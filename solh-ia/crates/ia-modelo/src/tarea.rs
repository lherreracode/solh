//! Para qué sirve un modelo (su **tarea**) y a qué familia pertenece (su **variante**).
//!
//! La tarea es explícita: un modelo de voz no se ofrece para chatear y uno de texto no se ofrece para transcribir. La familia se
//! reconoce por lo que declara el `config.json`, nunca adivinando (§1.4 de `PLAN-IA.md`): lo desconocido se rechaza con un mensaje.
use serde_json::Value;

use crate::config::Arquitectura;
use crate::voz;
use crate::Error;

/// Lo que hace un modelo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tarea {
    /// Texto a texto: chat, revisión y edición de código.
    Texto,
    /// Audio a texto: transcribir (Whisper).
    VozATexto,
    /// Texto a audio: hablar (Kokoro).
    TextoAVoz,
}

impl Tarea {
    pub const TODAS: [Tarea; 3] = [Self::Texto, Self::VozATexto, Self::TextoAVoz];

    /// El nombre estable que se guarda y viaja por la API.
    pub fn id(self) -> &'static str {
        match self {
            Self::Texto => "texto",
            Self::VozATexto => "voz_a_texto",
            Self::TextoAVoz => "texto_a_voz",
        }
    }

    /// Lo inverso de [`Tarea::id`]; `None` si no es una tarea conocida.
    pub fn desde_id(id: &str) -> Option<Self> {
        Self::TODAS.into_iter().find(|t| t.id() == id)
    }

    /// Para mensajes a quien eligió el modelo: «voz a texto».
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Texto => "texto",
            Self::VozATexto => "voz a texto",
            Self::TextoAVoz => "texto a voz",
        }
    }
}

/// La familia de un modelo: una arquitectura de texto o uno de los dos modelos de voz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variante {
    Texto(Arquitectura),
    /// Whisper (voz a texto).
    Whisper,
    /// Kokoro (texto a voz).
    Kokoro,
}

impl Variante {
    pub fn tarea(self) -> Tarea {
        match self {
            Self::Texto(_) => Tarea::Texto,
            Self::Whisper => Tarea::VozATexto,
            Self::Kokoro => Tarea::TextoAVoz,
        }
    }

    /// Cuál es, según `config.json`. Whisper y las arquitecturas de texto declaran `architectures` y `model_type`; Kokoro no declara
    /// ninguno y se reconoce por su firma (ver [`crate::voz`]).
    pub fn reconocer(v: &Value) -> Result<Self, Error> {
        if voz::declara_whisper(v) {
            return Ok(Self::Whisper);
        }
        if voz::declara_kokoro(v) {
            return Ok(Self::Kokoro);
        }
        Arquitectura::reconocer(v).map(Self::Texto)
    }
}

