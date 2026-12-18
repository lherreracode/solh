//! `POST /api/navegador/abrir[?url=]`: pide al escritorio que abra el Navegador SOLH (una ventana del shell) y, si se da, una dirección en una pestaña nueva.
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::ordenes::{Orden, Sistema};
use crate::{origen_valido, respuesta_valor};
use serde_json::json;

pub(crate) fn rutas(p: &Peticion, puerto: u16, sis: &Sistema) -> Option<Respuesta> {
    if p.ruta != "/api/navegador/abrir" {
        return None;
    }
    if p.metodo != "POST" {
        return Some(Respuesta::error(405, "Método no permitido"));
    }
    if !p
        .cabecera("origin")
        .is_some_and(|o| origen_valido(o, puerto))
    {
        return Some(Respuesta::error(403, "Origen no permitido"));
    }
    Some(respuesta_valor(abrir(p, sis)))
}

fn app(valor: &str) -> Result<&str, Error> {
    (valor == "navegador")
        .then_some(valor)
        .ok_or(Error::Http(400, "Aplicación web desconocida.".into()))
}

fn fallo(error: String) -> Error {
    Error::Http(503, error)
}

/// Dirección opcional que se entrega al navegador: la regla es la de `solh_comun::url_externa` (la misma que valida `solh-sesion`): solo `http`/`https`, ASCII visible sin usuario ni
/// contraseña y de tamaño acotado. Empieza por el esquema, así que no puede tomarse por una opción de línea de órdenes; se pasa como argumento de proceso, nunca por una shell.
use solh_comun::url_externa::es_valida as url_valida;

fn url_pedida(p: &Peticion) -> Result<Option<String>, Error> {
    match p.param("url") {
        None | Some("") => Ok(None),
        Some(u) if url_valida(u) => Ok(Some(u.to_string())),
        Some(_) => Err(Error::Http(
            400,
            "Solo se abren direcciones http o https sin usuario ni contraseña.".into(),
        )),
    }
}

/// `solh-sesion navegador APP [URL]`: le pasa el pedido al visor por el socket de la sesión, que se nombra por su `WAYLAND_DISPLAY`: sin él (también en simulado) no hay
/// a quién pedírselo.
fn orden(app: &str, url: Option<&str>) -> Result<Orden, Error> {
    if crate::entorno::var("WAYLAND_DISPLAY").is_none_or(|v| v.is_empty()) {
        return Err(fallo("No hay una sesión gráfica Wayland.".into()));
    }
    let bin = crate::entorno::var("SOLH_BIN").unwrap_or_else(|| "/usr/local/bin".into());
    Ok(Orden::nueva(format!("{bin}/solh-sesion"))
        .arg("navegador")
        .arg(app)
        .args(url))
}

fn lanzado(e: crate::ordenes::Fallo) -> Error {
    fallo(format!(
        "No se pudo iniciar el Navegador SOLH: {}",
        e.texto("solh-sesion")
    ))
}

/// El navegador es una ventana del shell: se le pide al escritorio (por `solh-sesion navegador`, que habla con el visor) que lo abra y, si se da, la dirección.
pub fn abrir(p: &Peticion, sis: &Sistema) -> Resultado {
    let url = url_pedida(p)?;
    let nombre = app(p.param("app").unwrap_or("navegador"))?;
    sis.soltar(&orden(nombre, url.as_deref())?)
        .map_err(lanzado)?;
    Ok(json!({"estado": "abierta", "simulado": sis.simulado()}))
}

