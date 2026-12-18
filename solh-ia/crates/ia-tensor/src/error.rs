use thiserror::Error;

pub type Resultado<T> = Result<T, Error>;

#[derive(Debug, Error, Clone, PartialEq)]
pub enum Error {
    /// Dimensiones, strides o índices que no cierran.
    #[error("{0}")]
    Forma(String),
    /// El tipo de dato no sirve para esa operación.
    #[error("{0}")]
    Tipo(String),
    /// No entra en la memoria del host.
    #[error("No hay memoria suficiente en el equipo: {0}")]
    SinMemoria(String),
    #[error(transparent)]
    Vulkan(#[from] ia_vulkan::Error),
}

impl Error {
    /// El motor tiene que abrir un contexto nuevo.
    pub fn es_fatal(&self) -> bool {
        matches!(self, Error::Vulkan(e) if e.es_fatal())
    }
}
