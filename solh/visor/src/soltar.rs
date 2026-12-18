//! Files dragged from the shell (Files app) onto a web view (WhatsApp, Teams, a Vista web tab of the Editor).
//!
//! The shell's drag is its own (pointer events, not a native drag) and the views are native views drawn above the shell, so they get nothing by themselves.
//! CEF's `drag_target_*` calls would be the way in, but they only work with windowless rendering, which these views do not use. So the page gets the drop
//! the way a page sees one: the files are read here and handed to the page's JavaScript as `File` objects inside a `DataTransfer`, with `dragenter`,
//! `dragover` and `drop` events at the drop point (WhatsApp Web and Teams take them as attachments). While dragging, a small badge drawn inside the page
//! follows the cursor, since the shell's own drag badge is hidden under the view.

use crate::motor::{self, registrar};
use cef::{Browser, ImplBrowser, ImplBrowserHost};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};

/// Most bytes handed to a page in one drop: the files travel inside the injected script (as base64).
pub(crate) const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// Id of the badge element inside the page.
const ID_INDICADOR: &str = "__solh_arrastre";

/// Hands `rutas` to the page as a drop at (`x`, `y`) (view pixels; `escala` is the view's zoom factor). Returns the names of the files left out
/// (over [`MAX_BYTES`] or unreadable), for the shell to tell the user.
pub fn entregar(b: &Browser, rutas: &[PathBuf], x: f64, y: f64, escala: f64) -> Vec<String> {
    let escala = if escala.is_finite() && escala > 0.0 {
        escala
    } else {
        1.0
    };
    // Preferred route: a native drag of the real files through Chromium's own drag events (trusted, with real `File`s), which pages like Teams and
    // WhatsApp Web accept. Only regular files: a named pipe would block, a folder is not a file.
    let (regulares, no_regulares): (Vec<PathBuf>, Vec<PathBuf>) = rutas
        .iter()
        .cloned()
        .partition(|r| std::fs::metadata(r).is_ok_and(|m| m.is_file()));
    if !regulares.is_empty() && soltar_nativo(b, &regulares, x / escala, y / escala) {
        return no_regulares.iter().map(|r| nombre(r)).collect();
    }
    // Fallback (DevTools refused the message): the page gets synthetic events with the files read here.
    let tamanos: Vec<(PathBuf, Option<u64>)> = rutas
        .iter()
        // Only regular files: reading a named pipe would block the UI thread.
        .map(|r| {
            let tamano = std::fs::metadata(r).ok().filter(|m| m.is_file());
            (r.clone(), tamano.map(|m| m.len()))
        })
        .collect();
    let (caben, mut omitidos) = repartir(&tamanos, MAX_BYTES);
    let mut archivos = Vec::new();
    for r in caben {
        match std::fs::read(&r) {
            Ok(datos) => archivos.push((nombre(&r), tipo_mime(&r), base64(&datos))),
            Err(e) => {
                registrar(format!("soltar: no se pudo leer {}: {e}", r.display()));
                omitidos.push(nombre(&r));
            }
        }
    }
    motor::ejecutar_js(
        b,
        &if archivos.is_empty() {
            JS_SIN_INDICADOR.to_owned()
        } else {
            js_soltar(&archivos, x / escala, y / escala)
        },
    );
    omitidos
}

/// Moves (or creates) the drag badge inside the page.
pub fn indicador(b: &Browser, x: f64, y: f64, n: u64, escala: f64) {
    let escala = if escala.is_finite() && escala > 0.0 {
        escala
    } else {
        1.0
    };
    motor::ejecutar_js(b, &js_indicador(x / escala, y / escala, n));
}

/// Removes the drag badge (the drag left the view or ended).
pub fn sin_indicador(b: &Browser) {
    motor::ejecutar_js(b, JS_SIN_INDICADOR);
}

fn nombre(r: &Path) -> String {
    r.file_name().map_or_else(
        || "archivo".to_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Splits the files (in order) into those that fit in `maximo` bytes together and the names of the rest (too big, or size unknown).
pub(crate) fn repartir(
    archivos: &[(PathBuf, Option<u64>)],
    maximo: u64,
) -> (Vec<PathBuf>, Vec<String>) {
    let (mut caben, mut omitidos, mut total) = (Vec::new(), Vec::new(), 0u64);
    for (r, tam) in archivos {
        match tam {
            Some(t) if total.saturating_add(*t) <= maximo => {
                total += t;
                caben.push(r.clone());
            }
            _ => omitidos.push(nombre(r)),
        }
    }
    (caben, omitidos)
}

/// MIME type by extension: pages decide by it whether a file is a photo, a video or a document.
pub(crate) fn tipo_mime(r: &Path) -> &'static str {
    let ext = r
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "heic" => "image/heic",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" => "video/x-msvideo",
        "3gp" => "video/3gpp",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "opus" => "audio/opus",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "csv" => "text/csv",
        "json" => "application/json",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        _ => "application/octet-stream",
    }
}

/// Ids of the DevTools messages this module sends (the range is its own: capture messages use small ids).
static PROXIMO_ID: AtomicI32 = AtomicI32::new(2_000_000);

/// `Input.dispatchDragEvent` message: `tipo` is `dragEnter`, `dragOver` or `drop`; (`x`, `y`) in CSS pixels of the page; `rutas` are the dragged files.
pub(crate) fn mensaje_arrastre(tipo: &str, id: i32, x: f64, y: f64, rutas: &[String]) -> String {
    json!({
        "id": id,
        "method": "Input.dispatchDragEvent",
        // dragOperationsMask: copy (1) | link (2) | move (16), like a file manager's drag. With copy alone, a page that asks for `move` or `link` in
        // `dragover` (`dataTransfer.dropEffect`) never gets the `drop`. The files are only read here, never moved or deleted, whatever the page asks.
        "params": {"type": tipo, "x": x, "y": y, "data": {"items": [], "files": rutas, "dragOperationsMask": 19}},
    })
    .to_string()
}

fn enviar_arrastre(b: &Browser, tipo: &str, x: f64, y: f64, rutas: &[String]) -> bool {
    let id = PROXIMO_ID.fetch_add(1, Ordering::Relaxed);
    let mensaje = mensaje_arrastre(tipo, id, x, y, rutas);
    b.host()
        .is_some_and(|h| h.send_dev_tools_message(Some(mensaje.as_bytes())) != 0)
}

/// Native drop: `dragEnter` and `dragOver` now, and after a moment (the page shows its drop zone) `dragOver` and `drop`. False if DevTools refused the first message.
fn soltar_nativo(b: &Browser, rutas: &[PathBuf], x: f64, y: f64) -> bool {
    let rutas: Vec<String> = rutas
        .iter()
        .map(|r| r.to_string_lossy().into_owned())
        .collect();
    motor::ejecutar_js(b, JS_SIN_INDICADOR);
    if !enviar_arrastre(b, "dragEnter", x, y, &rutas) {
        return false;
    }
    enviar_arrastre(b, "dragOver", x, y, &rutas);
    let b = b.clone();
    crate::vistas::en_ui_despues(250, move || {
        enviar_arrastre(&b, "dragOver", x, y, &rutas);
        if !enviar_arrastre(&b, "drop", x, y, &rutas) {
            registrar("soltar: DevTools no aceptó el drop");
        }
    });
    true
}

/// Standard base64 (RFC 4648, with padding).
pub(crate) fn base64(datos: &[u8]) -> String {
    const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(datos.len().div_ceil(3) * 4);
    for trozo in datos.chunks(3) {
        let n = (u32::from(trozo[0]) << 16)
            | (u32::from(*trozo.get(1).unwrap_or(&0)) << 8)
            | u32::from(*trozo.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= trozo.len() {
                s.push(ALFABETO[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

const JS_SIN_INDICADOR: &str = "document.getElementById('__solh_arrastre')?.remove();";

/// Page script for the drop: builds the files, removes the badge and fires `dragenter`/`dragover` at the point, then (after the page had time to show
/// its drop zone) `dragover`/`drop` on whatever is there now. Names and types go as JSON string literals: data, never code.
pub(crate) fn js_soltar(archivos: &[(String, &str, String)], x: f64, y: f64) -> String {
    let lista =
        serde_json::Value::Array(archivos.iter().map(|(n, t, d)| json!([n, t, d])).collect())
            .to_string();
    format!(
        "(async () => {{ {JS_SIN_INDICADOR}
  const x = {x:.1}, y = {y:.1};
  const dt = new DataTransfer();
  for (const [n, t, d] of {lista}) {{
    const bin = atob(d); const u = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) u[i] = bin.charCodeAt(i);
    dt.items.add(new File([u], n, {{ type: t }}));
  }}
  const lanzar = (tipo, el) => el.dispatchEvent(new DragEvent(tipo, {{ bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, dataTransfer: dt }}));
  const primero = document.elementFromPoint(x, y) || document.body;
  lanzar('dragenter', primero); lanzar('dragover', primero);
  await new Promise(r => setTimeout(r, 250));
  const destino = document.elementFromPoint(x, y) || primero;
  if (destino !== primero) lanzar('dragenter', destino);
  lanzar('dragover', destino); lanzar('drop', destino);
}})();"
    )
}

/// Page script for the drag badge: a fixed element (in a closed shadow root, so the page's styles do not reach it) that ignores the pointer.
pub(crate) fn js_indicador(x: f64, y: f64, n: u64) -> String {
    let texto = serde_json::Value::String(if n == 1 {
        "1 archivo".to_owned()
    } else {
        format!("{n} archivos")
    })
    .to_string();
    format!(
        "(() => {{
  let el = document.getElementById('{ID_INDICADOR}');
  if (!el) {{
    el = document.createElement('div'); el.id = '{ID_INDICADOR}'; el.setAttribute('aria-hidden', 'true');
    el.style.cssText = 'position:fixed;left:0;top:0;z-index:2147483647;pointer-events:none;';
    const s = el.attachShadow({{ mode: 'closed' }});
    const p = document.createElement('div');
    p.style.cssText = 'padding:6px 10px;border-radius:10px;background:#1c2838;color:#fff;font:600 13px system-ui,sans-serif;box-shadow:0 6px 18px #0006;white-space:nowrap;';
    s.append(p); el.__solhTexto = p;
    (document.body || document.documentElement).append(el);
  }}
  el.__solhTexto.textContent = {texto};
  el.style.transform = 'translate({x:.1}px, {y:.1}px) translate(14px, 14px)';
}})();"
    )
}

