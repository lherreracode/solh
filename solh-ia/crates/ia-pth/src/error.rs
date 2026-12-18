//! Errores del lector de `.pth`.
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("No se pudo leer el archivo: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP inválido: {0}")]
    Zip(String),
    #[error("Pickle rechazado: {0}")]
    Pickle(String),
    #[error("No se pudo convertir: {0}")]
    Conversion(String),
    #[error("Tensor inválido ({nombre}): {motivo}")]
    Tensor { nombre: String, motivo: String },
}

pub type Resultado<T> = Result<T, Error>;

pub(crate) fn zip(motivo: impl Into<String>) -> Error {
    Error::Zip(motivo.into())
}

pub(crate) fn pickle(motivo: impl Into<String>) -> Error {
    Error::Pickle(motivo.into())
}
