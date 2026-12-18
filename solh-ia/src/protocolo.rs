//! Mensajes entre el servicio y el proceso `solh-ia motor`: un JSON por línea, por stdin (pedidos) y stdout (respuestas). El
//! motor procesa un pedido por vez; `cancelar` es la excepción y se atiende aunque haya una generación en curso.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Pedido {
    /// Carga el modelo de `carpeta` (descarga de la VRAM el que hubiera).
    Cargar {
        carpeta: String,
    },
    Generar {
        id: String,
        mensajes: Vec<MensajeChat>,
        #[serde(default)]
        parametros: Parametros,
    },
    /// Revisa los cambios del repo de `carpeta` con el modelo cargado (R3 de `docs/revisar.md`): el avance va en `avance` y el
    /// final en `revisado`. Se cancela con `cancelar` como una generación.
    Revisar {
        id: String,
        carpeta: String,
        #[serde(default)]
        base: Option<String>,
        /// Tokens por pedazo (prompt y respuesta). Por omisión, 8192.
        #[serde(default)]
        contexto: Option<usize>,
        /// Tokens de cada respuesta. Por omisión, 768.
        #[serde(default)]
        respuesta: Option<usize>,
        /// R5: con el agente (contexto del repo, análisis y herramientas). Más lento.
        #[serde(default)]
        agente: bool,
    },
    /// Le pide al agente que escribe (E5 de `docs/editar.md`) cambios en el proyecto de `carpeta`. No escribe en el disco: el avance
    /// va en `avance` (`hecho` = paso, `ruta` = herramienta y archivo, `hallazgos` = archivos cambiados) y los cambios propuestos en
    /// `propuesto`. Se cancela con `cancelar`.
    Editar {
        id: String,
        carpeta: String,
        pedido: String,
    },
    Cancelar {
        id: String,
    },
    /// Libera el modelo y la VRAM.
    Soltar,
    Estado,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MensajeChat {
    /// `system`, `user` o `assistant`.
    pub rol: String,
    pub contenido: String,
}

/// Lo que no venga sale de `generation_config.json` del modelo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parametros {
    pub temperatura: Option<f32>,
    pub top_k: Option<usize>,
    pub top_p: Option<f32>,
    pub penalizacion_repeticion: Option<f32>,
    pub semilla: Option<u64>,
    pub max_tokens: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case")]
pub enum Respuesta {
    Listo,
    Cargado {
        carpeta: String,
        capas: usize,
        contexto: usize,
        vram: u64,
        milisegundos: u64,
        /// Tokens de contexto que entran en la VRAM que quedó.
        #[serde(default)]
        contexto_util: usize,
    },
    Token {
        id: String,
        texto: String,
    },
    Fin {
        id: String,
        /// `parada`, `largo`, `contexto` o `cancelado`.
        motivo: String,
        tokens_prompt: usize,
        tokens: usize,
        /// Hasta el primer token.
        ttft_ms: u64,
        tokens_por_segundo: f64,
    },
    /// Avance de una revisión: `pedazos` al empezar; después, cada pedazo terminado.
    Avance {
        id: String,
        hecho: usize,
        total: usize,
        #[serde(skip_serializing_if = "Option::is_none", default)]
        ruta: Option<String>,
        hallazgos: usize,
    },
    /// Fin de una revisión (también si se canceló: trae lo revisado hasta ahí).
    Revisado {
        id: String,
        markdown: String,
        informe: serde_json::Value,
    },
    /// Fin de un pedido de edición: los cambios propuestos (con su diff) y el resumen (`editar::servicio::propuesta`).
    Propuesto {
        id: String,
        propuesta: serde_json::Value,
    },
    Soltado,
    Estado {
        carpeta: Option<String>,
        vram_usada: u64,
        vram_total: u64,
    },
    /// Un pedido que falló. `id` es el de la generación, si era una.
    Error {
        #[serde(skip_serializing_if = "Option::is_none", default)]
        id: Option<String>,
        mensaje: String,
    },
}
