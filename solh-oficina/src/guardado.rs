//! Escritura segura. `guardar_atomico` reemplaza un archivo escribiendo antes a un temporal de la misma carpeta (con `fsync`) y renombrando:
//! si algo falla o se corta la luz, queda el original o queda el nuevo, nunca uno a medias. `guardar_copia` nunca pisa nada.
use crate::R;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Momento del guardado, para que las pruebas puedan simular un corte en el medio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fase {
    TemporalEscrito,
}

fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

fn temporal_junto_a(destino: &Path) -> PathBuf {
    let nombre = destino
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let azar = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    destino.with_file_name(format!(".{nombre}.solh-{}-{azar}.tmp", std::process::id()))
}

fn sincronizar_carpeta(destino: &Path) {
    if let Some(d) = destino
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .or(Some(Path::new(".")))
    {
        if let Ok(f) = File::open(d) {
            let _ = f.sync_all();
        }
    }
}

/// Reemplaza `destino` por `datos` de forma atómica. Conserva los permisos del archivo anterior. `gancho` se llama con el temporal ya
/// escrito y antes de renombrar; si devuelve error, el temporal se borra y el original queda intacto.
pub fn guardar_atomico(
    destino: &Path,
    datos: &[u8],
    gancho: Option<&dyn Fn(Fase) -> R<()>>,
) -> R<()> {
    if fs::symlink_metadata(destino).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("No se guarda sobre un enlace simbólico.".into());
    }
    let temporal = temporal_junto_a(destino);
    let r = (|| -> R<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporal)
            .map_err(e)?;
        f.write_all(datos).map_err(e)?;
        f.sync_all().map_err(e)?;
        if let Ok(m) = fs::metadata(destino) {
            fs::set_permissions(
                &temporal,
                fs::Permissions::from_mode(m.permissions().mode() & 0o7777),
            )
            .map_err(e)?;
        }
        if let Some(g) = gancho {
            g(Fase::TemporalEscrito)?;
        }
        fs::rename(&temporal, destino).map_err(e)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&temporal);
    } else {
        sincronizar_carpeta(destino);
    }
    r
}

/// Guarda `datos` como un archivo nuevo. Falla si ya existe (o si es un enlace): nunca se pisa nada.
pub fn guardar_copia(destino: &Path, datos: &[u8]) -> R<()> {
    let temporal = temporal_junto_a(destino);
    let r = (|| -> R<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&temporal)
            .map_err(e)?;
        f.write_all(datos).map_err(e)?;
        f.sync_all().map_err(e)?;
        // El enlace físico falla si el destino existe: es la comprobación y la publicación en un solo paso.
        fs::hard_link(&temporal, destino).map_err(|x| {
            if x.kind() == std::io::ErrorKind::AlreadyExists {
                "Ya existe un archivo con ese nombre.".to_string()
            } else {
                x.to_string()
            }
        })
    })();
    let _ = fs::remove_file(&temporal);
    if r.is_ok() {
        sincronizar_carpeta(destino);
    }
    r
}

/// Marca de versión de un archivo (modificación en nanosegundos y tamaño) para detectar cambios hechos por otros programas.
pub fn version(ruta: &Path) -> R<String> {
    let m = fs::metadata(ruta).map_err(e)?;
    Ok(format!(
        "{}-{}",
        m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128,
        m.len()
    ))
}

