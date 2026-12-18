//! Lector mínimo de ZIP para los `.pth` de PyTorch: solo entradas **sin comprimir** (método 0), sin ZIP64, sin cifrado.
//!
//! Lo que entra de afuera se valida entero antes de usarlo: el directorio central tiene que caber en el archivo, cada entrada
//! tiene que coincidir con su cabecera local, los nombres no pueden salirse de la carpeta (`..`, `/`, `\`) y las entradas no se
//! pueden pisar entre sí. Nada se descomprime, así que no hay bombas de compresión.
use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};

use crate::error::{zip, Resultado};

const FIRMA_FIN: u32 = 0x0605_4b50;
const FIRMA_CENTRAL: u32 = 0x0201_4b50;
const FIRMA_LOCAL: u32 = 0x0403_4b50;
const LARGO_FIN: u64 = 22;
const MAX_COMENTARIO: u64 = 65_535;
/// El directorio central de un modelo grande son unos cientos de entradas: 16 MiB sobra.
const MAX_CENTRAL: u64 = 16 << 20;
pub const MAX_ENTRADAS: usize = 100_000;
pub const MAX_NOMBRE: usize = 512;

/// Una entrada sin comprimir: dónde están sus bytes dentro del archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entrada {
    pub nombre: String,
    pub desde: u64,
    pub largo: u64,
}

#[derive(Debug)]
pub struct Zip<R> {
    lector: R,
    entradas: Vec<Entrada>,
}

fn u16_en(b: &[u8], i: usize) -> Resultado<u16> {
    b.get(i..i + 2)
        .and_then(|s| <[u8; 2]>::try_from(s).ok())
        .map(u16::from_le_bytes)
        .ok_or_else(|| zip("registro cortado"))
}

fn u32_en(b: &[u8], i: usize) -> Resultado<u32> {
    b.get(i..i + 4)
        .and_then(|s| <[u8; 4]>::try_from(s).ok())
        .map(u32::from_le_bytes)
        .ok_or_else(|| zip("registro cortado"))
}

/// Un nombre que no puede salirse de su carpeta ni confundir a quien lo use.
fn nombre_valido(nombre: &str) -> bool {
    !nombre.is_empty()
        && nombre.len() <= MAX_NOMBRE
        && !nombre.starts_with('/')
        && !nombre.contains(['\0', '\\'])
        && nombre.split('/').all(|parte| parte != "..")
}

impl<R: Read + Seek> Zip<R> {
    pub fn abrir(mut lector: R) -> Resultado<Self> {
        let total = lector.seek(SeekFrom::End(0))?;
        if total < LARGO_FIN {
            return Err(zip("el archivo es demasiado corto (no es un .pth moderno)"));
        }
        // El registro final está en la cola: 22 bytes más un comentario de hasta 65 535.
        let cola_len = total.min(LARGO_FIN + MAX_COMENTARIO);
        lector.seek(SeekFrom::Start(total - cola_len))?;
        let mut cola = vec![0u8; cola_len as usize];
        lector.read_exact(&mut cola)?;
        let fin = (0..=cola.len() - LARGO_FIN as usize)
            .rev()
            .find(|&i| u32_en(&cola, i).is_ok_and(|f| f == FIRMA_FIN))
            .ok_or_else(|| zip("no es un ZIP (falta el registro final); los .pth anteriores a PyTorch 1.6 no se leen"))?;
        let comentario = u16_en(&cola, fin + 20)? as usize;
        if fin + LARGO_FIN as usize + comentario != cola.len() {
            return Err(zip(
                "el comentario final no coincide con el largo del archivo",
            ));
        }
        let pos_fin = total - cola_len + fin as u64;
        if u16_en(&cola, fin + 4)? != 0 || u16_en(&cola, fin + 6)? != 0 {
            return Err(zip("ZIP partido en varios discos"));
        }
        let n = u16_en(&cola, fin + 10)?;
        if n != u16_en(&cola, fin + 8)? {
            return Err(zip("la cuenta de entradas no coincide"));
        }
        let tam_central = u32_en(&cola, fin + 12)?;
        let pos_central = u32_en(&cola, fin + 16)?;
        if n == 0xFFFF || tam_central == u32::MAX || pos_central == u32::MAX {
            return Err(zip("ZIP64 no soportado"));
        }
        let (n, tam_central, pos_central) =
            (n as usize, u64::from(tam_central), u64::from(pos_central));
        if n > MAX_ENTRADAS || tam_central > MAX_CENTRAL {
            return Err(zip("demasiadas entradas"));
        }
        if pos_central.checked_add(tam_central) != Some(pos_fin) {
            return Err(zip(
                "el directorio central no está donde dice el registro final",
            ));
        }
        lector.seek(SeekFrom::Start(pos_central))?;
        let mut central = vec![0u8; tam_central as usize];
        lector.read_exact(&mut central)?;

        let mut entradas = Vec::with_capacity(n);
        let mut vistos = HashSet::new();
        let mut i = 0usize;
        for _ in 0..n {
            if u32_en(&central, i)? != FIRMA_CENTRAL {
                return Err(zip("entrada del directorio central dañada"));
            }
            let banderas = u16_en(&central, i + 8)?;
            let metodo = u16_en(&central, i + 10)?;
            let comprimido = u32_en(&central, i + 20)?;
            let tamano = u32_en(&central, i + 24)?;
            let n_nombre = u16_en(&central, i + 28)? as usize;
            let n_extra = u16_en(&central, i + 30)? as usize;
            let n_coment = u16_en(&central, i + 32)? as usize;
            let local = u32_en(&central, i + 42)?;
            let nombre = central
                .get(i + 46..i + 46 + n_nombre)
                .ok_or_else(|| zip("nombre cortado"))?;
            i += 46 + n_nombre + n_extra + n_coment;
            let nombre = std::str::from_utf8(nombre).map_err(|_| zip("nombre que no es UTF-8"))?;
            if !nombre_valido(nombre) {
                return Err(zip(format!("nombre de entrada no permitido: {nombre:?}")));
            }
            if nombre.ends_with('/') {
                continue; // una carpeta: no tiene datos
            }
            if banderas & 1 != 0 {
                return Err(zip("hay entradas cifradas"));
            }
            if metodo != 0 {
                return Err(zip(format!(
                    "la entrada {nombre:?} está comprimida: IA LH solo lee .pth sin comprimir (torch.save los guarda así)"
                )));
            }
            if comprimido != tamano || comprimido == u32::MAX || local == u32::MAX {
                return Err(zip(format!("tamaños inconsistentes en {nombre:?}")));
            }
            if !vistos.insert(nombre.to_owned()) {
                return Err(zip(format!("entrada repetida: {nombre:?}")));
            }
            // La cabecera local tiene que decir lo mismo; ahí está el largo real del nombre y del extra.
            let local = u64::from(local);
            lector.seek(SeekFrom::Start(local))?;
            let mut cab = [0u8; 30];
            lector
                .read_exact(&mut cab)
                .map_err(|_| zip("cabecera local cortada"))?;
            if u32_en(&cab, 0)? != FIRMA_LOCAL {
                return Err(zip(format!("cabecera local dañada en {nombre:?}")));
            }
            let l_nombre = u16_en(&cab, 26)? as usize;
            let l_extra = u64::from(u16_en(&cab, 28)?);
            let mut l_nom = vec![0u8; l_nombre];
            lector
                .read_exact(&mut l_nom)
                .map_err(|_| zip("cabecera local cortada"))?;
            if l_nom != nombre.as_bytes() {
                return Err(zip(format!("la cabecera local no coincide con {nombre:?}")));
            }
            let desde = local + 30 + l_nombre as u64 + l_extra;
            let largo = u64::from(tamano);
            if desde.checked_add(largo).is_none_or(|fin| fin > pos_central) {
                return Err(zip(format!("{nombre:?} se sale del archivo")));
            }
            entradas.push(Entrada {
                nombre: nombre.to_owned(),
                desde,
                largo,
            });
        }
        if i != central.len() {
            return Err(zip("sobran bytes en el directorio central"));
        }
        // Dos entradas no pueden compartir bytes: así un largo falso no lee los datos de otra.
        let mut rangos: Vec<(u64, u64)> = entradas
            .iter()
            .map(|e| (e.desde, e.desde + e.largo))
            .collect();
        rangos.sort_unstable();
        if rangos.windows(2).any(|w| w[0].1 > w[1].0) {
            return Err(zip("entradas que se pisan"));
        }
        Ok(Self { lector, entradas })
    }

    pub fn entradas(&self) -> &[Entrada] {
        &self.entradas
    }

    pub fn entrada(&self, nombre: &str) -> Option<&Entrada> {
        self.entradas.iter().find(|e| e.nombre == nombre)
    }

    /// Lee la entrada entera; falla si pasa de `maximo` bytes.
    pub fn leer(&mut self, entrada: &Entrada, maximo: u64) -> Resultado<Vec<u8>> {
        if entrada.largo > maximo {
            return Err(zip(format!("{:?} es demasiado grande", entrada.nombre)));
        }
        let mut datos = vec![0u8; entrada.largo as usize];
        self.lector.seek(SeekFrom::Start(entrada.desde))?;
        self.lector.read_exact(&mut datos)?;
        Ok(datos)
    }

    /// Lee `largo` bytes desde `desde` (relativo a la entrada). Quien llama ya validó que entran.
    pub fn leer_tramo(
        &mut self,
        entrada: &Entrada,
        desde: u64,
        largo: usize,
    ) -> Resultado<Vec<u8>> {
        let fin = desde.checked_add(largo as u64);
        if fin.is_none_or(|f| f > entrada.largo) {
            return Err(zip(format!("lectura fuera de {:?}", entrada.nombre)));
        }
        let mut datos = vec![0u8; largo];
        self.lector.seek(SeekFrom::Start(entrada.desde + desde))?;
        self.lector.read_exact(&mut datos)?;
        Ok(datos)
    }
}

/// Arma un ZIP sin comprimir en memoria, para las pruebas.
#[cfg(test)]
pub(crate) fn armar(entradas: &[(&str, &[u8])]) -> Vec<u8> {
    let mut salida = Vec::new();
    let mut central = Vec::new();
    for (nombre, datos) in entradas {
        let local = salida.len() as u32;
        salida.extend_from_slice(&FIRMA_LOCAL.to_le_bytes());
        salida.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // versión, banderas, método, hora, fecha
        salida.extend_from_slice(&0u32.to_le_bytes()); // crc (no se mira)
        salida.extend_from_slice(&(datos.len() as u32).to_le_bytes());
        salida.extend_from_slice(&(datos.len() as u32).to_le_bytes());
        salida.extend_from_slice(&(nombre.len() as u16).to_le_bytes());
        salida.extend_from_slice(&0u16.to_le_bytes());
        salida.extend_from_slice(nombre.as_bytes());
        salida.extend_from_slice(datos);
        central.extend_from_slice(&FIRMA_CENTRAL.to_le_bytes());
        central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&(datos.len() as u32).to_le_bytes());
        central.extend_from_slice(&(datos.len() as u32).to_le_bytes());
        central.extend_from_slice(&(nombre.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0; 12]); // extra, comentario, disco, atributos internos y externos
        central.extend_from_slice(&local.to_le_bytes());
        central.extend_from_slice(nombre.as_bytes());
    }
    let pos_central = salida.len() as u32;
    salida.extend_from_slice(&central);
    salida.extend_from_slice(&FIRMA_FIN.to_le_bytes());
    salida.extend_from_slice(&[0, 0, 0, 0]);
    salida.extend_from_slice(&(entradas.len() as u16).to_le_bytes());
    salida.extend_from_slice(&(entradas.len() as u16).to_le_bytes());
    salida.extend_from_slice(&(central.len() as u32).to_le_bytes());
    salida.extend_from_slice(&pos_central.to_le_bytes());
    salida.extend_from_slice(&0u16.to_le_bytes());
    salida
}

