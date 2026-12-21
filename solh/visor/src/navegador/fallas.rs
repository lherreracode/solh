//! Las páginas de error: por qué falló una carga o cayó el proceso y la página que se muestra en su lugar.
use super::*;

/// Por qué falló la carga, o `None` si no es una falla que el usuario deba ver: navegación cancelada (otra la reemplazó, una descarga o una dirección descartada por la
/// política). Los códigos son los de `net::Error` de Chromium.
pub(super) fn falla_de_codigo(codigo: i32, texto: &str) -> Option<Falla> {
    Some(match codigo {
        -3 | -20 => return None,
        -105 => {
            if hay_red() {
                Falla::SinSitio
            } else {
                Falla::SinConexion
            }
        }
        -106 | -21 | -109 | -149 | -138 => Falla::SinConexion,
        -7 | -118 => Falla::Tiempo,
        -102 => Falla::Rechazada,
        -219..=-200 => Falla::Certificado(motivos_certificado(codigo)),
        _ => Falla::Otra(texto.to_string()),
    })
}

/// Los motivos de un certificado rechazado, para la página de error.
pub(super) fn motivos_certificado(codigo: i32) -> Vec<&'static str> {
    let (motivo, nombre) = match codigo {
        -200 => ("El certificado es de otro sitio", "NET::ERR_CERT_COMMON_NAME_INVALID"),
        -201 => (
            "El certificado del sitio venció o todavía no es válido. Si el sitio es tuyo, renová el certificado; si no, avisale a quien lo administra (y revisá que la fecha del equipo esté bien)",
            "NET::ERR_CERT_DATE_INVALID",
        ),
        -202 => ("No lo emitió una autoridad reconocida", "NET::ERR_CERT_AUTHORITY_INVALID"),
        -206 => ("El certificado fue revocado", "NET::ERR_CERT_REVOKED"),
        -208 | -212 => ("El certificado usa un cifrado inseguro", "NET::ERR_CERT_WEAK_SIGNATURE_ALGORITHM"),
        _ => ("El certificado no es válido", "NET::ERR_CERT_INVALID"),
    };
    vec![motivo, nombre]
}

/// ¿Alguna interfaz de red (no la local) está activa?
pub(super) fn hay_red() -> bool {
    std::fs::read_dir("/sys/class/net").is_ok_and(|d| {
        d.flatten().any(|e| {
            e.file_name() != "lo"
                && std::fs::read_to_string(e.path().join("operstate"))
                    .is_ok_and(|s| s.trim() == "up")
        })
    })
}

/// Una URL `data:` con `html` (porcentaje-codificado: solo quedan los caracteres no reservados).
pub(super) fn url_de_datos(html: &str) -> String {
    let mut s = String::from("data:text/html;charset=utf-8,");
    for b in html.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Si la página no carga, una página de error de SOLH en su lugar (la de Chromium es un texto suelto). La barra de direcciones conserva la dirección que falló.
pub(super) fn mostrar_falla(f: &Frame, falla: &Falla, url: &str) {
    f.load_url(Some(&cs(&url_de_datos(&paginas::pagina(falla, url)))));
    if let Some(id) = f.browser().and_then(|b| id_de(&b)) {
        if con_pestana(&id, |e| e.url = url.to_string()) {
            emitir_estado(&id);
        }
    }
}

pub(crate) fn fallo_de_carga(f: &Frame, codigo: i32, url: &str, texto: &str) {
    if url.starts_with("data:") {
        return;
    }
    if let Some(falla) = falla_de_codigo(codigo, texto) {
        mostrar_falla(f, &falla, url);
    }
}
