//! Captura de la página completa de una vista (la del Editor o una pestaña del Navegador): lo puro, sin CEF.
//!
//! La captura se hace con dos mensajes de DevTools: `Page.getLayoutMetrics` (cuánto mide la página entera) y `Page.captureScreenshot` con ese recorte. La respuesta trae
//! el PNG en base64: aquí se decodifica sin dependencias nuevas y se arma el nombre del archivo.
#![cfg_attr(not(feature = "gui"), allow(dead_code))]

use serde_json::{json, Value};

/// Alto máximo que se captura. Más allá, las texturas de la GPU no alcanzan y Chromium devuelve un error o una imagen en negro: la página se recorta y se avisa.
pub const ALTO_MAXIMO: f64 = 16384.0;
/// Ancho máximo, por la misma razón.
pub const ANCHO_MAXIMO: f64 = 16384.0;

/// El mensaje que pide las medidas de la página.
pub fn pedir_medidas(id: i32) -> String {
    json!({"id": id, "method": "Page.getLayoutMetrics"}).to_string()
}

/// El mensaje que pide el PNG de toda la página (`captureBeyondViewport`: sin mover el scroll ni redimensionar la vista).
pub fn pedir_captura(id: i32, ancho: f64, alto: f64) -> String {
    json!({
        "id": id,
        "method": "Page.captureScreenshot",
        "params": {
            "format": "png",
            "fromSurface": true,
            "captureBeyondViewport": true,
            "clip": {"x": 0, "y": 0, "width": ancho, "height": alto, "scale": 1}
        }
    })
    .to_string()
}

/// Lo que respondió Chromium a un mensaje nuestro: el `id` y, si hubo error, su texto.
pub struct Respuesta {
    pub id: i32,
    pub resultado: Result<Value, String>,
}

/// Interpreta un mensaje de DevTools. Los eventos (sin `id`) y lo que no es JSON devuelven `None`.
pub fn interpretar(bytes: &[u8]) -> Option<Respuesta> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let id = i32::try_from(v.get("id")?.as_i64()?).ok()?;
    let resultado = match v.get("error") {
        Some(e) => Err(e
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("error de DevTools")
            .to_owned()),
        None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
    };
    Some(Respuesta { id, resultado })
}

/// Medidas de la página entera, en píxeles CSS, ya limitadas a lo que se puede capturar. El segundo valor es `true` si hubo que recortar.
pub fn medidas(resultado: &Value) -> Option<(f64, f64, bool)> {
    let tam = resultado
        .get("cssContentSize")
        .or_else(|| resultado.get("contentSize"))?;
    let (ancho, alto) = (tam.get("width")?.as_f64()?, tam.get("height")?.as_f64()?);
    if !(ancho.is_finite() && alto.is_finite()) || ancho < 1.0 || alto < 1.0 {
        return None;
    }
    let (a, h) = (ancho.ceil().min(ANCHO_MAXIMO), alto.ceil().min(ALTO_MAXIMO));
    Some((a, h, a < ancho.ceil() || h < alto.ceil()))
}

/// El PNG de la respuesta de `Page.captureScreenshot`.
pub fn png(resultado: &Value) -> Option<Vec<u8>> {
    let bytes = base64(resultado.get("data")?.as_str()?)?;
    bytes.starts_with(b"\x89PNG\r\n\x1a\n").then_some(bytes)
}

/// Decodifica base64 estándar (con o sin relleno `=`). Cualquier otro carácter es un error.
pub fn base64(texto: &str) -> Option<Vec<u8>> {
    let datos = texto.trim_end_matches('=').as_bytes();
    if datos.len() % 4 == 1 {
        return None;
    }
    let mut salida = Vec::with_capacity(datos.len() / 4 * 3 + 3);
    let (mut acumulado, mut bits) = (0u32, 0u32);
    for &c in datos {
        let valor = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acumulado = (acumulado << 6) | u32::from(valor);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            salida.push((acumulado >> bits) as u8);
            acumulado &= (1 << bits) - 1;
        }
    }
    Some(salida)
}

/// `captura-<sitio>-AAAAMMDD-HHMMSS.png`. El sitio sale del host de la dirección y se limpia: nada que pueda salirse de la carpeta.
pub fn nombre(direccion: &str, fecha_hora: &str) -> String {
    let host: String = url::Url::parse(direccion)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    if host.is_empty() {
        format!("captura-{fecha_hora}.png")
    } else {
        format!("captura-{host}-{fecha_hora}.png")
    }
}

