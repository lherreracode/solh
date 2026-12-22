//! Lo común a las ventanas y vistas del visor sobre CEF: la ventana del escritorio, las vistas superpuestas (aplicaciones web y pestañas del Navegador SOLH), los
//! manejadores de CEF que las atienden (cada uno decide según el [`Rol`] de la vista y llama a las funciones de `visor`, `webapps` o `navegador`), los eventos hacia
//! el shell, las descargas y las tareas en el hilo de interfaz.
//!
//! Todo esto corre en el hilo de interfaz de CEF (el principal): las variables de hilo de este módulo no se tocan desde otro. Los hilos auxiliares (Alt+Tab,
//! señales, el socket del navegador) piden trabajo con [`en_ui`].
//!
//! Hay un `RequestContext` (perfil) por aplicación web y uno para el navegador (`motor::contexto`); el shell usa el global.
use crate::motor::{self, cs, registrar};
use crate::{captura, dialogo_archivos, navegador, visor, webapps};
use cef::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod capturas;
mod descargas;
mod manejadores;
pub use capturas::capturar_pagina;
pub use descargas::{cancelar_descarga, hay_descargas, nombre_seguro};
pub use manejadores::Cliente;

/// Qué es una vista: de eso depende qué política de navegación, permisos y eventos le tocan.
#[derive(Clone)]
pub enum Rol {
    /// El shell del escritorio.
    Escritorio,
    /// Una aplicación web (WhatsApp, Teams…), sobre el hueco del shell.
    App(&'static webapps::Def),
    /// La ventana de acceso (MSAL) que abre una aplicación web con accesos.
    Acceso(&'static webapps::Def),
    /// Una pestaña del Navegador SOLH.
    Pestana(String),
    /// Ventana auxiliar del inspector de una pestaña, sin puente del shell.
    Inspector,
    /// `--archivo-local`.
    Archivo,
    /// El inicio de sesión SAML de una VPN (`--sso-vpn`): solo https y sin ventanas nuevas.
    Sso,
    /// La lista de sugerencias de la barra de direcciones del Navegador (página propia, sin red).
    Sugerencias,
}

/// Qué hacer con una ventana nueva que pide una página.
pub enum Popup {
    Cancelar,
    /// Se deja abrir; la vista nueva tiene este rol (se monta en `DelegadoVista::on_popup_browser_view_created`).
    Permitir(Rol),
}

// ───────────────────────────── estado del hilo de interfaz ─────────────────────────────

/// Una vista superpuesta sobre la ventana del escritorio.
#[derive(Clone)]
pub struct Superpuesta {
    pub clave: String,
    pub ctl: OverlayController,
    pub vista: BrowserView,
}

thread_local! {
    static VENTANA: RefCell<Option<Window>> = const { RefCell::new(None) };
    static SHELL_VISTA: RefCell<Option<BrowserView>> = const { RefCell::new(None) };
    static SHELL_NAVEGADOR: RefCell<Option<Browser>> = const { RefCell::new(None) };
    static SUPERPUESTAS: RefCell<Vec<Superpuesta>> = const { RefCell::new(Vec::new()) };
    /// Views hidden while the shell's file picker is open (keys); `None` when nothing is covered.
    static TAPADAS: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
    static CONTEXTOS: RefCell<Vec<RequestContext>> = const { RefCell::new(Vec::new()) };
    /// Rol de la ventana emergente que acaba de aceptar `on_before_popup` (lo recoge `DelegadoVista`).
    static POPUP: RefCell<Option<Rol>> = const { RefCell::new(None) };
    /// Último tema que mandó el shell (`true` = oscuro), para los contextos que se creen después.
    static TEMA: Cell<Option<bool>> = const { Cell::new(None) };
}

pub fn fijar_ventana(w: Option<Window>) {
    VENTANA.with(|v| *v.borrow_mut() = w);
}

pub fn ventana() -> Option<Window> {
    VENTANA.with(|v| v.borrow().clone())
}

pub fn fijar_shell(vista: Option<BrowserView>) {
    SHELL_VISTA.with(|v| *v.borrow_mut() = vista);
}

pub fn shell_id() -> Option<i32> {
    SHELL_NAVEGADOR.with(|b| b.borrow().as_ref().map(|b| b.identifier()))
}

/// Pide el teclado para el shell (lo que hace falta al volver de una vista superpuesta, al desbloquear y con Alt+Tab).
pub fn enfocar_shell() {
    if let Some(v) = SHELL_VISTA.with(|v| v.borrow().clone()) {
        View::from(&v).request_focus();
    }
}

pub fn shell_tiene_foco() -> bool {
    SHELL_VISTA.with(|v| {
        v.borrow()
            .as_ref()
            .is_some_and(|v| View::from(v).has_focus() != 0)
    })
}

// ───────────────────────────── tareas e hilos ─────────────────────────────

/// El trabajo de una tarea; se toma una sola vez.
type Trabajo = std::rc::Rc<RefCell<Option<Box<dyn FnOnce()>>>>;

wrap_task! {
    struct Tarea {
        f: Trabajo,
    }

    impl Task {
        fn execute(&self) {
            if let Some(f) = self.f.borrow_mut().take() {
                f();
            }
        }
    }
}

/// Pide que `f` corra en el hilo de interfaz de CEF. Se puede llamar desde cualquier hilo (la tarea se arma ahí mismo: nada de `f` cruza hilos).
pub fn en_ui(f: impl FnOnce() + 'static) {
    post_task(
        ThreadId::UI,
        Some(&mut Tarea::new(std::rc::Rc::new(RefCell::new(Some(
            Box::new(f),
        ))))),
    );
}

/// Igual que [`en_ui`], después de `ms` milisegundos.
pub fn en_ui_despues(ms: i64, f: impl FnOnce() + 'static) {
    post_delayed_task(
        ThreadId::UI,
        Some(&mut Tarea::new(std::rc::Rc::new(RefCell::new(Some(
            Box::new(f),
        ))))),
        ms,
    );
}

// ───────────────────────────── eventos hacia el shell ─────────────────────────────

/// Si hay un escritorio en este proceso que pueda mostrar avisos al usuario.
pub fn hay_shell() -> bool {
    SHELL_NAVEGADOR.with(|b| b.borrow().is_some())
}

/// Despacha `solh:<nombre>` con `detalle` en la página del escritorio (`window`, o `document` con `en_documento`). El detalle viaja como JSON (dato, nunca código).
/// Avisa al shell que se guardó (o no) un PDF: es el mismo aviso que una descarga del Navegador, con nombre y carpeta sacados de la ruta. El número es propio
/// (por encima de los de CEF) para no confundirse con una descarga real.
pub fn avisar_pdf(destino: &str, error: Option<&str>) {
    thread_local! {
        static SIGUIENTE_PDF: Cell<u32> = const { Cell::new(0x8000_0000) };
    }
    let id = SIGUIENTE_PDF.with(|s| {
        s.set(s.get().wrapping_add(1) | 0x8000_0000);
        s.get()
    });
    let bytes = std::fs::metadata(destino).map_or(0, |m| m.len());
    let estado = if error.is_none() {
        "terminada"
    } else {
        "fallida"
    };
    evento(
        "navegador",
        &descargas::aviso(id, Some(destino), estado, error, bytes, bytes),
        false,
    );
}

pub fn evento(nombre: &str, detalle: &Value, en_documento: bool) {
    let Some(b) = SHELL_NAVEGADOR.with(|b| b.borrow().clone()) else {
        return;
    };
    motor::ejecutar_js(
        &b,
        &motor::js_evento(nombre, &detalle.to_string(), en_documento),
    );
}

/// Abre una dirección externa en el Navegador SOLH, que es una ventana del escritorio: se le pide al shell que la abra en una pestaña nueva. La dirección ya pasó por
/// la política. Sin escritorio en este proceso, se pide por el socket del navegador (`solh_comun::navegador`).
pub fn abrir_en_navegador(url: &str) {
    if navegador::pedir_abrir(Some(url)) {
        registrar(format!(
            "enlace externo ({}) abierto en el Navegador SOLH.",
            crate::politica::resumen(url)
        ));
    } else if let Err(e) = solh_comun::navegador::pedir(Some(url)) {
        eprintln!("solh-visor: no se pudo abrir el enlace en el Navegador SOLH: {e}");
    }
}

/// Trae el escritorio al frente (lo pide un enlace que llega de otro programa: la ventana activa podía ser otra).
pub fn al_frente() {
    if let Some(w) = ventana() {
        w.activate();
        w.bring_to_top();
    }
}

// ───────────────────────────── contextos, tema ─────────────────────────────

/// Crea el contexto (perfil) de una vista en `carpeta` (o efímero con `None`) y, cuando termina de iniciarse, le aplica el tema vigente y llama a `listo`. Hay que esperar:
/// con un contexto en disco recién creado, `browser_view_create` devuelve `None`. `false` si no se pudo crear (y `listo` no se llama).
pub fn contexto(carpeta: Option<&Path>, listo: impl FnOnce(RequestContext) + 'static) -> bool {
    motor::contexto_con_aviso(carpeta, move |c| {
        if let Some(oscuro) = TEMA.with(|t| t.get()) {
            aplicar_tema(&c, oscuro);
        }
        CONTEXTOS.with(|l| l.borrow_mut().push(c.clone()));
        listo(c);
    })
}

/// Quita un contexto de la lista (cuando se suelta el perfil).
pub fn olvidar_contexto(c: &RequestContext) {
    CONTEXTOS.with(|l| {
        l.borrow_mut()
            .retain(|x| x.is_same(Some(&mut c.clone())) == 0)
    });
}

fn aplicar_tema(c: &RequestContext, oscuro: bool) {
    c.set_chrome_color_scheme(
        if oscuro {
            ColorVariant::DARK
        } else {
            ColorVariant::LIGHT
        },
        0,
    );
}

/// El tema del shell (`oscuro`/`claro`): cambia el esquema de color de los perfiles, de modo que `prefers-color-scheme` y los menús sigan al shell.
pub fn tema(oscuro: bool) {
    TEMA.with(|t| t.set(Some(oscuro)));
    if let Some(g) = request_context_get_global_context() {
        aplicar_tema(&g, oscuro);
    }
    CONTEXTOS.with(|l| l.borrow().iter().for_each(|c| aplicar_tema(c, oscuro)));
}

// ───────────────────────────── vistas superpuestas ─────────────────────────────

pub fn buscar(clave: &str) -> Option<Superpuesta> {
    SUPERPUESTAS.with(|l| l.borrow().iter().find(|s| s.clave == clave).cloned())
}

/// La vista (superpuesta) que tiene este navegador, si es una.
pub fn clave_de(navegador: &Browser) -> Option<String> {
    let id = navegador.identifier();
    SUPERPUESTAS.with(|l| {
        l.borrow()
            .iter()
            .find(|s| s.vista.browser().is_some_and(|b| b.identifier() == id))
            .map(|s| s.clave.clone())
    })
}

/// Monta una vista ya creada sobre la ventana del escritorio, escondida hasta que el shell diga dónde.
pub fn montar(clave: &str, vista: &BrowserView) -> Option<Superpuesta> {
    let Some(ventana) = ventana() else {
        eprintln!("solh-visor: montar {clave}: no hay ventana");
        return None;
    };
    let Some(ctl) = ventana.add_overlay_view(Some(&mut View::from(vista)), DockingMode::CUSTOM, 1)
    else {
        eprintln!("solh-visor: montar {clave}: add_overlay_view devolvió nada");
        return None;
    };
    ctl.set_visible(0);
    let s = Superpuesta {
        clave: clave.to_string(),
        ctl,
        vista: vista.clone(),
    };
    SUPERPUESTAS.with(|l| l.borrow_mut().push(s.clone()));
    Some(s)
}

/// Crea la vista de un navegador (todavía sin montar en ninguna ventana). `contexto`: el perfil propio; sin él, el global. `fondo`: color ARGB mientras carga.
pub fn nueva_vista(
    rol: Rol,
    url: &str,
    contexto: Option<&mut RequestContext>,
    fondo: u32,
    extra: Option<&mut DictionaryValue>,
) -> Option<BrowserView> {
    let mut cliente = Cliente::new(rol.clone());
    let mut delegado = DelegadoVista::new(rol);
    let ajustes = BrowserSettings {
        background_color: fondo,
        javascript_access_clipboard: State::ENABLED,
        ..Default::default()
    };
    browser_view_create(
        Some(&mut cliente),
        Some(&cs(url)),
        Some(&ajustes),
        extra,
        contexto,
        Some(&mut delegado),
    )
}

/// Crea una vista con `url` y la monta (escondida). `contexto`: el perfil propio de la aplicación o del navegador.
pub fn crear(
    clave: &str,
    url: &str,
    rol: Rol,
    contexto: Option<&mut RequestContext>,
) -> Option<Superpuesta> {
    let Some(vista) = nueva_vista(rol, url, contexto, 0xFFFF_FFFF, None) else {
        eprintln!("solh-visor: crear {clave}: no se pudo crear la vista");
        return None;
    };
    montar(clave, &vista)
}

/// Pone la vista en el rectángulo que informa el shell (píxeles CSS = DIP, porque el factor de escala lo fija `--force-device-scale-factor`) y la muestra.
pub fn ubicar(s: &Superpuesta, x: f64, y: f64, ancho: f64, alto: f64) {
    s.ctl.set_bounds(Some(&Rect {
        x: x.round() as i32,
        y: y.round() as i32,
        width: ancho.round() as i32,
        height: alto.round() as i32,
    }));
    // Red de seguridad: si quedó el «tapado» activo pero ningún diálogo espera ya al shell (una respuesta que nunca llegó), se destapa en vez de dejar las vistas ocultas.
    if TAPADAS.with(|t| t.borrow().is_some()) && !hay_dialogos_pendientes() {
        destapar_todas();
    }
    // While the shell's file picker is open the views stay covered; this one is shown when it closes.
    let tapada = TAPADAS.with(|t| {
        let mut t = t.borrow_mut();
        let Some(lista) = t.as_mut() else {
            return false;
        };
        if !lista.iter().any(|c| c == &s.clave) {
            lista.push(s.clave.clone());
        }
        true
    });
    if !tapada && s.ctl.is_visible() == 0 {
        s.ctl.set_visible(1);
    }
}

/// ¿Algún diálogo del shell (archivos, impresión, «abandonar el sitio») espera todavía su respuesta?
fn hay_dialogos_pendientes() -> bool {
    crate::dialogo_archivos::hay_pendientes()
        || crate::imprimir::hay_pendiente()
        || crate::dialogo_salir::hay_pendiente()
        || crate::dialogo_clave::hay_pendiente()
}

pub fn ocultar(s: &Superpuesta) {
    s.ctl.set_visible(0);
    TAPADAS.with(|t| {
        if let Some(lista) = t.borrow_mut().as_mut() {
            lista.retain(|c| c != &s.clave);
        }
    });
}

/// Hides the visible views while the shell shows its file picker: they are drawn above the shell and would cover it. Calling it again while covered does nothing.
pub fn tapar_todas() {
    if TAPADAS.with(|t| t.borrow().is_some()) {
        return;
    }
    let todas: Vec<Superpuesta> = SUPERPUESTAS.with(|l| l.borrow().clone());
    let visibles: Vec<String> = todas
        .iter()
        .filter(|s| s.ctl.is_visible() != 0)
        .map(|s| s.clave.clone())
        .collect();
    for s in &todas {
        s.ctl.set_visible(0);
    }
    TAPADAS.with(|t| *t.borrow_mut() = Some(visibles));
}

/// Shows again the views that [`tapar_todas`] hid (and those the shell placed meanwhile), if they still exist.
pub fn destapar_todas() {
    let Some(claves) = TAPADAS.with(|t| t.borrow_mut().take()) else {
        return;
    };
    for clave in claves {
        if let Some(s) = buscar(&clave) {
            s.ctl.set_visible(1);
        }
    }
}

/// Esconde todas las vistas superpuestas sin cerrarlas (conservan sesión y página). Al recargar el shell (F5) este olvida dónde estaban sus ventanas: sin esto,
/// una vista como la de WhatsApp quedaría flotando con las medidas viejas hasta que el shell vuelva a pedirla.
pub fn ocultar_todas() {
    let todas: Vec<Superpuesta> = SUPERPUESTAS.with(|l| l.borrow().clone());
    for s in &todas {
        ocultar(s);
    }
}

pub fn enfocar(s: &Superpuesta) {
    View::from(&s.vista).request_focus();
}

pub fn tiene_foco(s: &Superpuesta) -> bool {
    View::from(&s.vista).has_focus() != 0
}

/// Cierra la vista: el navegador se destruye (sin procesos de dibujo que queden) y la vista sale de la ventana.
pub fn cerrar(clave: &str) {
    let s = SUPERPUESTAS.with(|l| {
        let mut l = l.borrow_mut();
        l.iter().position(|s| s.clave == clave).map(|i| l.remove(i))
    });
    let Some(s) = s else { return };
    if View::from(&s.vista).has_focus() != 0 {
        enfocar_shell();
    }
    // Primero se saca la vista de la ventana y después se cierra su navegador: cerrar el navegador mientras su vista sigue montada tumba el proceso principal (SIGTRAP).
    // Solo se saca la vista de la ventana y se sueltan las referencias: CEF cierra el navegador de una vista (BrowserView) al destruirse ella. Llamar además a
    // `close_browser` con la vista todavía montada tumbaba el proceso principal de Chromium (SIGTRAP) casi siempre al cerrar WhatsApp o Teams.
    s.ctl.destroy();
}

/// ¿Ya se cerraron los navegadores de esta vista? Si no, pide cerrarlos (CEF avisa y vuelve a preguntar).
pub(crate) fn cerrado(v: Option<&BrowserView>) -> bool {
    match v.and_then(|v| v.browser()).and_then(|b| b.host()) {
        Some(host) => host.try_close_browser() == 1,
        None => true,
    }
}

/// Para `can_close` de la ventana del escritorio: pide cerrar el shell y todas las vistas superpuestas, y dice si ya terminaron.
pub fn todo_cerrado() -> bool {
    // Sin `all`: hay que pedirle el cierre a todas, no cortar en la primera que todavía no terminó.
    #[allow(clippy::unnecessary_fold)]
    let sup = SUPERPUESTAS.with(|l| {
        l.borrow()
            .iter()
            .map(|s| cerrado(Some(&s.vista)))
            .fold(true, |a, b| a && b)
    });
    let shell = SHELL_VISTA.with(|v| cerrado(v.borrow().as_ref()));
    let lista = crate::navegador::sugerencias_cerradas();
    sup && shell && lista
}

pub fn soltar_todo() {
    crate::navegador::soltar_sugerencias();
    SUPERPUESTAS.with(|l| l.borrow_mut().clear());
    SHELL_VISTA.with(|v| *v.borrow_mut() = None);
    SHELL_NAVEGADOR.with(|v| *v.borrow_mut() = None);
    CONTEXTOS.with(|l| l.borrow_mut().clear());
}

/// JavaScript que redondea las esquinas de abajo de la página, como las de la ventana del shell (`redondo`/`solo_derecha`): una vista nativa no se puede recortar,
/// así que se recorta la página.
///
/// El recorte se mide sobre la caja de `<html>`, no sobre lo que se ve: en páginas cuyo contenido queda fuera de esa caja (YouTube) tapaba todo y la vista quedaba en
/// blanco, con el sonido andando. Por eso solo se aplica mientras `<html>` cubre todo el documento, y se vuelve a revisar cuando cambia su tamaño, el de la vista o
/// al desplazarse. Si no lo cubre, la página queda con las esquinas rectas.
///
/// Con esquinas redondas, `<html>` ocupa además al menos todo el alto de la vista (`min-height: 100vh`): en una página corta el fondo termina donde termina su
/// contenido y el recorte dejaba una franja sin página (con el fondo de la ventana) bajo ella, en vez de que la página llegue hasta las esquinas.
pub fn js_esquinas(redondo: bool, solo_derecha: bool) -> String {
    let recorte = match (redondo, solo_derecha) {
        (false, _) => "none",
        (true, false) => "inset(0 round 0 0 11px 11px)",
        (true, true) => "inset(0 round 0 0 11px 0)",
    };
    format!(
        "(() => {{ window.__solhRecorte = '{recorte}'; \
         window.__solhEsquinasAplicar = () => {{ const r = document.documentElement; let s = document.getElementById('solh-esquinas'); \
           if (!s) {{ s = document.createElement('style'); s.id = 'solh-esquinas'; (document.head || r).append(s); }} \
           const alto = window.__solhRecorte === 'none' ? '' : 'min-height: 100vh; '; \
           const previo = 'html {{ ' + alto + '}}'; \
           if (alto && !s.textContent.startsWith('html {{ min-height')) s.textContent = previo; \
           const cubre = r.offsetHeight >= r.scrollHeight - 1 && r.offsetWidth >= r.scrollWidth - 1; \
           const texto = 'html {{ ' + alto + 'clip-path: ' + (cubre ? window.__solhRecorte : 'none') + ' }}'; \
           if (s.textContent !== texto) s.textContent = texto; }}; \
         if (!window.__solhEsquinas) {{ window.__solhEsquinas = true; const vez = () => window.__solhEsquinasAplicar(); \
           new ResizeObserver(vez).observe(document.documentElement); addEventListener('resize', vez, {{ passive: true }}); addEventListener('scroll', vez, {{ passive: true }}); }} \
         window.__solhEsquinasAplicar(); }})()"
    )
}

/// Ejecuta `js` en el marco principal de la vista.
pub fn js_en(s: &Superpuesta, js: &str) {
    if let Some(b) = s.vista.browser() {
        motor::ejecutar_js(&b, js);
    }
}

// ───────────────────────────── ventana propia (archivo local, accesos) ─────────────────────────────

wrap_window_delegate! {
    struct VentanaPropia {
        vista: RefCell<Option<BrowserView>>,
        titulo: String,
        ancho: i32,
        alto: i32,
        app_id: &'static str,
        principal: bool,
    }

    impl ViewDelegate {
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            Size { width: self.ancho, height: self.alto }
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }

        fn on_window_created(&self, window: Option<&mut Window>) {
            let vista = self.vista.borrow();
            let (Some(ventana), Some(vista)) = (window, vista.as_ref()) else { return };
            ventana.add_child_view(Some(&mut View::from(vista)));
            ventana.set_title(Some(&cs(&self.titulo)));
            ventana.show();
            if self.principal {
                fijar_ventana(Some(ventana.clone()));
            }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            *self.vista.borrow_mut() = None;
            if self.principal {
                fijar_ventana(None);
                quit_message_loop();
            }
        }

        fn can_close(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            // Las auxiliares (acceso, llamada de Teams, inspector) no esperan a la página: una vacía puede no confirmar nunca y la X no hacía nada.
            // Al destruirse la vista, CEF cierra su navegador.
            if !self.principal {
                return 1;
            }
            cerrado(self.vista.borrow().as_ref()) as _
        }

        // Labwc muestra el botón `iconify` del tema, pero CEF lo deja deshabilitado si no se declara esta capacidad.
        fn can_minimize(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            1
        }

        fn linux_window_properties(&self, _window: Option<&mut Window>, properties: Option<&mut LinuxWindowProperties>) -> ::std::os::raw::c_int {
            let Some(p) = properties else { return 0 };
            p.wayland_app_id = motor::texto_para_cef(self.app_id);
            p.wm_class_class = motor::texto_para_cef(self.app_id);
            p.wm_class_name = motor::texto_para_cef(self.app_id);
            1
        }
    }
}

/// Una ventana normal (con marco) para una vista. `principal`: cierra el programa al cerrarse (archivo local); si no, es una ventana auxiliar (acceso).
pub fn ventana_propia(
    vista: &BrowserView,
    titulo: &str,
    ancho: i32,
    alto: i32,
    app_id: &'static str,
    principal: bool,
) {
    let mut d = VentanaPropia::new(
        RefCell::new(Some(vista.clone())),
        titulo.to_string(),
        ancho,
        alto,
        app_id,
        principal,
    );
    window_create_top_level(Some(&mut d));
}

// ───────────────────────────── manejadores de CEF ─────────────────────────────

wrap_browser_view_delegate! {
    struct DelegadoVista {
        rol: Rol,
    }

    impl ViewDelegate {}

    impl BrowserViewDelegate {
        // Hace falta el estilo Alloy en cada vista (ver `so/medicion-cef.md`, problema 1).
        fn browser_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }

        fn delegate_for_popup_browser_view(
            &self,
            _browser_view: Option<&mut BrowserView>,
            _settings: Option<&BrowserSettings>,
            _client: Option<&mut Client>,
            is_devtools: ::std::os::raw::c_int,
        ) -> Option<BrowserViewDelegate> {
            if is_devtools != 0 {
                return None;
            }
            let rol = POPUP.with(|p| p.borrow().clone())?;
            Some(DelegadoVista::new(rol))
        }

        fn on_popup_browser_view_created(
            &self,
            _browser_view: Option<&mut BrowserView>,
            popup_browser_view: Option<&mut BrowserView>,
            is_devtools: ::std::os::raw::c_int,
        ) -> ::std::os::raw::c_int {
            let Some(popup) = popup_browser_view else { return 0 };
            if is_devtools != 0 {
                if !matches!(self.rol, Rol::Pestana(_)) { return 0; }
                ventana_propia(popup, "Inspector web", 1050, 760, "ar.com.solh.Inspector", false);
                return 1;
            }
            match POPUP.with(|p| p.borrow_mut().take()) {
                Some(Rol::Acceso(d)) => webapps::montar_acceso(d, popup),
                Some(Rol::Pestana(id)) => navegador::montar_popup(&id, popup),
                _ => return 0,
            }
            1
        }

        fn on_browser_destroyed(&self, browser_view: Option<&mut BrowserView>, _browser: Option<&mut Browser>) {
            match &self.rol {
                Rol::Pestana(id) => navegador::destruida(id),
                // La página cerró su ventana de acceso (`window.close()`): se cierra la ventana.
                Rol::Acceso(_) => {
                    if let Some(w) = browser_view.and_then(|v| View::from(&*v).window()) {
                        w.close();
                    }
                }
                _ => {}
            }
        }
    }
}

wrap_life_span_handler! {
    struct Vida {
        rol: Rol,
    }

    impl LifeSpanHandler {
        // El inspector va en la ventana propia de CEF: dentro de una vista nuestra, CEF la inicia antes de que tenga ventana y se cae todo el visor.
        fn on_before_dev_tools_popup(
            &self,
            _browser: Option<&mut Browser>,
            _window_info: Option<&mut WindowInfo>,
            _client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            use_default_window: Option<&mut ::std::os::raw::c_int>,
        ) {
            if let Some(usar) = use_default_window {
                *usar = 1;
            }
        }

        fn on_before_popup(
            &self,
            browser: Option<&mut Browser>,
            frame: Option<&mut Frame>,
            _popup_id: ::std::os::raw::c_int,
            target_url: Option<&CefString>,
            _target_frame_name: Option<&CefString>,
            _target_disposition: WindowOpenDisposition,
            user_gesture: ::std::os::raw::c_int,
            _popup_features: Option<&PopupFeatures>,
            _window_info: Option<&mut WindowInfo>,
            client: Option<&mut Option<Client>>,
            _settings: Option<&mut BrowserSettings>,
            _extra_info: Option<&mut Option<DictionaryValue>>,
            _no_javascript_access: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            let destino = target_url.map(|u| u.to_string()).unwrap_or_default();
            let gesto = user_gesture != 0;
            let principal = frame.is_some_and(|f| f.is_main() != 0);
            let pagina = browser.map(|b| webapps::url_de(b)).unwrap_or_default();
            let decision = match &self.rol {
                Rol::Escritorio => visor::ventana_nueva(&destino, gesto),
                Rol::App(d) => webapps::ventana_nueva_de(d, &pagina, &destino, gesto, false, principal),
                Rol::Acceso(d) => webapps::ventana_nueva_de(d, &pagina, &destino, gesto, true, principal),
                Rol::Pestana(id) => navegador::ventana_nueva(id, &destino, gesto),
                Rol::Archivo | Rol::Inspector | Rol::Sugerencias | Rol::Sso => Popup::Cancelar,
            };
            match decision {
                Popup::Cancelar => 1,
                Popup::Permitir(rol) => {
                    if let Some(c) = client {
                        *c = Some(Cliente::new(rol.clone()));
                    }
                    POPUP.with(|p| *p.borrow_mut() = Some(rol));
                    0
                }
            }
        }

        fn on_before_popup_aborted(&self, _browser: Option<&mut Browser>, _popup_id: ::std::os::raw::c_int) {
            if let Some(Rol::Pestana(id)) = POPUP.with(|p| p.borrow_mut().take()) {
                navegador::destruida(&id);
            }
        }

        fn on_after_created(&self, browser: Option<&mut Browser>) {
            if let (Rol::Escritorio, Some(b)) = (&self.rol, browser) {
                SHELL_NAVEGADOR.with(|s| *s.borrow_mut() = Some(b.clone()));
            }
        }
    }
}

fn url_del_inspector(destino: &str) -> bool {
    destino == "about:blank"
        || url::Url::parse(destino)
            .is_ok_and(|url| url.scheme() == "devtools" && url.host_str() == Some("devtools"))
}

/// Un archivo local (que puede ser HTML recibido de cualquiera) se queda en lo local: ni la página ni sus marcos navegan a un sitio de la red.
/// El visor de PDF usa direcciones propias de CEF, que siguen pasando.
fn es_remoto(destino: &str) -> bool {
    url::Url::parse(destino)
        .is_ok_and(|u| matches!(u.scheme(), "http" | "https" | "ws" | "wss" | "ftp"))
}

/// `localhost`, `127.x.x.x` o `::1` por http(s): lo que sirve un servidor de desarrollo de la propia máquina.
fn es_servidor_local(destino: &str) -> bool {
    url::Url::parse(destino).is_ok_and(|u| {
        matches!(u.scheme(), "http" | "https")
            && match u.host() {
                Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                None => false,
            }
    })
}

/// Crea una carpeta con permisos 0700 (y las que falten).
pub fn carpeta_privada(ruta: &Path) -> bool {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(ruta)
        .is_ok()
}

/// `~/.local/share/solh/visor` (o bajo `XDG_DATA_HOME`): los datos del escritorio. Los perfiles de las aplicaciones y del navegador son carpetas hermanas.
pub fn datos_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    base.unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("solh/visor")
}
