//! Base Vulkan del motor de IA LH (fase M7 de `PLAN-IA.md`): elige la RTX 3070, abre una cola de cómputo y da buffers con un allocator
//! propio, kernels con pipelines en caché, lotes de comandos con barreras y un timeline semaphore. Ver `docs/arquitectura.md`.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod contexto;
pub mod error;
pub mod memoria;
pub mod perfil;
pub mod seleccion;
pub mod subasignador;


pub use contexto::{BufferId, Contexto, Info, Kernel, Lote, Opciones, Ticket, MARGEN_VRAM};
pub use error::{Error, Resultado};
pub use memoria::{EstadoHeap, Uso};
pub use perfil::Medicion;
pub use seleccion::{es_rtx_3070, Candidato, Eleccion};
