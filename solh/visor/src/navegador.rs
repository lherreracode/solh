//! Navegador SOLH: una ventana más del escritorio. El shell (`shell/navegador.js`) dibuja la ventana, las pestañas, la barra de direcciones y las descargas, con el mismo
//! aspecto que el resto de las aplicaciones; el visor pone **encima del hueco de la página** la vista de CEF de la pestaña elegida, igual que hace con las aplicaciones web
//! (ver `webapps.rs`). Cada pestaña es una vista; solo se ve la elegida.
//!
//! El shell manda órdenes JSON por el canal `navegador` del puente ([`orden`]) y el visor le contesta con eventos `solh:navegador` en `window`
//! (`{tipo:"estado"|"nueva"|"cerrada"|"foco"|"atajo"|"invalida"|"historial"|"descarga"|"permiso-medios"|"permiso-medios-fin", …}`). Los datos van siempre como JSON: el shell los trata como texto.
//!
//! Perfil propio (`~/.local/share/solh/navegador`, con cookies en disco e [`historial`]), separado del escritorio y de las aplicaciones web. Se crea con la primera pestaña y
//! se suelta cuando no quedan pestañas ni descargas en curso. Solo navega por `http`/`https` (y `about:blank`, `blob:` y `data:` dentro de la página); cámara, micrófono,
//! ubicación y notificaciones se deniegan; cámara y micrófono se preguntan al usuario con un aviso sobre la página (`Permisos` en `vistas.rs`, `preguntar_medios`) y, si los
//! permite (en el aviso o con el botón de la barra, orden `permiso-sitio`), quedan permitidos para ese sitio en el perfil ([`recordar_medios`]): así Chromium los da por
//! concedidos (`navigator.permissions.query` dice "granted", que es lo que miran páginas como Teams antes de pedirlos). User-Agent: el propio de Chromium.
//!
//! Lo que llega de fuera del escritorio (`xdg-open`, `solh-sesion navegador`, `solhd`) entra por un [`socket`].
//!
//! El inspector (F12) abre una ventana auxiliar de CEF para la pestaña visible, sin activar el puerto de depuración.
mod historial;
mod orden;
mod paginas;
mod socket;
mod sugerencias;

pub(crate) use socket::escuchar;

pub(crate) fn sugerencia_pulsada(destino: &str) -> bool {
    sugerencias::pulsada(destino)
}
pub(crate) fn sugerencias_cargada() {
    sugerencias::cargada();
}
pub(crate) fn sugerencias_cerradas() -> bool {
    sugerencias::cerrada()
}
pub(crate) fn soltar_sugerencias() {
    sugerencias::soltar();
}

use crate::motor::{self, cs, registrar};
use crate::politica::web;
use crate::vistas::{self, Popup, Rol};
use crate::webapps::nivel_de_zoom;
use cef::*;
use historial::Historial;
use orden::{destino, interpretar, Accion, Orden, INICIO};
use paginas::Falla;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

mod descarte;
use descarte::Descarte;
mod medios;
pub(crate) use medios::*;
mod fallas;
pub(crate) use fallas::*;

/// Pestañas abiertas a la vez, como mucho (cada una es una página viva). El shell tiene el mismo tope para avisar antes de pedir.
const MAX_PESTANAS: usize = 30;
/// Si el proceso de una pestaña vuelve a caer antes de este tiempo, ya no se recarga sola: se muestra la página de error.
const ENTRE_CAIDAS: Duration = Duration::from_secs(60);

type Hueco = (f64, f64, f64, f64);

/// Lo que se sabe de cada pestaña para el evento `estado`.
#[derive(Default)]
struct Pestana {
    /// La pestaña cuya página la abrió (ventanas nuevas): el shell la pone en la misma ventana del Navegador.
    origen: String,
    /// De incógnito: usa un perfil en memoria y no deja historial.
    privada: bool,
    titulo: String,
    favicon: String,
    favicon_pedido: u64,
    url: String,
    cargando: bool,
    progreso: f64,
    avisado: f64,
    atras: bool,
    adelante: bool,
    ultima_caida: Option<Instant>,
    redondo: bool,
    /// Mientras el perfil se inicia la vista no existe: la dirección con la que se creará y lo que el shell pidió mostrar entre tanto.
    url_inicial: Option<String>,
    por_mostrar: Option<(String, Hueco, bool, bool, f64)>,
    /// Zoom de la pestaña (niveles de CEF): el que eligió el usuario y el del marco de dispositivo del shell. La página se dibuja con la suma; se lleva por pestaña
    /// porque CEF guarda el zoom por sitio y lo comparte entre pestañas del mismo perfil.
    zoom_usuario: f64,
    zoom_marco: f64,
    /// Desde cuándo ninguna ventana la muestra (`None` si se ve o nunca se mostró) y si su página se descartó por inactividad (`descarte.rs`).
    oculta_desde: Option<Instant>,
    descarte: Descarte,
}

/// El perfil (cookies, caché) del navegador: existe mientras haya pestañas o descargas.
enum EstadoPerfil {
    Ninguno,
    /// Se está iniciando: lo que hay que hacer cuando esté listo.
    Iniciando(Vec<Box<dyn FnOnce(RequestContext)>>),
    Listo(RequestContext),
}

thread_local! {
    static PESTANAS: RefCell<HashMap<String, Pestana>> = RefCell::new(HashMap::new());
    /// Por cada ventana del Navegador, la pestaña que está sobre su hueco.
    static VISIBLE: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    static PERFIL: RefCell<EstadoPerfil> = const { RefCell::new(EstadoPerfil::Ninguno) };
    /// El de las pestañas de incógnito: sin carpeta, todo lo suyo se va con la última.
    static PERFIL_PRIVADO: RefCell<EstadoPerfil> = const { RefCell::new(EstadoPerfil::Ninguno) };
    /// Se lee la primera vez que hace falta (sugerencias o una visita), sin abrir el perfil.
    static HISTORIAL: RefCell<Option<Historial>> = const { RefCell::new(None) };
    /// Numera las descargas de favicon.
    static SIGUIENTE_FAVICON: Cell<u64> = const { Cell::new(0) };
    /// Para nombrar las pestañas que abre una página (`v1`, `v2`…).
    static SIGUIENTE: Cell<u32> = const { Cell::new(0) };
    /// Avisos de cámara o micrófono esperando la respuesta del usuario (por número de pedido).
    static MEDIOS: RefCell<HashMap<u32, PedidoMedios>> = RefCell::new(HashMap::new());
    static SIGUIENTE_MEDIOS: Cell<u32> = const { Cell::new(0) };
}

/// Origen web (`https://host[:puerto]/`) de una dirección `http`/`https` con host; `None` para lo demás. Es la clave con la que se recuerdan los permisos del sitio.
fn origen_web(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
        return None;
    }
    Some(format!("{}/", u.origin().ascii_serialization()))
}

/// El perfil del navegador, si ya está listo (no lo crea).
fn perfil(privado: bool) -> &'static std::thread::LocalKey<RefCell<EstadoPerfil>> {
    if privado {
        &PERFIL_PRIVADO
    } else {
        &PERFIL
    }
}

fn es_privada(id: &str) -> bool {
    PESTANAS.with(|p| p.borrow().get(id).is_some_and(|e| e.privada))
}

fn perfil_listo(privado: bool) -> Option<RequestContext> {
    perfil(privado).with(|p| match &*p.borrow() {
        EstadoPerfil::Listo(c) => Some(c.clone()),
        _ => None,
    })
}

/// Los permisos del perfil que corresponden a lo pedido.
fn tipos_de_medios(camara: bool, microfono: bool) -> impl Iterator<Item = ContentSettingTypes> {
    [
        (camara, ContentSettingTypes::MEDIASTREAM_CAMERA),
        (microfono, ContentSettingTypes::MEDIASTREAM_MIC),
    ]
    .into_iter()
    .filter_map(|(pedido, tipo)| pedido.then_some(tipo))
}

/// ¿El usuario permitió la cámara (`camara`) o el micrófono para el sitio de `origen` (una dirección web)? Solo se mira el perfil ya abierto.
fn medio_del_sitio(origen: &str, camara: bool, privado: bool) -> bool {
    let (Some(o), Some(c)) = (origen_web(origen), perfil_listo(privado)) else {
        return false;
    };
    let o = cs(&o);
    tipos_de_medios(camara, !camara)
        .all(|t| c.content_setting(Some(&o), Some(&o), t) == ContentSettingValues::ALLOW)
}

/// Para `Permisos` (vistas.rs): una pestaña con la página `pagina` pide medios (`camara`/`microfono`) desde `origen`; `true` si no hay que preguntar: el sitio
/// ya tiene permitido todo lo que pide y quien pide es la página misma (un marco de otro sitio, o el sitio permitido metido en otra página, se pregunta igual).
pub(crate) fn medios_recordados(
    id: &str,
    pagina: &str,
    origen: &str,
    camara: bool,
    microfono: bool,
) -> bool {
    let privado = es_privada(id);
    (camara || microfono)
        && mismo_sitio(pagina, origen)
        && (!camara || medio_del_sitio(origen, true, privado))
        && (!microfono || medio_del_sitio(origen, false, privado))
}

fn mismo_sitio(pagina: &str, origen: &str) -> bool {
    origen_web(pagina).is_some_and(|p| origen_web(origen).as_ref() == Some(&p))
}

/// Permite (o vuelve a "preguntar") la cámara y/o el micrófono para el sitio de `origen` en el perfil del navegador. Chromium lo guarda en el perfil, en disco.
fn recordar_medios(origen: &str, camara: bool, microfono: bool, permitir: bool, privado: bool) {
    let Some(o) = origen_web(origen) else { return };
    registrar(format!(
        "medios: {} -> {}",
        host_de(&o),
        if permitir { "recordado" } else { "olvidado" }
    ));
    con_perfil(privado, move |c| {
        let o = cs(&o);
        let valor = if permitir {
            ContentSettingValues::ALLOW
        } else {
            ContentSettingValues::DEFAULT
        };
        for t in tipos_de_medios(camara, microfono) {
            c.set_content_setting(Some(&o), Some(&o), t, valor);
        }
    });
}

fn host_de(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "?".into())
}

/// Botón de la barra: permite o quita cámara y micrófono para el sitio de la pestaña y la recarga, para que la página lea el permiso nuevo
/// (y, al quitarlo, suelte los que tenga abiertos).
fn permiso_sitio(id: &str, permitir: bool) {
    let Some(url) = PESTANAS.with(|p| p.borrow().get(id).map(|e| e.url.clone())) else {
        return;
    };
    if origen_web(&url).is_none() {
        return;
    }
    let privado = es_privada(id);
    recordar_medios(&url, true, true, permitir, privado);
    let id = id.to_string();
    con_perfil(privado, move |_| {
        if let Some(b) = vistas::buscar(&clave(&id)).and_then(|s| s.vista.browser()) {
            b.reload();
        }
        emitir_estado(&id);
    });
}

fn clave(id: &str) -> String {
    format!("tab:{id}")
}

fn carpeta_datos() -> PathBuf {
    vistas::datos_dir().with_file_name("navegador")
}

/// Evento `solh:navegador` para `shell/navegador.js`.
fn emitir(detalle: Value) {
    vistas::evento("navegador", &detalle, false);
}

/// Pide al shell que abra el navegador y, si se da, la dirección en una pestaña nueva (enlaces de otras aplicaciones y de fuera del escritorio).
/// Devuelve `false` si en este proceso no hay escritorio.
pub(crate) fn pedir_abrir(url: Option<&str>) -> bool {
    if vistas::ventana().is_none() {
        return false;
    }
    vistas::al_frente();
    vistas::evento("abrir-url", &json!({ "url": url }), true);
    true
}

/// Llama a `f` con el perfil del navegador cuando esté listo (lo crea con la primera pestaña: el perfil tarda en iniciarse).
fn con_perfil(privado: bool, f: impl FnOnce(RequestContext) + 'static) {
    let listo = perfil(privado).with(|p| match &*p.borrow() {
        EstadoPerfil::Listo(c) => Some(c.clone()),
        _ => None,
    });
    if let Some(c) = listo {
        f(c);
        return;
    }
    let crear = perfil(privado).with(|p| match &mut *p.borrow_mut() {
        EstadoPerfil::Iniciando(cola) => {
            cola.push(Box::new(f));
            false
        }
        e => {
            *e = EstadoPerfil::Iniciando(vec![Box::new(f)]);
            true
        }
    });
    if !crear {
        return;
    }
    let datos = (!privado).then(carpeta_datos);
    if datos
        .as_deref()
        .is_some_and(|d| !vistas::carpeta_privada(d))
    {
        registrar("no se pudo preparar el perfil del navegador");
    }
    let ok = vistas::contexto(datos.as_deref(), move |c| {
        let anterior = perfil(privado)
            .with(|p| std::mem::replace(&mut *p.borrow_mut(), EstadoPerfil::Listo(c.clone())));
        if let EstadoPerfil::Iniciando(cola) = anterior {
            for f in cola {
                f(c.clone());
            }
        }
        soltar_perfil_si_libre();
    });
    if !ok {
        eprintln!("solh-visor: navegador: no se pudo crear el perfil.");
        perfil(privado).with(|p| *p.borrow_mut() = EstadoPerfil::Ninguno);
    }
}

/// Sin pestañas ni descargas en curso no queda nada que use el perfil: se suelta (y con él los procesos de red y de páginas). Se hace en la vuelta siguiente del bucle y se
/// vuelve a comprobar entonces.
fn soltar_perfil_si_libre() {
    vistas::en_ui(|| {
        if vistas::hay_descargas() {
            return;
        }
        for privado in [false, true] {
            if PESTANAS.with(|p| p.borrow().values().any(|e| e.privada == privado)) {
                continue;
            }
            let anterior = perfil(privado).with(|p| {
                let mut p = p.borrow_mut();
                if matches!(*p, EstadoPerfil::Listo(_)) {
                    std::mem::replace(&mut *p, EstadoPerfil::Ninguno)
                } else {
                    EstadoPerfil::Ninguno
                }
            });
            if let EstadoPerfil::Listo(c) = anterior {
                vistas::olvidar_contexto(&c);
            }
        }
    });
}

/// Una descarga del navegador terminó: quizá ya no hace falta el perfil.
pub(crate) fn descarga_termino() {
    soltar_perfil_si_libre();
}

fn con_historial<R>(f: impl FnOnce(&mut Historial) -> R) -> R {
    HISTORIAL.with(|h| {
        f(h.borrow_mut()
            .get_or_insert_with(|| Historial::cargar(&carpeta_datos().join("historial.json"))))
    })
}

/// Anota una visita (cuando empieza a cargar el marco principal de una pestaña).
pub(crate) fn visita(id: &str, url: &str) {
    if es_privada(id) {
        return;
    }
    if let Err(e) = con_historial(|h| h.anotar(url)) {
        eprintln!("solh-visor: no se pudo guardar el historial: {e}");
    }
}

fn emitir_estado(id: &str) {
    let detalle = PESTANAS.with(|p| {
        p.borrow().get(id).map(|e| {
            json!({
                "tipo": "estado", "pestana": id, "url": e.url, "titulo": e.titulo,
                "cargando": e.cargando, "progreso": e.progreso, "atras": e.atras, "adelante": e.adelante,
                "medios": medio_del_sitio(&e.url, true, e.privada) || medio_del_sitio(&e.url, false, e.privada), "favicon": e.favicon,
                "privada": e.privada,
            })
        })
    });
    if let Some(d) = detalle {
        emitir(d);
    }
}

fn con_pestana(id: &str, f: impl FnOnce(&mut Pestana)) -> bool {
    PESTANAS.with(|p| p.borrow_mut().get_mut(id).map(f).is_some())
}

// Un identificador global evita confundir respuestas incluso al cerrar y recrear una pestaña.
fn siguiente_favicon() -> u64 {
    SIGUIENTE_FAVICON.with(|n| {
        n.set(n.get().wrapping_add(1));
        n.get()
    })
}

fn aplicar_favicon(p: &mut Pestana, pedido: u64, imagen: String) -> bool {
    if p.favicon_pedido != pedido {
        return false;
    }
    p.favicon = imagen;
    true
}

wrap_download_image_callback! {
    struct Favicon {
        pestana: String,
        pedido: u64,
    }
    impl DownloadImageCallback {
        fn on_download_image_finished(&self, _url: Option<&CefString>, _estado: ::std::os::raw::c_int, image: Option<&mut Image>) {
            let Some(imagen) = image else { return };
            let (mut ancho, mut alto) = (0, 0);
            let Some(png) = imagen.as_png(1.0, 1, Some(&mut ancho), Some(&mut alto)) else { return };
            // Solo se cruza al shell un PNG pequeño que Chromium ya decodificó (también desde ICO). Pedido a 32, puede llegar a 64 (www.wnpower.com).
            if !(1..=64).contains(&ancho) || !(1..=64).contains(&alto) || png.size() > 16_384 { return; }
            let mut bytes = vec![0; png.size()];
            if png.data(Some(&mut bytes), 0) != bytes.len() || bytes.is_empty() { return; }
            let datos = format!("data:image/png;base64,{}", CefString::from(&base64_encode(Some(&bytes))));
            let actualizado = PESTANAS.with(|p| p.borrow_mut().get_mut(&self.pestana)
                .is_some_and(|p| aplicar_favicon(p, self.pedido, datos)));
            if actualizado { emitir_estado(&self.pestana); }
        }
    }
}

pub(crate) fn reiniciar_favicon(id: &str) {
    if con_pestana(id, |p| {
        p.favicon.clear();
        p.favicon_pedido = siguiente_favicon();
    }) {
        emitir_estado(id);
    }
}

pub(crate) fn favicon(id: &str, browser: &Browser, urls: Vec<String>) {
    let pedido = siguiente_favicon();
    if !con_pestana(id, |p| {
        p.favicon_pedido = pedido;
        p.favicon.clear();
    }) {
        return;
    }
    emitir_estado(id);
    let Some(host) = browser.host() else { return };
    // CEF respeta el perfil de la página; el shell nunca solicita URLs remotas.
    for url in urls.into_iter().filter(|u| origen_web(u).is_some()).take(4) {
        host.download_image(
            Some(&cs(&url)),
            1,
            32,
            0,
            Some(&mut Favicon::new(id.into(), pedido)),
        );
    }
}

pub(crate) fn titulo(id: &str, _b: &Browser, t: String) {
    if con_pestana(id, |e| e.titulo = t) {
        emitir_estado(id);
    }
}

pub(crate) fn direccion(id: &str, _b: &Browser, url: String) {
    // La página de error de SOLH es un `data:`: la barra conserva la dirección que falló.
    if url.starts_with("data:") {
        return;
    }
    let host = url::Url::parse(&url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string));
    if let Some(host) = host {
        negar_medios_de(id, Some(&host), true);
    }
    if con_pestana(id, |e| e.url = url) {
        emitir_estado(id);
    }
}

pub(crate) fn progreso(id: &str, _b: &Browser, p: f64) {
    // El progreso cambia muchas veces por carga: se avisa a lo sumo cada décima.
    let avisar = PESTANAS.with(|l| {
        l.borrow_mut().get_mut(id).is_some_and(|e| {
            e.progreso = p;
            let sube = (p - e.avisado).abs() >= 0.1 || p >= 1.0;
            if sube {
                e.avisado = p;
            }
            sube
        })
    });
    if avisar {
        emitir_estado(id);
    }
}

pub(crate) fn carga(id: &str, b: &Browser, cargando: bool, atras: bool, adelante: bool) {
    let hay = con_pestana(id, |e| {
        e.cargando = cargando;
        e.atras = atras;
        e.adelante = adelante;
        if cargando {
            e.avisado = 0.0;
        }
    });
    if hay {
        // Al cambiar de sitio CEF pone el zoom guardado para ese sitio: se vuelve a poner el de la pestaña.
        if !cargando {
            aplicar_zoom(id, b);
        }
        emitir_estado(id);
    }
}

pub(crate) fn tomo_el_foco(id: &str) {
    if PESTANAS.with(|p| p.borrow().contains_key(id)) {
        emitir(json!({"tipo": "foco", "pestana": id}));
    }
}

/// El identificador de pestaña de un navegador de CEF.
fn id_de(b: &Browser) -> Option<String> {
    vistas::clave_de(b).and_then(|c| c.strip_prefix("tab:").map(str::to_string))
}

/// El título de la pestaña del Navegador a la que pertenece este navegador de CEF (`None` si no es una pestaña o aún no tiene título).
pub(crate) fn titulo_de(b: &Browser) -> Option<String> {
    let id = id_de(b)?;
    PESTANAS
        .with(|p| p.borrow().get(&id).map(|e| e.titulo.clone()))
        .filter(|t| !t.is_empty())
}

/// La hoja de estilo de SOLH (barras finas, selección) como un `<style>` al principio del documento (las reglas de la página, que van después, mandan), y las esquinas.
pub(crate) fn pagina_cargada(f: &Frame) {
    let js = format!(
        "(() => {{ if (document.getElementById('solh-estilo')) return; const s = document.createElement('style'); s.id = 'solh-estilo'; s.textContent = {}; (document.head || document.documentElement).prepend(s); }})()",
        motor::literal_js(paginas::ESTILO)
    );
    f.execute_java_script(Some(&cs(&js)), None, 0);
    if f.is_main() != 0 {
        let redondo = f
            .browser()
            .and_then(|b| id_de(&b))
            .and_then(|id| PESTANAS.with(|p| p.borrow().get(&id).map(|e| e.redondo)));
        if redondo == Some(true) {
            f.execute_java_script(Some(&cs(&vistas::js_esquinas(true, false))), None, 0);
        }
    }
}

// ───────────────────────────── navegación, ventanas nuevas, fallas ─────────────────────────────

/// ¿Es una dirección a la que una pestaña puede navegar? `about:srcdoc` es el marco `<iframe srcdoc>`: sin él, la verificación de Cloudflare (Turnstile) se queda en
/// «Un momento…».
pub(crate) fn navegacion_propia(uri: &str) -> bool {
    web(uri).is_some()
        || uri == "about:blank"
        || uri == "about:srcdoc"
        || uri.starts_with("blob:")
        || uri.starts_with("data:")
}

fn nuevo_id() -> Option<String> {
    if PESTANAS.with(|p| p.borrow().len()) >= MAX_PESTANAS {
        return None;
    }
    let n = SIGUIENTE.with(|s| {
        s.set(s.get() + 1);
        s.get()
    });
    Some(format!("v{n}"))
}

/// `target="_blank"`, `window.open` y «Abrir en una ventana nueva» del menú: una pestaña nueva, solo si lo pidió el usuario (nada de ventanas emergentes solas). La vista
/// queda relacionada con la que la abrió (comparten proceso y `window.opener`): así funcionan los accesos con ventana emergente (OAuth).
pub(crate) fn ventana_nueva(origen: &str, _destino: &str, gesto: bool) -> Popup {
    if !gesto {
        return Popup::Cancelar;
    }
    let Some(id) = nuevo_id() else {
        return Popup::Cancelar;
    };
    let pestana = Pestana {
        privada: es_privada(origen),
        origen: origen.to_string(),
        ..Pestana::default()
    };
    PESTANAS.with(|p| p.borrow_mut().insert(id.clone(), pestana));
    Popup::Permitir(Rol::Pestana(id))
}

/// La vista que CEF creó para la ventana emergente se monta como una pestaña más (ya está registrada por [`ventana_nueva`]).
pub(crate) fn montar_popup(id: &str, vista: &BrowserView) {
    if vistas::montar(&clave(id), vista).is_some() {
        let origen = PESTANAS.with(|p| p.borrow().get(id).map(|e| e.origen.clone()));
        emitir(
            json!({"tipo": "nueva", "pestana": id, "origen": origen, "privada": es_privada(id)}),
        );
    } else {
        destruida(id);
    }
}

/// ¿Es una dirección que el navegador abre (http o https)?
pub(crate) fn url_web(url: &str) -> bool {
    web(url).is_some()
}

/// Un enlace con Ctrl o botón del medio: una pestaña nueva con esa dirección (sin `window.opener`).
pub(crate) fn abrir_en_pestana_nueva(origen: &str, destino: &str, gesto: bool) {
    if !gesto || web(destino).is_none() {
        return;
    }
    let Some(id) = nuevo_id() else { return };
    let privada = es_privada(origen);
    crear(&id, destino, privada);
    emitir(json!({"tipo": "nueva", "pestana": id, "origen": origen, "privada": privada}));
}

/// El navegador de la vista se destruyó: o la cerró la página (`window.close()`, p. ej. la ventana emergente de un acceso al terminar) y se avisa al shell, o la cerró el
/// shell y ya no hay nada que hacer (las pestañas que cierra el shell salen de la lista antes, ver [`cerrar`]).
pub(crate) fn destruida(id: &str) {
    // Una pestaña descartada cierra su vista pero sigue en la barra: solo se avisa que ya se puede recrear.
    match PESTANAS.with(|p| p.borrow().get(id).map(|e| e.descarte)) {
        Some(Descarte::No) => {}
        Some(Descarte::Cerrando) => return descarte::cerrada(id),
        _ => return,
    }
    if PESTANAS.with(|p| p.borrow_mut().remove(id)).is_none() {
        return;
    }
    negar_medios_de(id, None, false);
    VISIBLE.with(|v| v.borrow_mut().retain(|_, visible| visible != id));
    vistas::cerrar(&clave(id));
    emitir(json!({"tipo": "cerrada", "pestana": id}));
    soltar_perfil_si_libre();
}

/// Si cae el proceso de la página se recarga una vez. Si vuelve a caer enseguida, o se quedó sin memoria, se muestra la página de error con «Reintentar».
pub(crate) fn proceso_cayo(id: &str, b: &Browser, status: TerminationStatus) {
    let (url, seguida) = {
        let Some((url, ultima)) =
            PESTANAS.with(|p| p.borrow().get(id).map(|e| (e.url.clone(), e.ultima_caida)))
        else {
            return;
        };
        (url, ultima.is_some_and(|t| t.elapsed() < ENTRE_CAIDAS))
    };
    con_pestana(id, |e| e.ultima_caida = Some(Instant::now()));
    let memoria = status == TerminationStatus::PROCESS_OOM;
    if (seguida || memoria) && web(&url).is_some() {
        registrar(format!(
            "navegador: cayó el proceso de la pestaña {id}; se muestra el aviso."
        ));
        if let Some(f) = b.main_frame() {
            mostrar_falla(&f, &Falla::Caida { memoria }, &url);
        }
    } else {
        registrar(format!(
            "navegador: cayó el proceso de la pestaña {id}; se recarga."
        ));
        b.reload();
    }
}

// ───────────────────────────── atajos ─────────────────────────────

/// Atajos de teclado con la página enfocada. La página es una vista aparte, así que sus teclas no llegan al shell: el visor reconoce las del navegador y decide quién las
/// atiende (él mismo o el shell). Lógica pura: se prueba sin una ventana. `tecla` es el código virtual de Windows de CEF (las letras, en mayúscula) y `mods` las banderas
/// de CEF (Mayús 2, Ctrl 4, Alt 8).
#[derive(Debug, PartialEq)]
pub(crate) enum Atajo {
    /// Lo atiende el shell: `nueva`, `cerrar`, `direccion`, `siguiente`, `anterior`.
    Shell(&'static str),
    Visor(Accion),
}

pub(crate) fn atajo(tecla: i32, mods: u32) -> Option<Atajo> {
    const MAYUS: u32 = 1 << 1;
    const CTRL: u32 = 1 << 2;
    const ALT: u32 = 1 << 3;
    let (ctrl, mayus, alt) = (mods & CTRL != 0, mods & MAYUS != 0, mods & ALT != 0);
    Some(match tecla {
        0x54 if ctrl => Atajo::Shell("nueva"),
        0x57 if ctrl => Atajo::Shell("cerrar"),
        0x4C if ctrl => Atajo::Shell("direccion"),
        0x75 => Atajo::Shell("direccion"),
        0x09 if ctrl => Atajo::Shell(if mayus { "anterior" } else { "siguiente" }),
        0x22 if ctrl => Atajo::Shell("siguiente"),
        0x21 if ctrl => Atajo::Shell("anterior"),
        0x52 if ctrl => Atajo::Visor(Accion::Recargar),
        0x74 => Atajo::Visor(Accion::Recargar),
        0x25 if alt => Atajo::Visor(Accion::Atras),
        0x27 if alt => Atajo::Visor(Accion::Adelante),
        0x7B => Atajo::Visor(Accion::Inspector),
        0x49 if ctrl && mayus => Atajo::Visor(Accion::Inspector),
        0xBB | 0x6B if ctrl => Atajo::Visor(Accion::ZoomMas),
        0xBD | 0x6D if ctrl => Atajo::Visor(Accion::ZoomMenos),
        0x30 | 0x60 if ctrl => Atajo::Visor(Accion::ZoomNormal),
        _ => return None,
    })
}

/// `on_pre_key_event` de una pestaña: `true` si la tecla es del navegador (se atiende aquí o se le pasa al shell) y no debe llegar a la página.
pub(crate) fn tecla(id: &str, b: &Browser, tecla: i32, mods: u32) -> bool {
    match atajo(tecla, mods) {
        Some(Atajo::Shell(nombre)) => {
            // La barra de direcciones es del shell: el teclado vuelve a la página del escritorio.
            if nombre == "direccion" {
                vistas::enfocar_shell();
            }
            emitir(json!({"tipo": "atajo", "pestana": id, "atajo": nombre}));
            true
        }
        Some(Atajo::Visor(a)) => {
            hacer(id, b, a);
            true
        }
        None => false,
    }
}

fn es_pestana_visible(id: &str) -> bool {
    VISIBLE.with(|v| v.borrow().values().any(|visible| visible == id))
}

/// Pone en la página de la pestaña visible su zoom (`zoom_usuario + zoom_marco`), si no lo tiene ya. Las ocultas lo reciben al mostrarse.
fn aplicar_zoom(id: &str, b: &Browser) {
    if !es_pestana_visible(id) {
        return;
    }
    let Some(nivel) = PESTANAS.with(|p| p.borrow().get(id).map(|e| e.zoom_usuario + e.zoom_marco))
    else {
        return;
    };
    if let Some(h) = b.host() {
        if (h.zoom_level() - nivel).abs() > 0.0001 {
            h.set_zoom_level(nivel);
        }
    }
}

fn hacer(id: &str, b: &Browser, accion: Accion) {
    let nivel = nivel_de_zoom;
    let (min, max) = (nivel(0.3), nivel(5.0));
    let host = b.host();
    let zoom = |delta: f64| {
        con_pestana(id, |e| {
            e.zoom_usuario = (e.zoom_usuario + delta).clamp(min, max)
        });
        aplicar_zoom(id, b);
    };
    match accion {
        Accion::Atras => b.go_back(),
        Accion::Adelante => b.go_forward(),
        Accion::Recargar => b.reload(),
        Accion::Detener => b.stop_load(),
        Accion::Captura => vistas::capturar_pagina(&Rol::Pestana(id.to_owned()), b),
        Accion::Inspector => {
            if !es_pestana_visible(id) {
                return;
            }
            let Some(h) = host else {
                return;
            };
            if h.has_dev_tools() != 0 {
                h.close_dev_tools();
            } else {
                let mut cliente = vistas::Cliente::new(Rol::Inspector);
                h.show_dev_tools(
                    Some(&WindowInfo::default()),
                    Some(&mut cliente),
                    Some(&BrowserSettings::default()),
                    None,
                );
            }
        }
        Accion::ZoomMas => zoom(nivel(1.1)),
        Accion::ZoomMenos => zoom(-nivel(1.1)),
        Accion::ZoomNormal => {
            con_pestana(id, |e| e.zoom_usuario = 0.0);
            aplicar_zoom(id, b);
        }
    }
}

// ───────────────────────────── órdenes del shell ─────────────────────────────

/// Empieza a crear la vista de una pestaña con `url` (el perfil puede tardar en iniciarse): queda registrada ya, y la vista aparece, escondida sobre la ventana, cuando el
/// perfil está listo. Si no se pudo, se avisa al shell que la pestaña se cerró.
fn crear(id: &str, url: &str, privada: bool) {
    descarte::armar();
    PESTANAS.with(|p| {
        let mut p = p.borrow_mut();
        let e = p.entry(id.to_string()).or_default();
        e.url_inicial = Some(url.to_string());
        e.privada = privada;
    });
    let id = id.to_string();
    con_perfil(privada, move |mut ctx| {
        // Si el shell la cerró mientras el perfil se iniciaba, no se crea nada.
        let Some(url) = PESTANAS.with(|p| {
            p.borrow_mut()
                .get_mut(&id)
                .and_then(|e| e.url_inicial.take())
        }) else {
            return;
        };
        if vistas::crear(&clave(&id), &url, Rol::Pestana(id.clone()), Some(&mut ctx)).is_none() {
            PESTANAS.with(|p| p.borrow_mut().remove(&id));
            emitir(
                json!({"tipo": "cerrada", "pestana": id, "motivo": "No se pudo abrir otra pestaña."}),
            );
            soltar_perfil_si_libre();
            return;
        }
        if let Some((ventana, hueco, redondo, enfocar, escala)) = PESTANAS.with(|p| {
            p.borrow_mut()
                .get_mut(&id)
                .and_then(|e| e.por_mostrar.take())
        }) {
            mostrar(&id, ventana, hueco, redondo, enfocar, escala);
        }
    });
}

/// Suelta la pestaña: el navegador se destruye y la vista sale de la ventana. Devuelve si la pestaña existía.
fn cerrar(id: &str) -> bool {
    sugerencias::ocultar();
    if PESTANAS.with(|p| p.borrow_mut().remove(id)).is_none() {
        return false;
    }
    negar_medios_de(id, None, false);
    VISIBLE.with(|v| v.borrow_mut().retain(|_, visible| visible != id));
    vistas::cerrar(&clave(id));
    soltar_perfil_si_libre();
    true
}

/// Pone la pestaña sobre el hueco del shell (`x`, `y`, `ancho`, `alto` en píxeles CSS) y esconde la que estaba en esa ventana.
fn mostrar(id: &str, ventana: String, hueco: Hueco, redondo: bool, enfocar: bool, escala: f64) {
    if enfocar || !es_pestana_visible(id) {
        sugerencias::ocultar();
    }
    let (x, y, ancho, alto) = hueco;
    let anterior = VISIBLE.with(|v| v.borrow_mut().insert(ventana.clone(), id.to_string()));
    if let Some(otra) = anterior.as_deref().filter(|a| *a != id) {
        con_pestana(otra, |e| e.oculta_desde = Some(Instant::now()));
        if let Some(s) = vistas::buscar(&clave(otra)) {
            vistas::ocultar(&s);
        }
    }
    con_pestana(id, |e| e.oculta_desde = None);
    let Some(s) = vistas::buscar(&clave(id)) else {
        // La vista todavía se está creando (o se descartó y hay que recrearla): se ubica cuando esté.
        con_pestana(id, |e| {
            e.por_mostrar = Some((ventana, hueco, redondo, enfocar, escala))
        });
        descarte::reabrir(id);
        return;
    };
    vistas::ubicar(&s, x, y, ancho, alto);
    con_pestana(id, |e| e.zoom_marco = nivel_de_zoom(escala));
    if let Some(b) = s.vista.browser() {
        aplicar_zoom(id, &b);
    }
    let antes = PESTANAS.with(|p| {
        p.borrow_mut()
            .get_mut(id)
            .map(|e| std::mem::replace(&mut e.redondo, redondo))
    });
    if antes.is_some_and(|a| a != redondo) {
        vistas::js_en(&s, &vistas::js_esquinas(redondo, false));
    }
    if enfocar {
        vistas::enfocar(&s);
    }
}

fn ocultar(ventana: &str) {
    sugerencias::ocultar();
    let Some(id) = VISIBLE.with(|v| v.borrow_mut().remove(ventana)) else {
        return;
    };
    con_pestana(&id, |e| {
        e.por_mostrar = None;
        e.oculta_desde = Some(Instant::now());
    });
    if let Some(s) = vistas::buscar(&clave(&id)) {
        let tenia_foco = vistas::tiene_foco(&s);
        vistas::ocultar(&s);
        if tenia_foco {
            vistas::enfocar_shell();
        }
    }
}

/// Carga `url` en la pestaña. `false` si no existe. Si su vista todavía se está creando, será la dirección con la que se crea.
fn cargar(id: &str, url: &str) -> bool {
    if let Some(f) = vistas::buscar(&clave(id))
        .and_then(|s| s.vista.browser())
        .and_then(|b| b.main_frame())
    {
        f.load_url(Some(&cs(url)));
        return true;
    }
    PESTANAS.with(|p| {
        p.borrow_mut().get_mut(id).is_some_and(|e| {
            let creando = e.url_inicial.is_some();
            if creando {
                e.url_inicial = Some(url.to_string());
            }
            // Descartada: la página se recrea con esta dirección cuando se muestre.
            let descartada = e.descarte != Descarte::No;
            if descartada {
                e.url = url.to_string();
            }
            creando || descartada
        })
    })
}

/// Lo que manda el shell por el canal `navegador`.
pub(crate) fn mensaje(texto: &str) {
    let Some(orden) = interpretar(texto) else {
        return;
    };
    match orden {
        Orden::Abrir {
            pestana,
            url,
            privada,
        } => {
            let url = url.as_ref().map_or(INICIO, url::Url::as_str);
            if !cargar(&pestana, url) {
                if PESTANAS.with(|p| p.borrow().len()) >= MAX_PESTANAS {
                    emitir(
                        json!({"tipo": "cerrada", "pestana": pestana, "motivo": "No se pudo abrir otra pestaña."}),
                    );
                } else {
                    crear(&pestana, url, privada);
                }
            }
        }
        Orden::Ir { pestana, texto } => match destino(&texto) {
            Some(url) => {
                if cargar(&pestana, url.as_str()) {
                    if let Some(s) = vistas::buscar(&clave(&pestana)) {
                        vistas::enfocar(&s);
                    }
                }
            }
            None => emitir(json!({"tipo": "invalida", "pestana": pestana})),
        },
        Orden::Mostrar {
            pestana,
            x,
            y,
            ancho,
            alto,
            redondo,
            enfocar,
            escala,
            ventana,
        } => mostrar(
            &pestana,
            ventana,
            (x, y, ancho, alto),
            redondo,
            enfocar,
            escala,
        ),
        Orden::Ocultar { ventana } => ocultar(&ventana),
        Orden::Enfocar { pestana } => {
            if let Some(s) = vistas::buscar(&clave(&pestana)).filter(|s| s.ctl.is_visible() != 0) {
                vistas::enfocar(&s);
            }
        }
        Orden::Hacer { pestana, accion } => {
            if let Some(b) = vistas::buscar(&clave(&pestana)).and_then(|s| s.vista.browser()) {
                hacer(&pestana, &b, accion);
            }
        }
        Orden::Cerrar { pestana } => {
            cerrar(&pestana);
        }
        Orden::CerrarTodo => {
            let ids: Vec<String> = PESTANAS.with(|p| p.borrow().keys().cloned().collect());
            for id in ids {
                cerrar(&id);
            }
        }
        Orden::Sugerencias { pestana, lista } => {
            if es_pestana_visible(&pestana) {
                sugerencias::mostrar(&pestana, &lista);
            } else if lista.entradas.is_empty() {
                sugerencias::ocultar();
            }
        }
        Orden::Historial => {
            let entradas = con_historial(|h| h.entradas().to_vec());
            emitir(json!({"tipo": "historial", "entradas": entradas}));
        }
        Orden::CancelarDescarga { id } => vistas::cancelar_descarga(id),
        Orden::PermisoMedios { pedido, permitir } => responder_medios(pedido, permitir),
        Orden::PermisoSitio { pestana, permitir } => permiso_sitio(&pestana, permitir),
    }
}
