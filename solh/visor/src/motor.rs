//! Lo común a todos los modos del visor sobre CEF: arrancar el motor, los ajustes y opciones de Chromium, el puente del shell en el proceso de
//! dibujo y algunas utilidades de texto.
//!
//! Los subprocesos de CEF (dibujo, GPU, red) son este mismo programa con `--type=…`: `main` llama a [`subproceso`] antes de mirar el modo.
//! Cada modo (escritorio, archivo local, PDF) arma su `BrowserProcessHandler` y llama a [`ejecutar`].

use cef::*;
use std::cell::RefCell;
use std::path::{Path, PathBuf};

/// Nombre de la función del puente que el proceso de dibujo pone en `window` del shell (la usa `shell/puente.js`).
pub const FUNCION_PUENTE: &str = "__solhVisor";
/// Nombre del mensaje entre procesos que lleva lo que el shell manda por el puente: argumentos `[canal, datos]`.
pub const MENSAJE_PUENTE: &str = "puente";
/// Clave de `extra_info` que marca un navegador como el shell (el único que recibe el puente).
pub const MARCA_SHELL: &str = "solh-shell";

/// Carpeta de CEF: `SOLH_CEF_DIR` en desarrollo; en la imagen, la que instala solh-cef.
pub fn dir_cef() -> PathBuf {
    std::env::var_os("SOLH_CEF_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/usr/lib/solh-cef"))
}

/// Mensajes de diagnóstico: solo con `SOLH_VISOR_DEPURAR`, y nunca con rutas ni consultas.
pub fn registrar(m: impl AsRef<str>) {
    if std::env::var_os("SOLH_VISOR_DEPURAR").is_some() {
        eprintln!("solh-visor: {}", m.as_ref());
    }
}

/// Un texto para un parámetro de salida de CEF (p. ej. `LinuxWindowProperties` o una excepción de V8).
///
/// `cef` 158 convierte un `CefString::from(&str)` en un texto **vacío** al devolverlo a CEF (ver `so/medicion-cef.md`, problema 2).
/// Este arma el texto con `cef_string_utf16_set` (copia propia, CEF lo libera).
pub fn texto_para_cef(s: &str) -> CefString {
    let utf16: Vec<u16> = s.encode_utf16().collect();
    // SAFETY: la estructura solo tiene un puntero, un largo y un `Option` de función: todo en cero es válido (texto vacío sin liberador).
    let mut crudo: sys::_cef_string_utf16_t = unsafe { std::mem::zeroed() };
    // SAFETY: `utf16` vive durante la llamada y `len` es su largo; con `copy = 1` CEF copia el texto y queda dueño de la copia.
    unsafe { sys::cef_string_utf16_set(utf16.as_ptr() as _, utf16.len(), &mut crudo, 1) };
    CefString::from(crudo)
}

/// Un `CefString` de entrada (lo que CEF lee y no devuelve).
pub fn cs(s: &str) -> CefString {
    CefString::from(s)
}

/// Un texto como literal de JavaScript (entre comillas, con escapes): lo que manda el visor nunca se interpreta como código.
pub fn literal_js(t: &str) -> String {
    let mut r = String::with_capacity(t.len() + 2);
    r.push('"');
    for c in t.chars() {
        match c {
            '"' => r.push_str("\\\""),
            '\\' => r.push_str("\\\\"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' || c == '<' => {
                r.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => r.push(c),
        }
    }
    r.push('"');
    r
}

/// JavaScript que dispara `solh:<nombre>` en `window` (o en `document` con `en_documento`) con `detail` = el JSON dado, igual que hacía el
/// visor de WebKit. `detalle_json` tiene que ser JSON válido (lo arma el visor con serde_json, nunca con texto de una página).
pub fn js_evento(nombre: &str, detalle_json: &str, en_documento: bool) -> String {
    let donde = if en_documento { "document" } else { "window" };
    format!(
        "{donde}.dispatchEvent(new CustomEvent({}, {{ detail: {detalle_json} }}))",
        literal_js(&format!("solh:{nombre}"))
    )
}

/// Ejecuta `js` en el marco principal de `navegador`.
pub fn ejecutar_js(navegador: &Browser, js: &str) {
    if let Some(f) = navegador.main_frame() {
        f.execute_java_script(Some(&cs(js)), None, 0);
    }
}

/// Lee un mensaje del puente que llegó al proceso principal. Devuelve `(canal, datos)` solo si viene del marco principal del navegador
/// `shell` (defensa doble: el proceso de dibujo ya solo da el puente al shell).
pub fn mensaje_del_puente(
    shell: Option<i32>,
    navegador: &Browser,
    marco: &Frame,
    mensaje: &ProcessMessage,
) -> Option<(String, String)> {
    if CefString::from(&mensaje.name()).to_string() != MENSAJE_PUENTE {
        return None;
    }
    if shell != Some(navegador.identifier()) || marco.is_main() == 0 {
        registrar("puente: mensaje rechazado (no viene del marco principal del shell)");
        return None;
    }
    let args = mensaje.argument_list()?;
    Some((
        CefString::from(&args.string(0)).to_string(),
        CefString::from(&args.string(1)).to_string(),
    ))
}

/// `extra_info` para crear el navegador del shell: lo marca para que el proceso de dibujo le dé el puente.
pub fn marca_shell() -> Option<DictionaryValue> {
    let d = dictionary_value_create()?;
    d.set_bool(Some(&cs(MARCA_SHELL)), 1);
    Some(d)
}

/// Puerto del protocolo de depuración (CDP): solo con `SOLH_VISOR_DEPURAR` y `SOLH_VISOR_PUERTO_CDP`. Chromium lo liga a 127.0.0.1.
pub fn puerto_depuracion() -> Option<u16> {
    std::env::var_os("SOLH_VISOR_DEPURAR")?;
    std::env::var("SOLH_VISOR_PUERTO_CDP")
        .ok()?
        .parse::<u16>()
        .ok()
        .filter(|p| *p >= 1024)
}

/// Opciones de Chromium comunes a todos los modos (decisión 6 del plan): sin servicios de Google, sin informes, memoria acotada.
/// La actualización de componentes queda activa: trae listas de revocación y correcciones sin esperar un CEF nuevo.
pub fn opciones_chromium() -> Vec<(&'static str, Option<String>)> {
    let mut o: Vec<(&'static str, Option<String>)> = vec![
        // `FedCm`: el diálogo de FedCM («Iniciar sesión con Google», p. ej. en chatgpt.com) usa un BrowserWindowInterface nulo en CEF
        // (identity_dialog_controller.cc, TrySetAccountView) y tumba el proceso del navegador, y con él todo el escritorio.
        // Sin FedCM, las páginas vuelven al inicio de sesión por iframe o ventana emergente.
        (
            "disable-features",
            Some(
                "Translate,OptimizationHints,MediaRouter,DialMediaRouteProvider,SafeBrowsing,FedCm,EnableOopPrintDrivers"
                    .into(),
            ),
        ),
        // Sin esto Chromium intenta su propia ventana de usuario y contraseña, que aquí no existe, y cancela sin preguntar al visor (`dialogo_clave.rs`).
        ("disable-chrome-login-prompt", None),
        ("disable-background-networking", None),
        ("disable-breakpad", None),
        ("disable-domain-reliability", None),
        ("no-default-browser-check", None),
        ("no-first-run", None),
        // Sin `enable-media-stream`: ese interruptor concede micrófono y cámara a cualquier página antes de consultar a `Permisos` (vistas.rs), y Chromium no
        // registra la concesión (`navigator.permissions.query` sigue en "prompt"). Quién los recibe lo decide `Permisos`.
        ("password-store", Some("basic".into())),
        (
            "js-flags",
            Some(format!("--max-old-space-size={}", limite_heap_mib())),
        ),
    ];
    if let Some(n) = std::env::var("SOLH_VISOR_PROCESOS")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|n| *n > 0)
    {
        o.push(("renderer-process-limit", Some(n.to_string())));
    } else {
        // Una página, un proceso, aunque sean del mismo sitio (dos ventanas de Google, por ejemplo): si una se cuelga o se desborda, no arrastra a la otra.
        // Cuesta algo de memoria; `SOLH_VISOR_PROCESOS` vuelve a agruparlas con un tope.
        o.push(("process-per-tab", None));
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        o.push(("ozone-platform", Some("wayland".into())));
    }
    // `SOLH_VISOR_GPU=0` apaga la GPU; sin la variable, Chromium decide solo (ver `gpu.rs`).
    if crate::gpu::orden() == Some(false) {
        o.push(("disable-gpu", None));
    }
    // Decodificación de video por hardware (VA-API) en Intel: el video por software es de lo que más batería gasta.
    // Si falta el driver VA o falla, Chromium vuelve solo al decodificador por software.
    if crate::gpu::orden() != Some(false) && crate::gpu::hay_intel() {
        o.push((
            "enable-features",
            Some("VaapiVideoDecoder,VaapiVideoDecodeLinuxGL,VaapiIgnoreDriverChecks".into()),
        ));
    }
    if let Some(z) = escala() {
        o.push(("force-device-scale-factor", Some(z.to_string())));
    }
    o
}

/// Límite del montón de JavaScript por proceso, en MiB (`SOLH_VISOR_HEAP_MIB`; por omisión 768, como el límite que tenía WebKit).
fn limite_heap_mib() -> u32 {
    std::env::var("SOLH_VISOR_HEAP_MIB")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n: &u32| (128..=8192).contains(n))
        .unwrap_or(768)
}

/// `SOLH_VISOR_ESCALA` (0,5 a 4), la misma variable del visor de WebKit.
pub fn escala() -> Option<f64> {
    std::env::var("SOLH_VISOR_ESCALA")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|z| (0.5..=4.0).contains(z))
}

/// Copia el diccionario de español que trae solh-cef a `<perfil>/Dictionaries/`, donde lo busca Chromium (si no está, lo bajaría de Google).
pub fn preparar_diccionarios(perfil: &Path) {
    let origen = dir_cef().join("Dictionaries");
    let Ok(lista) = std::fs::read_dir(&origen) else {
        return;
    };
    let destino = perfil.join("Dictionaries");
    for e in lista.flatten() {
        let d = destino.join(e.file_name());
        if !d.exists() {
            let _ = std::fs::create_dir_all(&destino);
            let _ = std::fs::copy(e.path(), &d);
        }
    }
}

wrap_v8_handler! {
    struct Enviar;

    impl V8Handler {
        fn execute(
            &self,
            _name: Option<&CefString>,
            _object: Option<&mut V8Value>,
            arguments: Option<&[Option<V8Value>]>,
            _retval: Option<&mut Option<V8Value>>,
            exception: Option<&mut CefString>,
        ) -> ::std::os::raw::c_int {
            let texto = |i: usize| {
                arguments.and_then(|a| a.get(i)).and_then(|v| v.as_ref()).filter(|v| v.is_string() != 0).map(|v| CefString::from(&v.string_value()).to_string())
            };
            // Por el error de `cef` 158 la excepción puede no lanzarse: `puente.js` valida los tipos antes de llamar.
            let (Some(canal), Some(datos)) = (texto(0), texto(1)) else {
                if let Some(e) = exception {
                    *e = texto_para_cef("__solhVisor(canal, datos): los dos tienen que ser texto");
                }
                return 1;
            };
            let Some(mut m) = process_message_create(Some(&cs(MENSAJE_PUENTE))) else { return 1 };
            if let Some(l) = m.argument_list() {
                l.set_string(0, Some(&cs(&canal)));
                l.set_string(1, Some(&cs(&datos)));
            }
            if let Some(f) = v8_context_get_current_context().and_then(|c| c.frame()) {
                f.send_process_message(ProcessId::BROWSER, Some(&mut m));
            }
            1
        }
    }
}

thread_local! {
    /// Proceso de dibujo: los navegadores marcados como shell al crearlos (`extra_info`).
    static SHELLS_AQUI: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
}

wrap_render_process_handler! {
    struct Dibujo;

    impl RenderProcessHandler {
        fn on_browser_created(&self, browser: Option<&mut Browser>, extra_info: Option<&mut DictionaryValue>) {
            let es_shell = extra_info.is_some_and(|d| d.bool(Some(&cs(MARCA_SHELL))) != 0);
            if let (true, Some(b)) = (es_shell, browser) {
                SHELLS_AQUI.with(|s| s.borrow_mut().push(b.identifier()));
            }
        }

        fn on_browser_destroyed(&self, browser: Option<&mut Browser>) {
            if let Some(b) = browser {
                let id = b.identifier();
                SHELLS_AQUI.with(|s| s.borrow_mut().retain(|x| *x != id));
            }
        }

        fn on_context_created(&self, browser: Option<&mut Browser>, frame: Option<&mut Frame>, context: Option<&mut V8Context>) {
            let (Some(b), Some(f), Some(c)) = (browser, frame, context) else { return };
            // Solo el marco principal del shell: ni las aplicaciones web, ni las pestañas, ni los iframes (decisión 3).
            let es_shell = SHELLS_AQUI.with(|s| s.borrow().contains(&b.identifier()));
            if !es_shell || f.is_main() == 0 {
                return;
            }
            let (Some(global), Some(mut funcion)) = (c.global(), v8_value_create_function(Some(&cs(FUNCION_PUENTE)), Some(&mut Enviar::new()))) else { return };
            global.set_value_bykey(
                Some(&cs(FUNCION_PUENTE)),
                Some(&mut funcion),
                V8Propertyattribute::from(sys::cef_v8_propertyattribute_t::V8_PROPERTY_ATTRIBUTE_READONLY),
            );
        }
    }
}

wrap_app! {
    struct Aplicacion {
        principal: Option<BrowserProcessHandler>,
    }

    impl App {
        fn on_before_command_line_processing(&self, process_type: Option<&CefString>, command_line: Option<&mut CommandLine>) {
            // Solo el proceso principal: Chromium pasa las opciones a los subprocesos que las necesitan.
            let principal = process_type.map(|t| t.to_string()).unwrap_or_default().is_empty();
            let (true, Some(l)) = (principal, command_line) else { return };
            for (nombre, valor) in opciones_chromium() {
                match valor {
                    Some(v) => l.append_switch_with_value(Some(&cs(nombre)), Some(&cs(&v))),
                    None => l.append_switch(Some(&cs(nombre))),
                }
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            self.principal.clone()
        }

        fn render_process_handler(&self) -> Option<RenderProcessHandler> {
            Some(Dibujo::new())
        }
    }
}

/// Si este proceso es un subproceso de CEF (`--type=…`), lo atiende y devuelve su código de salida. En el proceso principal devuelve `None`.
pub fn subproceso() -> Option<i32> {
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = args::Args::new();
    let mut app = Aplicacion::new(None);
    let codigo = execute_process(
        Some(args.as_main_args()),
        Some(&mut app),
        std::ptr::null_mut(),
    );
    (codigo >= 0).then_some(codigo)
}

/// Cómo arranca CEF un modo del visor.
pub struct Arranque {
    /// Carpeta raíz de perfiles y caché (`root_cache_path`). Los contextos de cada aplicación van debajo.
    pub datos: PathBuf,
    /// Caché del contexto global; vacío = en memoria (efímero).
    pub cache_global: Option<PathBuf>,
    /// Dibujo sin ventana (PDF).
    pub sin_ventana: bool,
    /// Color de fondo ARGB mientras carga una página.
    pub fondo: u32,
}

/// Inicia CEF con el manejador del proceso principal de un modo, corre el bucle hasta que el modo lo corte y lo apaga. Devuelve 0 o 1.
pub fn ejecutar(principal: BrowserProcessHandler, a: Arranque) -> i32 {
    let _ = std::fs::create_dir_all(&a.datos);
    preparar_diccionarios(&a.datos);
    let dir = dir_cef();
    let args = args::Args::new();
    let mut app = Aplicacion::new(Some(principal));
    let ajustes = Settings {
        no_sandbox: 0,
        windowless_rendering_enabled: a.sin_ventana as _,
        resources_dir_path: cs(&dir.to_string_lossy()),
        locales_dir_path: cs(&dir.join("locales").to_string_lossy()),
        root_cache_path: cs(&a.datos.to_string_lossy()),
        cache_path: cs(&a
            .cache_global
            .as_ref()
            .map(|c| c.to_string_lossy().into_owned())
            .unwrap_or_default()),
        persist_session_cookies: 1,
        locale: cs("es"),
        accept_language_list: cs("es-AR,es,en"),
        log_severity: if std::env::var_os("SOLH_VISOR_DEPURAR").is_some() {
            LogSeverity::WARNING
        } else {
            LogSeverity::DISABLE
        },
        remote_debugging_port: puerto_depuracion().map(i32::from).unwrap_or(0),
        background_color: a.fondo,
        ..Default::default()
    };
    if initialize(
        Some(args.as_main_args()),
        Some(&ajustes),
        Some(&mut app),
        std::ptr::null_mut(),
    ) != 1
    {
        eprintln!(
            "solh-visor: CEF no se pudo iniciar (¿está instalado solh-cef en {}?)",
            dir.display()
        );
        return 1;
    }
    run_message_loop();
    shutdown();
    0
}

/// Contexto de pedidos (perfil) propio con su caché en `carpeta`, o efímero (en memoria) con `None`. Solo en el hilo de interfaz.
#[allow(dead_code)]
pub fn contexto(carpeta: Option<&Path>) -> Option<RequestContext> {
    if let Some(c) = carpeta {
        let _ = std::fs::create_dir_all(c);
        preparar_diccionarios(c);
    }
    let ajustes = RequestContextSettings {
        cache_path: cs(&carpeta
            .map(|c| c.to_string_lossy().into_owned())
            .unwrap_or_default()),
        persist_session_cookies: carpeta.is_some() as _,
        accept_language_list: cs("es-AR,es,en"),
        ..Default::default()
    };
    let ctx = request_context_create_context(Some(&ajustes), None)?;
    activar_ortografia(&ctx);
    Some(ctx)
}

/// Lo que falta hacer cuando el contexto esté listo; se toma una sola vez.
type AlEstarListo = std::rc::Rc<RefCell<Option<Box<dyn FnOnce(RequestContext)>>>>;

wrap_request_context_handler! {
    struct ContextoListo {
        aviso: AlEstarListo,
    }

    impl RequestContextHandler {
        fn on_request_context_initialized(&self, request_context: Option<&mut RequestContext>) {
            let f = self.aviso.borrow_mut().take();
            if let (Some(f), Some(c)) = (f, request_context) {
                f(c.clone());
            }
        }
    }
}

/// Como [`contexto`], pero `listo` se llama (en el hilo de interfaz) cuando el perfil terminó de iniciarse: una vista (`browser_view_create`) creada antes con un
/// contexto en disco devuelve `None`. Devuelve `false` si no se pudo crear el contexto (y `listo` no se llama).
pub fn contexto_con_aviso(
    carpeta: Option<&Path>,
    listo: impl FnOnce(RequestContext) + 'static,
) -> bool {
    if let Some(c) = carpeta {
        let _ = std::fs::create_dir_all(c);
        preparar_diccionarios(c);
    }
    let ajustes = RequestContextSettings {
        cache_path: cs(&carpeta
            .map(|c| c.to_string_lossy().into_owned())
            .unwrap_or_default()),
        persist_session_cookies: carpeta.is_some() as _,
        accept_language_list: cs("es-AR,es,en"),
        ..Default::default()
    };
    let aviso: Box<dyn FnOnce(RequestContext)> = Box::new(listo);
    let mut manejador = ContextoListo::new(std::rc::Rc::new(RefCell::new(Some(aviso))));
    let Some(ctx) = request_context_create_context(Some(&ajustes), Some(&mut manejador)) else {
        return false;
    };
    activar_ortografia(&ctx);
    true
}

/// Ortografía en español en un contexto (solo en el hilo de interfaz). Con el idioma `es` alcanza con activarla (ver `medicion-cef.md`, problema 6).
pub fn activar_ortografia(ctx: &RequestContext) {
    let Some(mut si) = value_create() else { return };
    si.set_bool(1);
    let mut error = CefString::default();
    ctx.set_preference(
        Some(&cs("browser.enable_spellchecking")),
        Some(&mut si),
        Some(&mut error),
    );
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_pagina_tiene_su_proceso_salvo_que_se_pida_un_tope() {
        let o = opciones_chromium();
        let hay = |n: &str| o.iter().any(|(k, _)| *k == n);
        if std::env::var_os("SOLH_VISOR_PROCESOS").is_none() {
            assert!(hay("process-per-tab"));
            assert!(!hay("renderer-process-limit"));
        } else {
            assert!(!hay("process-per-tab"));
        }
    }
}
