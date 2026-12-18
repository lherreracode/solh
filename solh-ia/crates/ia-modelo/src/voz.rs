//! Los `config.json` de los modelos de voz: Whisper (voz a texto) y Kokoro (texto a voz).
//!
//! Igual que con los de texto, cada familia se reconoce por lo que declara y se valida en el borde: dimensiones acotadas, coherencia
//! entre campos y solo las variantes que IA LH sabe leer (por ejemplo, 80 o 128 bandas mel en Whisper). Lo que no encaja se rechaza
//! con un mensaje claro, nunca se adivina.
//!
//! - Whisper declara `architectures: ["WhisperForConditionalGeneration"]` y `model_type: "whisper"`.
//! - Kokoro **no** declara ninguna de las dos: su `config.json` trae solo los hiperparámetros. Se lo reconoce por una firma explícita
//!   ([`declara_kokoro`]): los bloques `istftnet`, `plbert` y `vocab` y los campos `style_dim` y `n_token`, y ningún `architectures`.
use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;

use crate::Error;

/// El nombre de clase de Whisper en `architectures`.
pub const CLASE_WHISPER: &str = "WhisperForConditionalGeneration";
/// El `model_type` de Whisper.
pub const TIPO_WHISPER: &str = "whisper";
/// Whisper trabaja con audio a 16 kHz.
pub const FRECUENCIA_WHISPER: u32 = 16_000;
/// Posiciones del codificador de Whisper: 30 s de audio (3000 cuadros de mel) con paso 2.
pub const POSICIONES_AUDIO_WHISPER: usize = 1500;
/// Kokoro sale a 24 kHz (no está en su `config.json`: es una constante del modelo).
pub const FRECUENCIA_KOKORO: u32 = 24_000;

const MAX_DIM: usize = 1 << 14;
const MAX_CAPAS: usize = 128;
const MAX_CABEZAS: usize = 128;
const MAX_POSICIONES_TEXTO: usize = 2048;
const MAX_TOKENS_KOKORO: usize = 4096;

fn config(mensaje: impl Into<String>) -> Error {
    Error::Config(mensaje.into())
}

fn no_soportado(mensaje: impl Into<String>) -> Error {
    Error::NoSoportado(mensaje.into())
}

/// `valor` tiene que estar entre 1 y `max`.
fn rango(valor: usize, campo: &str, max: usize) -> Result<usize, Error> {
    if valor == 0 || valor > max {
        Err(config(format!(
            "{campo} = {valor} está fuera de rango (de 1 a {max})"
        )))
    } else {
        Ok(valor)
    }
}

fn requerido(valor: Option<usize>, campo: &str, max: usize) -> Result<usize, Error> {
    rango(
        valor.ok_or_else(|| config(format!("falta {campo}")))?,
        campo,
        max,
    )
}

/// Una lista de 1 a `max_largo` valores, cada uno de 1 a `max_valor`.
fn lista(valores: &[usize], campo: &str, max_largo: usize, max_valor: usize) -> Result<(), Error> {
    if valores.is_empty() || valores.len() > max_largo {
        return Err(config(format!(
            "{campo} tiene {} valores (de 1 a {max_largo})",
            valores.len()
        )));
    }
    for &v in valores {
        rango(v, campo, max_valor)?;
    }
    Ok(())
}

/// ¿El `config.json` declara ser de Whisper? Los dos campos, si están, tienen que coincidir, y al menos uno tiene que estar.
pub(crate) fn declara_whisper(v: &Value) -> bool {
    let clases: Vec<&str> = v["architectures"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let tipo = v["model_type"].as_str();
    (!clases.is_empty() || tipo.is_some())
        && (clases.is_empty() || clases == [CLASE_WHISPER])
        && tipo.is_none_or(|t| t == TIPO_WHISPER)
}

/// ¿Tiene la firma de un `config.json` de Kokoro? Ver la documentación del módulo.
pub(crate) fn declara_kokoro(v: &Value) -> bool {
    let objeto = |campo: &str| v.get(campo).is_some_and(Value::is_object);
    let entero = |campo: &str| v.get(campo).is_some_and(Value::is_u64);
    objeto("istftnet")
        && objeto("plbert")
        && objeto("vocab")
        && entero("style_dim")
        && entero("n_token")
        && v.get("architectures").is_none()
        && v["model_type"].as_str().is_none_or(|t| t == "kokoro")
}

/// Whisper, ya validado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigWhisper {
    pub d_model: usize,
    pub encoder_layers: usize,
    pub decoder_layers: usize,
    pub encoder_attention_heads: usize,
    pub decoder_attention_heads: usize,
    pub encoder_ffn_dim: usize,
    pub decoder_ffn_dim: usize,
    /// Bandas del espectrograma mel: 80, o 128 en `large-v3`.
    pub num_mel_bins: usize,
    pub vocab_size: usize,
    /// Siempre [`POSICIONES_AUDIO_WHISPER`].
    pub max_source_positions: usize,
    pub max_target_positions: usize,
    pub scale_embedding: bool,
    pub decoder_start_token_id: u32,
    pub eos_token_id: u32,
}

/// Los campos tal como vienen, todos opcionales: se valida cuáles faltan.
#[derive(Deserialize)]
struct CrudoWhisper {
    d_model: Option<usize>,
    encoder_layers: Option<usize>,
    decoder_layers: Option<usize>,
    encoder_attention_heads: Option<usize>,
    decoder_attention_heads: Option<usize>,
    encoder_ffn_dim: Option<usize>,
    decoder_ffn_dim: Option<usize>,
    num_mel_bins: Option<usize>,
    vocab_size: Option<usize>,
    max_source_positions: Option<usize>,
    max_target_positions: Option<usize>,
    activation_function: Option<String>,
    #[serde(default)]
    scale_embedding: bool,
    decoder_start_token_id: Option<u32>,
    eos_token_id: Option<u32>,
}

impl ConfigWhisper {
    pub fn desde_json(texto: &str) -> Result<Self, Error> {
        let v: Value = serde_json::from_str(texto).map_err(|e| config(e.to_string()))?;
        Self::desde_valor(&v)
    }

    pub fn desde_valor(v: &Value) -> Result<Self, Error> {
        if !declara_whisper(v) {
            return Err(no_soportado("no es el config.json de un modelo Whisper"));
        }
        let c: CrudoWhisper =
            serde_json::from_value(v.clone()).map_err(|e| config(e.to_string()))?;
        let d_model = requerido(c.d_model, "d_model", MAX_DIM)?;
        let encoder_layers = requerido(c.encoder_layers, "encoder_layers", MAX_CAPAS)?;
        let decoder_layers = requerido(c.decoder_layers, "decoder_layers", MAX_CAPAS)?;
        let encoder_attention_heads = requerido(
            c.encoder_attention_heads,
            "encoder_attention_heads",
            MAX_CABEZAS,
        )?;
        let decoder_attention_heads = requerido(
            c.decoder_attention_heads,
            "decoder_attention_heads",
            MAX_CABEZAS,
        )?;
        let encoder_ffn_dim = requerido(c.encoder_ffn_dim, "encoder_ffn_dim", MAX_DIM)?;
        let decoder_ffn_dim = requerido(c.decoder_ffn_dim, "decoder_ffn_dim", MAX_DIM)?;
        let max_target_positions = requerido(
            c.max_target_positions,
            "max_target_positions",
            MAX_POSICIONES_TEXTO,
        )?;
        for (cabezas, campo) in [
            (encoder_attention_heads, "encoder_attention_heads"),
            (decoder_attention_heads, "decoder_attention_heads"),
        ] {
            if !d_model.is_multiple_of(cabezas) {
                return Err(config(format!(
                    "d_model = {d_model} no es múltiplo de {campo} = {cabezas}"
                )));
            }
        }
        let num_mel_bins = match c.num_mel_bins {
            Some(n @ (80 | 128)) => n,
            Some(n) => {
                return Err(no_soportado(format!(
                    "{n} bandas mel: IA LH lee Whisper con 80 o 128"
                )))
            }
            None => return Err(config("falta num_mel_bins")),
        };
        let vocab_size = match c.vocab_size {
            Some(n @ 51864..=51866) => n,
            Some(n) => {
                return Err(no_soportado(format!(
                    "vocabulario de {n} palabras: IA LH lee el de Whisper (51864, 51865 o 51866)"
                )))
            }
            None => return Err(config("falta vocab_size")),
        };
        let max_source_positions = match c.max_source_positions {
            Some(POSICIONES_AUDIO_WHISPER) => POSICIONES_AUDIO_WHISPER,
            Some(n) => {
                return Err(no_soportado(format!(
                    "max_source_positions = {n}: IA LH lee tramos de 30 s ({POSICIONES_AUDIO_WHISPER} posiciones)"
                )))
            }
            None => return Err(config("falta max_source_positions")),
        };
        match c.activation_function.as_deref() {
            None | Some("gelu") => {}
            Some(otra) => return Err(no_soportado(format!("activación {otra}: Whisper usa gelu"))),
        }
        let token = |valor: Option<u32>, campo: &str| -> Result<u32, Error> {
            let t = valor.ok_or_else(|| config(format!("falta {campo}")))?;
            if t as usize >= vocab_size {
                Err(config(format!(
                    "{campo} = {t} no entra en el vocabulario ({vocab_size})"
                )))
            } else {
                Ok(t)
            }
        };
        Ok(Self {
            d_model,
            encoder_layers,
            decoder_layers,
            encoder_attention_heads,
            decoder_attention_heads,
            encoder_ffn_dim,
            decoder_ffn_dim,
            num_mel_bins,
            vocab_size,
            max_source_positions,
            max_target_positions,
            scale_embedding: c.scale_embedding,
            decoder_start_token_id: token(c.decoder_start_token_id, "decoder_start_token_id")?,
            eos_token_id: token(c.eos_token_id, "eos_token_id")?,
        })
    }

    /// Bytes de KV cache de la autoatención del decodificador por token generado (en f16).
    pub fn kv_por_token(&self) -> u64 {
        self.decoder_layers as u64 * 2 * self.d_model as u64 * 2
    }

    /// Bytes de la KV cruzada del decodificador: depende de las posiciones del audio y no de lo que se genere (en f16).
    pub fn kv_cruzada(&self) -> u64 {
        self.decoder_layers as u64 * 2 * self.max_source_positions as u64 * self.d_model as u64 * 2
    }

    /// Estimación del espacio de trabajo en la GPU para un tramo de 30 s: las activaciones del codificador sobre las 1500 posiciones
    /// (en f32: x y sus normas, Q, K, V, la salida de la atención y las dos activaciones del MLP), los puntajes de atención de todas las
    /// cabezas, los logits de una posición y la KV cruzada. Se cuenta el doble en lo que se suelta, como en `requisitos`. Es un techo
    /// (el kernel puede hacer las cabezas de a una); se calibra con una medición en la RTX 3070 en V1-T9.
    pub fn trabajo(&self) -> u64 {
        let posiciones = self.max_source_positions as u64;
        let por_posicion = 8 * self.d_model as u64 + 2 * self.encoder_ffn_dim as u64;
        let activaciones = posiciones * por_posicion * 4;
        let puntajes = self.encoder_attention_heads as u64 * posiciones * posiciones * 4;
        let logits = self.vocab_size as u64 * 4;
        2 * (activaciones + puntajes + logits) + self.kv_cruzada()
    }
}

/// El PL-BERT (ALBERT) de Kokoro.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConfigPlbert {
    pub hidden_size: usize,
    pub num_attention_heads: usize,
    pub intermediate_size: usize,
    pub max_position_embeddings: usize,
    pub num_hidden_layers: usize,
}

impl ConfigPlbert {
    fn validar(&self) -> Result<(), Error> {
        rango(self.hidden_size, "plbert.hidden_size", MAX_DIM)?;
        rango(
            self.num_attention_heads,
            "plbert.num_attention_heads",
            MAX_CABEZAS,
        )?;
        rango(self.intermediate_size, "plbert.intermediate_size", MAX_DIM)?;
        rango(
            self.max_position_embeddings,
            "plbert.max_position_embeddings",
            8192,
        )?;
        rango(
            self.num_hidden_layers,
            "plbert.num_hidden_layers",
            MAX_CAPAS,
        )?;
        if !self.hidden_size.is_multiple_of(self.num_attention_heads) {
            return Err(config(format!(
                "plbert.hidden_size = {} no es múltiplo de plbert.num_attention_heads = {}",
                self.hidden_size, self.num_attention_heads
            )));
        }
        Ok(())
    }
}

/// El decodificador iSTFTNet de Kokoro (`istftnet`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConfigIstft {
    pub upsample_kernel_sizes: Vec<usize>,
    pub upsample_rates: Vec<usize>,
    pub gen_istft_hop_size: usize,
    pub gen_istft_n_fft: usize,
    pub resblock_dilation_sizes: Vec<Vec<usize>>,
    pub resblock_kernel_sizes: Vec<usize>,
    pub upsample_initial_channel: usize,
}

impl ConfigIstft {
    fn validar(&self) -> Result<(), Error> {
        lista(&self.upsample_rates, "istftnet.upsample_rates", 8, 64)?;
        lista(
            &self.upsample_kernel_sizes,
            "istftnet.upsample_kernel_sizes",
            8,
            64,
        )?;
        if self.upsample_rates.len() != self.upsample_kernel_sizes.len() {
            return Err(config(
                "istftnet: upsample_rates y upsample_kernel_sizes tienen que tener el mismo largo",
            ));
        }
        lista(
            &self.resblock_kernel_sizes,
            "istftnet.resblock_kernel_sizes",
            8,
            31,
        )?;
        if self.resblock_dilation_sizes.len() != self.resblock_kernel_sizes.len() {
            return Err(config(
                "istftnet: resblock_dilation_sizes y resblock_kernel_sizes tienen que tener el mismo largo",
            ));
        }
        for dilaciones in &self.resblock_dilation_sizes {
            lista(dilaciones, "istftnet.resblock_dilation_sizes", 8, 64)?;
        }
        rango(self.gen_istft_n_fft, "istftnet.gen_istft_n_fft", 1024)?;
        if self.gen_istft_n_fft < 2 {
            return Err(config("istftnet.gen_istft_n_fft tiene que ser al menos 2"));
        }
        rango(
            self.gen_istft_hop_size,
            "istftnet.gen_istft_hop_size",
            self.gen_istft_n_fft,
        )?;
        rango(
            self.upsample_initial_channel,
            "istftnet.upsample_initial_channel",
            MAX_DIM,
        )?;
        Ok(())
    }

    /// Muestras de audio que produce cada cuadro de la entrada del decodificador: el producto de las tasas de subida por el salto de la
    /// iSTFT (300 en Kokoro-82M, o sea 80 cuadros por segundo a 24 kHz).
    pub fn muestras_por_cuadro(&self) -> u64 {
        self.upsample_rates
            .iter()
            .map(|&r| r as u64)
            .product::<u64>()
            * self.gen_istft_hop_size as u64
    }
}

/// Kokoro, ya validado. Los nombres son los de su `config.json`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConfigKokoro {
    pub n_token: usize,
    pub dim_in: usize,
    pub hidden_dim: usize,
    pub max_conv_dim: usize,
    pub max_dur: usize,
    pub n_layer: usize,
    pub n_mels: usize,
    pub style_dim: usize,
    pub text_encoder_kernel_size: usize,
    #[serde(default)]
    pub multispeaker: bool,
    pub plbert: ConfigPlbert,
    pub istftnet: ConfigIstft,
    /// Símbolo (fonema o signo de puntuación) a id.
    pub vocab: BTreeMap<String, usize>,
}

impl ConfigKokoro {
    pub fn desde_json(texto: &str) -> Result<Self, Error> {
        let v: Value = serde_json::from_str(texto).map_err(|e| config(e.to_string()))?;
        Self::desde_valor(&v)
    }

    pub fn desde_valor(v: &Value) -> Result<Self, Error> {
        if !declara_kokoro(v) {
            return Err(no_soportado("no es el config.json de un modelo Kokoro"));
        }
        let c: Self = serde_json::from_value(v.clone())
            .map_err(|e| config(format!("campos inválidos o faltantes: {e}")))?;
        c.validar()?;
        Ok(c)
    }

    fn validar(&self) -> Result<(), Error> {
        rango(self.n_token, "n_token", MAX_TOKENS_KOKORO)?;
        rango(self.dim_in, "dim_in", MAX_DIM)?;
        rango(self.hidden_dim, "hidden_dim", MAX_DIM)?;
        rango(self.max_conv_dim, "max_conv_dim", MAX_DIM)?;
        rango(self.max_dur, "max_dur", 1024)?;
        rango(self.n_layer, "n_layer", MAX_CAPAS)?;
        rango(self.style_dim, "style_dim", MAX_DIM)?;
        rango(
            self.text_encoder_kernel_size,
            "text_encoder_kernel_size",
            31,
        )?;
        if self.text_encoder_kernel_size.is_multiple_of(2) {
            return Err(config("text_encoder_kernel_size tiene que ser impar"));
        }
        if self.n_mels != 80 {
            return Err(no_soportado(format!(
                "{} bandas mel en Kokoro: IA LH usa 80",
                self.n_mels
            )));
        }
        self.plbert.validar()?;
        self.istftnet.validar()?;
        if self.vocab.is_empty() || self.vocab.len() > self.n_token {
            return Err(config(format!(
                "el vocabulario tiene {} símbolos y n_token es {}",
                self.vocab.len(),
                self.n_token
            )));
        }
        let mut vistos = BTreeSet::new();
        for (simbolo, &id) in &self.vocab {
            if id >= self.n_token {
                return Err(config(format!(
                    "el símbolo «{simbolo}» tiene el id {id}, fuera del vocabulario de {}",
                    self.n_token
                )));
            }
            if !vistos.insert(id) {
                return Err(config(format!(
                    "el id {id} está repetido en el vocabulario"
                )));
            }
        }
        Ok(())
    }

    /// Cuántos tokens entran en una pasada: las posiciones del PL-BERT.
    pub fn max_tokens(&self) -> usize {
        self.plbert.max_position_embeddings
    }
}

/// Los `config.json` reales de Hugging Face, para las pruebas de este crate.

