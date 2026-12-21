//! Compresión, extracción y lectura del texto de documentos de oficina. Corre como proceso aparte (`solhd --ayudante
//! comprimidos …`) con la memoria limitada, porque procesa archivos de terceros: si algo sale mal solo muere el ayudante.
//! Reglas de seguridad: rutas internas sin `..` ni absolutas, nada de enlaces ni archivos especiales, límites de
//! entradas y de tamaño expandido, y los archivos se crean siempre con «crear nuevo» (nunca se pisa nada).
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const MAX_ENTRADAS: usize = 20_000;
const MAX_EXPANDIDO: u64 = 8 * 1024 * 1024 * 1024;
const BLOQUE: i64 = 256 * 1024;
const MEMORIA_MAX: u64 = 512 * 1024 * 1024;
const S_IFMT: u32 = 0o170000;
const S_IFREG: u32 = 0o100000;
const S_IFDIR: u32 = 0o040000;

type R<T> = Result<T, String>;

fn io_err(e: io::Error) -> String {
    e.to_string()
}

fn destino_seguro(salida: &Path, nombre: &str) -> R<PathBuf> {
    let partes: Vec<&str> = nombre
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if nombre.starts_with('/')
        || nombre.contains('\\')
        || partes.is_empty()
        || partes.contains(&"..")
        || partes.len() > 128
    {
        return Err(format!("Ruta interna inválida: {nombre:?}"));
    }
    Ok(partes.iter().fold(salida.to_path_buf(), |r, p| r.join(p)))
}

/// Archivo de progreso «hecho total», que lee solhd mientras el ayudante trabaja. Se reescribe como mucho cada 256 KiB.
pub struct Avance {
    ruta: PathBuf,
    temporal: PathBuf,
    hecho: u64,
    total: u64,
    ultimo: i64,
}

impl Avance {
    fn nuevo(ruta: &Path) -> Avance {
        let mut t = ruta.as_os_str().to_owned();
        t.push(".tmp");
        Avance {
            ruta: ruta.to_path_buf(),
            temporal: PathBuf::from(t),
            hecho: 0,
            total: 0,
            ultimo: -BLOQUE,
        }
    }

    fn registrar(&mut self, n: u64) -> R<()> {
        self.hecho += n;
        if self.hecho as i64 - self.ultimo < BLOQUE {
            return Ok(());
        }
        self.ultimo = self.hecho as i64;
        fs::write(&self.temporal, format!("{} {}", self.hecho, self.total)).map_err(io_err)?;
        fs::rename(&self.temporal, &self.ruta).map_err(io_err)
    }

    /// Copia exactamente `tamano` bytes; si el origen termina antes, es un error.
    fn copiar(
        &mut self,
        origen: &mut impl Read,
        destino: &mut impl Write,
        tamano: u64,
        informar: bool,
    ) -> R<()> {
        let mut restante = tamano;
        let mut buf = vec![0u8; BLOQUE as usize];
        while restante > 0 {
            let n = origen
                .read(&mut buf[..restante.min(BLOQUE as u64) as usize])
                .map_err(io_err)?;
            if n == 0 {
                return Err("El archivo terminó antes del tamaño esperado.".into());
            }
            destino.write_all(&buf[..n]).map_err(io_err)?;
            restante -= n as u64;
            if informar {
                self.registrar(n as u64)?;
            } else {
                self.hecho += n as u64;
            }
        }
        Ok(())
    }
}

/// Lector que informa de lo leído (del archivo comprimido, que es lo que mide el avance de un `.tar.*`).
struct Contador<'a, T: Read> {
    interno: T,
    avance: &'a std::cell::RefCell<Avance>,
}

impl<T: Read> Read for Contador<'_, T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.interno.read(buf)?;
        self.avance
            .borrow_mut()
            .registrar(n as u64)
            .map_err(io::Error::other)?;
        Ok(n)
    }
}

/// Abre sin seguir enlaces ni bloquearse con tuberías o dispositivos.
fn abrir_archivo(ruta: &Path) -> R<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(ruta)
        .map_err(io_err)
}

fn crear_nuevo(ruta: &Path) -> R<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(ruta)
        .map_err(io_err)
}

// ---------------------------------------------------------------- extraer
/// Formatos que sabe abrir el descompresor integrado. RAR, 7z y otros no se adivinan por la extensión:
/// se detectan por la cabecera para dar un mensaje claro en vez de un error críptico de `tar`.
fn formato_no_soportado(magia: &[u8]) -> Option<&'static str> {
    if magia.starts_with(b"Rar!\x1a\x07") {
        Some("RAR")
    } else if magia.starts_with(&[0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c]) {
        Some("7z")
    } else if magia.starts_with(&[0x50, 0x4b]) // ZIP
        || magia.starts_with(&[0x1f, 0x8b])
        || magia.starts_with(b"BZh")
        || magia.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00])
        || (magia.len() >= 262 && &magia[257..262] == b"ustar")
    {
        None // ZIP, o TAR sin comprimir o con gzip/bzip2/xz
    } else {
        Some("desconocido")
    }
}

fn extraer(archivo: &Path, salida: &Path, avance: &mut Avance) -> R<()> {
    let mut f = abrir_archivo(archivo)?;
    let mut magia = [0u8; 512];
    let leidos = f.read(&mut magia).map_err(io_err)?;
    drop(f);
    if let Some(formato) = formato_no_soportado(&magia[..leidos]) {
        return Err(format!(
            "Formato {formato} no compatible: el descompresor integrado abre ZIP y TAR (.tar, .tar.gz, .tar.bz2, .tar.xz)."
        ));
    }
    fs::create_dir(salida).map_err(io_err)?;
    if leidos >= 2 && &magia[..2] == b"PK" {
        extraer_zip(archivo, salida, avance)
    } else {
        extraer_tar(archivo, salida, avance)
    }
}

fn extraer_zip(archivo: &Path, salida: &Path, avance: &mut Avance) -> R<()> {
    let mut paquete = zip::ZipArchive::new(abrir_archivo(archivo)?).map_err(|e| e.to_string())?;
    let n = paquete.len();
    let mut total: u64 = 0;
    for i in 0..n {
        total = total.saturating_add(paquete.by_index_raw(i).map_err(|e| e.to_string())?.size());
    }
    if n > MAX_ENTRADAS || total > MAX_EXPANDIDO {
        return Err("El archivo supera los límites de extracción.".into());
    }
    avance.total = total;
    for i in 0..n {
        let mut e = paquete.by_index(i).map_err(|e| e.to_string())?;
        if let Some(modo) = e.unix_mode() {
            let tipo = modo & S_IFMT;
            if tipo != 0 && tipo != S_IFREG && tipo != S_IFDIR {
                return Err("No se permiten enlaces ni archivos especiales.".into());
            }
        }
        let destino = destino_seguro(salida, &e.name().map_err(|e| e.to_string())?)?;
        if e.is_dir() {
            fs::create_dir_all(&destino).map_err(io_err)?;
        } else {
            if let Some(p) = destino.parent() {
                fs::create_dir_all(p).map_err(io_err)?;
            }
            let mut out = crear_nuevo(&destino)?;
            let tamano = e.size();
            avance.copiar(&mut e, &mut out, tamano, true)?;
        }
    }
    Ok(())
}

/// Elige el descompresor por los bytes iniciales (gzip, bzip2, xz o tar sin comprimir).
fn descompresor<'a>(origen: impl Read + 'a) -> R<Box<dyn Read + 'a>> {
    let mut r = BufReader::new(origen);
    let cabeza = r.fill_buf().map_err(io_err)?.to_vec();
    Ok(if cabeza.starts_with(&[0x1f, 0x8b]) {
        Box::new(flate2::read::MultiGzDecoder::new(r))
    } else if cabeza.starts_with(b"BZh") {
        Box::new(bzip2_rs::DecoderReader::new(r))
    } else if cabeza.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00]) {
        Box::new(lzma_rust2::XzReader::new(r, true))
    } else {
        Box::new(r)
    })
}

fn extraer_tar(archivo: &Path, salida: &Path, avance: &mut Avance) -> R<()> {
    let fuente = abrir_archivo(archivo)?;
    let progreso = std::cell::RefCell::new(Avance::nuevo(&avance.ruta));
    progreso.borrow_mut().total = fuente.metadata().map_err(io_err)?.size();
    let mut paquete = tar::Archive::new(descompresor(Contador {
        interno: fuente,
        avance: &progreso,
    })?);
    for (i, entrada) in paquete.entries().map_err(io_err)?.enumerate() {
        let mut e = entrada.map_err(io_err)?;
        let tamano = e.header().size().map_err(io_err)?;
        if i >= MAX_ENTRADAS || tamano > MAX_EXPANDIDO - avance.hecho {
            return Err("El archivo supera los límites de extracción.".into());
        }
        let nombre = String::from_utf8_lossy(&e.path_bytes()).into_owned();
        let tipo = e.header().entry_type();
        if (nombre == "." || nombre == "./") && tipo.is_dir() {
            continue;
        }
        let destino = destino_seguro(salida, &nombre)?;
        if tipo.is_dir() {
            fs::create_dir_all(&destino).map_err(io_err)?;
        } else if tipo.is_file() {
            if let Some(p) = destino.parent() {
                fs::create_dir_all(p).map_err(io_err)?;
            }
            let mut out = crear_nuevo(&destino)?;
            avance.copiar(&mut e, &mut out, tamano, false)?;
        } else {
            return Err("No se permiten enlaces ni archivos especiales.".into());
        }
    }
    Ok(())
}

/// Suma el tamaño de lo que produce la extracción sin escribir nada. Sirve para comprobar el espacio
/// libre antes de empezar; si el formato no se puede leer, se deja que `extraer` dé su error de siempre.
fn tamano_extraido(archivo: &Path) -> R<u64> {
    let mut f = abrir_archivo(archivo)?;
    let mut magia = [0u8; 512];
    let leidos = f.read(&mut magia).map_err(io_err)?;
    drop(f);
    if let Some(formato) = formato_no_soportado(&magia[..leidos]) {
        return Err(format!("Formato {formato} no compatible."));
    }
    if leidos >= 2 && &magia[..2] == b"PK" {
        let mut paquete =
            zip::ZipArchive::new(abrir_archivo(archivo)?).map_err(|e| e.to_string())?;
        let n = paquete.len();
        let mut total = 0u64;
        for i in 0..n {
            total =
                total.saturating_add(paquete.by_index_raw(i).map_err(|e| e.to_string())?.size());
        }
        if n > MAX_ENTRADAS || total > MAX_EXPANDIDO {
            return Err("El archivo supera los límites de extracción.".into());
        }
        Ok(total)
    } else {
        let mut paquete = tar::Archive::new(descompresor(abrir_archivo(archivo)?)?);
        let mut total = 0u64;
        for (i, entrada) in paquete.entries().map_err(io_err)?.enumerate() {
            if i >= MAX_ENTRADAS {
                return Err("El archivo supera los límites de extracción.".into());
            }
            total = total.saturating_add(entrada.map_err(io_err)?.header().size().map_err(io_err)?);
            if total > MAX_EXPANDIDO {
                return Err("El archivo supera los límites de extracción.".into());
            }
        }
        Ok(total)
    }
}

// ---------------------------------------------------------------- comprimir
struct Elemento {
    ruta: PathBuf,
    nombre: String,
    meta: fs::Metadata,
}

fn elementos(rutas: &[PathBuf]) -> R<Vec<Elemento>> {
    let mut pendientes: Vec<(PathBuf, String)> = rutas
        .iter()
        .map(|r| {
            (
                r.clone(),
                r.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            )
        })
        .collect();
    let mut obtenidos = Vec::new();
    while let Some((ruta, nombre)) = pendientes.pop() {
        let meta = fs::symlink_metadata(&ruta).map_err(io_err)?;
        if obtenidos.len() >= MAX_ENTRADAS || nombre.matches('/').count() > 128 {
            return Err("La selección supera el límite de entradas o de profundidad.".into());
        }
        let tipo = meta.mode() & S_IFMT;
        if tipo == S_IFDIR {
            for h in fs::read_dir(&ruta).map_err(io_err)? {
                let h = h.map_err(io_err)?;
                pendientes.push((
                    h.path(),
                    format!("{nombre}/{}", h.file_name().to_string_lossy()),
                ));
            }
        } else if tipo != S_IFREG {
            return Err(format!(
                "No se puede comprimir un enlace o archivo especial: {}",
                ruta.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
        obtenidos.push(Elemento { ruta, nombre, meta });
    }
    Ok(obtenidos)
}

fn comprimir(nombre: &str, salida: &Path, rutas: &[PathBuf], avance: &mut Avance) -> R<()> {
    let lista = elementos(rutas)?;
    avance.total = lista
        .iter()
        .filter(|e| e.meta.mode() & S_IFMT == S_IFREG)
        .map(|e| e.meta.len())
        .sum();
    let minus = nombre.to_lowercase();
    if minus.ends_with(".zip") {
        let mut z = zip::ZipWriter::new(crear_nuevo(salida)?);
        for e in &lista {
            let opciones = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .large_file(true)
                .unix_permissions(e.meta.mode() & 0o777);
            if e.meta.mode() & S_IFMT == S_IFDIR {
                z.add_directory(&e.nombre, opciones)
                    .map_err(|x| x.to_string())?;
            } else {
                let mut origen = abrir_archivo(&e.ruta)?;
                z.start_file(&e.nombre, opciones)
                    .map_err(|x| x.to_string())?;
                avance.copiar(&mut origen, &mut z, e.meta.len(), true)?;
            }
        }
        z.finish().map_err(|x| x.to_string())?;
    } else if minus.ends_with(".tar.gz") {
        let mut t = tar::Builder::new(flate2::write::GzEncoder::new(
            crear_nuevo(salida)?,
            flate2::Compression::default(),
        ));
        for e in &lista {
            let mut cab = tar::Header::new_gnu();
            cab.set_metadata(&e.meta);
            if e.meta.mode() & S_IFMT == S_IFDIR {
                cab.set_size(0);
                t.append_data(&mut cab, &e.nombre, io::empty())
                    .map_err(io_err)?;
            } else {
                let origen = abrir_archivo(&e.ruta)?;
                // Si cambió entre listar y leer, es mejor fallar que escribir algo inconsistente.
                let ahora = origen.metadata().map_err(io_err)?;
                if ahora.mode() & S_IFMT != S_IFREG || ahora.len() != e.meta.len() {
                    return Err(format!(
                        "La entrada cambió durante la compresión: {}",
                        e.ruta.file_name().unwrap_or_default().to_string_lossy()
                    ));
                }
                let cell = std::cell::RefCell::new(std::mem::replace(
                    avance,
                    Avance::nuevo(Path::new("")),
                ));
                let r = t.append_data(
                    &mut cab,
                    &e.nombre,
                    Contador {
                        interno: origen,
                        avance: &cell,
                    },
                );
                *avance = cell.into_inner();
                r.map_err(io_err)?;
            }
        }
        t.into_inner().map_err(io_err)?.finish().map_err(io_err)?;
    } else {
        return Err("Usa un nombre terminado en .zip o .tar.gz.".into());
    }
    Ok(())
}

// ---------------------------------------------------------------- texto de documentos de oficina
const LIMITE_XML: u64 = 2 * 1024 * 1024;

fn numero_de(n: &str) -> Option<u64> {
    let medio = n.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?;
    if medio.is_empty() || !medio.bytes().all(|b| b.is_ascii_digit()) {
        None
    } else {
        medio.parse().ok()
    }
}

pub fn oficina(ruta: &Path) -> R<serde_json::Value> {
    let mut paquete = zip::ZipArchive::new(abrir_archivo(ruta)?).map_err(|e| e.to_string())?;
    let ext = ruta
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut nombres: Vec<String> = match ext.as_str() {
        "docx" => vec!["word/document.xml".into()],
        "odt" => vec!["content.xml".into()],
        _ => {
            let mut v: Vec<(u64, String)> = paquete
                .file_names()
                .filter_map(|n| n.ok())
                .filter_map(|n| numero_de(&n).map(|k| (k, n.to_string())))
                .collect();
            v.sort();
            v.into_iter().map(|(_, n)| n).collect()
        }
    };
    if nombres.is_empty() {
        return Err("El documento no contiene texto compatible.".into());
    }
    let mut parcial = nombres.len() > 100;
    nombres.truncate(100);
    let (mut partes, mut usados): (Vec<String>, u64) = (Vec::new(), 0);
    for nombre in &nombres {
        let mut e = paquete.by_name(nombre).map_err(|_| nombre.clone())?;
        if e.size() > LIMITE_XML - usados {
            parcial = true;
            break;
        }
        let mut xml = Vec::new();
        e.by_ref()
            .take(LIMITE_XML)
            .read_to_end(&mut xml)
            .map_err(io_err)?;
        usados += xml.len() as u64;
        let crudo = String::from_utf8_lossy(&xml);
        if crudo.contains("<!DOCTYPE") || crudo.contains("<!ENTITY") {
            return Err("Declaración XML no admitida.".into());
        }
        let doc = roxmltree::Document::parse(&crudo).map_err(|e| e.to_string())?;
        for nodo in doc
            .descendants()
            .filter(|n| n.is_element() && matches!(n.tag_name().name(), "p" | "h"))
        {
            partes.push(
                nodo.descendants()
                    .filter(|d| d.is_text())
                    .filter_map(|d| d.text())
                    .collect::<String>()
                    .trim()
                    .to_string(),
            );
        }
    }
    let texto = partes
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let largo = texto.chars().count();
    let corto: String = texto.chars().take(131_072).collect();
    Ok(serde_json::json!({ "texto": corto, "parcial": parcial || largo > 131_072 }))
}

// ---------------------------------------------------------------- punto de entrada del ayudante
/// Orden para lanzar este mismo binario como ayudante (`solhd --ayudante comprimidos …`).
pub fn ayudante_comando() -> io::Result<std::process::Command> {
    ayudante_comando_para("comprimidos")
}

/// Orden para lanzar este mismo binario como otro ayudante (`solhd --ayudante NOMBRE …`).
pub fn ayudante_comando_para(nombre: &str) -> io::Result<std::process::Command> {
    let mut c = std::process::Command::new(std::env::current_exe()?);
    c.args(["--ayudante", nombre]);
    Ok(c)
}

/// Solo para el proceso ayudante real (lo llama `main`): limita el espacio de direcciones a 512 MiB.
pub fn limitar_memoria() {
    let l = libc::rlimit {
        rlim_cur: MEMORIA_MAX,
        rlim_max: MEMORIA_MAX,
    };
    // SAFETY: `l` es un rlimit válido durante la llamada; setrlimit solo cambia los límites del propio proceso.
    unsafe { libc::setrlimit(libc::RLIMIT_AS, &l) };
}

/// `comprimidos oficina|tamano RUTA` | `comprimidos extraer|comprimir NOMBRE SALIDA PROGRESO RUTAS…`. Devuelve el código de salida;
/// los errores van por la salida de errores (solhd los muestra al usuario).
pub fn ayudante(args: &[String]) -> i32 {
    let r = match args {
        [a, ruta] if a == "oficina" => oficina(Path::new(ruta)).and_then(|v| {
            io::stdout()
                .write_all(v.to_string().as_bytes())
                .map_err(io_err)
        }),
        [a, ruta] if a == "tamano" => tamano_extraido(Path::new(ruta)).and_then(|n| {
            io::stdout()
                .write_all(n.to_string().as_bytes())
                .map_err(io_err)
        }),
        [a, nombre, salida, progreso, rutas @ ..] if a == "extraer" || a == "comprimir" => {
            let mut avance = Avance::nuevo(Path::new(progreso));
            if a == "extraer" {
                match rutas {
                    [ruta] if fs::symlink_metadata(ruta).is_ok_and(|m| m.is_file()) => {
                        extraer(Path::new(ruta), Path::new(salida), &mut avance)
                    }
                    _ => Err("Elige un archivo comprimido regular.".into()),
                }
            } else {
                comprimir(
                    nombre,
                    Path::new(salida),
                    &rutas.iter().map(PathBuf::from).collect::<Vec<_>>(),
                    &mut avance,
                )
            }
        }
        _ => Err("Operación inválida.".into()),
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(test)]
mod pruebas_de_destino {
    use super::*;

    #[test]
    fn un_comprimido_no_escribe_fuera_de_su_carpeta() {
        let salida = Path::new("/tmp/salida");
        for mala in [
            "../fuera",
            "a/../../fuera",
            "/etc/passwd",
            "a\\b",
            "",
            ".",
            "./",
        ] {
            assert!(destino_seguro(salida, mala).is_err(), "{mala:?}");
        }
        assert!(destino_seguro(salida, &"a/".repeat(129)).is_err());
        assert_eq!(
            destino_seguro(salida, "./a//b.txt").unwrap(),
            salida.join("a/b.txt")
        );
    }
}
