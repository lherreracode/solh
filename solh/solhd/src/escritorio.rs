//! Adaptador de las capturas del escritorio.
use crate::error::{Error, Resultado};

pub fn captura(modo: &str, cuerpo: &[u8], x: &crate::servidor_x::X) -> Resultado {
    let datos = crate::simulacion::cuerpo(cuerpo)?;
    crate::captura::hacer(modo, &datos, x.as_ref()).map_err(|e| Error::Http(400, e.to_string()))
}

pub(crate) fn rutas(
    p: &crate::http::Peticion,
    x: &crate::servidor_x::X,
) -> Option<crate::http::Respuesta> {
    use crate::http::Respuesta;
    use crate::respuesta_valor;
    match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/capturas/carpeta") => Some(respuesta_valor(
            crate::captura::carpeta_capturas()
                .map(|carpeta| serde_json::json!({"carpeta": carpeta}))
                .map_err(|e| Error::Http(400, e.to_string())),
        )),
        ("POST", "/api/capturas") => {
            let modo = p.param("modo").unwrap_or("");
            if !matches!(modo, "pantalla" | "ventana" | "region") {
                return Some(Respuesta::error(400, "Modo de captura no válido."));
            }
            Some(respuesta_valor(captura(modo, &p.cuerpo, x)))
        }
        ("GET", "/api/grabacion") => Some(respuesta_valor(Ok(crate::grabacion::estado()))),
        ("POST", "/api/grabacion/iniciar") => Some(respuesta_valor(
            crate::simulacion::cuerpo(&p.cuerpo)
                .and_then(|datos| crate::grabacion::iniciar(&datos, x.as_ref())),
        )),
        ("POST", "/api/grabacion/detener") => Some(respuesta_valor(crate::grabacion::detener())),
        _ => None,
    }
}

