use crate::http::{Peticion, Respuesta};

/// `arranque_listo`: dónde escribir la marca que espera la pantalla de arranque (`None` en simulado o fuera de la sesión).
pub(crate) fn rutas(p: &Peticion, arranque_listo: Option<&std::path::Path>) -> Option<Respuesta> {
    match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/ping") => Some(Respuesta::json(
            200,
            serde_json::json!({"ok": true}).to_string(),
        )),
        ("GET", "/api/calculadora") => Some(
            match crate::calculadora::calcular(
                p.param("expresion").unwrap_or(""),
                p.param("angulo") == Some("grados"),
            ) {
                Ok(valor) => {
                    Respuesta::json(200, serde_json::json!({"resultado": valor}).to_string())
                }
                Err(mensaje) => Respuesta::error(400, mensaje),
            },
        ),
        ("GET", "/api/sistema") => Some(Respuesta::json(
            200,
            crate::sistema::instantanea().to_string(),
        )),
        ("POST", "/api/arranque/listo") => Some(match arranque_listo {
            Some(ruta) => match std::fs::write(ruta, b"listo\n") {
                Ok(()) => crate::respuesta_valor(Ok(serde_json::json!({"ok":true}))),
                Err(e) => Respuesta::error(500, &e.to_string()),
            },
            None => crate::respuesta_valor(Ok(serde_json::json!({"ok":true}))),
        }),
        _ => None,
    }
}

