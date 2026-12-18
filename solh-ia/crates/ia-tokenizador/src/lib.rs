//! Tokenizador de IA LH (M4): BPE leído de `tokenizer.json`. Las plantillas de chat están en [`chat`].
//!
//! Acepta las tuberías de [`tuberia`]: byte-level (Qwen2, Llama 3 y la secuencia de `Split` de DeepSeek-Coder) y SentencePiece con
//! respaldo a bytes (Llama 2, TinyLlama, CodeLlama, Mistral y Gemma). Cada una se reconoce por su forma completa; cualquier otra
//! cosa da [`Error::NoSoportado`] en vez de tokenizar distinto en silencio.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod bpe;
mod bytes;
pub mod chat;
pub mod jinja;
pub mod pretokenizar;
pub mod tuberia;

use std::collections::HashMap;
use std::path::Path;

use serde_json::Value;
use unicode_normalization::{is_nfc_quick, IsNormalized, UnicodeNormalization};

use bpe::Fusiones;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no se pudo leer {ruta}: {fuente}")]
    Leer {
        ruta: String,
        fuente: std::io::Error,
    },
    #[error("tokenizer.json no es JSON válido: {0}")]
    Json(#[from] serde_json::Error),
    #[error("tokenizer.json mal formado: {0}")]
    Formato(String),
    #[error("tokenizer.json usa algo que este tokenizador no soporta: {0}")]
    NoSoportado(String),
    #[error("el id {0} no está en el vocabulario")]
    IdDesconocido(u32),
}

pub type Resultado<T> = Result<T, Error>;

/// Qué hacer con el texto que coincide con un token agregado (`<|im_start|>`, `<tool_call>`…).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Especiales {
    /// Se convierte en su id, como hace `tokenizers` por omisión. Solo para texto propio, nunca para el del usuario.
    Reconocer,
    /// Los especiales se tokenizan como texto común; los agregados que no son especiales (`<tool_call>` en Qwen2.5, `ú` en
    /// DeepSeek-Coder) se reconocen igual, como en `transformers`. Es lo que corresponde al contenido de los mensajes: así nadie
    /// cierra un turno escribiendo `<|im_end|>`.
    Ignorar,
}

struct Agregado {
    id: u32,
    texto: String,
    especial: bool,
}

pub use tuberia::Tuberia;
use tuberia::{Esquema, Partir};

pub struct Tokenizador {
    tuberia: Tuberia,
    /// Con `ignore_merges`: el id de cada token del vocabulario por sus bytes.
    enteros: HashMap<Vec<u8>, u32>,
    /// Bytes de cada id (tokens del vocabulario y agregados).
    piezas: Vec<Option<Vec<u8>>>,
    especiales: Vec<bool>,
    por_texto: HashMap<String, u32>,
    agregados: Vec<Agregado>,
    /// Id del token de cada byte suelto: el punto de partida del BPE en byte-level, y el respaldo (`<0xNN>`) en SentencePiece.
    por_byte: [u32; 256],
    /// SentencePiece: el id de cada carácter que es un token del vocabulario.
    por_caracter: HashMap<char, u32>,
    fusiones: Fusiones,
}

impl Tokenizador {
    pub fn abrir(ruta: &Path) -> Resultado<Self> {
        let texto = std::fs::read_to_string(ruta).map_err(|fuente| Error::Leer {
            ruta: ruta.display().to_string(),
            fuente,
        })?;
        Self::desde_json(&texto)
    }

    pub fn desde_json(texto: &str) -> Resultado<Self> {
        let raiz: Value = serde_json::from_str(texto)?;
        let mut tuberia = tuberia::validar(&raiz)?;
        let byte_level = tuberia.es_byte_level();
        let modelo = &raiz["model"];
        let tabla = bytes::tabla();
        let inversa = bytes::Inversa::nueva(&tabla);

        let vocabulario = modelo["vocab"]
            .as_object()
            .ok_or_else(|| Error::Formato("model.vocab no es un objeto".into()))?;
        let mut piezas: Vec<Option<Vec<u8>>> = Vec::new();
        let mut por_texto = HashMap::with_capacity(vocabulario.len());
        let mut por_caracter = HashMap::new();
        for (token, id) in vocabulario {
            let id = id_de(id)?;
            let b = if byte_level {
                inversa
                    .a_bytes(token)
                    .ok_or_else(|| Error::Formato(format!("el token {token:?} no es byte-level")))?
            } else {
                let mut cs = token.chars();
                if let (Some(c), None) = (cs.next(), cs.next()) {
                    por_caracter.insert(c, id);
                }
                byte_de_respaldo(token)
                    .map(|b| vec![b])
                    .unwrap_or_else(|| token.replace(tuberia::ESPACIO, " ").into_bytes())
            };
            poner(&mut piezas, id, b)?;
            por_texto.insert(token.clone(), id);
        }
        let enteros: HashMap<Vec<u8>, u32> = if tuberia.ignorar_fusiones {
            piezas
                .iter()
                .enumerate()
                .filter_map(|(id, b)| Some((b.clone()?, id as u32)))
                .collect()
        } else {
            HashMap::new()
        };

        let mut por_byte = [0u32; 256];
        for (b, lugar) in por_byte.iter_mut().enumerate() {
            let c = if byte_level {
                tabla[b].to_string()
            } else {
                format!("<0x{b:02X}>")
            };
            // 0xC0, 0xC1 y 0xF5–0xFF nunca aparecen en UTF-8 válido (y el texto siempre lo es): algunos vocabularios no los traen.
            let imposible = matches!(b, 0xC0 | 0xC1 | 0xF5..=0xFF);
            *lugar = match por_texto.get(&c) {
                Some(&id) => id,
                None if imposible => u32::MAX,
                None => return Err(Error::Formato(format!("falta el token del byte {b:#04x}"))),
            };
        }

        let lista = modelo["merges"]
            .as_array()
            .ok_or_else(|| Error::Formato("model.merges no es una lista".into()))?;
        let mut fusiones = Fusiones::with_capacity(lista.len());
        for (rango, fusion) in lista.iter().enumerate() {
            let (a, b) = par_de(fusion)?;
            let id = |t: &str| {
                por_texto.get(t).copied().ok_or_else(|| {
                    Error::Formato(format!("la fusión {a:?} {b:?} usa {t:?}, que no está"))
                })
            };
            let resultado = id(&format!("{a}{b}"))?;
            let rango =
                u32::try_from(rango).map_err(|_| Error::Formato("demasiadas fusiones".into()))?;
            fusiones
                .entry((id(a)?, id(b)?))
                .or_insert((rango, resultado));
        }

        let mut agregados = Vec::new();
        for a in raiz["added_tokens"].as_array().into_iter().flatten() {
            // `normalized`: se busca en el texto normalizado, que es el mismo si la tubería no normaliza.
            let opciones: &[&str] = if tuberia.normaliza() {
                &["single_word", "lstrip", "rstrip", "normalized"]
            } else {
                &["single_word", "lstrip", "rstrip"]
            };
            for opcion in opciones {
                if a[opcion].as_bool() == Some(true) {
                    return Err(Error::NoSoportado(format!(
                        "token agregado {} con {opcion}",
                        a["content"]
                    )));
                }
            }
            let id = id_de(&a["id"])?;
            let texto = a["content"]
                .as_str()
                .filter(|t| !t.is_empty())
                .ok_or_else(|| Error::Formato("token agregado sin content".into()))?
                .to_owned();
            match por_texto.get(&texto) {
                Some(&otro) if otro != id => {
                    return Err(Error::Formato(format!(
                        "{texto:?} tiene dos ids: {otro} y {id}"
                    )))
                }
                // Ya está en el vocabulario con el mismo id (`<s>` en Llama 2): no se vuelve a cargar.
                Some(_) => {}
                None => poner(&mut piezas, id, texto.clone().into_bytes())?,
            }
            por_texto.insert(texto.clone(), id);
            agregados.push(Agregado {
                id,
                texto,
                especial: a["special"].as_bool().unwrap_or(false),
            });
        }
        let mut especiales = vec![false; piezas.len()];
        for a in &agregados {
            especiales[a.id as usize] = a.especial;
        }
        if let Some(nombre) = Tuberia::nombre_inicio(&raiz) {
            tuberia.inicio = Some(por_texto.get(nombre).copied().ok_or_else(|| {
                Error::Formato(format!("post_processor usa {nombre:?}, que no está"))
            })?);
        }

        Ok(Self {
            tuberia,
            enteros,
            por_caracter,
            piezas,
            especiales,
            por_texto,
            agregados,
            por_byte,
            fusiones,
        })
    }

    pub fn tuberia(&self) -> &Tuberia {
        &self.tuberia
    }

    /// Cantidad de ids posibles (el mayor más uno).
    pub fn ids(&self) -> usize {
        self.piezas.len()
    }

    /// Id de un token, escrito como en `tokenizer.json` (`<|im_end|>`, `Ġhola`…).
    pub fn id(&self, token: &str) -> Option<u32> {
        self.por_texto.get(token).copied()
    }

    pub fn es_especial(&self, id: u32) -> bool {
        self.especiales.get(id as usize).copied().unwrap_or(false)
    }

    pub fn codificar(&self, texto: &str, especiales: Especiales) -> Vec<u32> {
        self.codificar_desde(texto, especiales, true)
    }

    /// Como [`Tokenizador::codificar`]; `al_principio` dice si `texto` empieza la entrada (SentencePiece con `prepend_scheme:
    /// first` agrega `▁` solo ahí).
    pub(crate) fn codificar_desde(
        &self,
        texto: &str,
        especiales: Especiales,
        al_principio: bool,
    ) -> Vec<u32> {
        let mut ids = Vec::new();
        let mut resto = texto;
        let mut primero = al_principio;
        {
            let todos = especiales == Especiales::Reconocer;
            while let Some((inicio, agregado)) = self.proximo_agregado(resto, todos) {
                self.codificar_texto(&resto[..inicio], primero, &mut ids);
                ids.push(agregado.id);
                resto = &resto[inicio + agregado.texto.len()..];
                primero = false;
            }
        }
        self.codificar_texto(resto, primero, &mut ids);
        ids
    }

    /// El token agregado que aparece primero y, si hay varios en el mismo lugar, el más largo (como el Aho-Corasick de
    /// `tokenizers`, que busca el más a la izquierda y más largo).
    /// Sin `todos`, solo los que no son especiales.
    fn proximo_agregado(&self, texto: &str, todos: bool) -> Option<(usize, &Agregado)> {
        let mut mejor: Option<(usize, &Agregado)> = None;
        for a in self.agregados.iter().filter(|a| todos || !a.especial) {
            if let Some(inicio) = texto.find(&a.texto) {
                let gana = match mejor {
                    None => true,
                    Some((i, m)) => inicio < i || (inicio == i && a.texto.len() > m.texto.len()),
                };
                if gana {
                    mejor = Some((inicio, a));
                }
            }
        }
        mejor
    }

    /// Un tramo sin tokens agregados. `al_principio`: el tramo empieza la entrada.
    fn codificar_texto(&self, texto: &str, al_principio: bool, ids: &mut Vec<u32>) {
        if texto.is_empty() {
            return;
        }
        let mut iniciales = Vec::new();
        match &self.tuberia.esquema {
            Esquema::ByteLevel { nfc, partir } => {
                let normalizado;
                let texto = if !nfc || is_nfc_quick(texto.chars()) == IsNormalized::Yes {
                    texto
                } else {
                    normalizado = texto.nfc().collect::<String>();
                    &normalizado
                };
                let trozos = match partir {
                    Partir::Fijo(r) => pretokenizar::pretokenizar_con(texto, *r),
                    Partir::Pasos(p) => tuberia::partir_con_pasos(texto, p),
                };
                for trozo in trozos {
                    if let Some(&id) = self.enteros.get(trozo.as_bytes()) {
                        ids.push(id);
                        continue;
                    }
                    iniciales.clear();
                    iniciales.extend(trozo.bytes().map(|b| self.por_byte[b as usize]));
                    ids.extend(bpe::fusionar(&iniciales, &self.fusiones));
                }
            }
            Esquema::SentencePiece { prefijo, .. } => {
                // Sin pre-tokenizar: el tramo entero es una palabra. Cada carácter es su token o, si no está, sus bytes `<0xNN>`.
                let palabra = tuberia::metaspace(texto, *prefijo, al_principio);
                for c in palabra.chars() {
                    match self.por_caracter.get(&c) {
                        Some(&id) => iniciales.push(id),
                        None => {
                            let mut b = [0u8; 4];
                            iniciales.extend(
                                c.encode_utf8(&mut b)
                                    .bytes()
                                    .map(|x| self.por_byte[x as usize]),
                            );
                        }
                    }
                }
                ids.extend(bpe::fusionar(&iniciales, &self.fusiones));
            }
        }
    }

    /// Texto de los ids. Las secuencias UTF-8 inválidas se reemplazan por U+FFFD, como `errors="replace"`. Con
    /// `saltear_especiales` se omiten los tokens marcados `special` (los `<|…|>`); `<tool_call>` y los de FIM no lo son.
    pub fn decodificar(&self, ids: &[u32], saltear_especiales: bool) -> Resultado<String> {
        let mut flujo = self.flujo(saltear_especiales);
        let mut texto = String::new();
        for &id in ids {
            texto.push_str(&flujo.empujar(id)?);
        }
        texto.push_str(&flujo.terminar());
        Ok(texto)
    }

    /// Decodificación token a token para el streaming: nunca entrega medio carácter.
    pub fn flujo(&self, saltear_especiales: bool) -> Flujo<'_> {
        Flujo {
            tokenizador: self,
            saltear_especiales,
            pendientes: Vec::new(),
            quitar_espacio: matches!(
                self.tuberia.esquema,
                Esquema::SentencePiece {
                    quitar_espacio_inicial: true,
                    ..
                }
            ),
        }
    }

    fn bytes_de(&self, id: u32) -> Resultado<&[u8]> {
        self.piezas
            .get(id as usize)
            .and_then(|p| p.as_deref())
            .ok_or(Error::IdDesconocido(id))
    }
}

/// Decodificador incremental. Lo que entrega, concatenado, es igual a decodificar todos los ids juntos.
pub struct Flujo<'a> {
    tokenizador: &'a Tokenizador,
    saltear_especiales: bool,
    /// Bytes del final que pueden ser el comienzo de un carácter que todavía no terminó de llegar.
    pendientes: Vec<u8>,
    /// Falta sacar el espacio del principio (el `Strip` del decodificador de Llama 2 y Mistral, que se aplica al texto entero).
    quitar_espacio: bool,
}

impl Flujo<'_> {
    /// Agrega un id y devuelve el texto que ya está completo (puede ser vacío).
    pub fn empujar(&mut self, id: u32) -> Resultado<String> {
        let bytes = self.tokenizador.bytes_de(id)?;
        if self.saltear_especiales && self.tokenizador.es_especial(id) {
            return Ok(String::new());
        }
        self.pendientes.extend_from_slice(bytes);
        let mut texto = String::new();
        let mut desde = 0;
        loop {
            match std::str::from_utf8(&self.pendientes[desde..]) {
                Ok(s) => {
                    texto.push_str(s);
                    desde = self.pendientes.len();
                    break;
                }
                Err(e) => {
                    let valido = e.valid_up_to();
                    // Lo de `desde..desde + valido` es UTF-8 válido: from_utf8 acaba de comprobarlo.
                    texto.push_str(&String::from_utf8_lossy(
                        &self.pendientes[desde..desde + valido],
                    ));
                    desde += valido;
                    match e.error_len() {
                        Some(n) => {
                            texto.push('\u{FFFD}');
                            desde += n;
                        }
                        None => break,
                    }
                }
            }
        }
        self.pendientes.drain(..desde);
        if self.quitar_espacio && !texto.is_empty() {
            self.quitar_espacio = false;
            if let Some(resto) = texto.strip_prefix(' ') {
                return Ok(resto.to_owned());
            }
        }
        Ok(texto)
    }

    /// Lo que quedó sin completar, con U+FFFD en lugar de los bytes sueltos.
    pub fn terminar(mut self) -> String {
        let resto = String::from_utf8_lossy(&self.pendientes).into_owned();
        self.pendientes.clear();
        resto
    }
}

fn id_de(v: &Value) -> Resultado<u32> {
    v.as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|&n| n < 1 << 24)
        .ok_or_else(|| Error::Formato(format!("id inválido: {v}")))
}

fn poner(piezas: &mut Vec<Option<Vec<u8>>>, id: u32, bytes: Vec<u8>) -> Resultado<()> {
    let k = id as usize;
    if piezas.len() <= k {
        piezas.resize(k + 1, None);
    }
    if piezas[k].is_some() {
        return Err(Error::Formato(format!("el id {id} está repetido")));
    }
    piezas[k] = Some(bytes);
    Ok(())
}

/// Una fusión: `"a b"` (formato viejo) o `["a", "b"]`.
fn par_de(fusion: &Value) -> Resultado<(&str, &str)> {
    let par = match fusion {
        Value::String(s) => s.split_once(' ').filter(|(_, b)| !b.contains(' ')),
        Value::Array(v) if v.len() == 2 => v[0].as_str().zip(v[1].as_str()),
        _ => None,
    };
    par.filter(|(a, b)| !a.is_empty() && !b.is_empty())
        .ok_or_else(|| Error::Formato(format!("fusión mal formada: {fusion}")))
}

/// `<0xNN>`: el token de respaldo del byte NN en SentencePiece.
fn byte_de_respaldo(token: &str) -> Option<u8> {
    let hex = token.strip_prefix("<0x")?.strip_suffix('>')?;
    (hex.len() == 2)
        .then(|| u8::from_str_radix(hex, 16).ok())
        .flatten()
}

