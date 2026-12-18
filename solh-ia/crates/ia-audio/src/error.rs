use thiserror::Error;

/// Lo que puede fallar al leer, escribir o transformar audio. Los mensajes dicen qué hacer, no solo qué pasó.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum Error {
    /// El archivo está dañado, truncado o no es un WAV.
    #[error("El archivo WAV no es válido: {0}")]
    WavInvalido(String),
    /// Es un WAV bien formado, pero de un formato que no se lee (por ejemplo, PCM de 24 bits).
    #[error("Formato de audio no soportado: {0}")]
    FormatoNoSoportado(String),
    /// Un argumento fuera de rango.
    #[error("Parámetro inválido: {0}")]
    Parametro(String),
}

pub type Resultado<T> = Result<T, Error>;
