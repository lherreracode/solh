//! `solh-visor --imprimir-pdf ENTRADA.html SALIDA.pdf`: genera el PDF del HTML de Oficina con CEF, sin ventana ni pantalla virtual.
//!
//! Un navegador sin ventana (dibujo fuera de pantalla) con contexto efímero carga el HTML; al terminar la carga del marco principal se llama a
//! `PrintToPDF` (A4 o el papel que declare el documento, con fondos y sin márgenes propios: los define la regla `@page` del HTML) y se cierra todo.
use crate::motor::{self, cs, Arranque};
use cef::*;
use std::cell::{Cell, RefCell};
use std::ffi::OsString;

/// Plazo total, igual que el exportador de WebKitGTK.
const PLAZO_MS: i64 = 55_000;
/// Papel A4 en milímetros: el de Oficina cuando el documento no declara otro.
const A4_MM: (f64, f64) = (210.0, 297.0);
const MM_POR_PULGADA: f64 = 25.4;

/// El papel que declara el documento (`<meta name="solh-papel" content="ANCHO ALTO">`, en milímetros).
fn papel(html: &str) -> Option<(f64, f64)> {
    let (_, resto) = html.split_once(r#"<meta name="solh-papel" content=""#)?;
    let (dimensiones, _) = resto.split_once('"')?;
    let (ancho, alto) = dimensiones.split_once(' ')?;
    let (ancho, alto) = (ancho.parse::<f64>().ok()?, alto.parse::<f64>().ok()?);
    (ancho.is_finite() && alto.is_finite() && ancho > 0.0 && alto > 0.0).then_some((ancho, alto))
}

/// Un documento como dirección `data:` (el HTML no tiene base: no lee archivos locales, como `load_html` sin base en WebKit).
fn url_de(html: &str) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(html.len() * 4 / 3 + 40);
    s.push_str("data:text/html;charset=utf-8;base64,");
    for trozo in html.as_bytes().chunks(3) {
        let n = trozo
            .iter()
            .enumerate()
            .fold(0u32, |a, (i, b)| a | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= trozo.len() {
                s.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

struct Trabajo {
    salida: String,
    papel: (f64, f64),
}

thread_local! {
    static TRABAJO: RefCell<Option<Trabajo>> = const { RefCell::new(None) };
    static NAVEGADOR: RefCell<Option<Browser>> = const { RefCell::new(None) };
    /// 0 = bien; 1 = falló. `None` mientras corre.
    static CODIGO: Cell<Option<i32>> = const { Cell::new(None) };
    static IMPRIMIENDO: Cell<bool> = const { Cell::new(false) };
}

/// Termina con ese código: cierra el navegador (si no, `shutdown()` espera) y el cierre corta el bucle.
fn terminar(codigo: i32, mensaje: Option<&str>) {
    if CODIGO.with(|c| c.get()).is_some() {
        return;
    }
    CODIGO.with(|c| c.set(Some(codigo)));
    if let Some(m) = mensaje {
        eprintln!("{m}");
    }
    match NAVEGADOR
        .with(|n| n.borrow().clone())
        .and_then(|b| b.host())
    {
        Some(host) => host.close_browser(1),
        None => quit_message_loop(),
    }
}

wrap_pdf_print_callback! {
    struct PdfListo;

    impl PdfPrintCallback {
        fn on_pdf_print_finished(&self, _ruta: Option<&CefString>, ok: ::std::os::raw::c_int) {
            if ok == 1 {
                terminar(0, None);
            } else {
                terminar(1, Some("No se pudo imprimir con CEF: la impresión falló"));
            }
        }
    }
}

fn imprimir(navegador: &Browser) {
    motor::registrar("carga terminada");
    if IMPRIMIENDO.with(|i| i.replace(true)) {
        return;
    }
    let Some((salida, (ancho, alto))) =
        TRABAJO.with(|t| t.borrow().as_ref().map(|t| (t.salida.clone(), t.papel)))
    else {
        return;
    };
    let ajustes = PdfPrintSettings {
        print_background: 1,
        paper_width: ancho / MM_POR_PULGADA,
        paper_height: alto / MM_POR_PULGADA,
        // El documento define sus márgenes con `@page`.
        margin_type: PdfPrintMarginType::NONE,
        prefer_css_page_size: 1,
        ..Default::default()
    };
    match navegador.host() {
        Some(host) => host.print_to_pdf(
            Some(&cs(&salida)),
            Some(&ajustes),
            Some(&mut PdfListo::new()),
        ),
        None => terminar(
            1,
            Some("No se pudo imprimir con CEF: el navegador no está disponible"),
        ),
    }
}

wrap_render_handler! {
    struct Dibujo;

    impl RenderHandler {
        fn view_rect(&self, _browser: Option<&mut Browser>, rect: Option<&mut Rect>) {
            // A 96 ppp: el ancho de un A4 en píxeles de CSS; el papel real lo da `PrintToPDF`.
            if let Some(r) = rect {
                *r = Rect { x: 0, y: 0, width: 794, height: 1123 };
            }
        }

        fn on_paint(&self, _browser: Option<&mut Browser>, _type_: PaintElementType, _dirty_rects: Option<&[Rect]>, _buffer: *const u8, _width: ::std::os::raw::c_int, _height: ::std::os::raw::c_int) {}
    }
}

wrap_load_handler! {
    struct Carga;

    impl LoadHandler {
        fn on_loading_state_change(&self, browser: Option<&mut Browser>, is_loading: ::std::os::raw::c_int, _can_go_back: ::std::os::raw::c_int, _can_go_forward: ::std::os::raw::c_int) {
            if let (0, Some(b)) = (is_loading, browser) {
                imprimir(b);
            }
        }

        fn on_load_error(&self, _browser: Option<&mut Browser>, frame: Option<&mut Frame>, _error_code: Errorcode, error_text: Option<&CefString>, _failed_url: Option<&CefString>) {
            if frame.is_some_and(|f| f.is_main() != 0) {
                let t = error_text.map(|t| t.to_string()).unwrap_or_default();
                terminar(1, Some(&format!("No se pudo imprimir con CEF: no cargó el documento ({t})")));
            }
        }
    }
}

wrap_life_span_handler! {
    struct Vida;

    impl LifeSpanHandler {
        fn on_after_created(&self, browser: Option<&mut Browser>) {
            motor::registrar("navegador creado");
            NAVEGADOR.with(|n| *n.borrow_mut() = browser.cloned());
        }

        fn on_before_close(&self, _browser: Option<&mut Browser>) {
            NAVEGADOR.with(|n| *n.borrow_mut() = None);
            quit_message_loop();
        }
    }
}

wrap_client! {
    struct Cliente;

    impl Client {
        fn render_handler(&self) -> Option<RenderHandler> {
            Some(Dibujo::new())
        }

        fn load_handler(&self) -> Option<LoadHandler> {
            Some(Carga::new())
        }

        fn life_span_handler(&self) -> Option<LifeSpanHandler> {
            Some(Vida::new())
        }
    }
}

wrap_task! {
    struct Plazo;

    impl Task {
        fn execute(&self) {
            terminar(1, Some("Se agotó el plazo de impresión"));
        }
    }
}

wrap_browser_process_handler! {
    struct Principal;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            motor::registrar("contexto iniciado");
            let html_url = URL.with(|u| u.borrow().clone());
            let ventana = WindowInfo {
                windowless_rendering_enabled: 1,
                runtime_style: RuntimeStyle::ALLOY,
                ..Default::default()
            };
            let mut contexto = motor::contexto(None);
            let creado = browser_host_create_browser(
                Some(&ventana),
                Some(&mut Cliente::new()),
                Some(&cs(&html_url)),
                Some(&BrowserSettings::default()),
                None,
                contexto.as_mut(),
            );
            if creado != 1 {
                terminar(1, Some("No se pudo crear el navegador de CEF"));
                return;
            }
            post_delayed_task(ThreadId::UI, Some(&mut Plazo::new()), PLAZO_MS);
        }
    }
}

thread_local! {
    static URL: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn ejecutar(args: &[OsString]) -> i32 {
    let [entrada, salida] = args else {
        eprintln!("Uso: solh-visor --imprimir-pdf ENTRADA.html SALIDA.pdf");
        return 2;
    };
    let html = match std::fs::read_to_string(entrada) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("No se pudo imprimir con CEF: {e}");
            return 1;
        }
    };
    let papel = papel(&html).unwrap_or(A4_MM);
    let Some(salida) = salida.to_str().map(str::to_owned) else {
        eprintln!("No se pudo imprimir con CEF: la ruta de salida no es UTF-8");
        return 1;
    };
    TRABAJO.with(|t| *t.borrow_mut() = Some(Trabajo { salida, papel }));
    URL.with(|u| *u.borrow_mut() = url_de(&html));
    // Carpeta de datos propia y desechable: este modo no deja perfil ni caché.
    let datos = std::env::temp_dir().join(format!("solh-visor-pdf-{}", std::process::id()));
    let r = motor::ejecutar(
        Principal::new(),
        Arranque {
            datos: datos.clone(),
            cache_global: None,
            sin_ventana: true,
            fondo: 0xFFFF_FFFF,
        },
    );
    let _ = std::fs::remove_dir_all(&datos);
    if r != 0 {
        return r;
    }
    CODIGO.with(|c| c.get()).unwrap_or(1)
}

