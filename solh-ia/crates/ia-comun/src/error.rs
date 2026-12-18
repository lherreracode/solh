use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("No se pudo leer {ruta}: {origen}")]
    Leer {
        ruta: PathBuf,
        #[source]
        origen: std::io::Error,
    },
    #[error("Configuración inválida en {ruta}: {origen}")]
    Analizar {
        ruta: PathBuf,
        #[source]
        origen: toml::de::Error,
    },
    #[error("{0}")]
    Validacion(String),
    #[error("No se pudo crear el registro {ruta}: {origen}")]
    Registro {
        ruta: PathBuf,
        #[source]
        origen: std::io::Error,
    },
    #[error("El registro ya estaba inicializado.")]
    RegistroDuplicado,
}
