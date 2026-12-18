//! Descarga verificada de modelos desde Hugging Face y registro de los modelos en disco (fase I1 de `PLAN-IA.md`).
//!
//! Qué se baja lo decide quien usa IA LH: el catálogo es solo una sugerencia. Lo que sí está fijo es **qué archivos** se aceptan
//! (pesos Safetensors, configuración, tokenizador y licencia; nunca código ni pickle, salvo el `.pth` de Kokoro y sus voces `.pt`,
//! que solo se aceptan en su perfil y se leen con `ia-pth`, que no ejecuta nada) y que cada uno se verifica contra el hash que
//! publica Hugging Face antes de usarlo.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod catalogo;
pub mod http;
pub mod hub;
pub mod modelos;

pub use hub::Perfil;
pub use modelos::{
    borrar, descargar, descargar_examinado, examinar, examinar_perfil, listar, Avance, Examen,
    Instalado, ModeloLocal,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Validacion(String),
    #[error("Red: {0}")]
    Red(String),
    #[error("Hugging Face: {0}")]
    Hub(String),
    #[error("Disco: {0}")]
    Disco(String),
    #[error("Verificación: {0}")]
    Verificacion(String),
    #[error("Descarga cancelada")]
    Cancelado,
}

