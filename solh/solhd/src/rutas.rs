//! Política compartida de escritura de Archivos, Editor y Oficina.
use crate::editor::{error_io, nombre_valido};
use crate::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const SIN_PERMISO: &str =
    "Solo se puede modificar la carpeta personal y las unidades montadas por tu usuario.";

pub(crate) use solh_base::rutas::{escribible, punto_de_montaje, CARPETA_COMPARTIDA};

/// Resuelve el padre de una entrada, aunque el archivo todavía no exista.
pub(crate) fn destino_escritura(ruta: &str) -> Result<(PathBuf, String), Error> {
    if ruta.is_empty() || !ruta.starts_with('/') || ruta.contains('\0') {
        return Err(Error::Http(400, "La ruta debe ser absoluta.".into()));
    }
    let p = Path::new(ruta);
    let nombre = p
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| nombre_valido(n))
        .ok_or(Error::Http(400, "Nombre no válido.".into()))?;
    let padre = p
        .parent()
        .ok_or(Error::Http(400, "Ruta no válida.".to_string()))?;
    let padre = fs::canonicalize(padre).map_err(|e| error_io(&e, "abrir la carpeta"))?;
    if !escribible(&padre) {
        return Err(Error::Http(403, SIN_PERMISO.into()));
    }
    Ok((padre, nombre.into()))
}
