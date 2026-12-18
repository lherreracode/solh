//! Aplicaciones de Linux instaladas fuera de la Tienda (un `.deb` suelto, un instalador como el de Cisco AnyConnect, Flatpak…): las que dejan un
//! archivo `.desktop` de freedesktop. El shell las suma al menú de SOLH y labwc maneja sus ventanas como las de cualquier programa nativo.
//!   - `GET  /api/apps-linux`             `{"apps":[{id, nombre, imagen?}]}`: las que se muestran en un menú (ver `entrada`). `imagen` es un `data:` URL.
//!   - `POST /api/apps-linux/abrir?id=`   abre una de esa lista, sin shell y en la sesión gráfica. Solo acepta un id de la lista: no ejecuta cualquier cosa.
use crate::ajustes::entorno_grafico;
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::ordenes::{Orden, Sistema};
use crate::{origen_valido, respuesta_valor};
use base64::Engine;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Las del propio SOLH (el Navegador, el visor de archivos) ya están en el menú como aplicaciones del shell.
const PREFIJO_SOLH: &str = "ar.com.solh.";
/// Nombre del escritorio para `OnlyShowIn`/`NotShowIn`.
const ESCRITORIO: &str = "SOLH";
/// Un `.desktop` es texto corto: uno más grande no se lee.
const MAX_ENTRADA: u64 = 64 * 1024;
/// El icono viaja dentro de la lista: uno más grande se omite (queda el icono genérico).
const MAX_ICONO: u64 = 256 * 1024;
/// Profundidad de las subcarpetas de `applications` (p. ej. `kde4/`), que forman parte del id.
const MAX_PROFUNDIDAD: usize = 4;
/// Tamaños del tema `hicolor`, en orden de preferencia para un mosaico de ~40 px.
const TAMANOS: &[&str] = &[
    "64x64", "48x48", "96x96", "128x128", "scalable", "256x256", "32x32",
];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct App {
    pub id: String,
    pub nombre: String,
    /// Programa y argumentos, ya sin códigos de campo (`%f`, `%U`…).
    pub exec: Vec<String>,
    pub carpeta: Option<String>,
    pub icono: Option<String>,
}

pub(crate) fn rutas(p: &Peticion, puerto: u16, sis: &Sistema) -> Option<Respuesta> {
    match (p.ruta.as_str(), p.metodo.as_str()) {
        ("/api/apps-linux", "GET") => Some(respuesta_valor(Ok(lista(&carpetas_datos())))),
        ("/api/apps-linux/abrir", "POST") => {
            if !p
                .cabecera("origin")
                .is_some_and(|o| origen_valido(o, puerto))
            {
                return Some(Respuesta::error(403, "Origen no permitido"));
            }
            Some(respuesta_valor(abrir(p, &carpetas_datos(), sis)))
        }
        ("/api/apps-linux" | "/api/apps-linux/abrir", _) => {
            Some(Respuesta::error(405, "Método no permitido"))
        }
        _ => None,
    }
}

fn var(k: &str) -> Option<String> {
    crate::entorno::var(k).filter(|v| !v.is_empty())
}

/// Las carpetas de datos de freedesktop, de mayor a menor prioridad: la del usuario y luego las del sistema.
fn carpetas_datos() -> Vec<PathBuf> {
    let mut carpetas = Vec::new();
    match var("XDG_DATA_HOME") {
        Some(d) => carpetas.push(PathBuf::from(d)),
        None => carpetas.extend(var("HOME").map(|h| Path::new(&h).join(".local/share"))),
    }
    let sistema = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    carpetas.extend(
        sistema
            .split(':')
            .filter(|d| !d.is_empty())
            .map(PathBuf::from),
    );
    carpetas
}

fn lista(carpetas: &[PathBuf]) -> Value {
    let apps: Vec<Value> = buscar(carpetas)
        .into_iter()
        .map(|a| {
            let mut v = json!({"id": a.id, "nombre": a.nombre});
            if let Some(imagen) = a.icono.as_deref().and_then(|i| icono(i, carpetas)) {
                v["imagen"] = imagen.into();
            }
            v
        })
        .collect();
    json!({ "apps": apps })
}

fn abrir(p: &Peticion, carpetas: &[PathBuf], sis: &Sistema) -> Resultado {
    let id = p
        .param("id")
        .filter(|v| !v.is_empty())
        .ok_or(Error::Http(400, "Aplicación inválida.".into()))?;
    let app = buscar(carpetas)
        .into_iter()
        .find(|a| a.id == id)
        .ok_or(Error::Http(404, "Esa aplicación no está instalada.".into()))?;
    let entorno = entorno_grafico().ok_or(Error::Http(
        503,
        "No hay una sesión gráfica (Wayland).".into(),
    ))?;
    let (programa, args) = app
        .exec
        .split_first()
        .expect("`entrada` solo acepta un Exec con programa");
    let mut orden = Orden::nueva(programa.as_str()).args(args).envs(entorno);
    if let Some(c) = &app.carpeta {
        orden = orden.carpeta(c.as_str());
    }
    sis.soltar(&orden).map_err(|e| {
        Error::Http(
            503,
            format!("No se pudo abrir {}: {}", app.nombre, e.texto(programa)),
        )
    })?;
    Ok(json!({"estado": "abierta", "simulado": sis.simulado()}))
}

/// Todas las aplicaciones para el menú, ordenadas por nombre. Un mismo id en varias carpetas vale solo la primera vez, aunque esa esté oculta: así un
/// `.desktop` del usuario con `Hidden=true` o `NoDisplay=true` tapa al del sistema, como pide la especificación.
pub(crate) fn buscar(carpetas: &[PathBuf]) -> Vec<App> {
    let mut vistos = HashSet::new();
    let mut apps = Vec::new();
    for carpeta in carpetas {
        let base = carpeta.join("applications");
        let mut archivos = Vec::new();
        recorrer(&base, 0, &mut archivos);
        archivos.sort();
        for archivo in archivos {
            let Some(id) = id_de(&base, &archivo) else {
                continue;
            };
            if !vistos.insert(id.clone()) {
                continue;
            }
            let texto = leer_acotado(&archivo, MAX_ENTRADA).and_then(|b| String::from_utf8(b).ok());
            apps.extend(texto.and_then(|t| entrada(&id, &t)));
        }
    }
    apps.sort_by_cached_key(|a| (a.nombre.to_lowercase(), a.id.clone()));
    apps
}

fn recorrer(carpeta: &Path, nivel: usize, archivos: &mut Vec<PathBuf>) {
    let Ok(leidas) = fs::read_dir(carpeta) else {
        return;
    };
    for e in leidas.flatten() {
        let ruta = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() && nivel < MAX_PROFUNDIDAD => recorrer(&ruta, nivel + 1, archivos),
            // `metadata` sigue los enlaces: un .desktop enlazado (como los de Flatpak) también cuenta.
            _ if ruta.extension().is_some_and(|x| x == "desktop") && ruta.is_file() => {
                archivos.push(ruta)
            }
            _ => {}
        }
    }
}

/// El id de escritorio: la ruta dentro de `applications`, sin `.desktop` y con `/` cambiada por `-` (`kde4/a.desktop` → `kde4-a`).
fn id_de(base: &Path, archivo: &Path) -> Option<String> {
    let relativa = archivo.strip_prefix(base).ok()?.to_str()?;
    let id = relativa.strip_suffix(".desktop")?.replace('/', "-");
    // El shell guarda los ids en listas separadas por comas (orden del menú, fijadas en el dock).
    (!id.is_empty() && !id.contains(',')).then_some(id)
}

/// Lee un `.desktop` y devuelve la aplicación si va en un menú de SOLH. Las de terminal se omiten (SOLH no tiene una terminal externa que las aloje).
pub(crate) fn entrada(id: &str, texto: &str) -> Option<App> {
    if id.starts_with(PREFIJO_SOLH) {
        return None;
    }
    let g = grupo_principal(texto);
    let verdadero = |k: &str| g.get(k).is_some_and(|v| v == "true");
    if g.get("Type").map(String::as_str) != Some("Application")
        || verdadero("NoDisplay")
        || verdadero("Hidden")
        || verdadero("Terminal")
    {
        return None;
    }
    let incluye = |k: &str| {
        g.get(k)
            .is_some_and(|v| v.split(';').any(|d| d == ESCRITORIO))
    };
    if (g.contains_key("OnlyShowIn") && !incluye("OnlyShowIn")) || incluye("NotShowIn") {
        return None;
    }
    if let Some(prueba) = g.get("TryExec").map(|v| desescapar(v)) {
        if !ejecutable(&prueba) {
            return None;
        }
    }
    let nombre = nombre_local(&g)?;
    let exec = partir_exec(&desescapar(g.get("Exec")?))?;
    Some(App {
        id: id.to_string(),
        nombre,
        exec,
        carpeta: g
            .get("Path")
            .map(|v| desescapar(v))
            .filter(|v| !v.is_empty()),
        icono: g
            .get("Icon")
            .map(|v| desescapar(v))
            .filter(|v| !v.is_empty()),
    })
}

/// Las claves del grupo `[Desktop Entry]` (la primera vez que aparece cada una). Las acciones y demás grupos no se usan.
fn grupo_principal(texto: &str) -> HashMap<String, String> {
    let mut claves = HashMap::new();
    let mut dentro = false;
    for linea in texto.lines().map(str::trim) {
        if linea.starts_with('[') {
            dentro = linea == "[Desktop Entry]";
        } else if dentro && !linea.starts_with('#') {
            if let Some((k, v)) = linea.split_once('=') {
                claves
                    .entry(k.trim().to_string())
                    .or_insert_with(|| v.trim().to_string());
            }
        }
    }
    claves
}

/// `Name[es_AR]`, `Name[es]` o `Name`, según `LANG`.
fn nombre_local(g: &HashMap<String, String>) -> Option<String> {
    let lang = var("LANG").unwrap_or_default();
    let base = lang.split(['.', '@']).next().unwrap_or_default();
    let idioma = base.split('_').next().unwrap_or_default();
    [base, idioma]
        .iter()
        .filter(|l| !l.is_empty())
        .find_map(|l| g.get(&format!("Name[{l}]")))
        .or_else(|| g.get("Name"))
        .map(|v| desescapar(v))
        .filter(|v| !v.trim().is_empty())
}

/// Escapes de los valores de texto: `\s`, `\n`, `\t`, `\r` y `\\`. Los demás quedan como están.
fn desescapar(v: &str) -> String {
    let mut salida = String::with_capacity(v.len());
    let mut c = v.chars();
    while let Some(x) = c.next() {
        if x != '\\' {
            salida.push(x);
            continue;
        }
        match c.next() {
            Some('s') => salida.push(' '),
            Some('n') => salida.push('\n'),
            Some('t') => salida.push('\t'),
            Some('r') => salida.push('\r'),
            Some('\\') => salida.push('\\'),
            // Otros escapes (`\"`, `\$`…) son de `Exec` y se resuelven al partirlo.
            Some(o) => {
                salida.push('\\');
                salida.push(o);
            }
            None => salida.push('\\'),
        }
    }
    salida
}

/// Parte `Exec` en programa y argumentos como manda la especificación: separa por espacios, respeta las comillas dobles (dentro, `\` escapa `"`, `` ` ``,
/// `$` y `\`) y quita los códigos de campo: SOLH abre la aplicación sin archivos ni direcciones. `%%` queda como `%`. `None` si está mal formado o vacío.
pub(crate) fn partir_exec(exec: &str) -> Option<Vec<String>> {
    let mut args: Vec<String> = Vec::new();
    let mut actual = String::new();
    let mut hay = false;
    let mut entre_comillas = false;
    let mut c = exec.chars();
    while let Some(x) = c.next() {
        match x {
            '"' => {
                entre_comillas = !entre_comillas;
                hay = true;
            }
            '\\' if entre_comillas => actual.push(c.next()?),
            ' ' | '\t' if !entre_comillas => {
                if hay {
                    args.push(std::mem::take(&mut actual));
                    hay = false;
                }
            }
            _ => {
                actual.push(x);
                hay = true;
            }
        }
    }
    if entre_comillas {
        return None;
    }
    if hay {
        args.push(actual);
    }
    let args: Vec<String> = args
        .iter()
        .filter(|a| !es_codigo_de_campo(a))
        .map(|a| sin_codigos(a))
        .collect();
    if args.first().is_none_or(|p| p.is_empty()) {
        return None;
    }
    Some(args)
}

fn es_codigo_de_campo(a: &str) -> bool {
    a.len() == 2 && a.starts_with('%') && a != "%%"
}

/// Dentro de un argumento: `%%` → `%` y se quitan los demás códigos (`--x=%u` → `--x=`).
fn sin_codigos(a: &str) -> String {
    let mut salida = String::with_capacity(a.len());
    let mut c = a.chars();
    while let Some(x) = c.next() {
        if x != '%' {
            salida.push(x);
        } else if c.next() == Some('%') {
            salida.push('%');
        }
    }
    salida
}

/// `TryExec`: una ruta absoluta ejecutable o un programa en el `PATH`.
fn ejecutable(programa: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let es = |r: &Path| {
        fs::metadata(r).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if programa.contains('/') {
        return es(Path::new(programa));
    }
    var("PATH")
        .unwrap_or_else(|| "/usr/local/bin:/usr/bin:/bin".into())
        .split(':')
        .filter(|d| !d.is_empty())
        .any(|d| es(&Path::new(d).join(programa)))
}

/// El icono como `data:` URL: una ruta absoluta, o un nombre buscado en el tema `hicolor` y en `pixmaps`. Solo png y svg (un svg en `<img>` no ejecuta
/// código). Sin icono o muy grande, `None`.
pub(crate) fn icono(nombre: &str, carpetas: &[PathBuf]) -> Option<String> {
    let ruta = if nombre.starts_with('/') {
        Some(PathBuf::from(nombre))
    } else if nombre.contains('/') || nombre.starts_with('.') {
        None
    } else {
        let mut candidatos = Vec::new();
        for c in carpetas {
            for t in TAMANOS {
                for ext in ["png", "svg"] {
                    candidatos.push(c.join(format!("icons/hicolor/{t}/apps/{nombre}.{ext}")));
                }
            }
        }
        for c in carpetas {
            for ext in ["png", "svg"] {
                candidatos.push(c.join(format!("pixmaps/{nombre}.{ext}")));
            }
        }
        candidatos.into_iter().find(|r| r.is_file())
    }?;
    let tipo = match ruta.extension()?.to_str()? {
        "png" => "image/png",
        "svg" => "image/svg+xml",
        _ => return None,
    };
    let datos = leer_acotado(&ruta, MAX_ICONO)?;
    Some(format!(
        "data:{tipo};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(datos)
    ))
}

/// Lee un archivo común de hasta `max` bytes. Un FIFO, un dispositivo (un enlace a `/dev/zero`) o un archivo de `/proc` (que dice medir 0) nunca traban
/// ni llenan la memoria: lo que no es un archivo común se descarta y la lectura se corta en `max + 1`.
fn leer_acotado(ruta: &Path, max: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    if !fs::metadata(ruta).ok()?.is_file() {
        return None;
    }
    let mut datos = Vec::new();
    fs::File::open(ruta)
        .ok()?
        .take(max + 1)
        .read_to_end(&mut datos)
        .ok()?;
    (datos.len() as u64 <= max).then_some(datos)
}

