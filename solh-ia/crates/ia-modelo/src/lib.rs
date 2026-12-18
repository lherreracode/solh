//! Modelos de IA LH: la carga de pesos desde Safetensors a la GPU (M3), la arquitectura Qwen2 (M5) y la generación con KV cache (M6).
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod cargar;
pub mod config;
pub mod decoder;
pub mod generar;
pub mod requisitos;
pub mod tarea;
pub mod voz;

pub use cargar::{cargar_prefijo, cargar_tensor, dtype_de, Error, Fuente};
pub use config::{Arquitectura, Config, EscaladoRope};
pub use decoder::{Decoder, KvCache, Logits};
pub use generar::{generar, muestrear, Fin, Generado, Muestreo, Pedido, Sesion};
pub use requisitos::Requisitos;
pub use tarea::{Tarea, Variante};
pub use voz::{ConfigKokoro, ConfigWhisper};

