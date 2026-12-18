//! Consultas a la API de Hugging Face: la revisión (commit) de un repositorio y la lista de archivos con sus hashes.
use serde::Deserialize;

use crate::{http, Error};

/// La API pública. Las pruebas usan un servidor local.
pub const HUB: &str = "https://huggingface.co";

/// Un archivo del repositorio según `/api/models/<repo>/tree/<sha>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoHub {
    pub ruta: String,
    pub tamano: u64,
    /// SHA-256 del contenido, para los archivos en LFS (los pesos).
    pub sha256: Option<String>,
    /// Id de git: SHA-1 de `blob <tamaño>\0<contenido>`. Es lo que se verifica en los archivos chicos.
    pub git: String,
}

/// `org/nombre` con letras, números, `.`, `_` y `-`, sin `..`.
pub fn repo_valido(repo: &str) -> bool {
    let parte = |p: &str| {
        !p.is_empty()
            && p.len() <= 96
            && p != "."
            && !p.contains("..")
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
            && !p.starts_with(['.', '-'])
    };
    matches!(repo.split_once('/'), Some((a, b)) if parte(a) && parte(b))
}

/// Un commit: 40 dígitos hexadecimales en minúscula.
pub fn sha_valido(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// Una rama o etiqueta para pedir la revisión (`main`, `v1.0`).
fn referencia_valida(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.contains("..")
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Los únicos archivos que se bajan: pesos Safetensors, su índice, configuración, tokenizador y licencia. Nunca `*.py`, `*.bin`
/// (pickle) ni nada ejecutable, y nada en subcarpetas.
pub fn permitido(nombre: &str) -> bool {
    const FIJOS: [&str; 7] = [
        "model.safetensors",
        "model.safetensors.index.json",
        "config.json",
        "generation_config.json",
        "tokenizer.json",
        "tokenizer_config.json",
        "LICENSE",
    ];
    if FIJOS.contains(&nombre) {
        return true;
    }
    // model-00001-of-00004.safetensors
    let Some(medio) = nombre
        .strip_prefix("model-")
        .and_then(|r| r.strip_suffix(".safetensors"))
    else {
        return false;
    };
    let digitos = |s: &str| s.len() == 5 && s.bytes().all(|b| b.is_ascii_digit());
    matches!(medio.split_once("-of-"), Some((a, b)) if digitos(a) && digitos(b))
}

/// Los pesos de Kokoro-82M: un `.pth` de PyTorch. Se acepta solo en este perfil, con ese nombre exacto y verificado con su hash; no
/// se ejecuta nunca: `ia-pth` lo lee con un pickle restringido y lo convierte a Safetensors (`solh-ia convertir`).
pub const PESOS_KOKORO: &str = "kokoro-v1_0.pth";

/// Qué archivos se aceptan de un repositorio según para qué sirve. Siempre una lista cerrada de nombres, nunca un patrón abierto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Perfil {
    /// Modelos de texto: pesos Safetensors (a veces en shards), configuración, tokenizador y licencia.
    Texto,
    /// Whisper: lo mismo que texto y además `preprocessor_config.json` (el banco de filtros mel).
    Whisper,
    /// Kokoro: `config.json`, los pesos `.pth` y las voces pedidas (`voices/<voz>.pt`), nada más.
    Kokoro { voces: Vec<String> },
}

/// Un identificador de voz de Kokoro: `ef_dora`, `em_alex`… (idioma y género, guion bajo, nombre).
pub fn voz_valida(voz: &str) -> bool {
    match voz.split_once('_') {
        Some((tipo, nombre)) => {
            tipo.len() == 2
                && tipo.bytes().all(|b| b.is_ascii_lowercase())
                && (1..=24).contains(&nombre.len())
                && nombre.bytes().all(|b| b.is_ascii_lowercase())
        }
        None => false,
    }
}

impl Perfil {
    pub fn permitido(&self, nombre: &str) -> bool {
        match self {
            Self::Texto => permitido(nombre),
            Self::Whisper => nombre == "preprocessor_config.json" || permitido(nombre),
            Self::Kokoro { voces } => {
                matches!(nombre, "config.json" | "LICENSE" | PESOS_KOKORO)
                    || nombre
                        .strip_prefix("voices/")
                        .and_then(|r| r.strip_suffix(".pt"))
                        .is_some_and(|v| voz_valida(v) && voces.iter().any(|x| x == v))
            }
        }
    }

    /// Las subcarpetas de la raíz que también se listan (la API de Hugging Face lista una carpeta por vez).
    pub fn carpetas(&self) -> &'static [&'static str] {
        match self {
            Self::Kokoro { .. } => &["voices"],
            _ => &[],
        }
    }

    /// Qué le falta a lo encontrado para poder usarlo; `None` si está todo.
    pub fn faltante(&self, repo: &str, archivos: &[ArchivoHub]) -> Option<String> {
        let tiene = |n: &str| archivos.iter().any(|a| a.ruta == n);
        match self {
            Self::Texto | Self::Whisper => {
                let pesos = archivos.iter().any(|a| a.ruta.ends_with(".safetensors"));
                (!tiene("config.json") || !tiene("tokenizer.json") || !pesos).then(|| {
                    format!("{repo} no tiene pesos Safetensors, config.json y tokenizer.json: IA LH no lo puede usar")
                })
            }
            Self::Kokoro { voces } => {
                if !tiene("config.json") || !tiene(PESOS_KOKORO) {
                    return Some(format!(
                        "{repo} no tiene config.json y {PESOS_KOKORO}: IA LH no lo puede usar"
                    ));
                }
                voces
                    .iter()
                    .find(|v| !tiene(&format!("voices/{v}.pt")))
                    .map(|v| format!("{repo} no tiene la voz {v}"))
            }
        }
    }

    /// Comprueba lo que viene de afuera (las voces que pidió quien llama).
    pub fn validar(&self) -> Result<(), Error> {
        if let Self::Kokoro { voces } = self {
            if voces.is_empty() || voces.len() > 64 || !voces.iter().all(|v| voz_valida(v)) {
                return Err(Error::Validacion(format!("voces no válidas: {voces:?}")));
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Revision {
    sha: String,
}

/// El commit de `referencia` (una rama, una etiqueta o un commit) en `repo`.
pub fn revision(base: &str, repo: &str, referencia: &str) -> Result<String, Error> {
    if !repo_valido(repo) {
        return Err(Error::Validacion(format!(
            "repositorio no válido: {repo:?}"
        )));
    }
    if !sha_valido(referencia) && !referencia_valida(referencia) {
        return Err(Error::Validacion(format!(
            "revisión no válida: {referencia:?}"
        )));
    }
    let r = http::get(
        &format!("{base}/api/models/{repo}/revision/{referencia}"),
        &[],
    )?;
    match r.estado {
        200 => {}
        401 | 403 => {
            return Err(Error::Hub(format!(
                "{repo} pide iniciar sesión o aceptar una licencia en Hugging Face: IA LH solo baja modelos públicos"
            )))
        }
        404 => return Err(Error::Hub(format!("{repo} (revisión {referencia}) no existe en Hugging Face"))),
        e => return Err(Error::Hub(format!("la API de Hugging Face respondió {e}"))),
    }
    let cuerpo = r.leer_todo(4 << 20)?;
    let v: Revision = serde_json::from_slice(&cuerpo)
        .map_err(|e| Error::Hub(format!("respuesta inesperada: {e}")))?;
    if !sha_valido(&v.sha) {
        return Err(Error::Hub(format!("revisión inesperada: {:?}", v.sha)));
    }
    Ok(v.sha)
}

#[derive(Deserialize)]
struct Entrada {
    #[serde(rename = "type")]
    tipo: String,
    path: String,
    size: u64,
    oid: String,
    lfs: Option<Lfs>,
}

#[derive(Deserialize)]
struct Lfs {
    oid: String,
    size: u64,
}

/// Los archivos de la raíz del repositorio en el commit `sha`.
pub fn arbol(base: &str, repo: &str, sha: &str) -> Result<Vec<ArchivoHub>, Error> {
    arbol_en(base, repo, sha, None)
}

/// Los archivos de una subcarpeta de la raíz (`voices`), con su ruta completa (`voices/ef_dora.pt`).
pub fn arbol_en(
    base: &str,
    repo: &str,
    sha: &str,
    carpeta: Option<&str>,
) -> Result<Vec<ArchivoHub>, Error> {
    if !repo_valido(repo) || !sha_valido(sha) {
        return Err(Error::Validacion(format!("{repo:?} @ {sha:?}")));
    }
    let sufijo = match carpeta {
        None => String::new(),
        Some(c)
            if (1..=32).contains(&c.len())
                && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') =>
        {
            format!("/{c}")
        }
        Some(c) => return Err(Error::Validacion(format!("carpeta no válida: {c:?}"))),
    };
    let r = http::get(&format!("{base}/api/models/{repo}/tree/{sha}{sufijo}"), &[])?;
    if r.estado != 200 {
        return Err(Error::Hub(format!(
            "la lista de archivos de {repo} respondió {}",
            r.estado
        )));
    }
    let cuerpo = r.leer_todo(16 << 20)?;
    let entradas: Vec<Entrada> = serde_json::from_slice(&cuerpo)
        .map_err(|e| Error::Hub(format!("respuesta inesperada: {e}")))?;
    let hex = |s: &str, n: usize| s.len() == n && s.chars().all(|c| c.is_ascii_hexdigit());
    let mut archivos = Vec::new();
    for e in entradas.into_iter().filter(|e| e.tipo == "file") {
        if !hex(&e.oid, 40) {
            return Err(Error::Hub(format!("{}: id de git inesperado", e.path)));
        }
        // Los repos con acceso restringido muestran la lista con los hashes tapados (`****`) y responden 401 a cada archivo.
        if e.lfs
            .as_ref()
            .is_some_and(|l| !l.oid.is_empty() && l.oid.bytes().all(|b| b == b'*'))
        {
            return Err(Error::Hub(format!(
                "{repo} pide iniciar sesión o aceptar una licencia en Hugging Face: IA LH solo baja modelos públicos"
            )));
        }
        let sha256 = match e.lfs {
            Some(l) if hex(&l.oid, 64) && l.size == e.size => Some(l.oid.to_ascii_lowercase()),
            Some(_) => return Err(Error::Hub(format!("{}: datos de LFS inesperados", e.path))),
            None => None,
        };
        archivos.push(ArchivoHub {
            ruta: e.path,
            tamano: e.size,
            sha256,
            git: e.oid.to_ascii_lowercase(),
        });
    }
    Ok(archivos)
}
