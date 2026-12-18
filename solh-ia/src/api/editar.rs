//! El agente que escribe, desde el Editor (E5 de `docs/editar.md`):
//!
//! - `POST /api/ia/editar {"carpeta", "pedido"}` arranca en el motor un trabajo que propone cambios sin tocar el disco; el final
//!   trae la propuesta (`editar::servicio::en_motor`).
//! - `POST /api/ia/aplicar {"carpeta", "pedido", "modelo"?, "cambios", "aceptados"}` escribe solo los cambios aceptados (todos o
//!   ninguno: si un archivo cambió desde que se propuso, no se aplica nada) y guarda el pedido con lo aceptado y lo rechazado en
//!   `~/.local/share/solh-ia/ediciones/` (queda en el equipo; no se usa para entrenar). Con `aceptados` vacío solo se guarda (se rechazó todo).
use std::collections::HashSet;
use std::sync::Arc;

use serde_json::{json, Value};
use solh_complemento::http::{Peticion, Respuesta};

use super::revisar::carpeta_dentro;
use super::{arrancar, cuerpo, error, ok, texto, App};
use crate::editar::borrador::{self, Cambio};
use crate::editar::servicio::{self, Decision, Registro};
use crate::protocolo::Pedido;

const MAX_PEDIDO: usize = 4000;
const MAX_CAMBIOS: usize = 200;

pub(super) fn editar(p: &Peticion, app: &Arc<App>) -> Option<Respuesta> {
    let v = match cuerpo(p) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (carpeta, pedido) = match carpeta_y_pedido(&v, app) {
        Ok(cp) => cp,
        Err(r) => return r,
    };
    arrancar(app, "edicion", |id| Pedido::Editar {
        id,
        carpeta,
        pedido,
    })
}

pub(super) fn aplicar(p: &Peticion, app: &Arc<App>) -> Option<Respuesta> {
    let v = match cuerpo(p) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let (carpeta, pedido) = match carpeta_y_pedido(&v, app) {
        Ok(cp) => cp,
        Err(r) => return r,
    };
    let cambios: Vec<Cambio> = match serde_json::from_value(v["cambios"].clone()) {
        Ok(c) => c,
        Err(e) => return error(400, format!("«cambios» no válidos: {e}")),
    };
    let aceptados: HashSet<String> = match serde_json::from_value(v["aceptados"].clone()) {
        Ok(a) => a,
        Err(_) => return error(400, "«aceptados» tiene que ser una lista de rutas."),
    };
    let modelo = match &v["modelo"] {
        Value::Null => None,
        Value::String(m) if m.len() <= 200 => Some(m.clone()),
        _ => return error(400, "«modelo» no válido."),
    };
    if cambios.is_empty() || cambios.len() > MAX_CAMBIOS {
        return error(400, format!("Entre 1 y {MAX_CAMBIOS} cambios."));
    }
    let rutas: HashSet<&str> = cambios.iter().map(|c| c.ruta.as_str()).collect();
    if rutas.len() != cambios.len() {
        return error(400, "Hay dos cambios para el mismo archivo.");
    }
    if let Some(r) = aceptados.iter().find(|r| !rutas.contains(r.as_str())) {
        return error(400, format!("«{r}» no está entre los cambios propuestos."));
    }
    let elegidos: Vec<Cambio> = cambios
        .iter()
        .filter(|c| aceptados.contains(&c.ruta))
        .cloned()
        .collect();
    // borrador::aplicar vuelve a validar cada ruta y que el archivo siga como al proponerse: lo que manda la interfaz no se cree
    if !elegidos.is_empty() {
        if let Err(e) = borrador::aplicar(std::path::Path::new(&carpeta), &elegidos) {
            return error(409, e);
        }
    }
    let registro = Registro {
        fecha: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
        carpeta,
        pedido,
        modelo,
        cambios: cambios
            .into_iter()
            .map(|c| Decision {
                aceptado: aceptados.contains(&c.ruta),
                cambio: c,
            })
            .collect(),
    };
    // si no se puede guardar el registro, lo aplicado igual quedó: se avisa sin fallar
    let (id, aviso) = match servicio::guardar(&app.ediciones, &registro) {
        Ok(id) => (Some(id), None),
        Err(e) => (None, Some(e)),
    };
    ok(json!({"aplicados": elegidos.len(), "registro": id, "aviso": aviso}))
}

fn carpeta_y_pedido(v: &Value, app: &App) -> Result<(String, String), Option<Respuesta>> {
    let carpeta = carpeta_dentro(&app.casa, texto(v, "carpeta")?).map_err(|e| error(400, e))?;
    let pedido = texto(v, "pedido")?.trim();
    if pedido.is_empty() || pedido.chars().count() > MAX_PEDIDO {
        return Err(error(
            400,
            format!("El pedido tiene que tener entre 1 y {MAX_PEDIDO} caracteres."),
        ));
    }
    Ok((carpeta, pedido.to_owned()))
}
