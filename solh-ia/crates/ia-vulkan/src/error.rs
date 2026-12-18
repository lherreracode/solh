use ash::vk;
use thiserror::Error;

pub type Resultado<T> = Result<T, Error>;

#[derive(Debug, Error, Clone, PartialEq)]
pub enum Error {
    #[error("No se pudo usar Vulkan: {0}")]
    SinVulkan(String),
    #[error("{0}")]
    SinDispositivo(String),
    /// No entra en la memoria: lo decidió el presupuesto propio o lo dijo el controlador. El motor puede seguir (con un modelo o contexto más chico).
    #[error("No hay memoria suficiente en la GPU: {0}")]
    SinMemoria(String),
    /// `VK_ERROR_DEVICE_LOST`: el contexto ya no sirve. Hay que soltarlo y abrir uno nuevo (el motor se reinicia).
    #[error("Se perdió el dispositivo Vulkan (la GPU se reinició o el controlador falló). Hay que reiniciar el motor.")]
    DispositivoPerdido,
    #[error("La GPU no terminó a tiempo: {0}")]
    Tiempo(String),
    #[error("{0}")]
    Argumento(String),
    #[error("Vulkan falló en {operacion}: {codigo}")]
    Vulkan {
        operacion: &'static str,
        codigo: vk::Result,
    },
}

impl Error {
    /// Traduce un código de Vulkan. La pérdida del dispositivo y la falta de memoria tienen su propia variante porque se tratan distinto.
    pub fn desde_vk(operacion: &'static str, codigo: vk::Result) -> Self {
        match codigo {
            vk::Result::ERROR_DEVICE_LOST => Error::DispositivoPerdido,
            vk::Result::ERROR_OUT_OF_DEVICE_MEMORY
            | vk::Result::ERROR_OUT_OF_HOST_MEMORY
            | vk::Result::ERROR_OUT_OF_POOL_MEMORY => {
                Error::SinMemoria(format!("{operacion}: {codigo}"))
            }
            otro => Error::Vulkan {
                operacion,
                codigo: otro,
            },
        }
    }

    /// El contexto quedó inutilizable y hay que abrir otro.
    pub fn es_fatal(&self) -> bool {
        matches!(self, Error::DispositivoPerdido)
    }
}

