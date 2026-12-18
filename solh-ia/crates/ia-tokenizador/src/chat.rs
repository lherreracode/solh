//! Plantillas de chat ([`Plantilla`]): la de Qwen2.5 escrita como código, que reproduce la del modelo incluidas las herramientas
//! (`tools`) y las llamadas del asistente (`tool_calls`), y para los demás modelos la Jinja de su `tokenizer_config.json`
//! ([`crate::jinja`]). Se usa la de código cuando el `chat_template` es exactamente el de Qwen2.5 (`plantillas/qwen2.5.jinja`):
//! se elige por la plantilla, no por la arquitectura, porque hay modelos Qwen2 con otra.
//!
//! Hay una diferencia buscada: el texto de la plantilla reconoce los tokens especiales, pero el contenido de los mensajes, los
//! nombres y el JSON se tokenizan como texto común. Con `apply_chat_template` + `encode`, un mensaje que dice `<|im_end|>` cierra
//! el turno; acá no. Sin ese texto en el contenido, los ids son idénticos.
use serde_json::Value;

use crate::jinja::{PlantillaJinja, Variables};
use crate::{Error, Especiales, Resultado, Tokenizador};

/// El `chat_template` de Qwen2.5 y Qwen2.5-Coder (todos los tamaños, igual en cada revisión fijada del catálogo).
const QWEN25: &str = include_str!("../plantillas/qwen2.5.jinja");

/// La plantilla de chat de un modelo.
#[derive(Debug, Clone)]
pub enum Plantilla {
    /// La de Qwen2.5, escrita como código ([`qwen2`]).
    Qwen25,
    Jinja(PlantillaJinja),
}

impl Plantilla {
    /// La del `tokenizer_config.json` del modelo (el texto).
    pub fn desde_config(texto: &str) -> Resultado<Self> {
        let v: Value = serde_json::from_str(texto)?;
        // `chat_template` es un texto o, en algunos modelos, una lista de {name, template}: se usa la «default».
        let fuente = match &v["chat_template"] {
            Value::String(t) => Some(t.clone()),
            Value::Array(a) => a
                .iter()
                .find(|x| x["name"] == "default")
                .and_then(|x| x["template"].as_str())
                .map(str::to_owned),
            _ => None,
        }
        .ok_or_else(|| {
            Error::NoSoportado(
                "tokenizer_config.json no trae chat_template (¿es un modelo base y no uno Instruct?)".into(),
            )
        })?;
        if fuente == QWEN25 {
            return Ok(Self::Qwen25);
        }
        let especial = |nombre: &str| match &v[nombre] {
            Value::String(s) => Some(s.clone()),
            Value::Object(o) => o.get("content").and_then(Value::as_str).map(str::to_owned),
            _ => None,
        };
        Ok(Self::Jinja(PlantillaJinja::nueva(
            fuente,
            especial("bos_token"),
            especial("eos_token"),
        )?))
    }

    /// Las piezas del prompt. `variables`: la fecha de `strftime_now` y `enable_thinking` (solo las usan algunas plantillas Jinja).
    pub fn piezas(
        &self,
        mensajes: &[Mensaje],
        herramientas: &[Value],
        abrir_respuesta: bool,
        variables: impl Into<Variables>,
    ) -> Resultado<Vec<Pieza>> {
        match self {
            Self::Qwen25 => Ok(qwen2(mensajes, herramientas, abrir_respuesta)),
            Self::Jinja(_) if !herramientas.is_empty() => Err(Error::NoSoportado(
                "herramientas con una plantilla Jinja: por ahora solo con la de Qwen2.5".into(),
            )),
            Self::Jinja(j) => j.piezas(mensajes, abrir_respuesta, variables),
        }
    }
}

/// Lo que pone la plantilla cuando la conversación no empieza con un mensaje de sistema.
pub const SISTEMA_POR_OMISION: &str =
    "You are Qwen, created by Alibaba Cloud. You are a helpful assistant.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rol {
    Sistema,
    Usuario,
    Asistente,
    Herramienta,
}

impl Rol {
    pub(crate) fn nombre(self) -> &'static str {
        match self {
            Rol::Sistema => "system",
            Rol::Usuario => "user",
            Rol::Asistente => "assistant",
            Rol::Herramienta => "tool",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Llamada {
    pub nombre: String,
    pub argumentos: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mensaje {
    pub rol: Rol,
    pub contenido: String,
    /// Llamadas a herramientas del asistente. Vacío en los demás roles.
    pub llamadas: Vec<Llamada>,
}

impl Mensaje {
    pub fn nuevo(rol: Rol, contenido: impl Into<String>) -> Self {
        Self {
            rol,
            contenido: contenido.into(),
            llamadas: Vec::new(),
        }
    }
}

/// Un pedazo del prompt: texto de la plantilla (reconoce tokens especiales) o contenido (no los reconoce).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pieza {
    Plantilla(String),
    Contenido(String),
}

#[derive(Default)]
struct Prompt(Vec<Pieza>);

impl Prompt {
    fn plantilla(&mut self, s: &str) {
        self.0.push(Pieza::Plantilla(s.to_owned()));
    }
    fn contenido(&mut self, s: &str) {
        self.0.push(Pieza::Contenido(s.to_owned()));
    }
}

/// Arma el prompt de una conversación. Con `abrir_respuesta` termina con `<|im_start|>assistant\n` (`add_generation_prompt`).
pub fn qwen2(mensajes: &[Mensaje], herramientas: &[Value], abrir_respuesta: bool) -> Vec<Pieza> {
    let mut p = Prompt::default();
    let sistema = mensajes.first().filter(|m| m.rol == Rol::Sistema);

    p.plantilla("<|im_start|>system\n");
    match sistema {
        Some(m) => p.contenido(&m.contenido),
        None => p.plantilla(SISTEMA_POR_OMISION),
    }
    if herramientas.is_empty() {
        p.plantilla("<|im_end|>\n");
    } else {
        p.plantilla(
            "\n\n# Tools\n\nYou may call one or more functions to assist with the user query.\n\nYou are provided with \
             function signatures within <tools></tools> XML tags:\n<tools>",
        );
        for h in herramientas {
            p.plantilla("\n");
            p.contenido(&a_json(h));
        }
        p.plantilla(
            "\n</tools>\n\nFor each function call, return a json object with function name and arguments within \
             <tool_call></tool_call> XML tags:\n<tool_call>\n{\"name\": <function-name>, \"arguments\": \
             <args-json-object>}\n</tool_call><|im_end|>\n",
        );
    }

    for (k, m) in mensajes.iter().enumerate() {
        match m.rol {
            // El primero ya está arriba.
            Rol::Sistema if k == 0 => {}
            Rol::Usuario | Rol::Sistema => {
                abrir(&mut p, m.rol);
                p.contenido(&m.contenido);
                p.plantilla("<|im_end|>\n");
            }
            Rol::Asistente if m.llamadas.is_empty() => {
                abrir(&mut p, m.rol);
                p.contenido(&m.contenido);
                p.plantilla("<|im_end|>\n");
            }
            Rol::Asistente => {
                p.plantilla("<|im_start|>assistant");
                if !m.contenido.is_empty() {
                    p.plantilla("\n");
                    p.contenido(&m.contenido);
                }
                for l in &m.llamadas {
                    p.plantilla("\n<tool_call>\n{\"name\": \"");
                    p.contenido(&l.nombre);
                    p.plantilla("\", \"arguments\": ");
                    p.contenido(&a_json(&l.argumentos));
                    p.plantilla("}\n</tool_call>");
                }
                p.plantilla("<|im_end|>\n");
            }
            Rol::Herramienta => {
                let anterior = k.checked_sub(1).map(|a| mensajes[a].rol);
                let siguiente = mensajes.get(k + 1).map(|s| s.rol);
                if anterior != Some(Rol::Herramienta) {
                    p.plantilla("<|im_start|>user");
                }
                p.plantilla("\n<tool_response>\n");
                p.contenido(&m.contenido);
                p.plantilla("\n</tool_response>");
                if siguiente != Some(Rol::Herramienta) {
                    p.plantilla("<|im_end|>\n");
                }
            }
        }
    }
    if abrir_respuesta {
        p.plantilla("<|im_start|>assistant\n");
    }
    p.0
}

fn abrir(p: &mut Prompt, rol: Rol) {
    p.plantilla("<|im_start|>");
    p.plantilla(rol.nombre());
    p.plantilla("\n");
}

/// El filtro `tojson` de `transformers`: `json.dumps(x, ensure_ascii=False)`, con `", "` y `": "` como separadores y las claves en
/// el orden en que vinieron.
pub fn a_json(v: &Value) -> String {
    a_json_con(v, None)
}

/// Como [`a_json`], con `indent` de `json.dumps`: cada elemento en su línea, con `,` como separador.
pub fn a_json_con(v: &Value, sangria: Option<usize>) -> String {
    let mut s = String::new();
    escribir_json(v, &mut s, sangria, 0);
    s
}

fn escribir_json(v: &Value, s: &mut String, sangria: Option<usize>, nivel: usize) {
    // Entre elementos: ", " sin sangría; ",\n" y la sangría del nivel con ella.
    let salto = |s: &mut String, nivel: usize| {
        if let Some(n) = sangria {
            s.push('\n');
            s.push_str(&" ".repeat(n * nivel));
        }
    };
    let coma = if sangria.is_some() { "," } else { ", " };
    match v {
        Value::Array(a) if !a.is_empty() => {
            s.push('[');
            for (k, x) in a.iter().enumerate() {
                if k > 0 {
                    s.push_str(coma);
                }
                salto(s, nivel + 1);
                escribir_json(x, s, sangria, nivel + 1);
            }
            salto(s, nivel);
            s.push(']');
        }
        Value::Object(o) if !o.is_empty() => {
            s.push('{');
            for (k, (clave, x)) in o.iter().enumerate() {
                if k > 0 {
                    s.push_str(coma);
                }
                salto(s, nivel + 1);
                s.push_str(&Value::String(clave.clone()).to_string());
                s.push_str(": ");
                escribir_json(x, s, sangria, nivel + 1);
            }
            salto(s, nivel);
            s.push('}');
        }
        Value::Array(_) => s.push_str("[]"),
        Value::Object(_) => s.push_str("{}"),
        // Cadenas, números, booleanos y null: serde_json escapa igual que Python (\n, \t, \u001f…) y no toca lo que no es ASCII.
        otro => s.push_str(&otro.to_string()),
    }
}

impl Tokenizador {
    /// Ids del prompt: las piezas seguidas de texto se juntan antes del BPE, como si fueran una sola cadena.
    pub fn codificar_piezas(&self, piezas: &[Pieza]) -> Vec<u32> {
        let mut ids = Vec::new();
        let mut texto = String::new();
        for pieza in piezas {
            match pieza {
                Pieza::Contenido(c) => texto.push_str(c),
                Pieza::Plantilla(t) => {
                    let mut resto = t.as_str();
                    while let Some((inicio, agregado)) = self.proximo_agregado(resto, true) {
                        texto.push_str(&resto[..inicio]);
                        ids.extend(self.codificar_desde(
                            &texto,
                            Especiales::Ignorar,
                            ids.is_empty(),
                        ));
                        texto.clear();
                        ids.push(agregado.id);
                        resto = &resto[inicio + agregado.texto.len()..];
                    }
                    texto.push_str(resto);
                }
            }
        }
        ids.extend(self.codificar_desde(&texto, Especiales::Ignorar, ids.is_empty()));
        ids
    }

    /// Los ids de una conversación con la plantilla del modelo. `variables`: una [`crate::jinja::Fecha`] o [`Variables`].
    pub fn codificar_conversacion(
        &self,
        plantilla: &Plantilla,
        mensajes: &[Mensaje],
        abrir_respuesta: bool,
        variables: impl Into<Variables>,
    ) -> Resultado<Vec<u32>> {
        Ok(self.codificar_piezas(&plantilla.piezas(mensajes, &[], abrir_respuesta, variables)?))
    }

    /// Atajo: la plantilla de Qwen2 y sus ids.
    pub fn codificar_chat(
        &self,
        mensajes: &[Mensaje],
        herramientas: &[Value],
        abrir_respuesta: bool,
    ) -> Vec<u32> {
        self.codificar_piezas(&qwen2(mensajes, herramientas, abrir_respuesta))
    }
}
