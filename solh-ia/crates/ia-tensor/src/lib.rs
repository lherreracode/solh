//! Motor tensorial de IA LH (fase M2 de `PLAN-IA.md`): tensores en la RTX 3070 y las operaciones del transformer, con kernels propios
//! (`ia-shaders`) sobre la base Vulkan (`ia-vulkan`). Tolerancias y forma de prueba en `docs/tolerancias.md`.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod cuantizar;
pub mod dtype;
pub mod error;
pub mod forma;
pub mod motor;
pub mod prng;
pub mod referencia;


pub use dtype::DType;
pub use error::{Error, Resultado};
pub use forma::Forma;
pub use motor::{Motor, PesoQ4, Tensor};
