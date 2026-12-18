//! Qué pide un modelo antes de bajarlo o cargarlo, leyendo solo su `config.json`: si el motor sabe correrlo (y si no, por qué, en
//! palabras para quien lo eligió) y cuánta VRAM ocupa además de los pesos. Sirve para cualquier `config.json`, aunque sea de una
//! arquitectura que el motor no tiene: así la app puede decir «no entra» o «todavía no se puede» antes de bajar gigas.
//!
//! La VRAM es una estimación, no una medida:
//! - KV cache: en f16, `capas × 2 (k y v) × cabezas kv × dim de cabeza × 2` bytes por token de contexto.
//! - Trabajo: las activaciones de un bloque de prefill ([`BLOQUE_PREFILL`] tokens, en f32) más los logits de una posición. Se cuenta
//!   el doble, porque lo que se suelta se recupera recién cuando la GPU termina el lote.
//! - [`MARGEN`]: los 600 MiB que el motor deja libres (`ia_vulkan::Opciones::margen_vram`) más lo que suele ocupar el escritorio en
//!   la misma GPU. Calibrado en la RTX 3070 (2026-12-01): con la KV cache en f32, el 3B (6,2 GB de pesos) corría un prompt de
//!   10 000 tokens y no uno de 12 000 (la cuenta daba 10 422); con la KV cache en f16 corre 22 000 y no 24 000, y la cuenta da
//!   20 846: queda del lado seguro.
use serde_json::Value;

use crate::config::{Arquitectura, Config};
use crate::decoder::BLOQUE_PREFILL;
use crate::tarea::{Tarea, Variante};
use crate::voz::{ConfigKokoro, ConfigWhisper};
use crate::Error;

/// Lo que suele ocupar el escritorio en la misma GPU (calibrado, ver arriba).
pub const ESCRITORIO: u64 = 256 << 20;
/// VRAM que se deja libre además de pesos, KV cache y trabajo: el margen del motor y el escritorio.
pub const MARGEN: u64 = ia_vulkan::MARGEN_VRAM + ESCRITORIO;
/// Con menos contexto que esto, un modelo «entra» pero no sirve para chatear ni revisar código.
pub const CONTEXTO_MINIMO: usize = 2048;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Requisitos {
    /// `architectures[0]` o, si falta, `model_type`.
    pub arquitectura: String,
    /// Por qué el motor no puede correrlo. `None`: puede.
    pub motivo: Option<String>,
    pub capas: Option<usize>,
    /// Bytes de KV cache por token de contexto.
    pub kv_por_token: Option<u64>,
    /// Bytes de trabajo (activaciones del prefill y logits), con su factor.
    pub trabajo: Option<u64>,
    /// `max_position_embeddings`.
    pub contexto_max: Option<usize>,
    /// Bytes que pesaría cuantizado a 4 bits (`solh-ia cuantizar`, M9): las capas lineales a 4 bits más la escala y el mínimo de
    /// cada grupo de 32, y el embedding en su tipo (16 bits).
    pub bytes_q4: Option<u64>,
    /// Para qué sirve. `Texto` si no se reconoce la familia (de todos modos no se puede usar: `motivo` lo dice).
    pub tarea: Tarea,
    /// Es un modelo de voz válido que el motor todavía no corre (fases V1 y V2): se puede bajar y examinar, pero `motivo` dice que
    /// aún no se usa. Pasa a `false` cuando llega su motor.
    pub motor_pendiente: bool,
}

fn entero(v: &Value, campo: &str) -> Option<u64> {
    v.get(campo)?.as_u64().filter(|n| *n > 0)
}

/// Lee `config.json` (el texto) y dice qué pide el modelo. Nunca falla: lo que no se puede leer va en `motivo`.
pub fn analizar(texto: &str) -> Requisitos {
    let v: Value = match serde_json::from_str(texto) {
        Ok(v @ Value::Object(_)) => v,
        _ => {
            return Requisitos {
                arquitectura: String::new(),
                motivo: Some("su config.json no es JSON válido".into()),
                capas: None,
                kv_por_token: None,
                trabajo: None,
                contexto_max: None,
                bytes_q4: None,
                tarea: Tarea::Texto,
                motor_pendiente: false,
            }
        }
    };
    let arquitectura = v["architectures"][0]
        .as_str()
        .or_else(|| v["model_type"].as_str())
        .unwrap_or("")
        .to_owned();
    // Los modelos de voz (Whisper, Kokoro) tienen otras dimensiones que los de texto: se leen aparte.
    match Variante::reconocer(&v) {
        Ok(Variante::Whisper) => return analizar_whisper(&v, arquitectura),
        Ok(Variante::Kokoro) => return analizar_kokoro(&v),
        _ => {}
    }
    // Los multimodales y otros guardan las dimensiones del texto en `text_config`.
    let t = if v["text_config"].is_object() {
        &v["text_config"]
    } else {
        &v
    };
    let capas = entero(t, "num_hidden_layers");
    let oculto = entero(t, "hidden_size");
    let cabezas = entero(t, "num_attention_heads");
    let kv = entero(t, "num_key_value_heads").or(cabezas);
    let dim = entero(t, "head_dim").or_else(|| Some(oculto? / cabezas?).filter(|d| *d > 0));
    let intermedio = entero(t, "intermediate_size");
    let vocab = entero(t, "vocab_size");
    // KV cache en f16 (M9): 2 bytes por valor
    let kv_por_token = (|| Some(capas? * 2 * kv? * dim? * 2))();
    let trabajo = (|| {
        let (h, i, q) = (oculto?, intermedio?, cabezas? * dim?);
        // x y sus normas (≈4 copias de [B, h]), Q, K y V, la salida de la atención, gate·up (2i) y la activación (i).
        let por_token = 4 * h + q + 2 * kv? * dim? + q + 3 * i;
        Some(2 * (BLOQUE_PREFILL as u64 * por_token * 4 + vocab? * 4))
    })();
    let bytes_q4 = (|| {
        let (h, i, l, voc) = (oculto?, intermedio?, capas?, vocab?);
        let (q, k) = (cabezas? * dim?, kv? * dim?);
        // por capa: Q, K, V, O, gate, up y down; más lm_head si no está atada al embedding
        let atada = v["tie_word_embeddings"].as_bool().unwrap_or(false);
        let lineales = l * (h * (q + 2 * k) + q * h + 3 * h * i) + if atada { 0 } else { voc * h };
        // 4 bits por valor y, por grupo de 32, una escala y un mínimo en f16: 4 bytes cada 32 valores
        Some(lineales / 2 + lineales / 8 + voc * h * 2)
    })();
    let motivo = motivo(&v, &arquitectura);
    Requisitos {
        arquitectura,
        motivo,
        capas: capas.map(|n| n as usize),
        kv_por_token,
        trabajo,
        contexto_max: entero(t, "max_position_embeddings").map(|n| n as usize),
        bytes_q4,
        tarea: Tarea::Texto,
        motor_pendiente: false,
    }
}

/// Whisper: las dimensiones salen de su propia configuración (`d_model`, capas del codificador y del decodificador…).
fn analizar_whisper(v: &Value, arquitectura: String) -> Requisitos {
    let config = ConfigWhisper::desde_valor(v);
    let cuantizado = motivo_cuantizado(v);
    let motor_pendiente = cuantizado.is_none() && config.is_ok();
    let motivo = cuantizado.or_else(|| match &config {
        Ok(_) => motor_de_voz_pendiente(Variante::Whisper),
        Err(e) => Some(motivo_de_error(e)),
    });
    let c = config.ok();
    Requisitos {
        arquitectura,
        motivo,
        capas: c.as_ref().map(|c| c.encoder_layers + c.decoder_layers),
        // Por token generado (autoatención del decodificador); la KV cruzada va en `trabajo`.
        kv_por_token: c.as_ref().map(ConfigWhisper::kv_por_token),
        trabajo: c.as_ref().map(ConfigWhisper::trabajo),
        contexto_max: c.as_ref().map(|c| c.max_target_positions),
        bytes_q4: None,
        tarea: Tarea::VozATexto,
        motor_pendiente,
    }
}

/// Kokoro: no tiene KV cache y su espacio de trabajo depende del largo del audio, que se mide en V2-T13: hasta entonces no se inventa
/// una cifra (`trabajo` queda en `None` y la app no promete que entra).
fn analizar_kokoro(v: &Value) -> Requisitos {
    let config = ConfigKokoro::desde_valor(v);
    let cuantizado = motivo_cuantizado(v);
    let motor_pendiente = cuantizado.is_none() && config.is_ok();
    let motivo = cuantizado.or_else(|| match &config {
        Ok(_) => motor_de_voz_pendiente(Variante::Kokoro),
        Err(e) => Some(motivo_de_error(e)),
    });
    let c = config.ok();
    Requisitos {
        arquitectura: "Kokoro".into(),
        motivo,
        capas: c.as_ref().map(|c| c.plbert.num_hidden_layers),
        kv_por_token: None,
        trabajo: None,
        // Tokens (fonemas) que entran en una pasada.
        contexto_max: c.as_ref().map(ConfigKokoro::max_tokens),
        bytes_q4: None,
        tarea: Tarea::TextoAVoz,
        motor_pendiente,
    }
}

fn motivo_cuantizado(v: &Value) -> Option<String> {
    let q = v.get("quantization_config").filter(|q| !q.is_null())?;
    let metodo = q["quant_method"].as_str().unwrap_or("desconocido");
    Some(format!(
        "está cuantizado ({metodo}): IA LH todavía corre solo pesos en bf16, f16 o f32 (la cuantización es la fase M9)"
    ))
}

fn motivo_de_error(e: &Error) -> String {
    match e {
        Error::NoSoportado(s) => format!("usa algo que el motor todavía no tiene: {s}"),
        otro => otro.to_string(),
    }
}

/// Mientras el motor no corra voz, un modelo de voz se reconoce y se examina, pero no se puede usar. Esto pasa a `None` cuando llegan la
/// fase V1 (Whisper) y la V2 (Kokoro) del plan de voz.
fn motor_de_voz_pendiente(variante: Variante) -> Option<String> {
    match variante {
        Variante::Whisper => Some(
            "IA LH reconoce este modelo de voz a texto (Whisper), pero el motor todavía no lo corre: llega con la fase V1 del plan de voz"
                .into(),
        ),
        Variante::Kokoro => Some(
            "IA LH reconoce este modelo de texto a voz (Kokoro), pero el motor todavía no lo corre: llega con la fase V2 del plan de voz"
                .into(),
        ),
        Variante::Texto(_) => None,
    }
}

fn motivo(v: &Value, arquitectura: &str) -> Option<String> {
    if let Some(m) = motivo_cuantizado(v) {
        return Some(m);
    }
    // La arquitectura primero: el config.json de otra no tiene por qué traer los campos de las que hay.
    if Arquitectura::reconocer(v).is_err() {
        return Some(format!(
            "IA LH todavía no corre la arquitectura {}: por ahora {}",
            if arquitectura.is_empty() {
                "desconocida"
            } else {
                arquitectura
            },
            Arquitectura::soportadas()
        ));
    }
    match Config::desde_json(&v.to_string()) {
        Ok(_) => None,
        Err(Error::NoSoportado(s)) => Some(format!("usa algo que el motor todavía no tiene: {s}")),
        Err(e) => Some(e.to_string()),
    }
}

/// La carpeta de los pesos que se usan: `carpeta/q4` si tiene una cuantización terminada (`solh-ia cuantizar`, M9), si no la del
/// modelo.
pub fn carpeta_pesos(carpeta: &std::path::Path) -> std::path::PathBuf {
    let q4 = carpeta.join("q4");
    if q4.join("cuantizacion.json").is_file() && q4.join("model.safetensors").is_file() {
        q4
    } else {
        carpeta.to_path_buf()
    }
}

/// Bytes de los pesos que se usan de un modelo bajado (los cuantizados, si hay).
pub fn bytes_pesos(carpeta: &std::path::Path) -> u64 {
    bytes_safetensors(&carpeta_pesos(carpeta))
}

/// La suma de los `.safetensors` de una carpeta.
pub fn bytes_safetensors(carpeta: &std::path::Path) -> u64 {
    std::fs::read_dir(carpeta)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".safetensors"))
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

impl Requisitos {
    pub fn soportado(&self) -> bool {
        self.motivo.is_none()
    }

    /// Si vale la pena bajarlo: o se puede usar, o es un modelo de voz válido cuyo motor todavía no llegó.
    pub fn bajable(&self) -> bool {
        self.soportado() || self.motor_pendiente
    }

    /// Si se puede ofrecer para chatear: es de texto y el motor lo corre.
    pub fn sirve_para_chat(&self) -> bool {
        self.tarea == Tarea::Texto && self.soportado()
    }

    /// VRAM para los pesos (`pesos` bytes) con `contexto` tokens.
    pub fn vram(&self, pesos: u64, contexto: usize) -> Option<u64> {
        Some(pesos + self.trabajo? + MARGEN + self.kv_por_token? * contexto as u64)
    }

    /// Cuántos tokens de contexto entran en `vram` bytes con estos pesos, hasta `contexto_max`. `None`: no se sabe (faltan
    /// dimensiones); `Some(0)`: ni los pesos entran.
    pub fn contexto_que_entra(&self, pesos: u64, vram: u64) -> Option<usize> {
        let fijo = pesos + self.trabajo? + MARGEN;
        let libre = vram.saturating_sub(fijo);
        let tokens = (libre / self.kv_por_token?) as usize;
        Some(self.contexto_max.map_or(tokens, |m| tokens.min(m)))
    }
}

