use super::*;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

// ---------------------------------------------------------------- imágenes de sistemas operativos

/// Bytes del principio del archivo que se miran: el área de sistema de una ISO (32 KiB) y sus descriptores de volumen.
pub const CABECERA: usize = 64 * 1024;
/// Bytes del final que se miran (el bloque `koly` de un `.dmg`).
pub const COLA: usize = 512;
const MAX_IMAGENES: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formato {
    Iso,
    Disco,
    Xz,
    Gz,
    Zst,
    Dmg,
}

impl Formato {
    pub fn clave(self) -> &'static str {
        match self {
            Formato::Iso => "iso",
            Formato::Disco => "disco",
            Formato::Xz => "xz",
            Formato::Gz => "gz",
            Formato::Zst => "zst",
            Formato::Dmg => "dmg",
        }
    }
    /// El programa que lo descomprime a la salida estándar, si hace falta uno.
    pub fn descompresor(self) -> Option<&'static str> {
        match self {
            Formato::Xz => Some("xz"),
            Formato::Gz => Some("gzip"),
            Formato::Zst => Some("zstd"),
            Formato::Dmg => Some("dmg2img"),
            Formato::Iso | Formato::Disco => None,
        }
    }
}

/// Cómo se arma el USB: la imagen tal cual (Linux, BSD y casi todo lo demás) o el modo Windows (GPT, FAT32 y los archivos de la ISO).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    Imagen,
    Windows,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Deteccion {
    pub formato: Formato,
    /// El modo, o por qué esta imagen no sirve para un USB arrancable.
    pub modo: Result<Modo, &'static str>,
    /// El identificador de volumen de una ISO (p. ej. «CCCOMA_X64FRE_ES-ES_DV9»).
    pub etiqueta: Option<String>,
}

fn en(c: &[u8], desde: usize, firma: &[u8]) -> bool {
    c.get(desde..desde + firma.len()) == Some(firma)
}

/// Qué es la imagen, por su contenido (no por su extensión): el principio del archivo y sus últimos 512 bytes.
pub fn detectar(cabecera: &[u8], cola: &[u8]) -> Deteccion {
    let solo = |formato| Deteccion {
        formato,
        modo: Ok(Modo::Imagen),
        etiqueta: None,
    };
    if en(cabecera, 0, &[0xfd, b'7', b'z', b'X', b'Z', 0]) {
        return solo(Formato::Xz);
    }
    if en(cabecera, 0, &[0x1f, 0x8b]) {
        return solo(Formato::Gz);
    }
    if en(cabecera, 0, &[0x28, 0xb5, 0x2f, 0xfd]) {
        return solo(Formato::Zst);
    }
    if en(cola, 0, b"koly") {
        return solo(Formato::Dmg);
    }
    if !en(cabecera, 0x8001, b"CD001") {
        return solo(Formato::Disco);
    }
    let etiqueta = cabecera
        .get(0x8028..0x8048)
        .map(|b| String::from_utf8_lossy(b).trim().to_string())
        .filter(|e| !e.is_empty());
    // Una ISO «híbrida» trae una tabla de particiones (MBR o GPT) en su área de sistema: grabada tal cual, arranca desde un USB.
    let hibrida = en(cabecera, 510, &[0x55, 0xaa]) || en(cabecera, 512, b"EFI PART");
    // Las ISO de Windows no son híbridas y guardan sus archivos en UDF (descriptores NSR02/NSR03 después de los de ISO 9660).
    let udf = (0x8000..CABECERA)
        .step_by(2048)
        .any(|s| en(cabecera, s + 1, b"NSR02") || en(cabecera, s + 1, b"NSR03"));
    let modo = if hibrida {
        Ok(Modo::Imagen)
    } else if udf {
        Ok(Modo::Windows)
    } else {
        Err("Esta ISO no se puede arrancar desde un USB: solo sirve para grabarla en un CD o DVD.")
    };
    Deteccion {
        formato: Formato::Iso,
        modo,
        etiqueta,
    }
}

pub struct Analisis {
    pub ruta: PathBuf,
    pub tamano: u64,
    pub deteccion: Deteccion,
}

impl Analisis {
    pub fn json(&self) -> Value {
        let d = &self.deteccion;
        json!({
            "ruta": self.ruta.to_string_lossy(), "nombre": self.ruta.file_name().map(|n| n.to_string_lossy().to_string()),
            "tamano": self.tamano, "formato": d.formato.clave(), "etiqueta": d.etiqueta,
            "tipo": match d.modo { Ok(Modo::Imagen) => "imagen", Ok(Modo::Windows) => "windows", Err(_) => "no-arrancable" },
            "problema": d.modo.err(),
        })
    }
}

/// Lee un archivo de imagen elegido por el usuario. Solo archivos comunes con ruta absoluta (nunca un dispositivo, una carpeta ni `/proc`).
pub fn analizar(ruta: &str) -> Result<Analisis, Error> {
    let invalida = || Error::Http(400, "Elige un archivo de imagen (ISO, IMG o DMG).".into());
    if !ruta.starts_with('/') || ruta.len() > 4096 || ruta.contains('\0') {
        return Err(invalida());
    }
    let ruta = PathBuf::from(ruta);
    let m = std::fs::metadata(&ruta)
        .map_err(|_| Error::Http(404, "No se encontró ese archivo.".into()))?;
    if !m.is_file() {
        return Err(invalida());
    }
    let mut f = std::fs::File::open(&ruta)
        .map_err(|_| Error::Http(403, "No se pudo leer ese archivo.".into()))?;
    let mut cabecera = Vec::with_capacity(CABECERA);
    (&mut f)
        .take(CABECERA as u64)
        .read_to_end(&mut cabecera)
        .map_err(|_| Error::Http(403, "No se pudo leer ese archivo.".into()))?;
    let mut cola = Vec::new();
    if m.len() >= COLA as u64 && f.seek(SeekFrom::End(-(COLA as i64))).is_ok() {
        let _ = (&mut f).take(COLA as u64).read_to_end(&mut cola);
    }
    Ok(Analisis {
        tamano: m.len(),
        deteccion: detectar(&cabecera, &cola),
        ruta,
    })
}

/// ¿El nombre parece una imagen? Solo para ofrecerla en la lista: lo que se graba se decide por el contenido.
pub fn es_imagen(nombre: &str) -> bool {
    let n = nombre.to_ascii_lowercase();
    if n.starts_with('.') {
        return false;
    }
    let base = ["xz", "gz", "zst"]
        .iter()
        .find_map(|c| n.strip_suffix(&format!(".{c}")))
        .unwrap_or(&n);
    n.ends_with(".dmg") || [".iso", ".img", ".raw"].iter().any(|e| base.ends_with(e))
}

/// Las imágenes de esas carpetas (sin entrar en subcarpetas), de la más nueva a la más vieja.
pub fn imagenes_en(carpetas: &[PathBuf]) -> Vec<Value> {
    let mut lista: Vec<(std::time::SystemTime, Value)> = Vec::new();
    for c in carpetas {
        let Ok(l) = std::fs::read_dir(c) else {
            continue;
        };
        for e in l.flatten() {
            let nombre = e.file_name().to_string_lossy().to_string();
            if !es_imagen(&nombre) {
                continue;
            }
            let Ok(m) = std::fs::metadata(e.path()) else {
                continue;
            };
            if !m.is_file() {
                continue;
            }
            let cuando = m.modified().unwrap_or(std::time::UNIX_EPOCH);
            lista.push((cuando, json!({ "nombre": nombre, "ruta": e.path().to_string_lossy(), "tamano": m.len(),
                "modificado": cuando.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) })));
        }
    }
    lista.sort_by_key(|x| std::cmp::Reverse(x.0));
    lista
        .into_iter()
        .take(MAX_IMAGENES)
        .map(|(_, v)| v)
        .collect()
}

/// Dónde se buscan imágenes: Descargas y la carpeta personal.
pub fn carpetas_de_imagenes() -> Vec<PathBuf> {
    let Some(casa) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let mut c: Vec<PathBuf> = ["Descargas", "Downloads", "Escritorio", "Desktop"]
        .iter()
        .map(|n| casa.join(n))
        .filter(|p| p.is_dir())
        .collect();
    c.push(casa);
    c
}

/// Cuánto ocupa la imagen ya descomprimida, si se puede saber sin descomprimirla: una ISO o un disco crudo, lo que dice el índice de un `.xz`.
pub fn tamano_de_los_datos(a: &Analisis, sis: &Sistema) -> Option<u64> {
    match a.deteccion.formato {
        Formato::Iso | Formato::Disco => Some(a.tamano),
        Formato::Xz => {
            // `xz --robot --list`: la línea «totals» trae, separados por tabuladores, flujos, bloques, comprimido y descomprimido
            let salida = sis
                .ejecutar(
                    &Orden::nueva("xz")
                        .args(["--robot", "--list", "--"])
                        .arg(a.ruta.to_string_lossy()),
                )
                .ok()?;
            salida
                .lines()
                .find(|l| l.starts_with("totals\t"))?
                .split('\t')
                .nth(4)?
                .parse()
                .ok()
        }
        Formato::Gz | Formato::Zst | Formato::Dmg => None,
    }
}
