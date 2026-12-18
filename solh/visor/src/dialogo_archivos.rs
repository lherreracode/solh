//! File chooser for pages (`<input type="file">`, «Save as…», folder pickers): instead of CEF's default dialog (GTK on Linux), the shell shows its own picker.
//!
//! Flow: CEF calls `on_file_dialog` (see `Dialogos` in `vistas.rs`) → [`pedir`] keeps the callback under a request number, covers the web views (they are
//! drawn above the shell and would hide its dialog) and sends the event `solh:archivos` `{tipo: "elegir", pedido, modo, titulo, nombre, filtros}` → the shell
//! answers through the `archivos` bridge channel with `{pedido, rutas}` (`rutas: null` cancels) → [`mensaje`] validates it and calls the callback.
//! Without a shell (an `--archivo-local` window) there is nobody to ask, so the dialog is cancelled.

use crate::motor::registrar;
use crate::vistas;
use cef::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// What the page asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Modo {
    Abrir,
    AbrirVarios,
    Carpeta,
    Guardar,
}

impl Modo {
    fn de_cef(m: FileDialogMode) -> Modo {
        if m == FileDialogMode::OPEN_MULTIPLE {
            Modo::AbrirVarios
        } else if m == FileDialogMode::OPEN_FOLDER {
            Modo::Carpeta
        } else if m == FileDialogMode::SAVE {
            Modo::Guardar
        } else {
            Modo::Abrir
        }
    }

    fn nombre(self) -> &'static str {
        match self {
            Modo::Abrir => "abrir",
            Modo::AbrirVarios => "abrir-varios",
            Modo::Carpeta => "carpeta",
            Modo::Guardar => "guardar",
        }
    }
}

/// One file type the page accepts: description and extensions (lower case, with the leading dot).
#[derive(Debug, PartialEq)]
pub(crate) struct Filtro {
    pub descripcion: String,
    pub extensiones: Vec<String>,
}

struct Pendiente {
    cb: FileDialogCallback,
    modo: Modo,
}

thread_local! {
    static PENDIENTES: RefCell<HashMap<u32, Pendiente>> = RefCell::new(HashMap::new());
    static SIGUIENTE: Cell<u32> = const { Cell::new(0) };
}

/// Most paths accepted in one answer (`<input multiple>`).
const MAX_RUTAS: usize = 500;

/// CEF asks for a file chooser. Always handled here (never CEF's GTK dialog): the callback is answered later by [`mensaje`], or cancelled right away when
/// there is no shell to show the picker.
pub fn pedir(
    modo: FileDialogMode,
    titulo: &str,
    ruta_sugerida: &str,
    filtros_cef: &[String],
    extensiones: &[String],
    descripciones: &[String],
    cb: FileDialogCallback,
) {
    if !vistas::hay_shell() {
        cb.cancel();
        return;
    }
    let modo = Modo::de_cef(modo);
    let pedido = SIGUIENTE.with(|s| {
        let n = s.get().wrapping_add(1);
        s.set(n);
        n
    });
    PENDIENTES.with(|p| p.borrow_mut().insert(pedido, Pendiente { cb, modo }));
    vistas::tapar_todas();
    vistas::evento(
        "archivos",
        &solicitud(
            pedido,
            modo,
            titulo,
            ruta_sugerida,
            &filtros(filtros_cef, extensiones, descripciones),
        ),
        false,
    );
}

/// The shell answered (bridge channel `archivos`). Anything malformed or unknown is ignored; an invalid path list cancels the dialog.
pub fn mensaje(texto: &str) {
    let Ok(datos) = serde_json::from_str::<Value>(texto) else {
        registrar("archivos: respuesta que no es JSON");
        return;
    };
    let Some(pedido) = datos
        .get("pedido")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
    else {
        return;
    };
    let Some(p) = PENDIENTES.with(|p| p.borrow_mut().remove(&pedido)) else {
        return;
    };
    match rutas_validas(&datos, p.modo) {
        Some(rutas) => {
            let mut lista = CefStringList::new();
            for r in &rutas {
                lista.append(r);
            }
            p.cb.cont(Some(&mut lista));
        }
        None => p.cb.cancel(),
    }
    if PENDIENTES.with(|p| p.borrow().is_empty()) {
        vistas::destapar_todas();
    }
}

/// Is a picker waiting for the shell's answer?
pub fn hay_pendientes() -> bool {
    PENDIENTES.with(|p| !p.borrow().is_empty())
}

/// The shell starts again (boot or F5): it forgot its open pickers, so every pending dialog is cancelled.
pub fn cancelar_todos() {
    let pendientes: Vec<Pendiente> =
        PENDIENTES.with(|p| p.borrow_mut().drain().map(|(_, v)| v).collect());
    for p in pendientes {
        p.cb.cancel();
    }
    vistas::destapar_todas();
}

/// The event sent to the shell. Only the file name of the suggested path is passed on: the folder is the shell's choice.
pub(crate) fn solicitud(
    pedido: u32,
    modo: Modo,
    titulo: &str,
    ruta_sugerida: &str,
    filtros: &[Filtro],
) -> Value {
    let nombre = (modo == Modo::Guardar && !ruta_sugerida.trim().is_empty())
        .then(|| vistas::nombre_seguro(ruta_sugerida));
    json!({
        "tipo": "elegir",
        "pedido": pedido,
        "modo": modo.nombre(),
        "titulo": titulo.chars().take(200).collect::<String>(),
        "nombre": nombre,
        "filtros": filtros.iter().map(|f| json!({"descripcion": f.descripcion, "extensiones": f.extensiones})).collect::<Vec<_>>(),
    })
}

/// File types from CEF's three parallel lists: an extension filter (`.dbp`) is used as is; a MIME type (`image/*`) uses its expansion
/// (`.png;.jpg;…`) and description. A MIME type without a known expansion is left out (the shell can always show every file).
pub(crate) fn filtros(
    filtros: &[String],
    extensiones: &[String],
    descripciones: &[String],
) -> Vec<Filtro> {
    let es_extension = |e: &str| {
        e.len() > 1
            && e.len() <= 32
            && e.starts_with('.')
            && e[1..]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+-_.".contains(c))
    };
    filtros
        .iter()
        .enumerate()
        .filter_map(|(i, filtro)| {
            let filtro = filtro.trim().to_lowercase();
            let mut exts: Vec<String> = extensiones
                .get(i)
                .map(|e| {
                    e.split(';')
                        .map(|x| x.trim().to_lowercase())
                        .filter(|x| es_extension(x))
                        .collect()
                })
                .unwrap_or_default();
            if exts.is_empty() && es_extension(&filtro) {
                exts.push(filtro.clone());
            }
            exts.dedup();
            if exts.is_empty() {
                return None;
            }
            let descripcion = descripciones
                .get(i)
                .map(|d| d.trim())
                .filter(|d| !d.is_empty())
                .map_or_else(|| exts.join(", "), str::to_owned);
            Some(Filtro {
                descripcion: descripcion.chars().take(100).collect(),
                extensiones: exts,
            })
        })
        .collect()
}

/// Paths of the answer, if they fit the mode: absolute, without NUL or `..` components, one path (several only for `AbrirVarios`).
/// `None` (cancel) for `rutas: null`, an empty list or anything invalid.
pub(crate) fn rutas_validas(datos: &Value, modo: Modo) -> Option<Vec<String>> {
    let rutas: Vec<String> = datos
        .get("rutas")?
        .as_array()?
        .iter()
        .map(|r| r.as_str().map(str::to_owned))
        .collect::<Option<_>>()?;
    let maximo = if modo == Modo::AbrirVarios {
        MAX_RUTAS
    } else {
        1
    };
    let valida = |r: &str| {
        r.starts_with('/')
            && !r.contains('\0')
            && !r.split('/').any(|c| c == "..")
            && r.len() <= 4096
    };
    (!rutas.is_empty() && rutas.len() <= maximo && rutas.iter().all(|r| valida(r))).then_some(rutas)
}

