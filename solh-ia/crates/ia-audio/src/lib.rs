//! Audio en CPU para los modelos de voz de IA LH (Whisper y Kokoro).
//!
//! No usa la GPU ni bibliotecas de audio: todo está escrito acá para que el uso no dependa de Python ni de paquetes pesados.
//! Los cálculos internos van en `f64`; las señales entran y salen como `f32`.
//!
//! - [`wav`]: leer y escribir WAV (PCM de 16 bits y float de 32; varios canales se promedian a mono).
//! - [`remuestreo`]: cambio de frecuencia de muestreo (sinc con ventana de Kaiser).
//! - [`fft`]: transformada de Fourier para cualquier largo (radix 2 y Bluestein).
//! - [`ventana`], [`stft`]: ventana de Hann, STFT e iSTFT como `torch.stft` y `torch.istft`.
//! - [`mel`]: banco mel de Slaney y el espectrograma log-mel que espera Whisper.

#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod error;
pub mod fft;
pub mod mel;
pub mod remuestreo;
pub mod stft;
pub mod ventana;
pub mod wav;

pub use error::{Error, Resultado};
