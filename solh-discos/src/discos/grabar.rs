use super::*;
use std::io::Read;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

// ---------------------------------------------------------------- crear un USB arrancable

/// Trozo de lectura y escritura.
const TROZO: usize = 4 * 1024 * 1024;
/// El archivo más grande que admite FAT32 (4 GiB menos un byte).
pub const MAX_FAT32: u64 = 4 * 1024 * 1024 * 1024 - 1;
/// Tamaño de cada parte de `install.wim` al partirlo, en MiB (por debajo del límite de FAT32, con margen).
const PARTE_WIM_MIB: &str = "3800";
/// Espacio que se deja libre en el USB de Windows (tabla, sistema de archivos, redondeos).
const MARGEN_WINDOWS: u64 = 64 * 1024 * 1024;

/// Dónde se escribe la imagen: el dispositivo que abre udisks2 o, en simulado y en las pruebas, otra cosa.
pub trait Destino: Send {
    fn escribir(&mut self, desde: u64, datos: &[u8]) -> std::io::Result<()>;
    /// Lleva todo al medio físico y descarta la caché, para que la verificación lea lo que quedó grabado.
    fn sincronizar(&mut self) -> std::io::Result<()>;
    /// ¿Lo grabado desde `desde` es igual a `datos`?
    fn coincide(&mut self, desde: u64, datos: &[u8]) -> std::io::Result<bool>;
}

/// Un dispositivo (o archivo) abierto.
pub struct Archivo(pub std::fs::File);

impl Destino for Archivo {
    fn escribir(&mut self, desde: u64, datos: &[u8]) -> std::io::Result<()> {
        self.0.write_all_at(datos, desde)
    }
    fn sincronizar(&mut self) -> std::io::Result<()> {
        self.0.sync_all()?;
        use std::os::fd::AsRawFd;
        // SAFETY: el descriptor es de `self.0`, abierto mientras dure la llamada.
        unsafe { libc::posix_fadvise(self.0.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
        Ok(())
    }
    fn coincide(&mut self, desde: u64, datos: &[u8]) -> std::io::Result<bool> {
        let mut leido = vec![0u8; datos.len()];
        match self.0.read_exact_at(&mut leido, desde) {
            Ok(()) => Ok(leido == datos),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
            Err(e) => Err(e),
        }
    }
}

/// Una ISO montada en un dispositivo de bucle (solo lectura).
#[derive(Clone, Debug)]
pub struct IsoMontada {
    pub objeto: String,
    pub montaje: PathBuf,
}

/// Lo que hay que hacer, ya validado.
#[derive(Clone, Debug)]
pub struct Grabacion {
    pub nombre: String,
    pub ruta: String,
    pub tamano_disco: u64,
    pub imagen: PathBuf,
    pub formato: Formato,
    pub modo: Modo,
    /// Etiqueta del volumen FAT32 (solo en el modo Windows).
    pub etiqueta: String,
    pub verificar: bool,
    pub tamano_datos: Option<u64>,
    pub montados: Vec<String>,
}

/// La primera partición del disco, como la nombra el núcleo (`sda` → `sda1`, `mmcblk0` → `mmcblk0p1`).
pub fn particion_de(disco: &str) -> String {
    if disco.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{disco}p1")
    } else {
        format!("{disco}1")
    }
}

/// Comprueba el pedido contra los discos de ahora. Es la barrera final antes de tocar un disco: se graba un disco entero, extraíble, que no es del
/// sistema, con el nombre, el tamaño y la serie que vio el usuario.
pub fn planificar_grabacion(
    p: &Pedido,
    imagen: &Analisis,
    tamano_datos: Option<u64>,
    verificar: bool,
    discos: &[Disco],
) -> Result<Grabacion, Error> {
    let disco = match discos.iter().find(|d| d.ruta == p.ruta) {
        Some(d) => d,
        None if discos
            .iter()
            .any(|d| d.particiones.iter().any(|x| x.ruta == p.ruta)) =>
        {
            return Err(Error::Http(
                400,
                "Un USB arrancable ocupa todo el dispositivo: elige el disco, no una partición."
                    .into(),
            ))
        }
        None => {
            return Err(Error::Http(
                404,
                "No se encontró ese dispositivo (¿se desconectó?).".into(),
            ))
        }
    };
    disco
        .permitido()
        .map_err(|m| Error::Http(403, format!("No se puede grabar en este dispositivo: {m}")))?;
    confirmar_destino(p, disco, &disco.nombre, disco.tamano)?;
    let modo = imagen
        .deteccion
        .modo
        .map_err(|m| Error::Http(409, m.into()))?;
    if tamano_datos.is_some_and(|t| t > disco.tamano) {
        return Err(Error::Http(
            409,
            format!(
                "La imagen no entra en {}: ocupa más que el dispositivo.",
                disco.nombre
            ),
        ));
    }
    let base: String = imagen
        .deteccion
        .etiqueta
        .as_deref()
        .unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(Fs::Fat32.etiqueta_max())
        .collect();
    let etiqueta = etiqueta_valida(Fs::Fat32, if base.is_empty() { "WINDOWS" } else { &base })?;
    let mut montados: Vec<String> = Vec::new();
    if !disco.montajes.is_empty() {
        montados.push(disco.ruta.clone());
    }
    montados.extend(
        disco
            .particiones
            .iter()
            .filter(|x| !x.montajes.is_empty())
            .map(|x| x.ruta.clone()),
    );
    Ok(Grabacion {
        nombre: disco.nombre.clone(),
        ruta: disco.ruta.clone(),
        tamano_disco: disco.tamano,
        imagen: imagen.ruta.clone(),
        formato: imagen.deteccion.formato,
        modo,
        etiqueta,
        verificar,
        tamano_datos,
        montados,
    })
}

/// Avisos del trabajo: fase, mensaje y avance (0 a 1, o desconocido).
pub type Avisar<'a> = &'a dyn Fn(Fase, &str, Option<f64>);

pub fn grabar(g: &Grabacion, u: &dyn Udisks, sis: &Sistema, avisar: Avisar) -> Result<(), String> {
    match g.modo {
        Modo::Imagen => grabar_imagen(g, u, avisar),
        Modo::Windows => grabar_windows(g, u, sis, avisar),
    }
}

// ---------------------------------------------------------------- imagen tal cual

/// La imagen descomprimida, como un flujo de bytes. Los descompresores corren aparte, sin shell, con la ruta como argumento.
struct Fuente {
    lector: Box<dyn Read>,
    hijo: Option<Child>,
}

impl Fuente {
    fn abrir(imagen: &Path, formato: Formato) -> Result<Fuente, String> {
        let Some(programa) = formato.descompresor() else {
            let f = std::fs::File::open(imagen)
                .map_err(|e| format!("No se pudo leer la imagen: {e}"))?;
            return Ok(Fuente {
                lector: Box::new(f),
                hijo: None,
            });
        };
        let mut orden = Command::new(programa);
        match formato {
            Formato::Dmg => orden.arg("-s").arg(imagen).arg("-"),
            _ => orden.args(["-d", "-c", "--"]).arg(imagen),
        };
        let mut hijo = orden
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("No se pudo ejecutar {programa}: {e}"))?;
        let salida = hijo.stdout.take().ok_or("Sin salida del descompresor.")?;
        Ok(Fuente {
            lector: Box::new(salida),
            hijo: Some(hijo),
        })
    }
    /// Llena `b` todo lo que pueda (menos solo al final). Devuelve cuántos bytes leyó.
    fn leer(&mut self, b: &mut [u8]) -> Result<usize, String> {
        let mut n = 0;
        while n < b.len() {
            match self.lector.read(&mut b[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(format!("No se pudo leer la imagen: {e}")),
            }
        }
        Ok(n)
    }
    /// El descompresor tiene que haber terminado bien: si no, la imagen estaba dañada o cortada.
    fn terminar(mut self) -> Result<(), String> {
        if let Some(mut h) = self.hijo.take() {
            self.lector = Box::new(std::io::empty());
            let bien = h.wait().map(|e| e.success()).unwrap_or(false);
            if !bien {
                return Err("La imagen comprimida está dañada o incompleta.".into());
            }
        }
        Ok(())
    }
}

impl Drop for Fuente {
    fn drop(&mut self) {
        if let Some(h) = &mut self.hijo {
            let _ = h.kill();
            let _ = h.wait();
        }
    }
}

fn avance(hecho: u64, total: Option<u64>) -> Option<f64> {
    total
        .filter(|t| *t > 0)
        .map(|t| (hecho as f64 / t as f64).min(1.0))
}

fn grabar_imagen(g: &Grabacion, u: &dyn Udisks, avisar: Avisar) -> Result<(), String> {
    avisar(Fase::Preparando, "Soltando las unidades montadas…", None);
    for d in &g.montados {
        u.desmontar(d)
            .map_err(|e| format!("No se pudo desmontar {d}: {e}"))?;
    }
    let mut destino = u.abrir_dispositivo(&g.ruta)?;
    let no_entra = || {
        format!(
            "La imagen no entra en {}: ocupa más que el dispositivo.",
            g.nombre
        )
    };
    let mut fuente = Fuente::abrir(&g.imagen, g.formato)?;
    let mut b = vec![0u8; TROZO];
    let mut escrito = 0u64;
    avisar(
        Fase::Grabando,
        "Grabando la imagen…",
        avance(0, g.tamano_datos),
    );
    loop {
        let n = fuente.leer(&mut b)?;
        if n == 0 {
            break;
        }
        if escrito + n as u64 > g.tamano_disco {
            return Err(no_entra());
        }
        destino.escribir(escrito, &b[..n]).map_err(|e| {
            if e.raw_os_error() == Some(libc::ENOSPC) {
                no_entra()
            } else {
                format!("No se pudo escribir en {}: {e}", g.nombre)
            }
        })?;
        escrito += n as u64;
        avisar(
            Fase::Grabando,
            &format!("Grabando la imagen… {}", tamano_legible(escrito)),
            avance(escrito, g.tamano_datos),
        );
    }
    fuente.terminar()?;
    avisar(
        Fase::Grabando,
        "Terminando de escribir (puede tardar un poco)…",
        Some(1.0),
    );
    destino
        .sincronizar()
        .map_err(|e| format!("No se pudo terminar de escribir en {}: {e}", g.nombre))?;
    if g.verificar {
        avisar(Fase::Verificando, "Comprobando lo grabado…", Some(0.0));
        let mut fuente = Fuente::abrir(&g.imagen, g.formato)?;
        let mut leido = 0u64;
        loop {
            let n = fuente.leer(&mut b)?;
            if n == 0 {
                break;
            }
            if !destino
                .coincide(leido, &b[..n])
                .map_err(|e| format!("No se pudo leer {} para comprobarlo: {e}", g.nombre))?
            {
                return Err(format!("Lo grabado en {} no coincide con la imagen: el dispositivo puede estar fallando. Prueba con otro.", g.nombre));
            }
            leido += n as u64;
            avisar(
                Fase::Verificando,
                "Comprobando lo grabado…",
                avance(leido, Some(escrito)),
            );
        }
        fuente.terminar()?;
    }
    drop(destino);
    // que el sistema lea la tabla de particiones nueva
    u.releer(&g.ruta);
    Ok(())
}

fn tamano_legible(b: u64) -> String {
    let gb = b as f64 / 1e9;
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", b as f64 / 1e6)
    }
}

// ---------------------------------------------------------------- Windows

/// Busca `ruta` (con `/`) dentro de `base` sin distinguir mayúsculas, como las ve Windows.
fn buscar(base: &Path, ruta: &str) -> Option<PathBuf> {
    let mut actual = base.to_path_buf();
    for parte in ruta.split('/') {
        let e = std::fs::read_dir(&actual)
            .ok()?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(parte))?;
        actual = e.path();
    }
    Some(actual)
}

/// Archivos (no carpetas ni enlaces) bajo `base`, con su tamaño.
fn archivos_de(base: &Path, salida: &mut Vec<(PathBuf, u64)>) -> std::io::Result<()> {
    for e in std::fs::read_dir(base)? {
        let e = e?;
        let t = e.file_type()?;
        if t.is_dir() {
            archivos_de(&e.path(), salida)?;
        } else if t.is_file() {
            salida.push((e.path(), e.metadata()?.len()));
        }
    }
    Ok(())
}

fn grabar_windows(
    g: &Grabacion,
    u: &dyn Udisks,
    sis: &Sistema,
    avisar: Avisar,
) -> Result<(), String> {
    avisar(Fase::Preparando, "Abriendo la ISO…", None);
    let iso = u.montar_iso(&g.imagen)?;
    let r = copiar_windows(g, &iso.montaje, u, sis, avisar);
    u.soltar_iso(&iso);
    r
}

fn copiar_windows(
    g: &Grabacion,
    origen: &Path,
    u: &dyn Udisks,
    sis: &Sistema,
    avisar: Avisar,
) -> Result<(), String> {
    // Todo se comprueba antes de tocar el disco.
    let instalador =
        buscar(origen, "sources/install.wim").or_else(|| buscar(origen, "sources/install.esd"));
    if instalador.is_none() || buscar(origen, "efi/boot/bootx64.efi").is_none() {
        return Err("Esta ISO no es un instalador de Windows que arranque con UEFI (le falta sources/install.wim o efi/boot/bootx64.efi).".into());
    }
    let mut archivos = Vec::new();
    archivos_de(origen, &mut archivos).map_err(|e| format!("No se pudo leer la ISO: {e}"))?;
    let total: u64 = archivos.iter().map(|(_, t)| t).sum();
    if total + MARGEN_WINDOWS > g.tamano_disco {
        return Err(format!(
            "Windows no entra en {}: hacen falta {}.",
            g.nombre,
            tamano_legible(total + MARGEN_WINDOWS)
        ));
    }
    let partir: Option<PathBuf> = archivos
        .iter()
        .find(|(p, t)| {
            *t > MAX_FAT32
                && p.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case("install.wim"))
        })
        .map(|(p, _)| p.clone());
    if let Some((p, _)) = archivos
        .iter()
        .find(|(p, t)| *t > MAX_FAT32 && Some(p) != partir.as_ref())
    {
        return Err(format!(
            "{} pasa de 4 GB y no entra en FAT32.",
            p.strip_prefix(origen).unwrap_or(p).display()
        ));
    }
    if partir.is_some() && u.herramientas()["wimlib"] != true {
        return Err("El install.wim de esta ISO pasa de 4 GB y hay que partirlo: falta wimlib-imagex (paquete wimtools).".into());
    }
    // El disco: tabla GPT y una partición FAT32, que es lo que arranca el firmware UEFI.
    avisar(Fase::Preparando, "Soltando las unidades montadas…", None);
    for d in &g.montados {
        u.desmontar(d)
            .map_err(|e| format!("No se pudo desmontar {d}: {e}"))?;
    }
    avisar(Fase::Formateando, "Preparando el USB (GPT y FAT32)…", None);
    u.formatear(&g.ruta, Tabla::Gpt.tipo_udisks(), &Opciones::default())
        .map_err(|e| format!("No se pudo crear la tabla de particiones: {e}"))?;
    u.particionar_y_formatear(
        &g.ruta,
        Fs::Fat32.tipo_udisks(),
        &Opciones {
            etiqueta: g.etiqueta.clone(),
            ..Default::default()
        },
    )
    .map_err(|e| format!("No se pudo formatear: {e}"))?;
    let particion = particion_de(&g.ruta);
    let destino = u.montar(&particion)?;
    let r = copiar_archivos(
        origen,
        &destino,
        &archivos,
        partir.as_deref(),
        total,
        sis,
        avisar,
    );
    let soltar = u
        .desmontar(&particion)
        .map_err(|e| format!("No se pudo desmontar {particion}: {e}"));
    r.and(soltar)
}

fn copiar_archivos(
    origen: &Path,
    destino: &Path,
    archivos: &[(PathBuf, u64)],
    partir: Option<&Path>,
    total: u64,
    sis: &Sistema,
    avisar: Avisar,
) -> Result<(), String> {
    let mut copiado = 0u64;
    let mut b = vec![0u8; TROZO];
    avisar(
        Fase::Copiando,
        "Copiando los archivos de Windows…",
        avance(0, Some(total)),
    );
    for (archivo, tamano) in archivos {
        let relativa = archivo
            .strip_prefix(origen)
            .map_err(|_| "Ruta inesperada en la ISO.".to_string())?;
        let hacia = destino.join(relativa);
        if let Some(c) = hacia.parent() {
            std::fs::create_dir_all(c)
                .map_err(|e| format!("No se pudo crear {}: {e}", c.display()))?;
        }
        if Some(archivo.as_path()) == partir {
            copiado += tamano;
            continue;
        }
        let mut de = std::fs::File::open(archivo)
            .map_err(|e| format!("No se pudo leer {}: {e}", relativa.display()))?;
        let mut a = std::fs::File::create(&hacia)
            .map_err(|e| format!("No se pudo crear {}: {e}", relativa.display()))?;
        loop {
            let n = de
                .read(&mut b)
                .map_err(|e| format!("No se pudo leer {}: {e}", relativa.display()))?;
            if n == 0 {
                break;
            }
            std::io::Write::write_all(&mut a, &b[..n])
                .map_err(|e| format!("No se pudo copiar {}: {e}", relativa.display()))?;
            copiado += n as u64;
            avisar(
                Fase::Copiando,
                &format!("Copiando {}…", relativa.display()),
                avance(copiado, Some(total)),
            );
        }
    }
    if let Some(wim) = partir {
        avisar(
            Fase::Copiando,
            "Partiendo install.wim en partes que entran en FAT32 (tarda varios minutos)…",
            None,
        );
        let partes = destino
            .join(wim.strip_prefix(origen).unwrap_or(wim))
            .with_file_name("install.swm");
        let orden = Orden::nueva("wimlib-imagex")
            .arg("split")
            .arg(wim.to_string_lossy())
            .arg(partes.to_string_lossy())
            .arg(PARTE_WIM_MIB)
            .plazo(Duration::from_secs(4 * 3600));
        sis.ejecutar(&orden).map_err(|f| {
            format!(
                "No se pudo partir install.wim: {}",
                f.texto("wimlib-imagex")
                    .chars()
                    .take(300)
                    .collect::<String>()
            )
        })?;
    }
    avisar(
        Fase::Copiando,
        "Terminando de escribir (puede tardar un poco)…",
        Some(1.0),
    );
    sincronizar_carpeta(destino)
}

/// Lleva al medio todo lo escrito en ese sistema de archivos.
fn sincronizar_carpeta(c: &Path) -> Result<(), String> {
    use std::os::fd::AsRawFd;
    let f = std::fs::File::open(c).map_err(|e| format!("No se pudo abrir {}: {e}", c.display()))?;
    // SAFETY: el descriptor es de `f`, abierto mientras dure la llamada.
    if unsafe { libc::syncfs(f.as_raw_fd()) } != 0 {
        return Err(format!(
            "No se pudo terminar de escribir: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}
