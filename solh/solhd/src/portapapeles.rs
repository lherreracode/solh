//! Historial del portapapeles (opcional, apagado por omisión) y reposición del contenido cuando la aplicación que lo
//! copió se cierra. Solo texto, solo en memoria: nada del contenido se escribe a disco. Habla con el compositor por `wlr-data-control`
//! (`solh_wayland::portapapeles`): el aviso de cada cambio llega sin consumir CPU, y para pegar lo del historial este servicio se vuelve
//! el dueño de la selección y la sirve a las demás aplicaciones (también a las de Xwayland, que labwc sincroniza).
//! Lo copiado por gestores de contraseñas que lo marcan (`x-kde-passwordManagerHint`) no se registra.
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use serde_json::json;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_ITEMS: usize = 50;
const MAX_BYTES: usize = 100_000;

struct Item {
    id: u64,
    texto: String,
    t: u64,
}
struct Estado {
    activo: bool,
    items: Vec<Item>, // el más reciente primero
    siguiente: u64,
}
static ESTADO: Mutex<Estado> = Mutex::new(Estado {
    activo: false,
    items: Vec::new(),
    siguiente: 1,
});

fn estado() -> std::sync::MutexGuard<'static, Estado> {
    ESTADO.lock().unwrap_or_else(|e| e.into_inner())
}

fn archivo_config() -> Option<String> {
    crate::entorno::casa_texto().map(|c| format!("{}/.config/solh/portapapeles", c))
}

fn ahora_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn registrar(texto: String) {
    let mut e = estado();
    if !e.activo {
        return;
    }
    e.items.retain(|i| i.texto != texto);
    let id = e.siguiente;
    e.siguiente += 1;
    e.items.insert(
        0,
        Item {
            id,
            texto,
            t: ahora_ms(),
        },
    );
    e.items.truncate(MAX_ITEMS);
}

type R<T> = Result<T, String>;

// ---------------------------------------------------------------- Wayland

/// Qué hace el historial con lo que ve el vigía: lo registra, o repone lo último si la aplicación que lo copiaba se cerró. Lo que está en blanco, lo que pasa del
/// tope y lo de los gestores de contraseñas no se registra.
fn atender_wayland(l: solh_wayland::portapapeles::Lectura) {
    use solh_wayland::portapapeles::Lectura as L;
    if !estado().activo {
        return;
    }
    match l {
        L::Texto(t) if t.trim().is_empty() || t.len() > MAX_BYTES => {}
        L::Texto(t) => registrar(t),
        // La aplicación que lo copió se cerró y la selección quedó vacía: se repone lo último, para poder pegar.
        L::Vacio => {
            let ultimo = estado().items.first().map(|i| i.texto.clone());
            if let Some(t) = ultimo {
                let _ = poner_en_wayland(&t, false);
            }
        }
        L::Ignorar => {}
    }
}

/// Vigía permanente de la sesión Wayland: reabre la conexión si cae, sin girar en vacío.
fn vigilar_wayland() {
    loop {
        let r = solh_wayland::Conn::abrir()
            .and_then(|c| solh_wayland::portapapeles::vigilar(&c, MAX_BYTES, atender_wayland));
        if let Err(m) = r {
            if std::env::var_os("SOLH_DEPURAR").is_some() {
                eprintln!("solhd: portapapeles (Wayland): {m}");
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    }
}

fn registrar_actual_wayland() {
    if let Ok(c) = solh_wayland::Conn::abrir() {
        if let Ok(solh_wayland::portapapeles::Lectura::Texto(t)) =
            solh_wayland::portapapeles::leer_actual(&c, MAX_BYTES)
        {
            if !t.trim().is_empty() && t.len() <= MAX_BYTES {
                registrar(t);
            }
        }
    }
}

/// Se vuelve dueño del portapapeles con `texto` y lo sirve (en un hilo) hasta que otra aplicación tome la selección. Devuelve cuando la propiedad ya es nuestra.
fn poner_en_wayland(texto: &str, como_gestor_de_contrasenas: bool) -> R<()> {
    let (avisa, espera) = std::sync::mpsc::channel::<R<()>>();
    let texto = texto.to_string();
    std::thread::spawn(move || {
        let aviso = avisa.clone();
        let r = solh_wayland::Conn::abrir().and_then(|c| {
            solh_wayland::portapapeles::servir(&c, &texto, como_gestor_de_contrasenas, || {
                let _ = aviso.send(Ok(()));
            })
        });
        if let Err(m) = r {
            let _ = avisa.send(Err(m));
        }
    });
    espera
        .recv_timeout(Duration::from_secs(3))
        .map_err(|_| "El compositor no respondió.".to_string())?
}

// ---------------------------------------------------------------- el portapapeles, detrás de un trait

/// Lo que el historial necesita del portapapeles del sistema. [`PortapapelesWayland`] es el real (todo lo de arriba); [`PortapapelesSimulado`],
/// uno en memoria para `--simular` y las pruebas.
pub(crate) trait Portapapeles: Send + Sync + std::panic::RefUnwindSafe {
    /// `Err` con el motivo si no hay portapapeles al que conectarse.
    fn disponible(&self) -> Result<(), String>;
    /// Arranca el vigía de cambios (no hace nada mientras el historial esté apagado).
    fn vigilar(&self);
    /// Registra en el historial lo que hay copiado ahora.
    fn registrar_actual(&self);
    /// Pone un texto en el portapapeles.
    fn poner(&self, texto: &str) -> Result<(), String>;
    /// Solo para informar a la interfaz.
    fn simulado(&self) -> bool;
}

pub(crate) type Seleccion = std::sync::Arc<dyn Portapapeles>;

/// El portapapeles de la sesión Wayland (`wlr-data-control`).
pub(crate) struct PortapapelesWayland;

impl Portapapeles for PortapapelesWayland {
    fn disponible(&self) -> Result<(), String> {
        let c = solh_wayland::Conn::abrir()
            .map_err(|_| "No hay una sesión gráfica (Wayland) a la que conectarse.".to_string())?;
        c.version("zwlr_data_control_manager_v1")
            .map(|_| ())
            .ok_or_else(|| "El compositor no ofrece wlr-data-control.".to_string())
    }
    fn vigilar(&self) {
        std::thread::spawn(vigilar_wayland);
    }
    fn registrar_actual(&self) {
        std::thread::spawn(registrar_actual_wayland);
    }
    fn poner(&self, texto: &str) -> Result<(), String> {
        poner_en_wayland(texto, false)
    }
    fn simulado(&self) -> bool {
        false
    }
}

/// Un portapapeles en memoria: lo que se pone queda «copiado» y se puede registrar.
#[derive(Default)]
pub(crate) struct PortapapelesSimulado {
    copiado: Mutex<Option<String>>,
}

impl Portapapeles for PortapapelesSimulado {
    fn disponible(&self) -> Result<(), String> {
        Ok(())
    }
    fn vigilar(&self) {}
    fn registrar_actual(&self) {
        if let Some(t) = crate::bloquear(&self.copiado).clone() {
            registrar(t);
        }
    }
    fn poner(&self, texto: &str) -> Result<(), String> {
        *crate::bloquear(&self.copiado) = Some(texto.to_string());
        Ok(())
    }
    fn simulado(&self) -> bool {
        true
    }
}

/// Lee el ajuste y arranca el vigía.
pub fn iniciar(s: &Seleccion) {
    if let Some(a) = archivo_config() {
        estado().activo = std::fs::read_to_string(a).is_ok_and(|t| t.trim() == "1");
    }
    s.vigilar();
}

fn vista(t: &str) -> String {
    t.chars()
        .take(200)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

fn guardar_ajuste(activo: bool) {
    if let Some(a) = archivo_config() {
        if let Some(d) = std::path::Path::new(&a).parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(a, if activo { "1\n" } else { "0\n" });
    }
}

pub fn manejar(p: &Peticion, accion: &str, s: &Seleccion) -> Resultado {
    match (p.metodo.as_str(), accion) {
        ("GET", "") => {
            let motivo = s.disponible().err();
            let e = estado();
            Ok(json!({
                "disponible": motivo.is_none(),
                "motivo": motivo,
                "simulado": s.simulado(),
                "activo": e.activo,
                "items": e.items.iter().map(|i| json!({ "id": i.id, "vista": vista(&i.texto), "largo": i.texto.chars().count(), "t": i.t })).collect::<Vec<_>>(),
            }))
        }
        ("POST", "historial") => {
            let activo = p.param("valor") == Some("1");
            let mut e = estado();
            e.activo = activo;
            if !activo {
                e.items.clear();
            } // al apagarlo no queda nada en memoria
            drop(e);
            guardar_ajuste(activo);
            if activo {
                s.registrar_actual();
            }
            Ok(json!({ "ok": true, "activo": activo }))
        }
        ("POST", "copiar") => {
            let id: u64 = p
                .param("id")
                .and_then(|v| v.parse().ok())
                .ok_or(Error::Http(400, "Falta el elemento.".to_string()))?;
            let texto = estado()
                .items
                .iter()
                .find(|i| i.id == id)
                .map(|i| i.texto.clone())
                .ok_or(Error::Http(
                    404,
                    "Ese elemento ya no está en el historial.".to_string(),
                ))?;
            s.poner(&texto)
                .map(|()| json!({ "ok": true, "simulado": s.simulado() }))
                .map_err(|m| Error::Http(503, m))
        }
        ("POST", "borrar") => {
            let id: u64 = p
                .param("id")
                .and_then(|v| v.parse().ok())
                .ok_or(Error::Http(400, "Falta el elemento.".to_string()))?;
            estado().items.retain(|i| i.id != id);
            Ok(json!({ "ok": true }))
        }
        ("POST", "limpiar") => {
            estado().items.clear();
            Ok(json!({ "ok": true }))
        }
        _ => Err(Error::Http(405, "Método no permitido.".into())),
    }
}

pub(crate) fn rutas(p: &Peticion, s: &Seleccion) -> Option<crate::http::Respuesta> {
    if p.ruta != "/api/portapapeles" && !p.ruta.starts_with("/api/portapapeles/") {
        return None;
    }
    Some(crate::respuesta_valor(manejar(
        p,
        p.ruta
            .strip_prefix("/api/portapapeles")
            .unwrap_or("")
            .trim_start_matches('/'),
        s,
    )))
}

