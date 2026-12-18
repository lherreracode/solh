//! Huella del certificado de cada router. Los routers usan certificados autofirmados, que no se pueden validar contra una autoridad: se recuerda el
//! de la primera conexión y después solo se acepta ese.
use std::fs;
use std::path::PathBuf;

use serde_json::{Map, Value};

use super::routeros::RosError;

/// SHA-256 del certificado en hexadecimal, como lo muestra RouterOS en `/certificate print detail`.
pub(super) fn de(der: &[u8]) -> String {
    openssl::sha::sha256(der)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn ruta() -> Result<PathBuf, RosError> {
    let config = solh_complemento::entorno::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| solh_complemento::entorno::casa().map(|c| c.join(".config")));
    Ok(config
        .ok_or_else(|| RosError("No se encontró la carpeta de configuración".into()))?
        .join("solh/winbox-huellas.json"))
}

/// Si el archivo existe y no se puede leer, es un error: seguir como si no hubiera huellas aceptaría cualquier certificado.
fn todas() -> Result<Map<String, Value>, RosError> {
    let ruta = ruta()?;
    let danado = |e: String| {
        RosError(format!(
            "No se pudieron leer los certificados guardados en {} ({e})",
            ruta.display()
        ))
    };
    match fs::read(&ruta) {
        Ok(datos) => serde_json::from_slice(&datos).map_err(|e| danado(e.to_string())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(danado(e.to_string())),
    }
}

pub(super) fn leer(host: &str) -> Result<Option<String>, RosError> {
    match todas()?.get(&host.to_ascii_lowercase()) {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .map(|h| Some(h.to_owned()))
            .ok_or_else(|| RosError("El certificado guardado de este router no es válido".into())),
    }
}

pub(super) fn guardar(host: &str, huella: &str) -> Result<(), RosError> {
    let mut m = todas()?;
    m.insert(host.to_ascii_lowercase(), Value::String(huella.to_owned()));
    solh_complemento::seguridad::escribir_privado(&ruta()?, Value::Object(m).to_string().as_bytes())
        .map_err(RosError)
}
