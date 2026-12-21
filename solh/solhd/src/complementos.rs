//! Complementos: aplicaciones del shell que no vienen con la imagen y se instalan aparte (paquetes `.deb` del repositorio de SOLH, desde la Tienda).
//!
//! Cada paquete deja un manifiesto en `/usr/share/solh/apps/<id>.json` y sus archivos de interfaz en `/usr/share/solh/shell/apps/<id>/`. El shell le
//! pregunta a `solhd` qué hay instalado (`GET /api/apps`) y, con eso, agrega los botones al menú y carga el módulo y el CSS de cada uno.
//!
//! Si el complemento trae un **servicio** (un programa propio que hace el trabajo, como `solh-discos`), `solhd` sigue siendo la única puerta de entrada:
//! valida el token y el origen como con cualquier otra ruta y recién entonces le pasa la petición a ese programa por un socket Unix privado
//! (`$XDG_RUNTIME_DIR/solh-<id>.sock`, modo 0600). Lo arranca cuando hace falta (`<ejecutable> servir <socket>`); el servicio se apaga solo si no se usa.
//!
//! Un manifiesto mal formado se ignora (no puede romper el shell) y todo lo que declara se valida: rutas dentro de `apps/<id>/`, el ejecutable solo
//! en `/usr/bin` o `/usr/lib/solh`, y la ruta de la API siempre es `/api/<id>`.
use crate::error::Error;
use crate::http::{Peticion, Respuesta};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[cfg_attr(test, allow(dead_code))] // en las pruebas `directorio()` no lo usa
const DIRECTORIO: &str = "/usr/share/solh/apps";

#[derive(Clone, Debug, PartialEq)]
pub struct Complemento {
    pub id: String,
    pub nombre: String,
    pub icono: String,
    pub color: Option<[String; 2]>,
    pub modulo: String,
    pub css: Vec<String>,
    pub version: String,
    pub servicio: Option<String>, // ejecutable
    /// El servicio tiene trabajo propio en segundo plano (p. ej. la cola de salida de Correo): `solhd` lo arranca al iniciar, no solo cuando el shell lo pide.
    pub al_iniciar: bool,
    /// Otros prefijos de API que atiende el servicio además de `/api/<id>` (p. ej. el Editor: `/api/git`, `/api/lsp`, `/api/mapa`).
    pub prefijos: Vec<String>,
    /// Pedidos del shell (`solh:*`) que atiende la interfaz y con qué método, ya validados: evento → lista de manejadores
    /// `{metodo, argumento?, si?, extensiones?}`. El shell arma con esto su tabla de pedidos (ver `pedidos.js`).
    pub atiende: Value,
    /// Ruta `GET` de su propia API que despierta el servicio poco después del arranque (el Editor: `/api/lsp/catalogo`).
    pub precarga: Option<String>,
}

/// Un nombre de JavaScript sencillo (método o campo): letras y dígitos, empezando por letra.
fn nombre_js(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 40
        && b[0].is_ascii_alphabetic()
        && b.iter().all(u8::is_ascii_alphanumeric)
}

/// `"atiende": {"solh:evento": manejador | [manejador…]}`. Hasta 8 eventos y 4 manejadores por evento; cada manejador:
/// `metodo` (el de la API que devuelve `montar`), `argumento` (el campo del detalle que se le pasa, que además tiene que venir),
/// `si` (un campo del detalle que tiene que ser verdadero, o falso con `!`) y `extensiones` (las de `ruta`, en minúsculas).
fn leer_atiende(v: &Value) -> Result<Value, String> {
    let error = || {
        "«atiende» es {\"solh:evento\": {\"metodo\", \"argumento\"?, \"si\"?, \"extensiones\"?}} (hasta 8 eventos)".to_string()
    };
    let eventos = match v {
        Value::Null => return Ok(json!({})),
        Value::Object(o) if o.len() <= 8 => o,
        _ => return Err(error()),
    };
    let mut salida = serde_json::Map::new();
    for (evento, m) in eventos {
        if !evento.strip_prefix("solh:").is_some_and(ident) {
            return Err(error());
        }
        let lista = match m {
            Value::Array(l) if !l.is_empty() && l.len() <= 4 => l.clone(),
            Value::Object(_) => vec![m.clone()],
            _ => return Err(error()),
        };
        let mut manejadores = Vec::new();
        for h in &lista {
            let metodo = h["metodo"]
                .as_str()
                .filter(|m| nombre_js(m))
                .ok_or_else(error)?;
            let mut limpio = json!({ "metodo": metodo });
            if let Some(a) = h.get("argumento") {
                limpio["argumento"] =
                    json!(a.as_str().filter(|a| nombre_js(a)).ok_or_else(error)?);
            }
            if let Some(c) = h.get("si") {
                limpio["si"] = json!(c
                    .as_str()
                    .filter(|c| nombre_js(c.strip_prefix('!').unwrap_or(c)))
                    .ok_or_else(error)?);
            }
            if let Some(e) = h.get("extensiones") {
                let l = e
                    .as_array()
                    .filter(|l| !l.is_empty() && l.len() <= 16)
                    .ok_or_else(error)?;
                let ext: Vec<&str> = l
                    .iter()
                    .map(|x| {
                        x.as_str().filter(|x| {
                            (1..=8).contains(&x.len())
                                && x.bytes()
                                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
                        })
                    })
                    .collect::<Option<_>>()
                    .ok_or_else(error)?;
                limpio["extensiones"] = json!(ext);
            }
            manejadores.push(limpio);
        }
        salida.insert(evento.clone(), Value::Array(manejadores));
    }
    Ok(Value::Object(salida))
}

fn ident(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 40
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

fn color_valido(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// Una ruta de archivo del shell que le pertenece al complemento: `apps/<id>/…` con la extensión esperada y sin escapar de la carpeta.
fn ruta_propia(ruta: &str, id: &str, extension: &str) -> bool {
    let prefijo = format!("apps/{id}/");
    ruta.starts_with(&prefijo)
        && ruta.len() > prefijo.len()
        && ruta.len() <= 200
        && ruta.ends_with(extension)
        && !ruta.contains("..")
        && !ruta.contains("//")
        && ruta
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
}

/// Un prefijo propio: `/api/<nombre>` sin más barras, que no choque con rutas del propio `solhd`.
fn prefijo_valido(p: &str) -> bool {
    const RESERVADOS: [&str; 11] = [
        "agentes",
        "apps",
        "archivos",
        "ajustes",
        "sesion",
        "terminal",
        "tienda",
        "calendario",
        "notificaciones",
        "portapapeles",
        "procesos",
    ];
    p.strip_prefix("/api/")
        .is_some_and(|r| ident(r) && !RESERVADOS.contains(&r))
}

fn ejecutable_valido(e: &str) -> bool {
    (e.starts_with("/usr/bin/") || e.starts_with("/usr/lib/solh/"))
        && !e.contains("..")
        && !e.contains('\0')
        && e.len() <= 120
        && !e.ends_with('/')
}

pub fn leer_manifiesto(json: &str) -> Result<Complemento, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("no es un JSON válido: {e}"))?;
    let texto = |c: &str| v[c].as_str().unwrap_or("").trim().to_string();
    let id = texto("id");
    if !ident(&id) {
        return Err(format!("identificador no válido: «{id}»"));
    }
    let nombre = texto("nombre");
    if nombre.is_empty() || nombre.chars().count() > 40 {
        return Err("falta el nombre (hasta 40 caracteres)".into());
    }
    let icono = texto("icono");
    if !ident(&icono) {
        return Err("falta un icono válido (el nombre de un icono del shell)".into());
    }
    let modulo = texto("modulo");
    if !ruta_propia(&modulo, &id, ".js") {
        return Err(format!("el módulo debe ser un .js dentro de apps/{id}/"));
    }
    let css: Vec<String> = v["css"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|c| c.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    if css.len() > 8 || css.iter().any(|c| !ruta_propia(c, &id, ".css")) {
        return Err(format!(
            "los estilos deben ser .css dentro de apps/{id}/ (hasta 8)"
        ));
    }
    let color = match v["color"].as_array() {
        None => None,
        Some(c) if c.len() == 2 && c.iter().all(|x| x.as_str().is_some_and(color_valido)) => {
            Some([
                c[0].as_str().unwrap().to_string(),
                c[1].as_str().unwrap().to_string(),
            ])
        }
        Some(_) => return Err("el color es una lista de dos #rrggbb".into()),
    };
    let servicio = match v["servicio"]["ejecutable"].as_str() {
        None => None,
        Some(e) if ejecutable_valido(e) => Some(e.to_string()),
        Some(e) => return Err(format!("ejecutable no permitido: «{e}»")),
    };
    let al_iniciar = match &v["servicio"]["al_iniciar"] {
        Value::Null => false,
        Value::Bool(b) => *b,
        _ => return Err("«al_iniciar» es verdadero o falso".into()),
    };
    if al_iniciar && servicio.is_none() {
        return Err("«al_iniciar» necesita un servicio".into());
    }
    let crudos = v["servicio"]["prefijos"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let prefijos: Vec<String> = crudos
        .iter()
        .map(|p| p.as_str().unwrap_or("").to_string())
        .collect();
    if !prefijos.is_empty()
        && (servicio.is_none() || prefijos.len() > 8 || prefijos.iter().any(|p| !prefijo_valido(p)))
    {
        return Err("«prefijos» es una lista de hasta 8 rutas /api/<nombre> (con servicio)".into());
    }
    let atiende = leer_atiende(&v["atiende"])?;
    let precarga = match v["precarga"].as_str() {
        None => None,
        // Solo una ruta de su propia API (la que reenvía a su servicio), sin consulta ni caracteres raros.
        Some(r)
            if servicio.is_some()
                && r.len() <= 120
                && !r.contains("..")
                && r.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_'))
                && std::iter::once(format!("/api/{id}"))
                    .chain(prefijos.iter().cloned())
                    .any(|p| r == p || r.starts_with(&format!("{p}/"))) =>
        {
            Some(r.to_string())
        }
        Some(_) => {
            return Err(
                "«precarga» es una ruta de la API propia del complemento (con servicio)".into(),
            )
        }
    };
    Ok(Complemento {
        id,
        nombre,
        icono,
        color,
        modulo,
        css,
        version: texto("version"),
        servicio,
        al_iniciar,
        prefijos,
        atiende,
        precarga,
    })
}

/// Lo instalado: un manifiesto por archivo `.json`; los que no pasan la validación se ignoran (y su nombre debe coincidir con el id).
pub fn instalados_en(dir: &Path) -> Vec<Complemento> {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<Complemento> = entradas
        .flatten()
        .filter_map(|e| {
            let ruta = e.path();
            if ruta.extension().and_then(|x| x.to_str()) != Some("json")
                || std::fs::metadata(&ruta).map_or(true, |m| !m.is_file() || m.len() > 16 * 1024)
            {
                return None;
            }
            let c = leer_manifiesto(&std::fs::read_to_string(&ruta).ok()?).ok()?;
            (ruta.file_stem().and_then(|s| s.to_str()) == Some(c.id.as_str())).then_some(c)
        })
        .collect();
    v.sort_by_cached_key(|c| c.nombre.to_lowercase());
    v
}

fn directorio() -> PathBuf {
    // En las pruebas nunca se miran los complementos instalados en la máquina: el resultado no puede depender de qué hay en /usr/share/solh.
    #[cfg(test)]
    return PathBuf::from("/nonexistent/solh-apps-de-prueba");
    #[cfg(not(test))]
    PathBuf::from(std::env::var("SOLH_APPS").unwrap_or_else(|_| DIRECTORIO.into()))
}

fn dir_sockets() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            // SAFETY: getuid no tiene precondiciones ni puede fallar.
            let uid = unsafe { libc::getuid() };
            carpeta_propia(&std::env::temp_dir().join(format!("solh-{uid}")), uid)
                .unwrap_or_else(|| PathBuf::from("/nonexistent/solh-sockets"))
        })
}

/// Sin carpeta de ejecución, los sockets van en una propia (0700) dentro de `/tmp`. Si otro usuario la preparó antes, no se usa: se haría pasar por un complemento.
fn carpeta_propia(ruta: &Path, uid: u32) -> Option<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    match std::fs::DirBuilder::new().mode(0o700).create(ruta) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let m = std::fs::symlink_metadata(ruta).ok()?;
            if !m.is_dir() || m.uid() != uid {
                return None;
            }
            std::fs::set_permissions(ruta, std::fs::Permissions::from_mode(0o700)).ok()?;
        }
        Err(_) => return None,
    }
    Some(ruta.to_path_buf())
}

pub fn json_de(c: &Complemento) -> Value {
    json!({ "id": c.id, "nombre": c.nombre, "icono": c.icono, "color": c.color, "modulo": c.modulo, "css": c.css, "version": c.version, "atiende": c.atiende, "precarga": c.precarga })
}

// ---------------------------------------------------------------- reenvío al servicio

fn socket_de(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("solh-{id}.sock"))
}

/// Un cerrojo por socket: si llegan varios pedidos juntos a un servicio apagado (el Editor, al abrirse, pide carpeta, Git, LSP y vigilancia a la vez),
/// solo uno lo arranca y los demás esperan y usan esa misma instancia. Antes cada pedido arrancaba la suya, la última le robaba el socket a la
/// anterior y el estado (vigilancia, sesiones LSP) quedaba repartido entre procesos: la primera apertura fallaba y había que volver a intentar.
fn cerrojo_de_arranque(socket: &Path) -> std::sync::Arc<std::sync::Mutex<()>> {
    static CERROJOS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<PathBuf, std::sync::Arc<std::sync::Mutex<()>>>>,
    > = std::sync::OnceLock::new();
    let mut mapa = CERROJOS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    mapa.entry(socket.to_path_buf()).or_default().clone()
}

/// Tiempo máximo para que un servicio recién lanzado abra su socket. Al arrancar la sesión (disco frío, USB y el visor empezando)
/// cinco segundos no alcanzaban: el primer pedido fallaba y el segundo, con el binario ya en caché, andaba.
const ESPERA_ARRANQUE: Duration = Duration::from_secs(20);

/// Conecta con el servicio; si no está en marcha lo arranca (uno a la vez por servicio) y espera a que abra su socket.
fn conectar(
    c: &Complemento,
    socket: &Path,
    ejecutable: &str,
    entorno: &[(String, String)],
) -> Result<UnixStream, Error> {
    if let Ok(f) = UnixStream::connect(socket) {
        return Ok(f);
    }
    let cerrojo = cerrojo_de_arranque(socket);
    let _arrancando = cerrojo.lock().unwrap_or_else(|e| e.into_inner());
    // Mientras se esperaba el cerrojo, otro pedido pudo haberlo arrancado.
    if let Ok(f) = UnixStream::connect(socket) {
        return Ok(f);
    }
    let mut hijo = Command::new(ejecutable);
    hijo.arg("servir")
        .arg(socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // El servicio se lanza de verdad también en `--simular` (el Editor, por ejemplo, vive en uno): `main.rs` le pasa `SOLH_SIMULAR=1` para que simule él.
    hijo.envs(entorno.iter().map(|(k, v)| (k, v)));
    let mut hijo = hijo
        .spawn()
        .map_err(|e| Error::de(503, format!("No se pudo iniciar {}: {e}", c.nombre)))?;
    let limite = Instant::now() + ESPERA_ARRANQUE;
    loop {
        if let Ok(f) = UnixStream::connect(socket) {
            std::thread::spawn(move || {
                let _ = hijo.wait();
            }); // sin zombis cuando el servicio se apague solo
            return Ok(f);
        }
        if hijo.try_wait().ok().flatten().is_some() || Instant::now() >= limite {
            solh_comun::procesos::matar(&mut hijo);
            return Err(Error::de(
                503,
                format!("El servicio de {} no respondió.", c.nombre),
            ));
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// Escribe la línea del pedido directamente en el socket: un cuerpo grande (hasta 17 MB) no se copia antes de enviarlo.
fn escribir_pedido(destino: &mut dyn Write, p: &Peticion) -> std::io::Result<()> {
    let mut w = BufWriter::new(destino);
    w.write_all(br#"{"metodo":"#)?;
    serde_json::to_writer(&mut w, &p.metodo)?;
    w.write_all(br#","ruta":"#)?;
    serde_json::to_writer(&mut w, &p.ruta)?;
    w.write_all(br#","consulta":"#)?;
    serde_json::to_writer(&mut w, &p.consulta)?;
    w.write_all(br#","cuerpo":"#)?;
    serde_json::to_writer(&mut w, &*String::from_utf8_lossy(&p.cuerpo))?;
    w.write_all(b"}\n")?;
    w.flush()
}

fn reenviar(
    c: &Complemento,
    p: &Peticion,
    dir: &Path,
    entorno: &[(String, String)],
) -> Result<Respuesta, Error> {
    let ejecutable = c
        .servicio
        .as_deref()
        .ok_or_else(|| Error::de(404, "Este complemento no tiene servicio."))?;
    let socket = socket_de(dir, &c.id);
    let mut flujo = conectar(c, &socket, ejecutable, entorno)?;
    let _ = flujo.set_read_timeout(Some(Duration::from_secs(90)));
    let _ = flujo.set_write_timeout(Some(Duration::from_secs(10)));
    escribir_pedido(&mut flujo, p)
        .map_err(|e| Error::de(502, format!("No se pudo hablar con {}: {e}", c.nombre)))?;
    let mut linea = String::new();
    // Tope de 96 MiB (un PDF en base64): una respuesta sin fin no puede llenar la memoria.
    BufReader::new(std::io::Read::take(flujo, 96 << 20))
        .read_line(&mut linea)
        .map_err(|e| Error::de(502, format!("{} no respondió: {e}", c.nombre)))?;
    let mut r: Value = serde_json::from_str(&linea).map_err(|_| {
        Error::de(
            502,
            format!("{} respondió algo que no se entiende.", c.nombre),
        )
    })?;
    // La línea ya no hace falta: con un PDF grande, soltarla antes de decodificar evita tener a la vez la línea, el base64 y los bytes.
    drop(linea);
    let estado = r["estado"]
        .as_u64()
        .filter(|e| (100..600).contains(e))
        .ok_or_else(|| Error::de(502, "Respuesta sin estado."))? as u16;
    if let Some(datos) = r["base64"].as_str() {
        // Contenido binario: solo los tipos de una lista cerrada (nunca HTML ni scripts) y siempre con el tipo que la lista dice, no el que pida el servicio.
        use base64::Engine;
        const TIPOS: [&str; 5] = [
            "application/pdf",
            "image/png",
            "image/jpeg",
            "image/gif",
            "image/webp",
        ];
        let tipo = TIPOS
            .iter()
            .copied()
            .find(|t| Some(*t) == r["tipo"].as_str())
            .ok_or_else(|| Error::de(502, "Tipo de contenido no permitido."))?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(datos)
            .map_err(|_| Error::de(502, "Contenido binario no válido."))?;
        let mut respuesta = Respuesta::bytes(estado, tipo, bytes);
        if let Some(cache) = r["cache"].as_str().filter(|c| {
            c.len() < 80
                && c.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b" ,=-".contains(&b))
        }) {
            respuesta.extra.push(("Cache-Control", cache.to_string()));
        }
        return Ok(respuesta);
    }
    // El cuerpo se saca del valor leído en lugar de copiarlo.
    let cuerpo = match r.get_mut("cuerpo").map(Value::take) {
        Some(Value::String(s)) => s,
        _ => "{}".to_string(),
    };
    Ok(Respuesta::json(estado, cuerpo))
}

/// ¿Es esta ruta de la API de este complemento? Su `/api/<id>` o alguno de sus prefijos propios, exactos (`/api/git` sí, `/api/gitx` no).
fn atiende(c: &Complemento, ruta: &str) -> bool {
    std::iter::once(format!("/api/{}", c.id))
        .chain(c.prefijos.iter().cloned())
        .any(|pre| ruta == pre || ruta.starts_with(&format!("{pre}/")))
}

/// Los POST del shell llevan el origen del propio shell, como en el resto de la API.
/// Los complementos que el shell puede abrir: además de un manifiesto válido, su módulo tiene que estar en el shell que sirve `solhd`. Un manifiesto que quedó
/// de un paquete viejo (p. ej. «Agentes de IA» tras quitar la app, o en `--dev`, donde el shell sale del proyecto y los manifiestos de la imagen) no aparece en el
/// menú: abrirlo solo daría «No se pudo cargar su código».
fn con_interfaz(apps: &Path, shell: &Path) -> Vec<Complemento> {
    instalados_en(apps)
        .into_iter()
        .filter(|c| shell.join(&c.modulo).is_file())
        .collect()
}

fn atender(
    p: &Peticion,
    puerto: u16,
    entorno: &[(String, String)],
    apps: &Path,
    sockets: &Path,
    shell: &Path,
) -> Option<Respuesta> {
    if p.ruta == "/api/apps" {
        return Some(if p.metodo == "GET" {
            Respuesta::json(200, json!({ "apps": con_interfaz(apps, shell).iter().map(json_de).collect::<Vec<_>>() }).to_string())
        } else {
            Respuesta::error(405, "Método no permitido")
        });
    }
    let c = instalados_en(apps)
        .into_iter()
        .find(|c| c.servicio.is_some() && atiende(c, &p.ruta))?;
    if p.metodo != "GET"
        && !p
            .cabecera("origin")
            .is_some_and(|o| crate::origen_valido(o, puerto))
    {
        return Some(Respuesta::error(403, "Origen no permitido"));
    }
    // Apagar un servicio que no está en marcha no tiene que arrancarlo.
    if p.ruta.ends_with("/apagar") && UnixStream::connect(socket_de(sockets, &c.id)).is_err() {
        return Some(Respuesta::json(200, "{}".to_string()));
    }
    Some(match reenviar(&c, p, sockets, entorno) {
        Ok(r) => r,
        Err(e) => crate::respuesta_valor(Err(e)),
    })
}

/// Arranca los servicios que declaran `al_iniciar` (Correo, para reintentar su cola de salida): una vez, unos segundos después de que `solhd` empezó, para no
/// competir con el arranque del escritorio. Cada uno se apaga solo cuando no tiene nada que hacer. `main.rs` no lo llama en `--simular`.
pub fn iniciar_servicios() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(25));
        arrancar_al_iniciar(&directorio(), &dir_sockets());
    });
}

fn arrancar_al_iniciar(apps: &Path, sockets: &Path) -> usize {
    let mut arrancados = 0;
    for c in instalados_en(apps).iter().filter(|c| c.al_iniciar) {
        let Some(ejecutable) = c.servicio.as_deref() else {
            continue;
        };
        if conectar(c, &socket_de(sockets, &c.id), ejecutable, &[]).is_ok() {
            arrancados += 1;
        }
    }
    arrancados
}

pub(crate) fn rutas(
    p: &Peticion,
    puerto: u16,
    entorno: &[(String, String)],
    shell: &Path,
) -> Option<Respuesta> {
    atender(p, puerto, entorno, &directorio(), &dir_sockets(), shell)
}

#[cfg(test)]
mod pruebas;
