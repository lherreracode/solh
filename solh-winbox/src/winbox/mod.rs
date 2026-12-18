//! Winbox LH dentro de SOLH: traduce las peticiones de la interfaz (shell/winbox/) a la API RouterOS de un router MikroTik. Antes era una app
//! de escritorio aparte (Tauri); ahora es parte de solhd. Las credenciales viven solo en memoria, mientras solhd está en marcha.
//!
//! Escrituras: solo sobre paths del registro de menús y con verbos de una lista blanca.

use std::sync::Mutex;
use std::time::Duration;

use serde_json::{json, Map, Value};

mod huellas;
mod routeros;
mod simulado;
pub use routeros::{Conector, Red};
pub use simulado::RouterSimulado;

use crate::bloquear;
use routeros::{RosError, RouterOs};

const TIMEOUT: Duration = Duration::from_secs(8);
const WRITE_VERBS: [&str; 5] = ["add", "set", "remove", "enable", "disable"];

#[derive(Clone)]
struct Credentials {
    host: String,
    user: String,
    pass: String,
    port: u16,
    tls: bool,
    huella: Option<String>,
}

#[derive(Default)]
pub struct AppState {
    credentials: Mutex<Option<Credentials>>,
}

/// Error con el mismo significado que los códigos HTTP del backend original.
#[derive(Debug)]
pub struct ApiError {
    pub status: u16,
    pub error: String,
}

type ApiResult = Result<Value, ApiError>;

fn fail(error: impl Into<String>) -> ApiError {
    ApiError {
        status: 400,
        error: error.into(),
    }
}

impl From<RosError> for ApiError {
    fn from(e: RosError) -> Self {
        ApiError {
            status: 502,
            error: format!("RouterOS: {e}"),
        }
    }
}

fn menus() -> &'static Map<String, Value> {
    static MENUS: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    MENUS.get_or_init(|| {
        serde_json::from_str(include_str!("menus.json"))
            .expect("menus.json es un objeto JSON válido")
    })
}

fn menu(id: &str) -> Result<&'static Map<String, Value>, ApiError> {
    menus()
        .get(id)
        .and_then(Value::as_object)
        .ok_or_else(|| fail("Menu desconocido"))
}

fn flag(menu: &Map<String, Value>, key: &str) -> bool {
    menu.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn text<'a>(source: &'a Value, key: &str) -> &'a str {
    source.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Entero que puede llegar como número o como texto.
fn integer(source: &Value, key: &str, default: i64) -> i64 {
    match source.get(key) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(default),
        Some(Value::String(s)) => s.trim().parse().unwrap_or(default),
        _ => default,
    }
}

fn all_chars(s: &str, max: usize, extra: &str) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
}

fn valid_address(s: &str) -> bool {
    all_chars(s, 120, "._:-")
}

fn valid_interface(s: &str) -> bool {
    all_chars(s, 64, "._-")
}

/// Id de fila de RouterOS: `*` opcional seguido de hexadecimales.
fn valid_row_id(s: &str) -> bool {
    let digits = s.strip_prefix('*').unwrap_or(s);
    !digits.is_empty() && digits.chars().all(|c| c.is_ascii_hexdigit())
}

/// Valor de un parámetro: texto, número o booleano, sin bytes de control y de largo acotado.
fn param_value(v: &Value) -> Option<String> {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => (if *b { "yes" } else { "no" }).to_owned(),
        _ => return None,
    };
    let control = |b: u8| matches!(b, 0x00..=0x08 | 0x0E..=0x1F | 0x7F);
    (s.len() <= 2048 && !s.bytes().any(control)).then_some(s)
}

fn session(state: &AppState, con: &dyn Conector) -> Result<RouterOs, ApiError> {
    let credentials = bloquear(&state.credentials).clone().ok_or(ApiError {
        status: 401,
        error: "No conectado".into(),
    })?;
    Ok(con.conectar(
        &credentials.host,
        &credentials.user,
        &credentials.pass,
        credentials.port,
        credentials.tls,
        credentials.huella.as_deref(),
        TIMEOUT,
    )?)
}

fn first(rows: Vec<Map<String, Value>>) -> Value {
    rows.into_iter()
        .next()
        .map(Value::Object)
        .unwrap_or_else(|| json!({}))
}

fn number(row: &Value, key: &str) -> i64 {
    text(row, key).parse().unwrap_or(0)
}

fn connect(state: &AppState, con: &dyn Conector, body: &Value) -> ApiResult {
    let host = text(body, "host").trim().to_owned();
    let user = text(body, "user").trim().to_owned();
    let pass = text(body, "pass").to_owned();
    let tls = body.get("tls").and_then(Value::as_bool).unwrap_or(true);
    if host.is_empty() || user.is_empty() {
        return Err(fail("Faltan host o usuario"));
    }
    let port = u16::try_from(integer(body, "port", if tls { 8729 } else { 8728 }))
        .map_err(|_| fail("Puerto inválido"))?;

    // Valida las credenciales abriendo una sesión real.
    let confiar_en_el_nuevo = body
        .get("confiar_certificado")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let recordada = if tls && !confiar_en_el_nuevo {
        huellas::leer(&host)?
    } else {
        None
    };
    let mut ros = con
        .conectar(
            &host,
            &user,
            &pass,
            port,
            tls,
            recordada.as_deref(),
            TIMEOUT,
        )
        .map_err(|e| {
            if e.0.starts_with(routeros::CERTIFICADO_CAMBIADO) {
                ApiError {
                    status: 409,
                    error: e.0,
                }
            } else {
                e.into()
            }
        })?;
    let identity = first(ros.print_path("/system/identity")?);
    let resource = first(ros.print_path("/system/resource")?);
    let huella = ros.huella.clone();
    // Se recuerda recién con la sesión iniciada: una conexión que falla no cambia nada.
    if let Some(h) = huella
        .as_deref()
        .filter(|h| recordada.as_deref() != Some(*h))
    {
        huellas::guardar(&host, h)?;
    }
    *bloquear(&state.credentials) = Some(Credentials {
        host,
        user,
        pass,
        port,
        tls,
        huella: huella.clone(),
    });
    Ok(json!({
        "ok": true,
        "huella": huella,
        "identity": text(&identity, "name"),
        "version": text(&resource, "version"),
        "board": text(&resource, "board-name"),
    }))
}

fn menu_tree() -> Value {
    let tree: Vec<Value> = menus()
        .iter()
        .filter_map(|(id, m)| Some((id, m.as_object()?)))
        .map(|(id, m)| {
            json!({
                "id": id,
                "group": m.get("group"),
                "title": m.get("title"),
                "add": flag(m, "add"),
                "edit": flag(m, "edit"),
                "toggle": flag(m, "toggle"),
                "remove": flag(m, "remove"),
                "tool": m.get("tool"),
            })
        })
        .collect();
    json!({ "menus": tree })
}

fn read(state: &AppState, con: &dyn Conector, query: &Value) -> ApiResult {
    let m = menu(text(query, "menu"))?;
    let path = m
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| fail("Menu desconocido"))?;
    let rows = session(state, con)?.print_path(path)?;
    Ok(json!({
        "cols": m.get("cols"),
        "rows": rows,
        "path": path,
        "fields": m.get("fields").cloned().unwrap_or_else(|| json!({})),
    }))
}

/// Construye las palabras del comando de escritura, validando todo antes de tocar el router.
fn exec_words(body: &Value) -> Result<Vec<String>, ApiError> {
    let m = menu(text(body, "menu"))?;
    let verb = text(body, "verb");
    if !WRITE_VERBS.contains(&verb) {
        return Err(fail("Verbo no permitido"));
    }
    let (capability, denied) = match verb {
        "add" => ("add", "Este menu no permite crear"),
        "remove" => ("remove", "Este menu no permite borrar"),
        "set" => ("edit", "Este menu no permite modificar"),
        _ => ("toggle", "Este menu no permite habilitar/deshabilitar"),
    };
    if !flag(m, capability) {
        return Err(fail(denied));
    }
    let path = m
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| fail("Menu desconocido"))?;
    let mut words = vec![format!("{}/{verb}", path.trim_end_matches('/'))];

    let id = match body.get("id") {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    };
    if !id.is_empty() {
        if !valid_row_id(&id) {
            return Err(fail("ID invalido"));
        }
        words.push(format!("=.id={id}"));
    }
    if let Some(params) = body.get("params").and_then(Value::as_object) {
        for (key, value) in params {
            if !all_chars(key, 128, "._-") {
                return Err(fail(format!("Parametro invalido: {key}")));
            }
            let value =
                param_value(value).ok_or_else(|| fail(format!("Valor invalido para: {key}")))?;
            words.push(format!("={key}={value}"));
        }
    }
    Ok(words)
}

fn exec(state: &AppState, con: &dyn Conector, body: &Value) -> ApiResult {
    let mut words = exec_words(body)?;
    let command = words.remove(0);
    let reply = session(state, con)?.command(&command, words)?;
    Ok(json!({ "ok": true, "ret": reply.ret }))
}

fn ping(state: &AppState, con: &dyn Conector, body: &Value) -> ApiResult {
    let address = text(body, "address").trim();
    if !valid_address(address) {
        return Err(fail("Dirección inválida"));
    }
    let count = integer(body, "count", 5).clamp(1, 20);
    let mut args = vec![format!("=address={address}"), format!("=count={count}")];
    let interface = text(body, "interface");
    if valid_interface(interface) {
        args.push(format!("=interface={interface}"));
    }
    let reply = session(state, con)?.command("/ping", args)?;
    Ok(json!({ "rows": reply.rows }))
}

fn traceroute(state: &AppState, con: &dyn Conector, body: &Value) -> ApiResult {
    let address = text(body, "address").trim();
    if !valid_address(address) {
        return Err(fail("Dirección inválida"));
    }
    let count = integer(body, "count", 1).clamp(1, 5);
    let args = vec![format!("=address={address}"), format!("=count={count}")];
    let reply = session(state, con)?.command("/tool/traceroute", args)?;
    Ok(json!({ "rows": reply.rows }))
}

fn sysaction(state: &AppState, con: &dyn Conector, body: &Value) -> ApiResult {
    let (command, message) = match text(body, "do") {
        "reboot" => ("/system/reboot", "Reinicio solicitado"),
        "shutdown" => ("/system/shutdown", "Apagado solicitado"),
        _ => return Err(fail("Acción de sistema no permitida")),
    };
    session(state, con)?.command(command, Vec::new())?;
    Ok(json!({ "ok": true, "msg": message }))
}

fn monitor(state: &AppState, con: &dyn Conector, query: &Value) -> ApiResult {
    match query
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("traffic")
    {
        "traffic" => {
            let interface = text(query, "iface");
            if !valid_interface(interface) {
                return Err(fail("Interfaz inválida"));
            }
            let args = vec![format!("=interface={interface}"), "=once=".to_owned()];
            let row = first(
                session(state, con)?
                    .command("/interface/monitor-traffic", args)?
                    .rows,
            );
            Ok(json!({
                "rx": number(&row, "rx-bits-per-second"),
                "tx": number(&row, "tx-bits-per-second"),
                "rxpps": number(&row, "rx-packets-per-second"),
                "txpps": number(&row, "tx-packets-per-second"),
            }))
        }
        "resource" => {
            let row = first(session(state, con)?.print_path("/system/resource")?);
            let total = number(&row, "total-memory");
            Ok(json!({
                "cpu": number(&row, "cpu-load"),
                "mem-used": total - number(&row, "free-memory"),
                "mem-total": total,
                "uptime": text(&row, "uptime"),
            }))
        }
        _ => Err(fail("Tipo de monitor desconocido")),
    }
}

/// Punto de entrada único, con las mismas acciones que el `api.php` original.
pub fn handle(
    state: &AppState,
    con: &dyn Conector,
    action: &str,
    query: &Value,
    body: &Value,
) -> ApiResult {
    match action {
        "connect" => connect(state, con, body),
        "disconnect" => {
            *bloquear(&state.credentials) = None;
            Ok(json!({ "ok": true }))
        }
        "session" => {
            let credentials = bloquear(&state.credentials);
            Ok(json!({
                "connected": credentials.is_some(),
                "simulado": con.simulado(),
                "host": credentials.as_ref().map(|c| c.host.clone()),
            }))
        }
        "menus" => Ok(menu_tree()),
        "read" => read(state, con, query),
        "exec" => exec(state, con, body),
        "ping" => ping(state, con, body),
        "traceroute" => traceroute(state, con, body),
        "sysaction" => sysaction(state, con, body),
        "monitor" => monitor(state, con, query),
        _ => Err(fail("Accion desconocida")),
    }
}

// ---------------------------------------------------------------- integración con solhd

static ESTADO: std::sync::OnceLock<AppState> = std::sync::OnceLock::new();

/// Parámetros de la URL como objeto JSON (los valores llegan siempre como texto; `integer` ya los acepta así).
fn consulta(p: &crate::http::Peticion) -> Value {
    Value::Object(
        p.consulta
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect(),
    )
}

fn cuerpo(p: &crate::http::Peticion) -> crate::error::Resultado {
    if p.cuerpo.is_empty() {
        return Ok(Value::Object(Default::default()));
    }
    serde_json::from_slice(&p.cuerpo)
        .map_err(|_| crate::error::Error::de(400, "Petición no válida."))
}

/// Acciones que solo leen. Todo lo demás exige POST (y, como cualquier POST de solhd, el origen del propio shell).
const LECTURAS: [&str; 4] = ["session", "menus", "read", "monitor"];

pub fn manejar(
    p: &crate::http::Peticion,
    accion: &str,
    con: &dyn Conector,
) -> crate::error::Resultado {
    use crate::error::Error;
    let lectura = LECTURAS.contains(&accion);
    if lectura != (p.metodo == "GET") {
        return Err(Error::de(405, "Método no permitido."));
    }
    let estado = ESTADO.get_or_init(AppState::default);
    handle(estado, con, accion, &consulta(p), &cuerpo(p)?).map_err(|e| Error::de(e.status, e.error))
}

/// `con` es quien abre las conexiones con los routers: la red de verdad o el router de ejemplo del modo simulado (lo elige `main.rs`).
pub(crate) fn rutas(
    p: &crate::http::Peticion,
    con: &dyn Conector,
) -> Option<crate::http::Respuesta> {
    let accion = p.ruta.strip_prefix("/api/winbox/")?;
    Some(crate::respuesta_valor(manejar(p, accion, con)))
}

/// ¿Hay una conexión a un router abierta? Sus credenciales viven solo en la memoria de este servicio, así que no se apaga mientras sea así.
pub fn ocupado() -> bool {
    ESTADO
        .get()
        .is_some_and(|e| bloquear(&e.credentials).is_some())
}

