//! Sustitución de fuentes de documentos por las que trae la imagen de SOLH.
//!
//! El nombre original se conserva siempre como primera opción (no se reescribe el DOCX); si no está instalado, Chromium usa el
//! sustituto de la lista. La imagen de referencia trae DejaVu Sans/Serif/Mono y Nimbus Sans/Roman/Mono PS (URW), sin Arial,
//! Calibri, Times New Roman ni Courier New. Los sustitutos Nimbus son compatibles en métricas con Arial/Times/Courier; DejaVu
//! cubre Calibri y las genéricas. Esta tabla debe coincidir con `profiles/kiosk/shell/fuentes-oficina.js` para que la pantalla
//! y el PDF usen exactamente la misma pila.

/// Pila por omisión del contenido: la misma en el editor y en la página impresa.
pub const BASE: &str = "\"DejaVu Serif\",serif";

/// Devuelve un valor CSS `font-family`: la fuente pedida, un sustituto instalado y la genérica.
pub fn pila(familia: &str) -> String {
    let f = familia.trim();
    if f.is_empty() {
        return BASE.to_string();
    }
    let (sustituto, generico) = match f.to_ascii_lowercase().as_str() {
        "arial" | "helvetica" | "helvetica neue" | "liberation sans" | "nimbus sans"
        | "nimbus sans narrow" | "ms sans serif" => ("Nimbus Sans", "sans-serif"),
        "times new roman" | "times" | "liberation serif" | "nimbus roman" => {
            ("Nimbus Roman", "serif")
        }
        "courier new" | "courier" | "liberation mono" | "nimbus mono ps" => {
            ("Nimbus Mono PS", "monospace")
        }
        "consolas" | "dejavu sans mono" => ("DejaVu Sans Mono", "monospace"),
        "calibri" | "carlito" | "segoe ui" | "tahoma" | "verdana" | "dejavu sans" => {
            ("DejaVu Sans", "sans-serif")
        }
        "cambria" | "georgia" | "bookman" | "urw bookman" | "dejavu serif" => {
            ("DejaVu Serif", "serif")
        }
        _ => ("DejaVu Serif", "serif"),
    };
    if f.eq_ignore_ascii_case(sustituto) {
        format!("\"{f}\",{generico}")
    } else {
        format!("\"{f}\",\"{sustituto}\",{generico}")
    }
}

