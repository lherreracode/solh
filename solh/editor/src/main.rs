//! solh-editor: la parte «pesada» del Editor de SOLH como programa aparte, para poder instalarlo (o no) desde la Tienda.
//!
//! Leer, guardar y buscar archivos sigue siendo del núcleo (`solhd`, que lo comparte con Archivos, Oficina y el visor de medios). Este servicio lleva
//! lo propio del Editor: **Git** (`/api/git/*`), los **servidores de lenguaje** (`/api/lsp/*`), el **mapa de código** y la **vigilancia de carpetas**
//! (`/api/editor/mapa` y `/api/editor/vigilar`). `solhd` le pasa esas rutas por un socket Unix privado (ver `solh-complemento`).
mod ajustes;
mod editor;
mod git;
mod lsp;
mod mapa;
mod vigilancia;

use std::sync::Arc;
use std::time::Duration;

pub use solh_complemento::{bloquear, entorno, error, http, respuesta_valor};

pub mod archivos {
    use crate::error::Error;
    use std::io::ErrorKind;
    use std::path::PathBuf;

    /// Ruta absoluta y canónica; falla con un mensaje claro si no existe o no se puede abrir.
    pub fn normalizar(ruta: &str) -> Result<PathBuf, Error> {
        if ruta.is_empty() || !ruta.starts_with('/') || ruta.contains('\0') {
            return Err(Error::Http(400, "La ruta debe ser absoluta.".into()));
        }
        std::fs::canonicalize(ruta).map_err(|e| match e.kind() {
            ErrorKind::NotFound => Error::Http(404, "No existe esa carpeta.".into()),
            ErrorKind::PermissionDenied => Error::Http(403, "Sin permiso para entrar.".into()),
            _ => Error::Http(400, format!("No se pudo abrir: {}", e)),
        })
    }
}

fn main() {
    solh_complemento::servicio::principal(
        "editor",
        env!("CARGO_PKG_VERSION"),
        Duration::from_secs(900),
        Arc::new(|p, ctx: &solh_complemento::servicio::Contexto| {
            git::rutas(p)
                .or_else(|| lsp::rutas(p, ctx.es_simulado()))
                .or_else(|| mapa::rutas(p))
                .or_else(|| vigilancia::rutas(p))
        }),
        // Mientras haya un servidor de lenguaje abierto o una carpeta vigilada, el servicio sigue vivo.
        Arc::new(|| lsp::ocupado() || vigilancia::ocupado()),
    );
}
