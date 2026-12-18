//! Política compartida de escritura de Archivos, Editor y Oficina.
use crate::editor::{dentro_de_casa, error_io, nombre_valido};
use crate::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) const SIN_PERMISO: &str =
    "Solo se puede modificar la carpeta personal y las unidades montadas por tu usuario.";

/// La carpeta que Equipos enlazados comparte (`~/Compartido` es un enlace a ella). Está fuera de la carpeta personal: se la permite por su ruta
/// exacta, y nada más de `/srv/solh-compartido` (ni la carpeta misma, que no se puede borrar ni renombrar desde Archivos: eso exige poder
/// escribir en su padre).
pub(crate) const CARPETA_COMPARTIDA: &str = "/srv/solh-compartido/Compartido";

/// Recibe una ruta canónica. Los llamadores comprueban el padre antes de modificar una entrada.
pub(crate) fn escribible(ruta: &Path) -> bool {
    if dentro_de_casa(ruta) || ruta.starts_with(CARPETA_COMPARTIDA) {
        return true;
    }
    let Ok(usuario) = std::env::var("USER") else {
        return false;
    };
    if !nombre_valido(&usuario) {
        return false;
    }
    fs::read_to_string("/proc/self/mountinfo")
        .is_ok_and(|montajes| en_unidad(ruta, &usuario, &montajes))
}

fn en_unidad(ruta: &Path, usuario: &str, montajes: &str) -> bool {
    let puntos = [
        Path::new("/media").join(usuario),
        Path::new("/run/media").join(usuario),
    ];
    montajes
        .lines()
        .filter_map(punto_de_montaje)
        .any(|montaje| {
            let montaje = Path::new(&montaje);
            puntos
                .iter()
                .any(|padre| montaje != padre && montaje.starts_with(padre))
                && ruta.starts_with(montaje)
        })
}

/// Devuelve el quinto campo de una línea de mountinfo con los escapes del kernel resueltos.
pub(crate) fn punto_de_montaje(linea: &str) -> Option<String> {
    let campo = linea.split_whitespace().nth(4)?;
    Some(
        campo
            .replace("\\040", " ")
            .replace("\\011", "\t")
            .replace("\\012", "\n")
            .replace("\\134", "\\"),
    )
}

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

