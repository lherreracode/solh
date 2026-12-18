//! Modelos en disco: `<base>/<org>--<nombre>/<commit>/`, con `modelo.json` escrito al final, cuando todo quedó verificado. Una
//! carpeta sin `modelo.json` es una descarga a medias (se puede reanudar).
//!
//! Descarga: cada archivo va a `<nombre>.parcial` (creado con `O_NOFOLLOW`, modo 0600). Si ya existe, se pide el resto con
//! `Range`. Al terminar se comprueba el tamaño y el hash (SHA-256 de LFS o el id de git), y solo entonces se renombra.
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use sha1::Sha1;
use sha2::{Digest, Sha256};

use crate::hub::{self, ArchivoHub, Perfil};
use crate::{http, Error};

const REGISTRO: &str = "modelo.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchivoLocal {
    pub ruta: String,
    pub tamano: u64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub sha256: Option<String>,
    pub git: String,
}

/// Lo que dice `modelo.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeloLocal {
    pub repo: String,
    pub revision: String,
    pub archivos: Vec<ArchivoLocal>,
    /// Segundos desde 1970.
    pub descargado: u64,
}

impl ModeloLocal {
    pub fn bytes(&self) -> u64 {
        self.archivos.iter().map(|a| a.tamano).sum()
    }
}

/// Un modelo en la carpeta de modelos: completo o a medio bajar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instalado {
    pub repo: String,
    pub revision: String,
    pub carpeta: PathBuf,
    /// `None` si la descarga no terminó.
    pub registro: Option<ModeloLocal>,
}

/// Avance de una descarga.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Avance {
    /// Ya se sabe qué bajar: commit, archivos y bytes en total (incluido lo que ya estaba).
    Plan {
        revision: String,
        archivos: usize,
        total: u64,
    },
    /// Bytes ya en disco del total.
    Bytes {
        archivo: String,
        hechos: u64,
        total: u64,
    },
    Verificando {
        archivo: String,
    },
}

pub fn carpeta_de(base: &Path, repo: &str, revision: &str) -> Result<PathBuf, Error> {
    if !hub::repo_valido(repo) || !hub::sha_valido(revision) {
        return Err(Error::Validacion(format!("{repo:?} @ {revision:?}")));
    }
    Ok(base.join(repo.replace('/', "--")).join(revision))
}

/// Crea `carpeta` (y lo que falte hasta `base`) y comprueba que ninguna parte desde `base` sea un enlace simbólico.
fn preparar_carpeta(base: &Path, carpeta: &Path) -> Result<(), Error> {
    fs::create_dir_all(carpeta).map_err(|e| Error::Disco(format!("{}: {e}", carpeta.display())))?;
    let relativa = carpeta
        .strip_prefix(base)
        .map_err(|_| Error::Validacion("la carpeta queda fuera de la de modelos".into()))?;
    let mut actual = base.to_path_buf();
    for parte in std::iter::once(None).chain(relativa.components().map(Some)) {
        if let Some(p) = parte {
            actual.push(p);
        }
        let m = fs::symlink_metadata(&actual)
            .map_err(|e| Error::Disco(format!("{}: {e}", actual.display())))?;
        if !m.is_dir() || m.file_type().is_symlink() {
            return Err(Error::Validacion(format!(
                "{} no es una carpeta común",
                actual.display()
            )));
        }
    }
    Ok(())
}

/// Crea `<carpeta>/<sub>` (una sola capa, p. ej. `voices`) y comprueba que no sea un enlace simbólico ni otra cosa que una carpeta.
fn preparar_subcarpeta(carpeta: &Path, sub: &str) -> Result<(), Error> {
    if sub.is_empty() || sub.contains(['/', '\\', '.']) {
        return Err(Error::Validacion(format!("subcarpeta no válida: {sub:?}")));
    }
    let ruta = carpeta.join(sub);
    let disco = |e: std::io::Error| Error::Disco(format!("{}: {e}", ruta.display()));
    match fs::symlink_metadata(&ruta) {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&ruta).map_err(disco)?
        }
        Err(e) => return Err(disco(e)),
    }
    let m = fs::symlink_metadata(&ruta).map_err(disco)?;
    if !m.is_dir() || m.file_type().is_symlink() {
        return Err(Error::Validacion(format!(
            "{} no es una carpeta común",
            ruta.display()
        )));
    }
    Ok(())
}

/// Bytes libres en el sistema de archivos de `ruta`.
fn libre(ruta: &Path) -> Option<u64> {
    let c = std::ffi::CString::new(ruta.as_os_str().as_encoded_bytes()).ok()?;
    // SAFETY: `statvfs` es una estructura de enteros: todo en cero es un valor válido.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` es una cadena C válida y `s` es memoria propia del tamaño correcto.
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    Some(s.f_bavail as u64 * s.f_frsize as u64)
}

enum Hash {
    Sha256(Sha256),
    Git(Sha1),
}

impl Hash {
    fn nuevo(a: &ArchivoHub) -> Self {
        match a.sha256 {
            Some(_) => Hash::Sha256(Sha256::new()),
            None => {
                let mut h = Sha1::new();
                h.update(format!("blob {}\0", a.tamano).as_bytes());
                Hash::Git(h)
            }
        }
    }
    fn agregar(&mut self, b: &[u8]) {
        match self {
            Hash::Sha256(h) => h.update(b),
            Hash::Git(h) => h.update(b),
        }
    }
    fn coincide(self, a: &ArchivoHub) -> bool {
        match (self, &a.sha256) {
            (Hash::Sha256(h), Some(e)) => format!("{:x}", h.finalize()) == *e,
            (Hash::Git(h), None) => format!("{:x}", h.finalize()) == a.git,
            _ => false,
        }
    }
}

fn abrir_parcial(ruta: &Path) -> Result<File, Error> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(ruta)
        .map_err(|e| Error::Disco(format!("{}: {e}", ruta.display())))
}

/// Baja `a` a `carpeta`, reanudando lo que haya en `.parcial`. Al volver, el archivo final existe y está verificado.
#[allow(clippy::too_many_arguments)]
fn bajar_archivo(
    base_hub: &str,
    repo: &str,
    sha: &str,
    a: &ArchivoHub,
    carpeta: &Path,
    hechos_antes: u64,
    total: u64,
    cancelar: &AtomicBool,
    avance: &mut dyn FnMut(Avance),
) -> Result<(), Error> {
    let final_ = carpeta.join(&a.ruta);
    let parcial = carpeta.join(format!("{}.parcial", a.ruta));
    let disco = |e: std::io::Error| Error::Disco(format!("{}: {e}", parcial.display()));
    let mut archivo = abrir_parcial(&parcial)?;
    let mut ya = archivo.metadata().map_err(disco)?.len();
    if ya > a.tamano {
        archivo.set_len(0).map_err(disco)?;
        ya = 0;
    }
    // El hash empieza por lo que ya estaba en el .parcial.
    let mut hash = Hash::nuevo(a);
    let mut bufer = vec![0u8; 1 << 20];
    let mut leidos = 0u64;
    while leidos < ya {
        let n = archivo.read(&mut bufer).map_err(disco)?;
        if n == 0 {
            break;
        }
        hash.agregar(&bufer[..n]);
        leidos += n as u64;
    }
    if ya < a.tamano {
        let url = format!("{base_hub}/{repo}/resolve/{sha}/{}", a.ruta);
        let rango = format!("bytes={ya}-");
        let cabeceras: Vec<(&str, &str)> = if ya > 0 {
            vec![("Range", &rango)]
        } else {
            vec![]
        };
        let mut r = http::get(&url, &cabeceras)?;
        match r.estado {
            206 if ya > 0 => {}
            200 => {
                // El servidor ignoró el rango: se empieza de cero.
                if ya > 0 {
                    archivo.set_len(0).map_err(disco)?;
                    use std::io::Seek;
                    archivo.seek(std::io::SeekFrom::Start(0)).map_err(disco)?;
                    hash = Hash::nuevo(a);
                    ya = 0;
                }
            }
            e => return Err(Error::Hub(format!("{} respondió {e}", a.ruta))),
        }
        let mut hechos = ya;
        let mut ultimo_aviso = 0u64;
        loop {
            if cancelar.load(Ordering::Relaxed) {
                return Err(Error::Cancelado);
            }
            let n = r
                .read(&mut bufer)
                .map_err(|e| Error::Red(format!("{}: {e}", a.ruta)))?;
            if n == 0 {
                break;
            }
            if hechos + n as u64 > a.tamano {
                return Err(Error::Verificacion(format!(
                    "{}: el servidor mandó más de {} bytes",
                    a.ruta, a.tamano
                )));
            }
            archivo.write_all(&bufer[..n]).map_err(disco)?;
            hash.agregar(&bufer[..n]);
            hechos += n as u64;
            if hechos - ultimo_aviso >= 4 << 20 || hechos == a.tamano {
                ultimo_aviso = hechos;
                avance(Avance::Bytes {
                    archivo: a.ruta.clone(),
                    hechos: hechos_antes + hechos,
                    total,
                });
            }
        }
        if hechos != a.tamano {
            return Err(Error::Red(format!(
                "{}: la conexión terminó en {hechos} de {} bytes (se puede reanudar)",
                a.ruta, a.tamano
            )));
        }
    }
    avance(Avance::Verificando {
        archivo: a.ruta.clone(),
    });
    if !hash.coincide(a) {
        drop(archivo);
        let _ = fs::remove_file(&parcial);
        return Err(Error::Verificacion(format!(
            "{}: el contenido no coincide con el hash de Hugging Face",
            a.ruta
        )));
    }
    archivo.sync_all().map_err(disco)?;
    drop(archivo);
    fs::rename(&parcial, &final_).map_err(disco)?;
    Ok(())
}

/// Lo que se sabe de un repo antes de bajar los pesos: la revisión resuelta, los archivos que se bajarían, su `config.json` y lo
/// que se haya leído con [`Examen::leer`]. Lo leído se guarda: la descarga lo escribe sin volver a pedirlo.
#[derive(Debug, Clone)]
pub struct Examen {
    pub repo: String,
    pub revision: String,
    /// Solo los permitidos (`hub::permitido`).
    pub archivos: Vec<ArchivoHub>,
    /// `config.json`, ya verificado con su hash.
    pub config: String,
    /// Archivos ya bajados y verificados (incluido `config.json`).
    leidos: Vec<(String, Vec<u8>)>,
}

impl Examen {
    /// Bytes de los pesos (los `.safetensors`, o el `.pth` de Kokoro).
    pub fn bytes_pesos(&self) -> u64 {
        self.archivos
            .iter()
            .filter(|a| a.ruta.ends_with(".safetensors") || a.ruta.ends_with(".pth"))
            .map(|a| a.tamano)
            .sum()
    }

    /// Baja `nombre` (uno de `archivos`, de hasta `maximo` bytes), lo verifica con su hash y lo devuelve. Queda guardado para la
    /// descarga.
    pub fn leer(&mut self, hub_url: &str, nombre: &str, maximo: u64) -> Result<&[u8], Error> {
        if let Some(k) = self.leidos.iter().position(|(n, _)| n == nombre) {
            return Ok(&self.leidos[k].1);
        }
        let a = self
            .archivos
            .iter()
            .find(|a| a.ruta == nombre)
            .ok_or_else(|| Error::Hub(format!("{} no tiene {nombre}", self.repo)))?;
        let bytes = leer_verificado(hub_url, &self.repo, &self.revision, a, maximo)?;
        self.leidos.push((nombre.to_owned(), bytes));
        Ok(&self.leidos[self.leidos.len() - 1].1)
    }
}

/// Un archivo chico del repo en memoria, verificado con su hash (SHA-256 de LFS o id de git).
fn leer_verificado(
    hub_url: &str,
    repo: &str,
    sha: &str,
    a: &ArchivoHub,
    maximo: u64,
) -> Result<Vec<u8>, Error> {
    if a.tamano > maximo {
        return Err(Error::Hub(format!(
            "{repo}: {} de {} bytes (el límite es {maximo})",
            a.ruta, a.tamano
        )));
    }
    let r = http::get(&format!("{hub_url}/{repo}/resolve/{sha}/{}", a.ruta), &[])?;
    if r.estado != 200 {
        return Err(Error::Hub(format!("{} respondió {}", a.ruta, r.estado)));
    }
    let bytes = r.leer_todo(maximo as usize)?;
    let mut hash = Hash::nuevo(a);
    hash.agregar(&bytes);
    if bytes.len() as u64 != a.tamano || !hash.coincide(a) {
        return Err(Error::Verificacion(format!(
            "{}: el contenido no coincide con el hash de Hugging Face",
            a.ruta
        )));
    }
    Ok(bytes)
}

/// Resuelve `referencia`, lista los archivos y baja solo `config.json` (unos KB), para decidir antes de bajar gigas.
pub fn examinar(hub_url: &str, repo: &str, referencia: &str) -> Result<Examen, Error> {
    examinar_perfil(hub_url, repo, referencia, &Perfil::Texto)
}

/// Lo mismo que [`examinar`], para los archivos que acepta `perfil` (Whisper, Kokoro).
pub fn examinar_perfil(
    hub_url: &str,
    repo: &str,
    referencia: &str,
    perfil: &Perfil,
) -> Result<Examen, Error> {
    perfil.validar()?;
    let sha = hub::revision(hub_url, repo, referencia)?;
    let mut todos = hub::arbol(hub_url, repo, &sha)?;
    for carpeta in perfil.carpetas() {
        todos.extend(hub::arbol_en(hub_url, repo, &sha, Some(carpeta))?);
    }
    let archivos: Vec<ArchivoHub> = todos
        .into_iter()
        .filter(|a| perfil.permitido(&a.ruta))
        .collect();
    if let Some(falta) = perfil.faltante(repo, &archivos) {
        return Err(Error::Hub(falta));
    }
    let mut examen = Examen {
        repo: repo.to_owned(),
        revision: sha,
        archivos,
        config: String::new(),
        leidos: Vec::new(),
    };
    let config = examen.leer(hub_url, "config.json", 1 << 20)?.to_vec();
    examen.config = String::from_utf8(config)
        .map_err(|_| Error::Verificacion("config.json no es UTF-8".into()))?;
    Ok(examen)
}

/// Baja `repo` en la revisión `referencia` (rama, etiqueta o commit) a `base`. Lo que ya está completo y verificado no se vuelve a
/// bajar. `hub` es la URL de la API (`hub::HUB`).
pub fn descargar(
    hub_url: &str,
    base: &Path,
    repo: &str,
    referencia: &str,
    cancelar: &AtomicBool,
    avance: &mut dyn FnMut(Avance),
) -> Result<ModeloLocal, Error> {
    let examen = examinar(hub_url, repo, referencia)?;
    descargar_examinado(hub_url, base, examen, cancelar, avance)
}

/// Baja lo que [`examinar`] encontró (quien llama ya decidió que lo quiere).
pub fn descargar_examinado(
    hub_url: &str,
    base: &Path,
    examen: Examen,
    cancelar: &AtomicBool,
    avance: &mut dyn FnMut(Avance),
) -> Result<ModeloLocal, Error> {
    let Examen {
        repo,
        revision: sha,
        archivos,
        leidos,
        ..
    } = examen;
    let repo = repo.as_str();
    let carpeta = carpeta_de(base, repo, &sha)?;
    preparar_carpeta(base, &carpeta)?;
    for a in &archivos {
        if let Some((sub, _)) = a.ruta.split_once('/') {
            preparar_subcarpeta(&carpeta, sub)?;
        }
    }
    let total: u64 = archivos.iter().map(|a| a.tamano).sum();
    avance(Avance::Plan {
        revision: sha.clone(),
        archivos: archivos.len(),
        total,
    });

    // Lo que falta: todo menos los finales que ya están con el tamaño correcto (se verificaron antes de renombrarlos).
    let completo = |a: &ArchivoHub| {
        fs::symlink_metadata(carpeta.join(&a.ruta))
            .is_ok_and(|m| m.is_file() && m.len() == a.tamano)
    };
    let faltan: u64 = archivos
        .iter()
        .filter(|a| !completo(a))
        .map(|a| {
            let parcial = fs::symlink_metadata(carpeta.join(format!("{}.parcial", a.ruta)))
                .map_or(0, |m| m.len());
            a.tamano.saturating_sub(parcial)
        })
        .sum();
    if let Some(l) = libre(&carpeta) {
        // Margen de 256 MiB para no dejar el disco lleno.
        if l < faltan + (256 << 20) {
            return Err(Error::Disco(format!(
                "faltan {} MB y hay {} MB libres",
                faltan / 1_000_000,
                l / 1_000_000
            )));
        }
    }

    // Lo que ya se bajó y verificó al examinar se guarda sin pedirlo otra vez.
    for (nombre, bytes) in &leidos {
        let Some(a) = archivos.iter().find(|a| &a.ruta == nombre && !completo(a)) else {
            continue;
        };
        let parcial = carpeta.join(format!("{nombre}.parcial"));
        let disco = |e: std::io::Error| Error::Disco(format!("{}: {e}", parcial.display()));
        let mut f = abrir_parcial(&parcial)?;
        f.set_len(0).map_err(disco)?;
        f.write_all(bytes).map_err(disco)?;
        f.sync_all().map_err(disco)?;
        drop(f);
        fs::rename(&parcial, carpeta.join(&a.ruta)).map_err(disco)?;
    }

    let mut hechos = 0u64;
    for a in &archivos {
        if cancelar.load(Ordering::Relaxed) {
            return Err(Error::Cancelado);
        }
        if !completo(a) {
            bajar_archivo(
                hub_url, repo, &sha, a, &carpeta, hechos, total, cancelar, avance,
            )?;
        }
        hechos += a.tamano;
        avance(Avance::Bytes {
            archivo: a.ruta.clone(),
            hechos,
            total,
        });
    }

    let registro = ModeloLocal {
        repo: repo.to_owned(),
        revision: sha,
        archivos: archivos
            .iter()
            .map(|a| ArchivoLocal {
                ruta: a.ruta.clone(),
                tamano: a.tamano,
                sha256: a.sha256.clone(),
                git: a.git.clone(),
            })
            .collect(),
        descargado: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
    };
    let temporal = carpeta.join(format!("{REGISTRO}.parcial"));
    let json = serde_json::to_vec_pretty(&registro).map_err(|e| Error::Disco(e.to_string()))?;
    let mut f = abrir_parcial(&temporal)?;
    let disco = |e: std::io::Error| Error::Disco(format!("{}: {e}", temporal.display()));
    f.set_len(0).map_err(disco)?;
    f.write_all(&json).map_err(disco)?;
    f.sync_all().map_err(disco)?;
    fs::rename(&temporal, carpeta.join(REGISTRO)).map_err(disco)?;
    Ok(registro)
}

/// Los modelos de `base`, completos y a medias, ordenados por repositorio.
pub fn listar(base: &Path) -> Vec<Instalado> {
    let mut lista = Vec::new();
    let Ok(repos) = fs::read_dir(base) else {
        return lista;
    };
    for r in repos.flatten() {
        let nombre = r.file_name().to_string_lossy().into_owned();
        let Some((org, modelo)) = nombre.split_once("--") else {
            continue;
        };
        let repo = format!("{org}/{modelo}");
        if !hub::repo_valido(&repo) || !r.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(revisiones) = fs::read_dir(r.path()) else {
            continue;
        };
        for v in revisiones.flatten() {
            let revision = v.file_name().to_string_lossy().into_owned();
            if !hub::sha_valido(&revision) || !v.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let carpeta = v.path();
            let registro = fs::read(carpeta.join(REGISTRO))
                .ok()
                .and_then(|b| serde_json::from_slice::<ModeloLocal>(&b).ok())
                .filter(|m| m.repo == repo && m.revision == revision);
            lista.push(Instalado {
                repo: repo.clone(),
                revision,
                carpeta,
                registro,
            });
        }
    }
    lista.sort_by(|a, b| (&a.repo, &a.revision).cmp(&(&b.repo, &b.revision)));
    lista
}

/// Borra un modelo (completo o a medias). La carpeta tiene que ser la que corresponde a `repo` y `revision` dentro de `base`.
pub fn borrar(base: &Path, repo: &str, revision: &str) -> Result<(), Error> {
    let carpeta = carpeta_de(base, repo, revision)?;
    let m = fs::symlink_metadata(&carpeta)
        .map_err(|e| Error::Disco(format!("{}: {e}", carpeta.display())))?;
    if !m.is_dir() || m.file_type().is_symlink() {
        return Err(Error::Validacion(format!(
            "{} no es una carpeta común",
            carpeta.display()
        )));
    }
    fs::remove_dir_all(&carpeta)
        .map_err(|e| Error::Disco(format!("{}: {e}", carpeta.display())))?;
    // Si era la única revisión, se va también la carpeta del repositorio.
    if let Some(padre) = carpeta.parent() {
        let _ = fs::remove_dir(padre);
    }
    Ok(())
}
