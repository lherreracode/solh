//! Imprimir desde una página o un PDF. En Linux, CEF no habla con las impresoras: genera el PDF del trabajo y le pide a la aplicación que lo
//! entregue (`CefPrintHandler`). Sin este manejador, «Imprimir» falla con «Error de impresión» aunque CUPS esté bien. Aquí se entrega a CUPS con `lp`.
//!
//! Las ventanas de SOLH son de estilo Alloy, sin vista previa, y no hay diálogo de GTK: se pregunta con uno del escritorio. CEF llama a
//! `on_print_dialog` → se tapan las vistas web y se manda `solh:imprimir` `{pedido}` → el shell (dialogo-imprimir.js) contesta por el canal
//! `imprimir` con `{pedido, opciones}` (`opciones: null` cancela) → [`mensaje`] lo valida, se guarda para `lp` y se le responde a CEF.
//! Además, motor.rs desactiva `EnableOopPrintDrivers`: con la impresión en un proceso aparte, el manejador no sirve y el trabajo falla.
use crate::motor::{cs, registrar};
use crate::vistas;
use cef::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::fs::File;
use std::process::{Command, Stdio};

/// Puntos por pulgada y papel A4 en esas unidades, con el margen que las impresoras no alcanzan a dibujar (unos 4 mm).
const PPP: i32 = 300;
const A4: (i32, i32) = (2480, 3508);
const MARGEN: i32 = 50;
/// CEF se cae si los ajustes no traen un nombre de impresora. Es solo un rótulo: a `lp` le llega la elegida en el diálogo.
const NOMBRE: &str = "predeterminada";

/// Lo elegido en el diálogo.
#[derive(Clone, Debug, Default, PartialEq)]
struct Opciones {
    /// Vacía: la predeterminada de CUPS.
    impresora: String,
    copias: u64,
    /// Vacías: todas. Como las entiende CUPS: `1-3,5`.
    paginas: String,
    /// Vacías: lo que diga la cola.
    caras: String,
    grises: bool,
}

const CARAS: [&str; 4] = [
    "",
    "one-sided",
    "two-sided-long-edge",
    "two-sided-short-edge",
];
const MAX_COPIAS: u64 = 99;

thread_local! {
    static PENDIENTE: RefCell<Option<(u32, PrintDialogCallback)>> = const { RefCell::new(None) };
    static SIGUIENTE: Cell<u32> = const { Cell::new(0) };
    static OPCIONES: RefCell<Opciones> = RefCell::new(Opciones::default());
}

/// Páginas como `2`, `1-3` o `1-3,5,8-9`, con cada tramo creciente y desde la 1.
fn paginas_validas(t: &str) -> bool {
    let numero = |n: &str| {
        n.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| n.parse::<u32>().ok())
            .flatten()
            .filter(|n| *n > 0)
    };
    t.is_empty()
        || t.split(',').all(|tramo| match tramo.split_once('-') {
            Some((a, b)) => matches!((numero(a), numero(b)), (Some(a), Some(b)) if a <= b),
            None => numero(tramo).is_some(),
        })
}

/// La respuesta del shell, comprobada: cualquier cosa rara es un «no imprimir».
fn opciones(datos: &Value) -> Option<Opciones> {
    let o = datos.get("opciones")?.as_object()?;
    let texto = |k: &str| o.get(k).and_then(Value::as_str);
    let r = Opciones {
        impresora: texto("impresora")?.to_string(),
        copias: o
            .get("copias")?
            .as_u64()
            .filter(|n| (1..=MAX_COPIAS).contains(n))?,
        paginas: texto("paginas")?.to_string(),
        caras: texto("caras")?.to_string(),
        grises: o.get("grises")?.as_bool()?,
    };
    (solh_comun::impresoras::nombre_valido(&r.impresora)
        && paginas_validas(&r.paginas)
        && CARAS.contains(&r.caras.as_str()))
    .then_some(r)
}

fn poner_ajustes(ajustes: &PrintSettings) {
    let hoja = Size {
        width: A4.0,
        height: A4.1,
    };
    let area = Rect {
        x: MARGEN,
        y: MARGEN,
        width: A4.0 - 2 * MARGEN,
        height: A4.1 - 2 * MARGEN,
    };
    ajustes.set_device_name(Some(&cs(NOMBRE)));
    ajustes.set_dpi(PPP);
    ajustes.set_printer_printable_area(Some(&hoja), Some(&area), 1);
}

/// Los argumentos de `lp` (el PDF le llega por la entrada estándar).
fn argumentos(o: &Opciones, titulo: &str) -> Vec<String> {
    let mut a = Vec::new();
    let mut opcion = |k: &str, v: String| a.extend([k.to_string(), v]);
    if !o.impresora.is_empty() {
        opcion("-d", o.impresora.clone());
    }
    if !titulo.is_empty() {
        opcion("-t", titulo.to_string());
    }
    if o.copias > 1 {
        opcion("-n", o.copias.to_string());
        opcion("-o", "collate=true".into());
    }
    if !o.paginas.is_empty() {
        opcion("-o", format!("page-ranges={}", o.paginas));
    }
    if !o.caras.is_empty() {
        opcion("-o", format!("sides={}", o.caras));
    }
    if o.grises {
        opcion("-o", "print-color-mode=monochrome".into());
    }
    a
}

/// Manda el PDF a CUPS. `lp` solo lo deja en la cola: responde enseguida, y CEF borra el archivo recién después.
fn entregar(pdf: &str, titulo: &str) -> Result<(), String> {
    let archivo = File::open(pdf).map_err(|e| format!("no se pudo abrir el PDF: {e}"))?;
    let estado = Command::new("lp")
        .args(OPCIONES.with(|o| argumentos(&o.borrow(), titulo)))
        .stdin(Stdio::from(archivo))
        .stdout(Stdio::null())
        .status()
        .map_err(|e| format!("no se pudo ejecutar lp: {e}"))?;
    if estado.success() {
        Ok(())
    } else {
        Err(format!("lp no aceptó el trabajo ({estado})"))
    }
}

/// El shell contestó (canal `imprimir`).
pub fn mensaje(texto: &str) {
    let Ok(datos) = serde_json::from_str::<Value>(texto) else {
        registrar("imprimir: respuesta que no es JSON");
        return;
    };
    let pedido = datos.get("pedido").and_then(Value::as_u64);
    let Some((_, c)) = PENDIENTE.with(|p| {
        let mut p = p.borrow_mut();
        if p.as_ref()
            .is_some_and(|(n, _)| pedido == Some(u64::from(*n)))
        {
            p.take()
        } else {
            None
        }
    }) else {
        return;
    };
    vistas::destapar_todas();
    let (Some(o), Some(mut ajustes)) = (opciones(&datos), print_settings_create()) else {
        c.cancel();
        return;
    };
    OPCIONES.with(|x| *x.borrow_mut() = o);
    ajustes.set_copies(1);
    poner_ajustes(&ajustes);
    c.cont(Some(&mut ajustes));
}

/// ¿Hay un diálogo de impresión esperando la respuesta del shell?
pub fn hay_pendiente() -> bool {
    PENDIENTE.with(|p| p.borrow().is_some())
}

/// El shell volvió a empezar (o hay otro pedido): el diálogo anterior ya no existe.
pub fn cancelar_todos() {
    if let Some((_, c)) = PENDIENTE.with(|p| p.borrow_mut().take()) {
        c.cancel();
        vistas::destapar_todas();
    }
}

wrap_print_handler! {
    pub struct Impresion;

    impl PrintHandler {
        fn on_print_settings(&self, _browser: Option<&mut Browser>, settings: Option<&mut PrintSettings>, _get_defaults: ::std::os::raw::c_int) {
            if let Some(s) = settings {
                poner_ajustes(s);
            }
        }

        /// El «diálogo del sistema» lo dibuja el shell. Sin shell no hay a quién preguntar: no se imprime.
        fn on_print_dialog(&self, _browser: Option<&mut Browser>, _has_selection: ::std::os::raw::c_int, callback: Option<&mut PrintDialogCallback>) -> ::std::os::raw::c_int {
            let Some(c) = callback else { return 0 };
            if !vistas::hay_shell() {
                return 0;
            }
            cancelar_todos();
            let pedido = SIGUIENTE.with(|s| {
                s.set(s.get().wrapping_add(1));
                s.get()
            });
            // La respuesta llega después, por `mensaje`: CEF se cae si se le responde dentro de esta misma llamada.
            PENDIENTE.with(|p| *p.borrow_mut() = Some((pedido, c.clone())));
            vistas::tapar_todas();
            vistas::evento("imprimir", &json!({ "pedido": pedido }), false);
            1
        }

        fn on_print_job(&self, _browser: Option<&mut Browser>, document_name: Option<&CefString>, pdf_file_path: Option<&CefString>, callback: Option<&mut PrintJobCallback>) -> ::std::os::raw::c_int {
            let (Some(pdf), Some(c)) = (pdf_file_path, callback) else { return 0 };
            let titulo = document_name.map(CefString::to_string).unwrap_or_default();
            match entregar(&pdf.to_string(), &titulo) {
                Ok(()) => {
                    c.cont();
                    1
                }
                Err(e) => {
                    eprintln!("solh-visor: no se pudo imprimir: {e}");
                    0
                }
            }
        }

        fn pdf_paper_size(&self, _browser: Option<&mut Browser>, device_units_per_inch: ::std::os::raw::c_int) -> Size {
            Size { width: A4.0 * device_units_per_inch / PPP, height: A4.1 * device_units_per_inch / PPP }
        }
    }
}

