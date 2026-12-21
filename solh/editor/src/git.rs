//! Git para el editor: estado, versión base de un archivo (para comparar), preparar, quitar, descartar, commit, historial,
//! ramas y push/pull. Se ejecuta el programa `git` sin shell, con argumentos validados y sin pedir nada por terminal.
use crate::ajustes::{ejecutar, ejecutar_completo};
use crate::archivos::normalizar;
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::respuesta_valor;
use serde_json::{json, Value};
use solh_complemento::rutas::carpeta_de_trabajo;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) fn rutas(p: &Peticion) -> Option<Respuesta> {
    Some(match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/git/estado") => respuesta_valor(estado(p.param("raiz").unwrap_or(""))),
        ("GET", "/api/git/base") => respuesta_valor(base(p.param("ruta").unwrap_or(""))),
        ("GET", "/api/git/historial") => respuesta_valor(historial(p.param("raiz").unwrap_or(""))),
        ("GET", "/api/git/ramas") => respuesta_valor(ramas(p.param("raiz").unwrap_or(""))),
        ("GET", "/api/git/identidad") => respuesta_valor(identidad()),
        ("POST", "/api/git/identidad") => respuesta_valor(fijar_identidad(
            p.param("nombre").unwrap_or(""),
            p.param("correo").unwrap_or(""),
        )),
        ("POST", "/api/git/preparar") | ("POST", "/api/git/quitar") => {
            let rutas: Vec<String> = String::from_utf8_lossy(&p.cuerpo)
                .lines()
                .map(|l| l.to_string())
                .filter(|l| !l.is_empty())
                .collect();
            respuesta_valor(preparar(
                p.param("raiz").unwrap_or(""),
                &rutas,
                p.ruta.ends_with("quitar"),
            ))
        }
        ("POST", "/api/git/descartar") => respuesta_valor(descartar(
            p.param("raiz").unwrap_or(""),
            p.param("ruta").unwrap_or(""),
        )),
        ("POST", "/api/git/commit") => respuesta_valor(commit(
            p.param("raiz").unwrap_or(""),
            &String::from_utf8_lossy(&p.cuerpo),
        )),
        ("POST", "/api/git/rama") => respuesta_valor(cambiar_rama(
            p.param("raiz").unwrap_or(""),
            p.param("nombre").unwrap_or(""),
            p.param("crear") == Some("1"),
        )),
        ("POST", "/api/git/iniciar") => respuesta_valor(iniciar(p.param("raiz").unwrap_or(""))),
        ("POST", "/api/git/subir") => {
            respuesta_valor(sincronizar(p.param("raiz").unwrap_or(""), true))
        }
        ("POST", "/api/git/bajar") => {
            respuesta_valor(sincronizar(p.param("raiz").unwrap_or(""), false))
        }
        (_, r) if r.starts_with("/api/git/") => Respuesta::error(405, "Método no permitido"),
        _ => return None,
    })
}

const CORTO: Duration = Duration::from_secs(10);
const RED: Duration = Duration::from_secs(90);

fn entorno() -> Vec<(String, String)> {
    let mut v = vec![
        ("GIT_TERMINAL_PROMPT".into(), "0".into()), // nunca preguntar por usuario o contraseña en una terminal
        ("GIT_OPTIONAL_LOCKS".into(), "0".into()),  // consultar el estado no debe bloquear al resto
        ("LC_ALL".into(), "C".into()),
        ("GIT_PAGER".into(), "cat".into()),
    ];
    // Propaga al hijo el estado inyectado (las pruebas no cambian el entorno del proceso).
    for k in ["HOME", "GIT_CONFIG_GLOBAL"] {
        if let Some(valor) = crate::entorno::var(k) {
            v.push((k.into(), valor));
        }
    }
    v
}

/// ¿Es una clave de configuración que hace que git ejecute un programa? (claves en minúsculas, como las lista `git config --list`).
/// Los hooks (`.git/hooks`) no entran: solo corren con una acción explícita (commit, push, cambiar de rama), como en git por terminal.
fn clave_ejecuta(clave: &str) -> bool {
    let partes: Vec<&str> = clave.split('.').collect();
    let (primera, ultima) = (partes[0], *partes.last().unwrap_or(&""));
    matches!(clave, "core.fsmonitor" | "core.sshcommand" | "core.askpass" | "core.pager" | "core.editor" | "diff.external"
        | "credential.helper" | "gpg.program" | "sequence.editor")
        || (primera == "filter" && partes.len() >= 3 && matches!(ultima, "clean" | "smudge" | "process"))
        || (primera == "diff" && partes.len() >= 3 && matches!(ultima, "textconv" | "command"))
        || (primera == "merge" && partes.len() >= 3 && ultima == "driver")
        || (primera == "gpg" && partes.len() >= 3 && ultima == "program")
        || (primera == "credential" && partes.len() >= 3 && ultima == "helper") // `credential.<url>.helper`
        || (primera == "remote" && partes.len() >= 3 && matches!(ultima, "uploadpack" | "receivepack"))
}

/// Claves que la configuración **del propio repositorio** (`.git/config`, sus `include` y la del worktree) mandaría a ejecutar,
/// leídas de `git config --list --show-scope -z` (`ámbito\0clave\nvalor\0`). La clave se devuelve tal como la escribe git: puede
/// llevar `=` y la subsección distingue mayúsculas. La configuración del usuario (`~/.gitconfig`) y la del sistema se respetan.
/// Una clave peligrosa que no es UTF-8 no se puede anular, así que es un error.
fn claves_del_repositorio(lista: &str) -> Result<Vec<String>, String> {
    let mut v: Vec<String> = Vec::new();
    let mut campos = lista.split('\0');
    while let (Some(ambito), Some(entrada)) = (campos.next(), campos.next()) {
        if !matches!(ambito, "local" | "worktree") {
            continue;
        }
        let clave = entrada.split_once('\n').map_or(entrada, |(c, _)| c);
        let minusculas = clave.to_ascii_lowercase();
        if minusculas == "core.fsmonitor" || !clave_ejecuta(&minusculas) {
            continue;
        }
        if clave.contains(char::REPLACEMENT_CHARACTER) {
            return Err(
                "La configuración del repositorio tiene una clave que no se puede anular.".into(),
            );
        }
        if !v.iter().any(|x| x == clave) {
            v.push(clave.to_string());
        }
    }
    Ok(v)
}

/// Lo que se fija siempre: el demonio de fsmonitor no se usa aquí, y git no debe entrar en submódulos para traer, subir o cambiar archivos.
const FIJAS: [(&str, &str); 4] = [
    ("core.fsmonitor", "false"),
    ("submodule.recurse", "false"),
    ("fetch.recurseSubmodules", "false"),
    ("push.recurseSubmodules", "no"),
];

/// El entorno de git con las anulaciones. Van por `GIT_CONFIG_KEY_n` y no por `-c`, que corta la clave en el primer `=`.
/// Los procesos que git lanza en los submódulos las heredan.
fn entorno_anulado(claves: &[String]) -> Vec<(String, String)> {
    let mut v = entorno();
    let pares = FIJAS
        .into_iter()
        .chain(claves.iter().map(|c| (c.as_str(), "")));
    let mut n = 0;
    for (clave, valor) in pares {
        v.push((format!("GIT_CONFIG_KEY_{n}"), clave.into()));
        v.push((format!("GIT_CONFIG_VALUE_{n}"), valor.into()));
        n += 1;
    }
    v.push(("GIT_CONFIG_COUNT".into(), n.to_string()));
    v
}

const TOPE_CONFIG: u64 = 4 * 1024 * 1024;
const TOPE_INDICE: u64 = 64 * 1024 * 1024;
const MAXIMO_SUBMODULOS: usize = 200;

/// Claves a anular en el repositorio de `raiz` y en sus submódulos (los enlaces del índice, a cualquier profundidad), que tienen
/// su propia configuración y git los recorre al consultar el estado. Si algo no se puede leer entero, es un error y git no se ejecuta.
fn claves_a_anular(raiz: &Path) -> Result<Vec<String>, String> {
    let mut claves: Vec<String> = Vec::new();
    let mut pendientes = vec![raiz.to_path_buf()];
    let mut vistos = HashSet::new();
    while let Some(dir) = pendientes.pop() {
        if !vistos.insert(std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone())) {
            continue;
        }
        if vistos.len() > MAXIMO_SUBMODULOS + 1 {
            return Err("El repositorio tiene demasiados submódulos.".into());
        }
        let d = dir.display().to_string();
        // Leer la configuración y el índice no ejecuta nada (fsmonitor ya va apagado).
        let lista = ejecutar_completo(
            "git",
            &["-C", &d, "config", "--list", "--show-scope", "-z"],
            &entorno_anulado(&[]),
            CORTO,
            TOPE_CONFIG,
        )?;
        for c in claves_del_repositorio(&lista)? {
            if !claves.contains(&c) {
                claves.push(c);
            }
        }
        let indice = match ejecutar_completo(
            "git",
            &["-C", &d, "ls-files", "--stage", "-z", "--", ":/"],
            &entorno_anulado(&claves),
            CORTO,
            TOPE_INDICE,
        ) {
            Ok(t) => t,
            Err(e) if e.to_lowercase().contains("not a git repository") => continue,
            Err(e) => return Err(e),
        };
        for entrada in indice.split('\0').filter(|e| e.starts_with("160000 ")) {
            let Some((_, ruta)) = entrada.split_once('\t') else {
                continue;
            };
            if ruta.contains(char::REPLACEMENT_CHARACTER) {
                return Err(
                    "El repositorio tiene un submódulo cuyo nombre no se puede leer.".into(),
                );
            }
            let sub = dir.join(ruta);
            if sub.join(".git").exists() {
                pendientes.push(sub);
            }
        }
    }
    Ok(claves)
}

fn git(raiz: &Path, args: &[&str], plazo: Duration) -> Result<String, String> {
    let r = raiz.display().to_string();
    let claves = claves_a_anular(raiz)?;
    let mut todos: Vec<&str> = vec![
        "-C",
        &r,
        "-c",
        "core.quotepath=false",
        "-c",
        "color.ui=never",
    ];
    todos.extend_from_slice(args);
    ejecutar("git", &todos, &entorno_anulado(&claves), plazo)
}

fn traducir(e: String) -> Error {
    let t = e.to_lowercase();
    if e.starts_with("Falta git") {
        Error::Http(503, "Git no está instalado en este sistema.".into())
    } else if t.contains("not a git repository") {
        Error::Http(409, "Esta carpeta no es un repositorio de git.".into())
    } else if t.contains("author identity unknown")
        || t.contains("unable to auto-detect email")
        || t.contains("empty ident")
    {
        Error::Http(
            412,
            "Falta tu nombre y correo para firmar los commits.".into(),
        )
    } else if t.contains("could not resolve host")
        || t.contains("unable to access")
        || t.contains("could not read from remote")
        || t.contains("authentication failed")
        || t.contains("terminal prompts disabled")
    {
        Error::Http(
            502,
            format!(
                "No se pudo hablar con el servidor remoto: {}",
                e.lines().next().unwrap_or("")
            ),
        )
    } else {
        Error::Http(400, e.lines().take(4).collect::<Vec<_>>().join(" "))
    }
}

/// Raíz del repositorio que contiene `ruta` (archivo o carpeta).
fn raiz_repo(ruta: &str) -> Result<PathBuf, Error> {
    let p = normalizar(ruta)?;
    let dir = if p.is_dir() {
        p
    } else {
        p.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("/"))
    };
    let t = git(&dir, &["rev-parse", "--show-toplevel"], CORTO).map_err(traducir)?;
    Ok(PathBuf::from(t.trim()))
}

/// Para las operaciones que escriben, el repositorio debe estar en la carpeta personal o en una unidad montada.
fn repo_escribible(ruta: &str) -> Result<PathBuf, Error> {
    let r = raiz_repo(ruta)?;
    if !carpeta_de_trabajo(&std::fs::canonicalize(&r).unwrap_or(r.clone())) {
        return Err(Error::Http(
            403,
            "Solo se pueden modificar repositorios de tu carpeta personal o de tus unidades montadas.".into(),
        ));
    }
    Ok(r)
}

fn relativa_valida(raiz: &Path, ruta: &str) -> Result<String, Error> {
    let r = Path::new(ruta);
    let rel = if r.is_absolute() {
        r.strip_prefix(raiz)
            .map_err(|_| Error::Http(400, "Esa ruta no está en el repositorio.".to_string()))?
            .to_path_buf()
    } else {
        r.to_path_buf()
    };
    let t = rel.display().to_string();
    if t.is_empty()
        || t.starts_with('-')
        || t.contains('\0')
        || rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(Error::Http(400, "Ruta no válida.".into()));
    }
    Ok(t)
}

fn nombre_rama_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 200
        && !n.starts_with('-')
        && !n.starts_with('/')
        && !n.ends_with('/')
        && !n.contains("..")
        && !n.contains("//")
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
}

// ---------------------------------------------------------------- Estado

pub struct Cambio {
    pub x: char,
    pub y: char,
    pub ruta: String,
    pub original: Option<String>,
}

pub struct EstadoGit {
    pub rama: String,
    pub remoto: Option<String>,
    pub adelante: i64,
    pub atras: i64,
    pub cambios: Vec<Cambio>,
}

/// Interpreta `git status --porcelain=v1 -b -z`.
pub fn parsear_estado(salida: &str) -> EstadoGit {
    let mut partes = salida.split('\0');
    let cab = partes.next().unwrap_or("").trim_start_matches("## ");
    let (nombres, info) = match cab.split_once(" [") {
        Some((a, b)) => (a, b.trim_end_matches(']')),
        None => (cab, ""),
    };
    let (rama, remoto) = match nombres.split_once("...") {
        Some((a, b)) => (a.to_string(), Some(b.to_string())),
        None => (nombres.to_string(), None),
    };
    let rama = rama
        .strip_prefix("No commits yet on ")
        .or_else(|| rama.strip_prefix("Initial commit on "))
        .unwrap_or(&rama)
        .to_string();
    let num = |clave: &str| {
        info.split(',')
            .find_map(|p| {
                p.trim()
                    .strip_prefix(clave)
                    .and_then(|n| n.trim().parse::<i64>().ok())
            })
            .unwrap_or(0)
    };
    let mut cambios = Vec::new();
    while let Some(e) = partes.next() {
        if e.len() < 4 {
            continue;
        }
        let (x, y) = (e.as_bytes()[0] as char, e.as_bytes()[1] as char);
        let ruta = e[3..].to_string();
        let original = if x == 'R' || x == 'C' {
            partes.next().map(|o| o.to_string())
        } else {
            None
        };
        cambios.push(Cambio {
            x,
            y,
            ruta,
            original,
        });
    }
    EstadoGit {
        rama,
        remoto,
        adelante: num("ahead"),
        atras: num("behind"),
        cambios,
    }
}

pub fn estado(raiz: &str) -> Resultado {
    let top = match raiz_repo(raiz) {
        Ok(t) => t,
        Err(Error::Http(409, _)) => return Ok(json!({"repo": false})),
        Err(e) => return Err(e),
    };
    let t = git(&top, &["status", "--porcelain=v1", "-b", "-z"], CORTO).map_err(traducir)?;
    let e = parsear_estado(&t);
    let cambios: Vec<Value> = e
        .cambios
        .into_iter()
        .map(|c| {
            json!({
                "ruta": c.ruta,
                "x": c.x.to_string(),
                "y": c.y.to_string(),
                "original": c.original,
            })
        })
        .collect();
    Ok(json!({
        "repo": true,
        "raiz": top.display().to_string(),
        "rama": e.rama,
        "remoto": e.remoto,
        "adelante": e.adelante,
        "atras": e.atras,
        "cambios": cambios,
    }))
}

/// Contenido del archivo en el último commit (para compararlo con lo que hay en el editor).
pub fn base(ruta: &str) -> Resultado {
    let top = raiz_repo(ruta)?;
    let rel = relativa_valida(&top, &normalizar(ruta)?.display().to_string())?;
    match git(&top, &["show", &format!("HEAD:{}", rel)], CORTO) {
        Ok(t) if t.len() <= 5 * 1024 * 1024 => Ok(json!({"existe": true, "contenido": t})),
        Ok(_) => Err(Error::Http(
            413,
            "El archivo es demasiado grande para compararlo.".into(),
        )),
        // Sin commit previo, o archivo nuevo: no hay con qué comparar.
        Err(_) => Ok(json!({"existe": false})),
    }
}

// ---------------------------------------------------------------- Cambios

pub fn preparar(raiz: &str, rutas: &[String], quitar: bool) -> Resultado {
    let top = repo_escribible(raiz)?;
    let mut args: Vec<String> = if quitar {
        vec!["restore".into(), "--staged".into(), "--".into()]
    } else {
        vec!["add".into(), "--".into()]
    };
    for r in rutas {
        args.push(relativa_valida(&top, r)?);
    }
    let base_args = if quitar { 3 } else { 2 }; // "add --" o "restore --staged --"
    if args.len() == base_args {
        return Err(Error::Http(400, "No se indicó ningún archivo.".into()));
    }
    let refs: Vec<&str> = args.iter().map(|x| x.as_str()).collect();
    // Con un repositorio sin commits `restore --staged` no sirve: se usa `rm --cached`.
    match git(&top, &refs, CORTO) {
        Err(e) if quitar && e.to_lowercase().contains("could not resolve head") => {
            let mut a2 = vec!["rm", "--cached", "-r", "--"];
            let tail: Vec<&str> = args.iter().skip(3).map(|x| x.as_str()).collect();
            a2.extend(tail);
            git(&top, &a2, CORTO).map_err(traducir)?;
        }
        Err(e) => return Err(traducir(e)),
        Ok(_) => {}
    }
    Ok(json!({"ok": true}))
}

/// Deshace los cambios sin preparar de un archivo con seguimiento. Los archivos nuevos (sin seguimiento) no se tocan aquí.
pub fn descartar(raiz: &str, ruta: &str) -> Resultado {
    let top = repo_escribible(raiz)?;
    let rel = relativa_valida(&top, ruta)?;
    git(&top, &["restore", "--", &rel], CORTO).map_err(traducir)?;
    Ok(json!({"ok": true}))
}

pub fn commit(raiz: &str, mensaje: &str) -> Resultado {
    let m = mensaje.trim();
    if m.is_empty() || m.len() > 5000 {
        return Err(Error::Http(
            400,
            "Escribe un mensaje para el commit (hasta 5000 caracteres).".into(),
        ));
    }
    let top = repo_escribible(raiz)?;
    let t = git(&top, &["commit", "-m", m], CORTO).map_err(traducir)?;
    Ok(json!({"ok": true, "detalle": t.lines().next().unwrap_or("")}))
}

pub fn identidad() -> Resultado {
    let nombre = ejecutar(
        "git",
        &["config", "--global", "user.name"],
        &entorno(),
        CORTO,
    )
    .unwrap_or_default();
    let correo = ejecutar(
        "git",
        &["config", "--global", "user.email"],
        &entorno(),
        CORTO,
    )
    .unwrap_or_default();
    Ok(json!({"nombre": nombre.trim(), "correo": correo.trim()}))
}

pub fn fijar_identidad(nombre: &str, correo: &str) -> Resultado {
    let (n, c) = (nombre.trim(), correo.trim());
    let ok_texto = |t: &str| {
        !t.is_empty()
            && t.len() <= 200
            && !t.chars().any(|x| x.is_control() || x == '<' || x == '>')
    };
    if !ok_texto(n) || !ok_texto(c) || !c.contains('@') {
        return Err(Error::Http(
            400,
            "Escribe un nombre y un correo válidos.".into(),
        ));
    }
    ejecutar(
        "git",
        &["config", "--global", "user.name", n],
        &entorno(),
        CORTO,
    )
    .map_err(traducir)?;
    ejecutar(
        "git",
        &["config", "--global", "user.email", c],
        &entorno(),
        CORTO,
    )
    .map_err(traducir)?;
    Ok(json!({"ok": true}))
}

// ---------------------------------------------------------------- Historial y ramas

pub fn historial(raiz: &str) -> Resultado {
    let top = raiz_repo(raiz)?;
    // Un repositorio sin commits hace fallar `git log`: es un historial vacío.
    let t = git(
        &top,
        &[
            "log",
            "-n",
            "60",
            "--pretty=format:%H%x1f%h%x1f%an%x1f%at%x1f%s%x1e",
        ],
        CORTO,
    )
    .unwrap_or_default();
    let commits: Vec<Value> = t.split('\x1e').filter(|r| !r.trim().is_empty()).filter_map(|r| {
        let c: Vec<&str> = r.trim_start_matches('\n').split('\x1f').collect();
        (c.len() == 5).then(|| json!({"hash": c[0], "corto": c[1], "autor": c[2], "cuando": c[3].parse::<i64>().unwrap_or(0), "mensaje": c[4]}))
    }).collect();
    Ok(json!({"commits": commits}))
}

pub fn ramas(raiz: &str) -> Resultado {
    let top = raiz_repo(raiz)?;
    let t = git(
        &top,
        &["branch", "--format=%(HEAD)%1f%(refname:short)"],
        CORTO,
    )
    .map_err(traducir)?;
    let lista: Vec<Value> = t
        .lines()
        .filter_map(|l| l.split_once('\x1f'))
        .map(|(h, n)| json!({"nombre": n, "actual": h == "*"}))
        .collect();
    Ok(json!({"ramas": lista}))
}

/// `git init` en una carpeta de la casa del usuario que todavía no esté dentro de un repositorio.
pub fn iniciar(raiz: &str) -> Resultado {
    let p = normalizar(raiz)?;
    let real = std::fs::canonicalize(&p)
        .map_err(|_| Error::Http(404, "La carpeta no existe.".to_string()))?;
    if !real.is_dir() {
        return Err(Error::Http(400, "No es una carpeta.".into()));
    }
    if !carpeta_de_trabajo(&real) {
        return Err(Error::Http(
            403,
            "Solo se pueden crear repositorios en tu carpeta personal o en tus unidades montadas."
                .into(),
        ));
    }
    if raiz_repo(&real.display().to_string()).is_ok() {
        return Err(Error::Http(
            409,
            "Esta carpeta ya está dentro de un repositorio de git.".into(),
        ));
    }
    git(&real, &["init", "-q"], CORTO).map_err(traducir)?;
    Ok(json!({"ok": true}))
}

pub fn cambiar_rama(raiz: &str, nombre: &str, crear: bool) -> Resultado {
    if !nombre_rama_valido(nombre) {
        return Err(Error::Http(
            400,
            "Nombre de rama no válido (letras, números, . _ - y /).".into(),
        ));
    }
    let top = repo_escribible(raiz)?;
    let args: Vec<&str> = if crear {
        vec!["switch", "-c", nombre]
    } else {
        vec!["switch", nombre]
    };
    git(&top, &args, CORTO).map_err(|e| {
        if e.to_lowercase().contains("would be overwritten") {
            Error::Http(
                409,
                "Tienes cambios que se perderían al cambiar de rama: guárdalos o haz commit antes."
                    .into(),
            )
        } else {
            traducir(e)
        }
    })?;
    Ok(json!({"ok": true}))
}

pub fn sincronizar(raiz: &str, subir: bool) -> Resultado {
    let top = repo_escribible(raiz)?;
    let args: Vec<&str> = if subir {
        vec!["push"]
    } else {
        vec!["pull", "--ff-only"]
    };
    let t = git(&top, &args, RED).map_err(traducir)?;
    Ok(json!({"ok": true, "detalle": t.lines().last().unwrap_or("")}))
}
