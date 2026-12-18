//! `POST /api/ia/revisar {"carpeta", "base"?, "agente"?}` (R3 y R5 de `docs/revisar.md`): valida la carpeta, la base y la opción
//! del agente, y arranca la revisión en el motor.
use std::sync::Arc;

use serde_json::Value;
use solh_complemento::http::{Peticion, Respuesta};

use super::{arrancar, cuerpo, error, texto, App};
use crate::protocolo::Pedido;

/// Revisión de código de solo lectura (R3 de `docs/revisar.md`): `{"carpeta", "base"?}`. La carpeta tiene que estar dentro de la
/// casa del usuario; el motor junta los cambios con git (sin ejecutar nada del repo) y los revisa con el modelo cargado.
pub(super) fn revisar(p: &Peticion, app: &Arc<App>) -> Option<Respuesta> {
    let v = match cuerpo(p) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let carpeta = match texto(&v, "carpeta") {
        Ok(c) => c,
        Err(r) => return r,
    };
    let carpeta = match carpeta_dentro(&app.casa, carpeta) {
        Ok(c) => c,
        Err(e) => return error(400, e),
    };
    // R5: con el agente (contexto del repo, análisis y herramientas); más lento
    let agente = match &v["agente"] {
        Value::Null => false,
        Value::Bool(b) => *b,
        _ => return error(400, "«agente» tiene que ser true o false."),
    };
    let base = match &v["base"] {
        Value::Null => None,
        Value::String(b) if b.trim().is_empty() => None,
        Value::String(b) if base_valida(b) => Some(b.clone()),
        _ => {
            return error(
                400,
                "«base» tiene que ser una referencia de git (rama, etiqueta o commit).",
            )
        }
    };
    arrancar(app, "revision", |id| Pedido::Revisar {
        id,
        carpeta,
        base,
        contexto: None,
        respuesta: None,
        agente,
    })
}

/// `carpeta` resuelta (sin `..` ni enlaces), si es una carpeta dentro de `casa`.
pub(super) fn carpeta_dentro(casa: &std::path::Path, carpeta: &str) -> Result<String, String> {
    let ruta = std::path::Path::new(carpeta);
    if !ruta.is_absolute() {
        return Err("La carpeta tiene que ser una ruta absoluta.".into());
    }
    let real = ruta
        .canonicalize()
        .map_err(|_| format!("No existe la carpeta {carpeta}."))?;
    let casa = casa.canonicalize().unwrap_or_else(|_| casa.to_path_buf());
    if !real.is_dir() || !real.starts_with(&casa) {
        return Err("Solo se usan carpetas que estén dentro de tu carpeta personal.".into());
    }
    real.into_os_string()
        .into_string()
        .map_err(|_| "La ruta de la carpeta no es UTF-8.".into())
}

/// Una referencia de git razonable: sin opciones (`-x`), espacios ni caracteres de control. `recolectar` igual la verifica con git.
fn base_valida(b: &str) -> bool {
    b.len() <= 200 && !b.starts_with('-') && b.chars().all(|c| c.is_ascii_graphic() && c != '\\')
}
