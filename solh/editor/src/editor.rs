//! Lo que el Editor comparte con el núcleo de solhd: recorrer un proyecto respetando lo ignorado (.gitignore y carpetas generadas).
use std::fs;
use std::path::{Path, PathBuf};

const MAX_ARCHIVOS: usize = 30_000;
const IGNORADOS: [&str; 7] = [
    ".git",
    "node_modules",
    "target",
    "__pycache__",
    ".cache",
    ".venv",
    ".svn",
];

/// Comparación con comodines `*` y `?` (sin cruzar `/`).
pub fn coincide(patron: &[u8], texto: &[u8]) -> bool {
    match (patron.first(), texto.first()) {
        (None, None) => true,
        (Some(b'*'), _) => {
            coincide(&patron[1..], texto)
                || (!texto.is_empty() && texto[0] != b'/' && coincide(patron, &texto[1..]))
        }
        (Some(b'?'), Some(c)) if *c != b'/' => coincide(&patron[1..], &texto[1..]),
        (Some(a), Some(b)) if a == b => coincide(&patron[1..], &texto[1..]),
        _ => false,
    }
}

pub struct Ignorar {
    reglas: Vec<(String, bool, bool)>, // patrón, solo carpetas, anclado
}

impl Ignorar {
    /// Lee un .gitignore sencillo: nombres, `*.ext`, `carpeta/` y rutas con `/`. No admite negaciones (`!`).
    pub fn desde(raiz: &Path) -> Self {
        let t = fs::read_to_string(raiz.join(".gitignore")).unwrap_or_default();
        let mut reglas = Vec::new();
        for l in t.lines() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') || l.starts_with('!') {
                continue;
            }
            let carpeta = l.ends_with('/');
            let sin = l.trim_end_matches('/');
            let anclado = sin.starts_with('/') || sin.contains('/');
            reglas.push((sin.trim_start_matches('/').to_string(), carpeta, anclado));
        }
        Ignorar { reglas }
    }
    pub fn ignora(&self, rel: &str, es_carpeta: bool) -> bool {
        let nombre = rel.rsplit('/').next().unwrap_or(rel);
        if IGNORADOS.contains(&nombre) {
            return true;
        }
        self.reglas.iter().any(|(p, solo_carpeta, anclado)| {
            (!solo_carpeta || es_carpeta)
                && if *anclado {
                    coincide(p.as_bytes(), rel.as_bytes())
                } else {
                    coincide(p.as_bytes(), nombre.as_bytes())
                }
        })
    }
}

/// Entrega rutas relativas en orden. Devuelve true si se llega al tope de archivos
/// o si el visitante indica con false que ya encontró todo lo que necesita.
pub fn recorrer(raiz: &Path, mut visitar: impl FnMut(String) -> bool) -> bool {
    let ign = Ignorar::desde(raiz);
    let mut archivos = 0;
    let mut pila: Vec<(PathBuf, String)> = vec![(raiz.to_path_buf(), String::new())];
    while let Some((dir, prefijo)) = pila.pop() {
        let mut entradas: Vec<_> = match fs::read_dir(&dir) {
            Ok(d) => d.flatten().map(|e| (e.file_name(), e)).collect(),
            Err(_) => continue,
        };
        entradas.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        for (nombre, e) in entradas {
            let texto = nombre.to_string_lossy();
            let rel = if prefijo.is_empty() {
                texto.into_owned()
            } else {
                format!("{prefijo}/{texto}")
            };
            let tipo = match e.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if tipo.is_dir() {
                if !ign.ignora(&rel, true) {
                    pila.push((dir.join(nombre), rel));
                }
            } else if tipo.is_file() && !ign.ignora(&rel, false) {
                if archivos == MAX_ARCHIVOS || !visitar(rel) {
                    return true;
                }
                archivos += 1;
            }
        }
    }
    false
}

/// ¿Está esta ruta dentro de la carpeta personal?
pub fn dentro_de_casa(ruta: &Path) -> bool {
    crate::entorno::casa().is_some_and(|c| ruta.starts_with(&c))
}

#[cfg(test)]
#[test]
fn recorrido_ordena_por_nombre_nativo_y_abre_carpetas_no_utf8() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let raiz = std::env::temp_dir().join(format!("solh-editor-nombres-{}", std::process::id()));
    fs::create_dir(&raiz).unwrap();
    let sub = raiz.join(OsStr::from_bytes(b"d\xff"));
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("hoja.js"), "").unwrap();
    for nombre in [b"x\xff-a", b"x\xfe-z"] {
        fs::write(raiz.join(OsStr::from_bytes(nombre)), "").unwrap();
    }
    let mut rutas = Vec::new();
    assert!(!recorrer(&raiz, |ruta| {
        rutas.push(ruta);
        true
    }));
    assert_eq!(rutas, ["x�-z", "x�-a", "d�/hoja.js"]);
    fs::remove_dir_all(raiz).unwrap();
}
