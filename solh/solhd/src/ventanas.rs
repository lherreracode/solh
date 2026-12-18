//! Ventanas nativas para el selector de Alt+Tab del shell (`shell/alternador.js`).
//!
//! Las aplicaciones de SOLH son ventanas **dentro** del escritorio (HTML en `solh-visor`); las nativas (los programas sueltos) las
//! maneja labwc. Alt+Tab de labwc avisa al visor (`solh-visor --alt-tab`) y el shell muestra un único selector con las dos clases de
//! ventanas. Para eso necesita:
//!   - `GET  /api/ventanas`             las ventanas nativas abiertas (todas las que administra labwc menos la del propio escritorio).
//!   - `POST /api/ventanas/activar?id=` trae al frente una de esas ventanas. Solo acepta una ventana que esté en la lista: no activa cualquier cosa.
use crate::error::{Error, FalloAdaptador, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::servidor_x::X;
use crate::{origen_valido, respuesta_valor};
use serde_json::{json, Value};

/// `app_id` de la ventana del escritorio (solh-visor): no se lista, el shell ya conoce sus propias ventanas. labwc además la oculta de las listas de ventanas
/// con su regla `skipTaskbar`.
const CLASE_ESCRITORIO: &str = "ar.com.solh.Escritorio";

pub(crate) fn rutas(p: &Peticion, puerto: u16, x: &X) -> Option<Respuesta> {
    match (p.ruta.as_str(), p.metodo.as_str()) {
        ("/api/ventanas", "GET") => Some(respuesta_valor(lista(x))),
        ("/api/ventanas/activar", "POST") => {
            if !p
                .cabecera("origin")
                .is_some_and(|o| origen_valido(o, puerto))
            {
                return Some(Respuesta::error(403, "Origen no permitido"));
            }
            let id = match id_pedido(p) {
                Ok(id) => id,
                Err(e) => return Some(respuesta_valor(Err(e))),
            };
            Some(respuesta_valor(activar(id, x)))
        }
        ("/api/ventanas" | "/api/ventanas/activar", _) => {
            Some(Respuesta::error(405, "Método no permitido"))
        }
        _ => None,
    }
}

fn id_pedido(p: &Peticion) -> Result<u32, Error> {
    p.param("id")
        .and_then(|v| v.parse::<u32>().ok())
        .filter(|id| *id != 0)
        .ok_or(Error::Http(400, "Ventana inválida.".into()))
}

fn no_disponible(m: FalloAdaptador) -> Error {
    Error::Http(503, m.to_string())
}

/// ¿La ventana es la del escritorio (no se lista ni se activa desde aquí)?
fn es_escritorio(clase: Option<&(String, String)>) -> bool {
    clase.is_some_and(|(i, k)| i == CLASE_ESCRITORIO || k == CLASE_ESCRITORIO)
}

fn lista(x: &X) -> Resultado {
    let (ventanas, activa) = x.ventanas().map_err(no_disponible)?;
    let salida: Vec<Value> = ventanas
        .into_iter()
        .filter(|v| !es_escritorio(v.clase.as_ref()))
        .map(|v| {
            let (instancia, clase) = v.clase.unwrap_or_default();
            let titulo = v
                .titulo
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| {
                    if clase.is_empty() {
                        instancia.clone()
                    } else {
                        clase.clone()
                    }
                });
            json!({"id": v.id, "titulo": titulo, "clase": clase, "activa": Some(v.id) == activa})
        })
        .collect();
    Ok(json!({"ventanas": salida, "simulado": x.simulado()}))
}

fn activar(id: u32, x: &X) -> Resultado {
    let (ventanas, _) = x.ventanas().map_err(no_disponible)?;
    if !ventanas
        .iter()
        .any(|v| v.id == id && !es_escritorio(v.clase.as_ref()))
    {
        return Err(Error::Http(404, "Esa ventana ya no está abierta.".into()));
    }
    x.activar(id).map_err(|m| Error::Http(500, m.to_string()))?;
    Ok(json!({"estado": "activada", "simulado": x.simulado()}))
}

