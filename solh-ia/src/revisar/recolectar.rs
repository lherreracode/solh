//! Junta lo que hay que revisar: qué archivos cambiaron, el diff de cada uno y su contenido actual (R1 de `docs/revisar.md`).
//!
//! Correr `git` en un repo ajeno puede ejecutar código del repo: `core.fsmonitor`, `diff.external`, textconv y los filtros
//! `clean`/`smudge`/`process` de `.gitattributes`. Por eso cada llamada desactiva todo eso desde la línea de comandos (que le gana a
//! la configuración del repo), con los nombres de filtro que declara la configuración, sin pager ni prompts y sin la configuración
//! del sistema ni la global. Los archivos los lee este módulo, no git: tienen que quedar dentro de la carpeta pedida, sin enlaces
//! simbólicos, y con límites de tamaño.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Tamaño máximo del contenido de un archivo y de su diff.
pub const MAX_ARCHIVO: usize = 256 * 1024;
/// Tamaño máximo de todo lo que se junta.
pub const MAX_TOTAL: usize = 4 * 1024 * 1024;

/// Árbol vacío de git: base para revisar el primer commit de un repo.
const ARBOL_VACIO: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Archivo {
    /// Ruta relativa a la raíz del repo, con `/`.
    pub ruta: String,
    /// Diff unificado (vacío en un archivo nuevo sin seguimiento: ahí todo el contenido es nuevo).
    pub diff: String,
    pub contenido: String,
    pub nuevo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Omitido {
    pub ruta: String,
    pub motivo: String,
}

#[derive(Debug, Clone)]
pub struct Cambios {
    pub raiz: PathBuf,
    /// Commit de HEAD (None en un repo sin commits).
    pub commit: Option<String>,
    /// Qué se comparó, para el informe.
    pub comparacion: String,
    pub archivos: Vec<Archivo>,
    pub omitidos: Vec<Omitido>,
}

pub(super) struct Git {
    pub(super) raiz: PathBuf,
    seguro: Vec<OsString>,
}

impl Git {
    pub(super) fn abrir(carpeta: &Path) -> Result<Self, String> {
        let mut g = Git {
            raiz: carpeta.to_owned(),
            seguro: Vec::new(),
        };
        let raiz = g
            .texto(&["rev-parse", "--show-toplevel"])
            .map_err(|_| format!("{} no está dentro de un repo git", carpeta.display()))?;
        g.raiz = PathBuf::from(raiz.trim_end_matches('\n'));
        // `git config` no ejecuta filtros ni fsmonitor; sigue los include, así que ve todos los drivers declarados.
        let config = g.salida(&["config", "--list", "-z"])?;
        let mut seguro: Vec<OsString> = Vec::new();
        let mut opcion = |o: String| {
            seguro.push("-c".into());
            seguro.push(o.into());
        };
        for o in [
            "core.fsmonitor=false",
            "core.untrackedCache=false",
            "core.pager=cat",
            "diff.external=",
            "core.hooksPath=/dev/null",
            "diff.relative=false",
            "core.quotePath=false",
        ] {
            opcion(o.to_owned());
        }
        let mut filtros = std::collections::BTreeSet::new();
        for entrada in config.split(|b| *b == 0) {
            let entrada = String::from_utf8_lossy(entrada);
            let clave = entrada.split('\n').next().unwrap_or("").to_lowercase();
            if let Some(resto) = clave.strip_prefix("filter.") {
                if let Some(punto) = resto.rfind('.') {
                    filtros.insert(resto[..punto].to_owned());
                }
            }
        }
        for f in filtros {
            for campo in ["clean", "smudge", "process"] {
                opcion(format!("filter.{f}.{campo}="));
            }
            opcion(format!("filter.{f}.required=false"));
        }
        g.seguro = seguro;
        Ok(g)
    }

    pub(super) fn salida(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        let s = Command::new("git")
            .arg("--no-pager")
            .arg("-C")
            .arg(&self.raiz)
            .args(&self.seguro)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_EXTERNAL_DIFF")
            .stdin(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("no se pudo ejecutar git: {e}"))?;
        if !s.status.success() {
            return Err(format!(
                "git {} falló: {}",
                args.first().unwrap_or(&""),
                String::from_utf8_lossy(&s.stderr).trim()
            ));
        }
        Ok(s.stdout)
    }

    fn texto(&self, args: &[&str]) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.salida(args)?).into_owned())
    }
}

/// Lockfiles, generados y minificados: no se revisan.
pub(crate) fn excluido(ruta: &str) -> bool {
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
    const NOMBRES: &[&str] = &[
        "Cargo.lock",
        "package-lock.json",
        "yarn.lock",
        "pnpm-lock.yaml",
        "bun.lockb",
        "poetry.lock",
        "Pipfile.lock",
        "uv.lock",
        "go.sum",
        "composer.lock",
        "Gemfile.lock",
    ];
    const SUFIJOS: &[&str] = &[".min.js", ".min.css", ".map", ".spv", ".lock"];
    NOMBRES.contains(&nombre) || SUFIJOS.iter().any(|s| nombre.ends_with(s))
}

/// Lee un archivo del repo si queda dentro de `dentro`, no es un enlace simbólico, entra en el límite y es texto UTF-8.
pub(crate) fn leer(raiz: &Path, dentro: &Path, ruta: &str) -> Result<String, String> {
    let completa = raiz.join(ruta);
    let meta = std::fs::symlink_metadata(&completa).map_err(|e| format!("no se pudo leer: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err("es un enlace simbólico".into());
    }
    if !meta.is_file() {
        return Err("no es un archivo común".into());
    }
    let canonica = completa
        .canonicalize()
        .map_err(|e| format!("no se pudo resolver: {e}"))?;
    if !canonica.starts_with(dentro) {
        return Err("queda fuera de la carpeta pedida".into());
    }
    if meta.len() > MAX_ARCHIVO as u64 {
        return Err(format!("pasa los {} KiB", MAX_ARCHIVO / 1024));
    }
    let bytes = std::fs::read(&canonica).map_err(|e| format!("no se pudo leer: {e}"))?;
    if bytes.contains(&0) {
        return Err("es binario".into());
    }
    String::from_utf8(bytes).map_err(|_| "no es UTF-8".into())
}

/// Qué comparar: con `base`, base contra el árbol de trabajo; sin `base`, los cambios sin commit contra HEAD, o si no hay, el último
/// commit contra su padre (o contra el árbol vacío si es el primero).
fn rango(git: &Git, base: Option<&str>) -> Result<(Vec<String>, String, bool), String> {
    let head = git
        .salida(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
        .ok();
    if let Some(b) = base {
        if b.starts_with('-') {
            return Err(format!("base no válida: {b}"));
        }
        let sha = git
            .texto(&[
                "rev-parse",
                "--verify",
                "--quiet",
                &format!("{b}^{{commit}}"),
            ])
            .map_err(|_| format!("no existe la referencia {b}"))?;
        let sha = sha.trim().to_owned();
        return Ok((vec![sha], format!("{b} contra el árbol de trabajo"), true));
    }
    let Some(_) = head else {
        return Ok((
            vec![ARBOL_VACIO.to_owned()],
            "repo sin commits: todo el árbol de trabajo".into(),
            true,
        ));
    };
    let pendientes = !git
        .salida(&[
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--name-only",
            "-z",
            "HEAD",
        ])?
        .is_empty();
    let sin_seguimiento = !git
        .salida(&["ls-files", "--others", "--exclude-standard", "-z"])?
        .is_empty();
    if pendientes || sin_seguimiento {
        return Ok((
            vec!["HEAD".into()],
            "cambios sin commit contra HEAD".into(),
            true,
        ));
    }
    let padre = git
        .texto(&["rev-parse", "--verify", "--quiet", "HEAD~1^{commit}"])
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|_| ARBOL_VACIO.to_owned());
    Ok((
        vec![padre, "HEAD".into()],
        "último commit contra su padre".into(),
        false,
    ))
}

pub fn recolectar(carpeta: &Path, base: Option<&str>) -> Result<Cambios, String> {
    let dentro = carpeta
        .canonicalize()
        .map_err(|e| format!("{}: {e}", carpeta.display()))?;
    if !dentro.is_dir() {
        return Err(format!("{} no es una carpeta", carpeta.display()));
    }
    let git = Git::abrir(&dentro)?;
    let raiz = git
        .raiz
        .canonicalize()
        .map_err(|e| format!("{}: {e}", git.raiz.display()))?;
    let commit = git
        .texto(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])
        .ok()
        .map(|s| s.trim().to_owned());
    let (revs, comparacion, con_trabajo) = rango(&git, base)?;
    // solo lo que está debajo de la carpeta pedida; `literal` para que la ruta no se lea como patrón
    let relativa = dentro
        .strip_prefix(&raiz)
        .map_err(|_| "la carpeta queda fuera del repo".to_owned())?
        .to_str()
        .ok_or("la ruta de la carpeta no es UTF-8")?;
    let filtro = format!(":(top,literal){relativa}");
    let mut args = vec![
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--no-color",
        "--numstat",
        "-z",
    ];
    args.extend(revs.iter().map(String::as_str));
    args.extend(["--", filtro.as_str()]);
    let numstat = git.salida(&args)?;
    // con -z y sin renombres: "agregadas\tborradas\truta\0"
    let mut cambiados: Vec<(String, bool)> = Vec::new();
    for e in numstat.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        let e = String::from_utf8_lossy(e);
        let mut partes = e.splitn(3, '\t');
        let (Some(a), Some(_), Some(ruta)) = (partes.next(), partes.next(), partes.next()) else {
            continue;
        };
        cambiados.push((ruta.to_owned(), a == "-"));
    }
    let mut nuevos: Vec<String> = Vec::new();
    if con_trabajo {
        let otros = git.salida(&[
            "ls-files",
            "--others",
            "--exclude-standard",
            "-z",
            "--",
            &filtro,
        ])?;
        nuevos = otros
            .split(|b| *b == 0)
            .filter(|e| !e.is_empty())
            .map(|e| String::from_utf8_lossy(e).into_owned())
            .collect();
    }
    let mut c = Cambios {
        raiz: raiz.clone(),
        commit,
        comparacion,
        archivos: Vec::new(),
        omitidos: Vec::new(),
    };
    let mut total = 0usize;
    let omitir = |c: &mut Cambios, ruta: &str, motivo: &str| {
        c.omitidos.push(Omitido {
            ruta: ruta.to_owned(),
            motivo: motivo.to_owned(),
        })
    };
    let todos = cambiados
        .into_iter()
        .map(|(r, b)| (r, b, false))
        .chain(nuevos.into_iter().map(|r| (r, false, true)));
    for (ruta, binario, nuevo) in todos {
        if excluido(&ruta) {
            omitir(&mut c, &ruta, "lockfile o generado");
            continue;
        }
        if binario {
            omitir(&mut c, &ruta, "es binario");
            continue;
        }
        if std::fs::symlink_metadata(raiz.join(&ruta)).is_err() {
            omitir(&mut c, &ruta, "se borró");
            continue;
        }
        let contenido = match leer(&raiz, &dentro, &ruta) {
            Ok(t) => t,
            Err(motivo) => {
                omitir(&mut c, &ruta, &motivo);
                continue;
            }
        };
        let diff = if nuevo {
            String::new()
        } else {
            let mut args = vec![
                "diff",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--no-color",
                "-U3",
            ];
            args.extend(revs.iter().map(String::as_str));
            args.extend(["--", ruta.as_str()]);
            git.texto(&args)?
        };
        if diff.len() > MAX_ARCHIVO {
            omitir(&mut c, &ruta, "el diff es demasiado grande");
            continue;
        }
        total += diff.len() + contenido.len();
        if total > MAX_TOTAL {
            omitir(
                &mut c,
                &ruta,
                "se llegó al límite total de lo que se revisa",
            );
            continue;
        }
        c.archivos.push(Archivo {
            ruta,
            diff,
            contenido,
            nuevo,
        });
    }
    Ok(c)
}

