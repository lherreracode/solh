//! Servicio de notificaciones de SOLH: implementa `org.freedesktop.Notifications` en el bus de sesión (lo usan `notify-send`,
//! el visor para las notificaciones web de Teams, Outlook o WhatsApp y cualquier programa del sistema) y guarda las
//! notificaciones en memoria. El shell las lee por la API de `solhd` (`/api/notificaciones`).
//!
//! El texto de las notificaciones viene de otros programas: es dato no confiable. Aquí se quita el marcado y se acota el
//! tamaño; el shell lo muestra siempre como texto, nunca como HTML.
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_ITEMS: usize = 100;
const MAX_APP: usize = 60;
const MAX_TITULO: usize = 200;
const MAX_CUERPO: usize = 2000;
/// Segundos que se recuerda una notificación «transitoria» (solo se muestra como aviso emergente, no queda en el centro).
const VIDA_TRANSITORIA: u64 = 60;
const RUTA: &str = "/org/freedesktop/Notifications";
const INTERFAZ: &str = "org.freedesktop.Notifications";

#[derive(Clone, Debug)]
pub struct Notif {
    pub id: u32,
    pub app: String,
    pub titulo: String,
    pub cuerpo: String,
    pub urgencia: u8,
    pub t: u64,
    pub seq: u64,
    pub transitoria: bool,
    carpeta_descarga: Option<String>,
}

impl Notif {
    fn a_json(&self) -> Value {
        let mut valor = json!({ "id": self.id, "app": self.app, "titulo": self.titulo, "cuerpo": self.cuerpo, "urgencia": self.urgencia, "t": self.t, "seq": self.seq, "transitoria": self.transitoria });
        if let Some(carpeta) = &self.carpeta_descarga {
            valor["carpeta_descarga"] = json!(carpeta);
        }
        valor
    }
}

/// Quita el marcado de la especificación (<b>, <i>, <a>…), decodifica las entidades, quita los caracteres de control y acota el largo.
pub fn limpiar_texto(texto: &str, maximo: usize) -> String {
    let mut sin = String::with_capacity(texto.len());
    let mut dentro = false;
    for c in texto.chars() {
        match c {
            '<' => dentro = true,
            '>' if dentro => dentro = false,
            _ if !dentro => sin.push(c),
            _ => {}
        }
    }
    // Un «<» sin su «>» no es una etiqueta: se conserva como texto.
    if dentro {
        if let Some(i) = texto.rfind('<') {
            sin.push_str(&texto[i..]);
        }
    }
    let mut dec = String::with_capacity(sin.len());
    let mut resto = sin.as_str();
    while let Some(i) = resto.find('&') {
        dec.push_str(&resto[..i]);
        resto = &resto[i..];
        let fin = resto.find(';').filter(|f| *f <= 10);
        let reemplazo = fin.and_then(|f| match &resto[1..f] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16)
                .ok()
                .and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        });
        match (reemplazo, fin) {
            (Some(c), Some(f)) => {
                dec.push(c);
                resto = &resto[f + 1..];
            }
            _ => {
                dec.push('&');
                resto = &resto[1..];
            }
        }
    }
    dec.push_str(resto);
    let limpio: String = dec
        .chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect();
    limpio.trim().chars().take(maximo).collect()
}

fn ahora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

struct Interno {
    items: Vec<Notif>, // en orden de llegada; la más nueva al final
    siguiente: u32,
    seq: u64,
    dnd: bool,
}

type AlCerrar = Box<dyn Fn(u32, u32) + Send + Sync>;

pub struct Almacen {
    e: Mutex<Interno>,
    cv: Condvar,
    archivo_dnd: Option<std::path::PathBuf>,
    al_cerrar: Mutex<Option<AlCerrar>>,
}

impl Almacen {
    pub fn nuevo(archivo_dnd: Option<std::path::PathBuf>) -> Almacen {
        let dnd = archivo_dnd
            .as_ref()
            .and_then(|a| std::fs::read_to_string(a).ok())
            .is_some_and(|t| t.trim() == "1");
        Almacen {
            e: Mutex::new(Interno {
                items: Vec::new(),
                siguiente: 1,
                seq: 1,
                dnd,
            }),
            cv: Condvar::new(),
            archivo_dnd,
            al_cerrar: Mutex::new(None),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Interno> {
        self.e.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn podar(e: &mut Interno) {
        let corte = ahora_ms().saturating_sub(VIDA_TRANSITORIA * 1000);
        e.items.retain(|i| !(i.transitoria && i.t < corte));
        let normales = e.items.iter().filter(|i| !i.transitoria).count();
        if normales > MAX_ITEMS {
            let mut sobran = normales - MAX_ITEMS;
            e.items.retain(|i| {
                if !i.transitoria && sobran > 0 {
                    sobran -= 1;
                    false
                } else {
                    true
                }
            });
        }
    }

    fn avisar_cierre(&self, id: u32, razon: u32) {
        if let Some(f) = self
            .al_cerrar
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            f(id, razon);
        }
    }

    pub fn agregar(
        &self,
        app: &str,
        titulo: &str,
        cuerpo: &str,
        urgencia: i64,
        reemplaza: u32,
        transitoria: bool,
    ) -> u32 {
        self.agregar_con_carpeta(app, titulo, cuerpo, urgencia, reemplaza, transitoria, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn agregar_con_carpeta(
        &self,
        app: &str,
        titulo: &str,
        cuerpo: &str,
        urgencia: i64,
        reemplaza: u32,
        transitoria: bool,
        carpeta_descarga: Option<&str>,
    ) -> u32 {
        let (titulo, cuerpo) = (
            limpiar_texto(titulo, MAX_TITULO),
            limpiar_texto(cuerpo, MAX_CUERPO),
        );
        let mut app = limpiar_texto(app, MAX_APP);
        if app.is_empty() {
            app = "Sistema".into();
        }
        let titulo = if titulo.is_empty() && cuerpo.is_empty() {
            app.clone()
        } else {
            titulo
        };
        let mut e = self.lock();
        let id = if reemplaza != 0 && e.items.iter().any(|i| i.id == reemplaza) {
            reemplaza
        } else {
            let n = e.siguiente;
            e.siguiente = e.siguiente.wrapping_add(1).max(1);
            n
        };
        e.items.retain(|i| i.id != id);
        e.seq += 1;
        let seq = e.seq;
        e.items.push(Notif {
            id,
            app,
            titulo,
            cuerpo,
            urgencia: urgencia.clamp(0, 2) as u8,
            t: ahora_ms(),
            seq,
            transitoria,
            carpeta_descarga: carpeta_descarga.map(str::to_owned),
        });
        Self::podar(&mut e);
        self.cv.notify_all();
        id
    }

    pub fn cerrar(&self, id: u32, razon: u32) -> bool {
        let hubo = {
            let mut e = self.lock();
            let antes = e.items.len();
            e.items.retain(|i| i.id != id);
            let hubo = e.items.len() != antes;
            if hubo {
                e.seq += 1;
                self.cv.notify_all();
            }
            hubo
        };
        if hubo {
            self.avisar_cierre(id, razon);
        }
        hubo
    }

    pub fn limpiar(&self) -> usize {
        let ids: Vec<u32> = {
            let mut e = self.lock();
            let ids: Vec<u32> = e
                .items
                .iter()
                .filter(|i| !i.transitoria)
                .map(|i| i.id)
                .collect();
            e.items.retain(|i| i.transitoria);
            if !ids.is_empty() {
                e.seq += 1;
                self.cv.notify_all();
            }
            ids
        };
        for id in &ids {
            self.avisar_cierre(*id, 2);
        }
        ids.len()
    }

    pub fn fijar_dnd(&self, valor: bool) {
        {
            let mut e = self.lock();
            e.dnd = valor;
            e.seq += 1;
            self.cv.notify_all();
        }
        if let Some(a) = &self.archivo_dnd {
            if let Some(d) = a.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(a, if valor { "1\n" } else { "0\n" });
        }
    }

    /// Si `desde` es el estado actual, espera hasta `espera` segundos a que cambie. `emergentes` son las notificaciones nuevas
    /// desde `desde` que deben verse como aviso (todas con «No molestar» apagado; solo las críticas con él encendido).
    pub fn estado(&self, desde: u64, espera: u64) -> Value {
        let mut e = self.lock();
        if desde != 0 && desde <= e.seq && espera > 0 {
            e = self
                .cv
                .wait_timeout_while(e, Duration::from_secs(espera.min(30)), |e| e.seq == desde)
                .unwrap_or_else(|x| x.into_inner())
                .0;
        }
        Self::podar(&mut e);
        let nuevas = desde != 0 && desde <= e.seq;
        let emergentes: Vec<Value> = e
            .items
            .iter()
            .filter(|i| nuevas && i.seq > desde && (!e.dnd || i.urgencia == 2))
            .map(Notif::a_json)
            .collect();
        let lista: Vec<Value> = e
            .items
            .iter()
            .rev()
            .filter(|i| !i.transitoria)
            .map(Notif::a_json)
            .collect();
        json!({ "seq": e.seq, "dnd": e.dnd, "lista": lista, "emergentes": emergentes })
    }
}

// ---------------------------------------------------------------- servicio D-Bus
static ALMACEN: OnceLock<Almacen> = OnceLock::new();
static CONEXION: OnceLock<zbus::Connection> = OnceLock::new();

fn almacen() -> &'static Almacen {
    ALMACEN.get_or_init(|| {
        let config = crate::entorno::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| crate::entorno::casa().map(|h| h.join(".config")));
        Almacen::nuevo(config.map(|c| c.join("solh").join("no-molestar")))
    })
}

/// Un aviso del propio solhd, para el centro de notificaciones del shell.
pub(crate) fn avisar(app: &str, titulo: &str, cuerpo: &str) {
    almacen().agregar(app, titulo, cuerpo, 1, 0, false);
}

struct Servicio;

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Servicio {
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["body", "persistence"]
    }

    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app_name: &str,
        replaces_id: u32,
        _app_icon: &str,
        summary: &str,
        body: &str,
        _actions: Vec<String>,
        hints: HashMap<String, zbus::OwnedVariant>,
        _expire_timeout: i32,
    ) -> u32 {
        let urgencia = hints
            .get("urgency")
            .and_then(|v| v.downcast_ref::<u8>().ok())
            .map_or(1, i64::from);
        let transitoria = hints
            .get("transient")
            .and_then(|v| v.downcast_ref::<bool>().ok())
            .unwrap_or(false);
        almacen().agregar(app_name, summary, body, urgencia, replaces_id, transitoria)
    }

    fn close_notification(&self, id: u32) {
        almacen().cerrar(id, 3);
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("SOLH", "SOLH", "1.0", "1.2")
    }
}

/// Arranca el servicio en un hilo. Si otro programa ya tiene el nombre (p. ej. el escritorio del anfitrión en desarrollo) no se
/// lo quita: el centro de notificaciones sigue funcionando con las que envía el propio shell.
pub fn iniciar() {
    let a = almacen();
    *a.al_cerrar.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(|id, razon| {
        if let Some(c) = CONEXION.get() {
            let c = c.clone();
            std::thread::spawn(move || {
                let _ = zbus::block_on(c.emit_signal(
                    None::<&str>,
                    RUTA,
                    INTERFAZ,
                    "NotificationClosed",
                    &(id, razon),
                ));
            });
        }
    }));
    std::thread::spawn(|| {
        let r = zbus::block_on(async {
            zbus::connection::Builder::session()
                .name(INTERFAZ)
                .serve_at(RUTA, Servicio)
                .build()
                .await
        });
        match r {
            Ok(c) => { let _ = CONEXION.set(c); }
            Err(e) => eprintln!("solhd: no se pudo ofrecer org.freedesktop.Notifications ({e}); se usan solo las notificaciones del propio shell."),
        }
    });
}

// ---------------------------------------------------------------- API HTTP
fn numero(p: &Peticion, nombre: &str, defecto: u64) -> Result<u64, Error> {
    match p.param(nombre) {
        None => Ok(defecto),
        Some(v) => v
            .parse()
            .map_err(|_| Error::Http(400, "Parámetros no válidos.".to_string())),
    }
}

/// `accion` es lo que sigue a `/api/notificaciones`: "" (estado), "cerrar", "limpiar", "no-molestar", "notificar".
pub fn manejar(p: &Peticion, accion: &str) -> Resultado {
    manejar_en(almacen(), p, accion)
}

fn manejar_en(a: &Almacen, p: &Peticion, accion: &str) -> Resultado {
    match (p.metodo.as_str(), accion) {
        ("GET", "") => Ok(a.estado(numero(p, "desde", 0)?, numero(p, "espera", 0)?)),
        ("POST", "cerrar") => {
            let id = u32::try_from(numero(p, "id", 0)?)
                .map_err(|_| Error::Http(400, "Identificador no válido.".to_string()))?;
            Ok(json!({ "ok": a.cerrar(id, 2) }))
        }
        ("POST", "limpiar") => Ok(json!({ "ok": true, "cerradas": a.limpiar() })),
        ("POST", "no-molestar") => {
            a.fijar_dnd(p.param("valor") == Some("1"));
            Ok(json!({ "ok": true, "dnd": p.param("valor") == Some("1") }))
        }
        ("POST", "notificar") => {
            let v: Value = serde_json::from_slice(&p.cuerpo)
                .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
            let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
            let carpeta = v["carpeta_descarga"]
                .as_str()
                .filter(|r| r.starts_with('/') && r.len() <= 4096 && !r.contains('\0'));
            let transitoria = v["transitoria"].as_bool().unwrap_or(false);
            let id = a.agregar_con_carpeta(
                &t("app"),
                &t("titulo"),
                &t("cuerpo"),
                v["urgencia"].as_i64().unwrap_or(1),
                0,
                transitoria,
                carpeta,
            );
            Ok(json!({ "ok": true, "id": id }))
        }
        _ => Err(Error::Http(405, "Método no permitido.".into())),
    }
}

pub(crate) fn rutas(p: &Peticion) -> Option<crate::http::Respuesta> {
    if p.ruta != "/api/notificaciones" && !p.ruta.starts_with("/api/notificaciones/") {
        return None;
    }
    Some(crate::respuesta_valor(manejar(
        p,
        p.ruta
            .strip_prefix("/api/notificaciones")
            .unwrap_or("")
            .trim_start_matches('/'),
    )))
}

