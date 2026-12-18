//! `config.json` de un decoder. Ninguna dimensión está fija en el código: todo sale de acá.
//!
//! Cada arquitectura se reconoce por su nombre (`architectures` o `model_type`) y tiene sus propias reglas: no se adivina a partir
//! de los campos que traiga. Lo que una arquitectura no implementa (ventana deslizante, otro escalado de RoPE, otra activación,
//! bias donde el motor no lo pone) da [`Error::NoSoportado`] al leer, no un resultado distinto en silencio.
//!
//! Las que hay comparten el mismo bloque ([`crate::decoder`]): RMSNorm → atención con GQA y RoPE de mitades rotadas → residuo →
//! RMSNorm → MLP SwiGLU → residuo. Cambia lo que dice cada `Config`: bias en Q, K y V, dimensión de cabeza y escalado de RoPE.
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::Error;

/// Las familias que el motor sabe correr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arquitectura {
    /// Qwen2, Qwen2.5 y Qwen2.5-Coder: bias en Q, K y V.
    Qwen2,
    /// Llama 2 y 3.x, y los que la usan (DeepSeek-Coder 1.x, Yi…): sin bias, con escalado de RoPE opcional.
    Llama,
    /// Qwen3: sin bias y con RMSNorm de Q y K por cabeza (`q_norm`, `k_norm`) antes de RoPE.
    Qwen3,
    /// Mistral: como Llama, con ventana deslizante opcional en todas las capas.
    Mistral,
    /// Gemma 3 (solo texto): GeGLU, normas `x · (1 + w)` antes y después de la atención y del MLP, normas de Q y K, embedding
    /// escalado, ventana deslizante en las capas locales (con su propio θ de RoPE) y escala de atención propia.
    Gemma3,
}

/// La activación del MLP: `down(act(gate) · up)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activacion {
    Silu,
    /// `gelu_pytorch_tanh` (Gemma).
    GeluTanh,
}

impl Arquitectura {
    pub const TODAS: [Arquitectura; 5] = [
        Self::Qwen2,
        Self::Llama,
        Self::Qwen3,
        Self::Mistral,
        Self::Gemma3,
    ];

    /// El nombre en `architectures`.
    pub fn clase(self) -> &'static str {
        match self {
            Self::Qwen2 => "Qwen2ForCausalLM",
            Self::Llama => "LlamaForCausalLM",
            Self::Qwen3 => "Qwen3ForCausalLM",
            Self::Mistral => "MistralForCausalLM",
            Self::Gemma3 => "Gemma3ForCausalLM",
        }
    }

    pub fn model_type(self) -> &'static str {
        match self {
            Self::Qwen2 => "qwen2",
            Self::Llama => "llama",
            Self::Qwen3 => "qwen3",
            Self::Mistral => "mistral",
            Self::Gemma3 => "gemma3_text",
        }
    }

    /// Para mensajes: «Qwen2 y Llama».
    pub fn soportadas() -> String {
        let nombres: Vec<_> = Self::TODAS.iter().map(|a| format!("{a:?}")).collect();
        match nombres.split_last() {
            Some((ultimo, resto)) if !resto.is_empty() => {
                format!("{} y {ultimo}", resto.join(", "))
            }
            _ => nombres.concat(),
        }
    }

    /// Cuál es, según `architectures` (si está) y `model_type` (si está); los dos tienen que coincidir.
    pub fn reconocer(v: &Value) -> Result<Self, Error> {
        let clases: Vec<&str> = v["architectures"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let tipo = v["model_type"].as_str();
        let nombre = clases.first().copied().or(tipo).unwrap_or("desconocida");
        Self::TODAS
            .into_iter()
            .find(|a| {
                (clases.is_empty() || clases == [a.clase()])
                    && tipo.is_none_or(|t| t == a.model_type())
            })
            .filter(|_| !clases.is_empty() || tipo.is_some())
            .ok_or_else(|| Error::NoSoportado(format!("arquitectura {nombre}")))
    }
}

/// Escalado de RoPE (`rope_scaling`): cambia las frecuencias, no el kernel.
#[derive(Debug, Clone, PartialEq)]
pub enum EscaladoRope {
    /// `linear`: todas las frecuencias divididas por `factor` (DeepSeek-Coder 1.x).
    Lineal { factor: f64 },
    /// `llama3`: divide las frecuencias bajas, deja las altas y suaviza las del medio (Llama 3.1 y 3.2).
    Llama3 {
        factor: f64,
        baja: f64,
        alta: f64,
        original: usize,
    },
}

/// Lo que el motor necesita de `config.json`, ya validado para su arquitectura.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub arquitectura: Arquitectura,
    pub vocab_size: usize,
    pub hidden_size: usize,
    pub intermediate_size: usize,
    pub num_hidden_layers: usize,
    pub num_attention_heads: usize,
    pub num_key_value_heads: usize,
    /// Dimensión de cada cabeza (`head_dim`, o `hidden_size / num_attention_heads`).
    pub head_dim: usize,
    pub rms_norm_eps: f64,
    pub rope_theta: f64,
    pub escalado_rope: Option<EscaladoRope>,
    pub max_position_embeddings: usize,
    pub tie_word_embeddings: bool,
    /// Q, K y V con bias (Qwen2). Nunca en O ni en el MLP.
    pub sesgo_qkv: bool,
    /// RMSNorm de Q y K por cabeza antes de RoPE (Qwen3, Gemma 3).
    pub norma_qk: bool,
    pub activacion: Activacion,
    /// Las RMSNorm multiplican por `1 + w` (Gemma).
    pub norma_mas_uno: bool,
    /// Normas también después de la atención y antes y después del MLP (Gemma 2 y 3).
    pub normas_sandwich: bool,
    /// El embedding se multiplica por esto (√hidden en Gemma, redondeado al tipo de los pesos al cargar).
    pub escala_embedding: Option<f64>,
    /// Escala de los puntajes de atención; `None`: 1/√head_dim.
    pub escala_atencion: Option<f64>,
    /// Ventana deslizante de las capas locales.
    pub ventana: Option<usize>,
    /// Qué capas usan la ventana (todas en Mistral; 5 de cada 6 en Gemma 3).
    pub capas_locales: Vec<bool>,
    /// θ de RoPE de las capas locales, sin escalado (Gemma 3). `None`: el mismo que las demás.
    pub rope_theta_local: Option<f64>,
}

/// Los campos tal como vienen, todos opcionales: cada arquitectura decide cuáles exige.
#[derive(Deserialize)]
struct Crudo {
    vocab_size: Option<usize>,
    hidden_size: Option<usize>,
    intermediate_size: Option<usize>,
    num_hidden_layers: Option<usize>,
    num_attention_heads: Option<usize>,
    num_key_value_heads: Option<usize>,
    head_dim: Option<usize>,
    rms_norm_eps: Option<f64>,
    rope_theta: Option<f64>,
    max_position_embeddings: Option<usize>,
    tie_word_embeddings: Option<bool>,
    hidden_act: Option<String>,
    #[serde(default)]
    use_sliding_window: bool,
    #[serde(default)]
    rope_scaling: Option<Value>,
    #[serde(default)]
    attention_bias: bool,
    #[serde(default)]
    mlp_bias: bool,
    pretraining_tp: Option<usize>,
    #[serde(default)]
    layer_types: Option<Vec<String>>,
    hidden_activation: Option<String>,
    sliding_window: Option<usize>,
    sliding_window_pattern: Option<usize>,
    query_pre_attn_scalar: Option<f64>,
    rope_local_base_freq: Option<f64>,
    #[serde(default)]
    attn_logit_softcapping: Option<f64>,
    #[serde(default)]
    final_logit_softcapping: Option<f64>,
}

impl Config {
    pub fn leer(ruta: &Path) -> Result<Self, Error> {
        let texto = std::fs::read_to_string(ruta)
            .map_err(|e| Error::Config(format!("{}: {e}", ruta.display())))?;
        Self::desde_json(&texto)
    }

    pub fn desde_json(texto: &str) -> Result<Self, Error> {
        let v: Value = serde_json::from_str(texto).map_err(|e| Error::Config(e.to_string()))?;
        let arquitectura = Arquitectura::reconocer(&v)?;
        let c: Crudo = serde_json::from_value(v).map_err(|e| Error::Config(e.to_string()))?;
        let no = |s: String| Err(Error::NoSoportado(s));
        let falta = |campo: &str| Error::Config(format!("falta {campo}"));
        let gemma = arquitectura == Arquitectura::Gemma3;
        let activacion = if gemma {
            match c.hidden_activation.as_deref().or(c.hidden_act.as_deref()) {
                Some("gelu_pytorch_tanh") => Activacion::GeluTanh,
                otra => return no(format!("hidden_activation {otra:?}")),
            }
        } else if c.hidden_act.as_deref() == Some("silu") {
            Activacion::Silu
        } else {
            return no(format!("hidden_act {:?}", c.hidden_act));
        };
        let sin_escalado = |nombre: &str| -> Result<(), Error> {
            if c.rope_scaling.as_ref().is_some_and(|v| !v.is_null()) {
                return Err(Error::NoSoportado(format!(
                    "rope_scaling: el escalado de RoPE no está implementado en {nombre}"
                )));
            }
            Ok(())
        };
        let sin_bias = || -> Result<(), Error> {
            if c.attention_bias {
                return Err(Error::NoSoportado(
                    "attention_bias: bias en la atención".into(),
                ));
            }
            if c.mlp_bias {
                return Err(Error::NoSoportado("mlp_bias: bias en el MLP".into()));
            }
            Ok(())
        };
        let num_hidden_layers = c
            .num_hidden_layers
            .ok_or_else(|| falta("num_hidden_layers"))?;
        // (escalado de RoPE, ventana, capas locales)
        let (escalado_rope, ventana, capas_locales) = match arquitectura {
            Arquitectura::Qwen2 | Arquitectura::Qwen3 => {
                if arquitectura == Arquitectura::Qwen3 {
                    sin_bias()?;
                }
                let alguna_local = c
                    .layer_types
                    .as_ref()
                    .is_some_and(|t| t.iter().any(|x| x != "full_attention"));
                if c.use_sliding_window || alguna_local {
                    return no(format!(
                        "use_sliding_window: la ventana deslizante no está implementada en {arquitectura:?}"
                    ));
                }
                sin_escalado(&format!("{arquitectura:?}"))?;
                (None, None, vec![false; num_hidden_layers])
            }
            Arquitectura::Llama | Arquitectura::Mistral => {
                sin_bias()?;
                if c.pretraining_tp.is_some_and(|tp| tp != 1) {
                    return no(format!("pretraining_tp {:?}", c.pretraining_tp));
                }
                let ventana = if arquitectura == Arquitectura::Mistral {
                    c.sliding_window
                } else {
                    None
                };
                (
                    escalado(c.rope_scaling.as_ref())?,
                    ventana,
                    vec![ventana.is_some(); num_hidden_layers],
                )
            }
            Arquitectura::Gemma3 => {
                sin_bias()?;
                if c.attn_logit_softcapping.is_some() || c.final_logit_softcapping.is_some() {
                    return no("softcapping de los logits (Gemma 2): todavía no".into());
                }
                let ventana = c.sliding_window.ok_or_else(|| falta("sliding_window"))?;
                // `layer_types` en las configs nuevas; `sliding_window_pattern` en las primeras: la capa i es global si (i + 1) es
                // múltiplo del patrón.
                let locales = match (&c.layer_types, c.sliding_window_pattern) {
                    (Some(t), _) => t
                        .iter()
                        .map(|x| match x.as_str() {
                            "sliding_attention" => Ok(true),
                            "full_attention" => Ok(false),
                            otro => Err(Error::NoSoportado(format!("layer_types {otro:?}"))),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    (None, Some(n)) if n > 0 => {
                        (0..num_hidden_layers).map(|i| (i + 1) % n != 0).collect()
                    }
                    _ => return Err(falta("layer_types o sliding_window_pattern")),
                };
                if locales.len() != num_hidden_layers {
                    return Err(Error::Config(
                        "layer_types no tiene una entrada por capa".into(),
                    ));
                }
                (escalado(c.rope_scaling.as_ref())?, Some(ventana), locales)
            }
        };
        if ventana == Some(0) {
            return Err(Error::Config("sliding_window 0".into()));
        }
        let hidden_size = c.hidden_size.ok_or_else(|| falta("hidden_size"))?;
        let num_attention_heads = c
            .num_attention_heads
            .ok_or_else(|| falta("num_attention_heads"))?;
        let config = Config {
            arquitectura,
            vocab_size: c.vocab_size.ok_or_else(|| falta("vocab_size"))?,
            hidden_size,
            intermediate_size: c
                .intermediate_size
                .ok_or_else(|| falta("intermediate_size"))?,
            num_hidden_layers,
            num_attention_heads,
            num_key_value_heads: c
                .num_key_value_heads
                .ok_or_else(|| falta("num_key_value_heads"))?,
            head_dim: c
                .head_dim
                .unwrap_or(hidden_size / num_attention_heads.max(1)),
            rms_norm_eps: c.rms_norm_eps.ok_or_else(|| falta("rms_norm_eps"))?,
            rope_theta: c.rope_theta.ok_or_else(|| falta("rope_theta"))?,
            escalado_rope,
            max_position_embeddings: c
                .max_position_embeddings
                .ok_or_else(|| falta("max_position_embeddings"))?,
            // Si falta, lo que pone `transformers` en cada arquitectura: Gemma ata los embeddings; Qwen, Llama y Mistral no.
            tie_word_embeddings: c.tie_word_embeddings.unwrap_or(gemma),
            sesgo_qkv: arquitectura == Arquitectura::Qwen2,
            norma_qk: matches!(arquitectura, Arquitectura::Qwen3 | Arquitectura::Gemma3),
            activacion,
            norma_mas_uno: gemma,
            normas_sandwich: gemma,
            escala_embedding: gemma.then(|| (hidden_size as f64).sqrt()),
            escala_atencion: if gemma {
                Some(
                    1.0 / c
                        .query_pre_attn_scalar
                        .ok_or_else(|| falta("query_pre_attn_scalar"))?
                        .sqrt(),
                )
            } else {
                None
            },
            ventana,
            capas_locales,
            rope_theta_local: if gemma {
                Some(
                    c.rope_local_base_freq
                        .ok_or_else(|| falta("rope_local_base_freq"))?,
                )
            } else {
                None
            },
        };
        config.validar()?;
        Ok(config)
    }

    /// Dimensión de cada cabeza de atención.
    pub fn dim_cabeza(&self) -> usize {
        self.head_dim
    }

    /// Frecuencias de RoPE de las capas locales (Gemma 3: su propio θ, sin escalado), si son distintas de las demás.
    pub fn frecuencias_rope_local(&self) -> Option<Vec<f32>> {
        let theta = self.rope_theta_local? as f32;
        let d = self.head_dim;
        Some(
            (0..d / 2)
                .map(|i| 1.0 / theta.powf((2 * i) as f32 / d as f32))
                .collect(),
        )
    }

    /// Frecuencias de RoPE (`inv_freq` de `transformers`, en f32 como allá), con el escalado ya aplicado.
    pub fn frecuencias_rope(&self) -> Vec<f32> {
        let d = self.head_dim;
        let theta = self.rope_theta as f32;
        let base = (0..d / 2).map(|i| 1.0 / theta.powf((2 * i) as f32 / d as f32));
        match &self.escalado_rope {
            None => base.collect(),
            Some(EscaladoRope::Lineal { factor }) => base.map(|f| f / *factor as f32).collect(),
            Some(EscaladoRope::Llama3 {
                factor,
                baja,
                alta,
                original,
            }) => {
                let (factor, baja, alta, original) =
                    (*factor as f32, *baja as f32, *alta as f32, *original as f32);
                let onda_baja = original / baja;
                let onda_alta = original / alta;
                base.map(|f| {
                    let onda = 2.0 * std::f32::consts::PI / f;
                    if onda < onda_alta {
                        f
                    } else if onda > onda_baja {
                        f / factor
                    } else {
                        let suave = (original / onda - baja) / (alta - baja);
                        (1.0 - suave) * f / factor + suave * f
                    }
                })
                .collect()
            }
        }
    }

    fn validar(&self) -> Result<(), Error> {
        let mal = |s: &str| Err(Error::Config(s.to_owned()));
        let positivos = [
            self.vocab_size,
            self.hidden_size,
            self.intermediate_size,
            self.num_hidden_layers,
            self.num_attention_heads,
            self.num_key_value_heads,
            self.max_position_embeddings,
            self.head_dim,
        ];
        if positivos.contains(&0) {
            return mal("hay dimensiones en 0");
        }
        if !self
            .num_attention_heads
            .is_multiple_of(self.num_key_value_heads)
        {
            return mal("num_attention_heads no es múltiplo de num_key_value_heads");
        }
        let d = self.head_dim;
        if self.arquitectura == Arquitectura::Qwen2
            && d * self.num_attention_heads != self.hidden_size
        {
            return mal("hidden_size no es múltiplo de num_attention_heads");
        }
        if !d.is_multiple_of(2) || d > 256 {
            return Err(Error::NoSoportado(format!(
                "dimensión de cabeza {d} (tiene que ser par y hasta 256)"
            )));
        }
        if !(self.rms_norm_eps > 0.0 && self.rms_norm_eps.is_finite())
            || !(self.rope_theta > 0.0 && self.rope_theta.is_finite())
        {
            return mal("rms_norm_eps y rope_theta tienen que ser positivos");
        }
        if self
            .escala_atencion
            .is_some_and(|e| !(e > 0.0 && e.is_finite()))
            || self
                .rope_theta_local
                .is_some_and(|t| !(t > 0.0 && t.is_finite()))
        {
            return mal("query_pre_attn_scalar y rope_local_base_freq tienen que ser positivos");
        }
        Ok(())
    }
}

/// `rope_scaling` de Llama: ninguno, `linear` o `llama3` (con `rope_type` o, en configs viejas, `type`).
fn escalado(v: Option<&Value>) -> Result<Option<EscaladoRope>, Error> {
    let Some(v) = v.filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let tipo = v["rope_type"].as_str().or(v["type"].as_str()).unwrap_or("");
    let num = |campo: &str| {
        v[campo]
            .as_f64()
            .filter(|x| *x > 0.0 && x.is_finite())
            .ok_or_else(|| Error::Config(format!("rope_scaling.{campo} falta o no es positivo")))
    };
    match tipo {
        "default" => Ok(None),
        "linear" => Ok(Some(EscaladoRope::Lineal {
            factor: num("factor")?,
        })),
        "llama3" => {
            let (baja, alta) = (num("low_freq_factor")?, num("high_freq_factor")?);
            if alta <= baja {
                return Err(Error::Config(
                    "rope_scaling: high_freq_factor ≤ low_freq_factor".into(),
                ));
            }
            Ok(Some(EscaladoRope::Llama3 {
                factor: num("factor")?,
                baja,
                alta,
                original: num("original_max_position_embeddings")? as usize,
            }))
        }
        otro => Err(Error::NoSoportado(format!(
            "rope_scaling {otro:?}: el motor tiene linear y llama3"
        ))),
    }
}

