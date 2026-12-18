//! Modelos sugeridos. Es solo una ayuda para elegir: se puede bajar cualquier repositorio público que IA LH pueda usar (ver
//! `solh-ia examinar`).
//!
//! Datos tomados de la API de Hugging Face el 2026-11-30: el commit de `main` (queda fijado), la licencia que declara cada
//! repositorio (la definitiva es su `LICENSE`, que se baja con el modelo) y el tamaño de los pesos en bf16, 2 bytes por parámetro
//! (el archivo suma unos KB de encabezado). En `catalogo/` está el `config.json` de cada uno en esa revisión.
use serde::Serialize;

use crate::hub::Perfil;

#[derive(Debug, Clone, Serialize)]
pub struct Sugerido {
    pub repo: &'static str,
    pub nombre: &'static str,
    pub descripcion: &'static str,
    /// Commit fijado. Sin él, se baja el último commit de `main` y queda anotado en `modelo.json`.
    pub revision: Option<&'static str>,
    /// Bytes de los pesos (aproximado).
    pub bytes: u64,
    pub licencia: &'static str,
    /// Para qué sirve: `texto`, `voz_a_texto` o `texto_a_voz` (los mismos nombres que `ia_modelo::Tarea::id`).
    pub tarea: &'static str,
    /// Las voces que se bajan con un modelo de texto a voz (`voices/<voz>.pt`); vacío en los demás.
    pub voces: &'static [&'static str],
    /// `config.json` del repo en `revision` (copiado en `catalogo/`), para saber qué pide el modelo sin consultar Hugging Face.
    #[serde(skip)]
    pub config: &'static str,
}

impl Sugerido {
    /// Qué archivos se aceptan al bajarlo (`hub::Perfil`).
    pub fn perfil(&self) -> Perfil {
        match self.tarea {
            "voz_a_texto" => Perfil::Whisper,
            "texto_a_voz" => Perfil::Kokoro {
                voces: self.voces.iter().map(|v| (*v).to_owned()).collect(),
            },
            _ => Perfil::Texto,
        }
    }
}

pub const SUGERIDOS: &[Sugerido] = &[
    Sugerido {
        repo: "Qwen/Qwen2.5-Coder-0.5B-Instruct",
        nombre: "Qwen2.5 Coder 0.5B",
        descripcion: "Programación. El más liviano: es con el que se prueba IA LH.",
        revision: Some("ea3f2471cf1b1f0db85067f1ef93848e38e88c25"),
        bytes: 988_097_824,
        licencia: "Apache-2.0",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/Qwen2.5-Coder-0.5B-Instruct.json"),
    },
    Sugerido {
        repo: "Qwen/Qwen2.5-Coder-1.5B-Instruct",
        nombre: "Qwen2.5 Coder 1.5B",
        descripcion: "Programación. Mejor que el 0.5B y todavía rápido.",
        revision: Some("2e1fd397ee46e1388853d2af2c993145b0f1098a"),
        bytes: 3_087_428_608,
        licencia: "Apache-2.0",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/Qwen2.5-Coder-1.5B-Instruct.json"),
    },
    Sugerido {
        repo: "Qwen/Qwen2.5-Coder-3B-Instruct",
        nombre: "Qwen2.5 Coder 3B",
        descripcion: "Programación. Ocupa unos 6 GB de VRAM.",
        revision: Some("488639f1ff808d1d3d0ba301aef8c11461451ec5"),
        bytes: 6_171_877_376,
        licencia: "Qwen Research (uso no comercial)",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/Qwen2.5-Coder-3B-Instruct.json"),
    },
    Sugerido {
        repo: "Qwen/Qwen2.5-Coder-7B-Instruct",
        nombre: "Qwen2.5 Coder 7B",
        descripcion: "Programación. El más preciso para revisar código. Se cuantiza a 4 bits en tu equipo al bajarlo (5,5 GB).",
        revision: Some("c03e6d358207e414f1eca0bb1891e29f1db0e242"),
        bytes: 15_231_233_024,
        licencia: "Apache-2.0",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/Qwen2.5-Coder-7B-Instruct.json"),
    },
    Sugerido {
        repo: "Qwen/Qwen2.5-0.5B-Instruct",
        nombre: "Qwen2.5 0.5B",
        descripcion: "Uso general, liviano.",
        revision: Some("7ae557604adf67be50417f59c2c2f167def9a775"),
        bytes: 988_065_536,
        licencia: "Apache-2.0",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/Qwen2.5-0.5B-Instruct.json"),
    },
    Sugerido {
        repo: "Qwen/Qwen2.5-1.5B-Instruct",
        nombre: "Qwen2.5 1.5B",
        descripcion: "Uso general.",
        revision: Some("989aa7980e4cf806f80c7fef2b1adb7bc71aa306"),
        bytes: 3_087_428_608,
        licencia: "Apache-2.0",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/Qwen2.5-1.5B-Instruct.json"),
    },
    Sugerido {
        repo: "unsloth/Llama-3.2-1B-Instruct",
        nombre: "Llama 3.2 1B",
        descripcion: "Uso general, de Meta. Rápido (108 tokens/s en la RTX 3070). Es la copia pública de unsloth: el repositorio \
                      oficial pide aceptar la licencia en Hugging Face.",
        revision: Some("5a8abab4a5d6f164389b1079fb721cfab8d7126c"),
        bytes: 2_471_645_608,
        licencia: "Llama 3.2 Community License",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/Llama-3.2-1B-Instruct.json"),
    },
    Sugerido {
        repo: "deepseek-ai/deepseek-coder-1.3b-instruct",
        nombre: "DeepSeek-Coder 1.3B",
        descripcion: "Programación. Responde solo sobre código.",
        revision: Some("e063262dac8366fc1f28a4da0ff3c50ea66259ca"),
        bytes: 2_692_969_128,
        licencia: "DeepSeek License (permite uso comercial, con restricciones de uso)",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/deepseek-coder-1.3b-instruct.json"),
    },
    Sugerido {
        repo: "Qwen/Qwen3-0.6B",
        nombre: "Qwen3 0.6B",
        descripcion: "Uso general, liviano. «Piensa» antes de responder (en la revisión de código se le pide que no).",
        revision: Some("c1899de289a04d12100db370d81485cdf75e47ca"),
        bytes: 1_503_300_328,
        licencia: "Apache-2.0",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/Qwen3-0.6B.json"),
    },
    Sugerido {
        repo: "unsloth/gemma-3-1b-it",
        nombre: "Gemma 3 1B",
        descripcion: "Uso general, de Google. Es la copia pública de unsloth: el repositorio oficial pide aceptar la licencia.",
        revision: Some("5b11413a10db4e486ef16a20101fd028f8f2499c"),
        bytes: 1_999_811_208,
        licencia: "Gemma Terms of Use",
        tarea: "texto",
        voces: &[],
        config: include_str!("../catalogo/gemma-3-1b-it.json"),
    },
    Sugerido {
        repo: "openai/whisper-tiny",
        nombre: "Whisper tiny",
        descripcion: "Voz a texto, en varios idiomas (español incluido). El más liviano (151 MB): sirve para probar y para audios claros.",
        revision: Some("169d4a4341b33bc18d8881c4b69c2e104e1cc0af"),
        bytes: 151_061_672,
        licencia: "Apache-2.0",
        tarea: "voz_a_texto",
        voces: &[],
        config: include_str!("../catalogo/whisper-tiny.json"),
    },
    Sugerido {
        repo: "openai/whisper-base",
        nombre: "Whisper base",
        descripcion: "Voz a texto, en varios idiomas (español incluido). Un paso arriba de tiny (290 MB).",
        revision: Some("e37978b90ca9030d5170a5c07aadb050351a65bb"),
        bytes: 290_403_936,
        licencia: "Apache-2.0",
        tarea: "voz_a_texto",
        voces: &[],
        config: include_str!("../catalogo/whisper-base.json"),
    },
    Sugerido {
        repo: "openai/whisper-small",
        nombre: "Whisper small",
        descripcion: "Voz a texto, en varios idiomas (español incluido). Buen equilibrio entre precisión y tamaño (967 MB).",
        revision: Some("973afd24965f72e36ca33b3055d56a652f456b4d"),
        bytes: 966_995_080,
        licencia: "MIT",
        tarea: "voz_a_texto",
        voces: &[],
        config: include_str!("../catalogo/whisper-small.json"),
    },
    Sugerido {
        repo: "openai/whisper-large-v3-turbo",
        nombre: "Whisper large-v3 turbo",
        descripcion: "Voz a texto, en varios idiomas (español incluido). El más preciso de la lista (1,6 GB), con un decodificador liviano.",
        revision: Some("41f01f3fe87f28c78e2fbf8b568835947dd65ed9"),
        bytes: 1_617_824_864,
        licencia: "MIT",
        tarea: "voz_a_texto",
        voces: &[],
        config: include_str!("../catalogo/whisper-large-v3-turbo.json"),
    },
    Sugerido {
        repo: "hexgrad/Kokoro-82M",
        nombre: "Kokoro 82M",
        descripcion: "Texto a voz, 82 M de parámetros, sale a 24 kHz. Trae las voces en español ef_dora, em_alex y em_santa. Se convierte a Safetensors en tu equipo al bajarlo (ocupa el doble en disco).",
        revision: Some("f3ff3571791e39611d31c381e3a41a3af07b4987"),
        bytes: 327_212_226,
        licencia: "Apache-2.0",
        tarea: "texto_a_voz",
        voces: &["ef_dora", "em_alex", "em_santa"],
        config: include_str!("../catalogo/Kokoro-82M.json"),
    },
];

