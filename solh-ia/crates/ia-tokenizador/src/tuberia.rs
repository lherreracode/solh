//! Qué tuberías de `tokenizer.json` reproduce IA LH. Cada una se reconoce por su forma completa y se exigen todos sus campos: lo
//! que no encaja da [`Error::NoSoportado`] en vez de tokenizar distinto en silencio.
//!
//! - **Byte-level** (GPT-2): cada byte es un carácter del vocabulario y el texto se parte antes del BPE.
//!   - Con el regex de Qwen2 (y normalización NFC) o el de Llama 3 (y `ignore_merges`): escritos a mano en [`crate::pretokenizar`],
//!     porque usan lookahead.
//!   - Con una secuencia de `Split` (regex sin lookahead, comportamiento `Isolated`) y `Digits` (DeepSeek-Coder).
//! - **SentencePiece** (BPE con `▁` y respaldo a bytes `<0xNN>`): el texto no se parte; los espacios pasan a `▁` y, según la variante,
//!   se agrega uno al principio. Llama 2, TinyLlama y CodeLlama (normalizador `Prepend`), Mistral v0.3 (`Metaspace` con
//!   `prepend_scheme`) y Gemma (solo `Replace`).
use serde_json::{json, Value};

use crate::pretokenizar::Regex;
use crate::{Error, Resultado};

/// El reemplazo del espacio en SentencePiece.
pub const ESPACIO: char = '\u{2581}';

/// Un paso de la secuencia de pre-tokenizadores genérica.
#[derive(Debug, Clone)]
pub enum Paso {
    /// `Split` con `behavior: Isolated`: cada coincidencia es un trozo, y lo que queda entre coincidencias también.
    Partir(regex::Regex),
    /// `Digits`: con `individual`, cada dígito es un trozo; si no, cada racha de dígitos.
    Digitos { individual: bool },
}

/// Cómo se parte el texto en byte-level.
#[derive(Debug, Clone)]
pub enum Partir {
    /// El regex de Qwen2 o el de Llama 3, escrito a mano.
    Fijo(Regex),
    Pasos(Vec<Paso>),
}

/// Cuándo SentencePiece agrega `▁` al principio de un tramo de texto (lo que queda entre tokens agregados).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prefijo {
    /// Gemma.
    Nunca,
    /// Normalizador `Prepend` (Llama 2): a cada tramo no vacío, aunque ya empiece con `▁`.
    Siempre,
    /// `Metaspace` con `prepend_scheme: always`: a cada tramo que no empiece con `▁`.
    SiFalta,
    /// `Metaspace` con `prepend_scheme: first` (Mistral v0.3): solo al tramo que empieza el texto, si no empieza con `▁`.
    AlPrincipio,
}

#[derive(Debug, Clone)]
pub enum Esquema {
    ByteLevel {
        nfc: bool,
        partir: Partir,
    },
    SentencePiece {
        prefijo: Prefijo,
        /// El decodificador termina con `Strip` de un espacio al principio (Llama 2, Mistral).
        quitar_espacio_inicial: bool,
    },
}

/// Cómo se procesa el texto antes del BPE y después de él.
#[derive(Debug, Clone)]
pub struct Tuberia {
    pub esquema: Esquema,
    /// `ignore_merges` (Llama 3): un trozo que ya es un token del vocabulario no pasa por el BPE.
    pub ignorar_fusiones: bool,
    /// El token que el post-procesador pone al principio con `encode` (`<|begin_of_text|>`, `<s>`, `<bos>`…). `codificar` no lo
    /// agrega: lo pone la plantilla de chat.
    pub inicio: Option<u32>,
}

impl Tuberia {
    pub fn es_byte_level(&self) -> bool {
        matches!(self.esquema, Esquema::ByteLevel { .. })
    }

    /// Si el texto cambia antes de buscar los tokens agregados (NFC, o los espacios a `▁` de un normalizador). Con `Metaspace` el
    /// cambio viene después, en el pre-tokenizador.
    pub fn normaliza(&self) -> bool {
        match &self.esquema {
            Esquema::ByteLevel { nfc, .. } => *nfc,
            Esquema::SentencePiece { prefijo, .. } => {
                matches!(prefijo, Prefijo::Siempre | Prefijo::Nunca)
            }
        }
    }

    /// El regex fijo, si es una tubería byte-level de Qwen2 o Llama 3.
    pub fn regex(&self) -> Option<Regex> {
        match &self.esquema {
            Esquema::ByteLevel {
                partir: Partir::Fijo(r),
                ..
            } => Some(*r),
            _ => None,
        }
    }

    /// El nombre del token de inicio que agrega el post-procesador, si hay.
    pub(crate) fn nombre_inicio(raiz: &Value) -> Option<&str> {
        let pp = &raiz["post_processor"];
        let plantilla = if pp["type"] == "TemplateProcessing" {
            pp
        } else {
            pp["processors"]
                .as_array()?
                .iter()
                .find(|x| x["type"] == "TemplateProcessing")?
        };
        plantilla["single"][0]["SpecialToken"]["id"].as_str()
    }
}

fn no(raiz: &Value, campo: &str) -> Resultado<Tuberia> {
    Err(Error::NoSoportado(format!("{campo} = {}", raiz[campo])))
}

/// Reconoce la tubería de `tokenizer.json`.
pub fn validar(raiz: &Value) -> Resultado<Tuberia> {
    for campo in ["truncation", "padding"] {
        if !raiz[campo].is_null() {
            return Err(Error::NoSoportado(campo.into()));
        }
    }
    let modelo = &raiz["model"];
    for (campo, valor) in [("type", json!("BPE")), ("dropout", Value::Null)] {
        if modelo[campo] != valor {
            return Err(Error::NoSoportado(format!(
                "model.{campo} = {}",
                modelo[campo]
            )));
        }
    }
    for campo in ["continuing_subword_prefix", "end_of_word_suffix"] {
        if !(modelo[campo].is_null() || modelo[campo] == "") {
            return Err(Error::NoSoportado(format!(
                "model.{campo} = {}",
                modelo[campo]
            )));
        }
    }
    if !post_procesador_valido(&raiz["post_processor"]) {
        return no(raiz, "post_processor");
    }
    if modelo["byte_fallback"] == true {
        sentencepiece(raiz)
    } else {
        byte_level(raiz)
    }
}

/// Ninguno, `ByteLevel` (solo toca offsets), el que agrega el token de inicio, o los dos en secuencia.
fn post_procesador_valido(pp: &Value) -> bool {
    let inicio = |t: &Value| {
        t["type"] == "TemplateProcessing"
            && t["single"].as_array().is_some_and(|s| {
                s.len() == 2
                    && s[0]["SpecialToken"]["id"].is_string()
                    && s[1]["Sequence"]["id"] == "A"
            })
    };
    pp.is_null()
        || pp["type"] == "ByteLevel"
        || inicio(pp)
        || (pp["type"] == "Sequence"
            && pp["processors"]
                .as_array()
                .is_some_and(|p| p.len() == 2 && p[0]["type"] == "ByteLevel" && inicio(&p[1])))
}

fn byte_level(raiz: &Value) -> Resultado<Tuberia> {
    let modelo = &raiz["model"];
    for (campo, valor) in [("unk_token", Value::Null), ("fuse_unk", json!(false))] {
        if modelo[campo] != valor {
            return Err(Error::NoSoportado(format!(
                "model.{campo} = {}",
                modelo[campo]
            )));
        }
    }
    let partes = raiz["pre_tokenizer"]["pretokenizers"].as_array();
    let (Some([pasos @ .., ultimo]), Some("Sequence")) = (
        partes.map(Vec::as_slice),
        raiz["pre_tokenizer"]["type"].as_str(),
    ) else {
        return no(raiz, "pre_tokenizer");
    };
    // ByteLevel al final: `trim_offsets` solo cambia los offsets, que acá no se usan.
    if !(ultimo["type"] == "ByteLevel"
        && ultimo["add_prefix_space"] == false
        && ultimo["use_regex"] == false
        && ultimo["trim_offsets"].is_boolean())
    {
        return no(raiz, "pre_tokenizer");
    }
    // El decoder ByteLevel pasa de vuelta a bytes sin mirar sus opciones.
    if raiz["decoder"]["type"] != "ByteLevel" {
        return no(raiz, "decoder");
    }
    let fijo = match pasos {
        [split] => split["pattern"]["Regex"]
            .as_str()
            .and_then(Regex::de_texto)
            .filter(|r| {
                *split == json!({"type": "Split", "pattern": {"Regex": r.texto()}, "behavior": "Isolated", "invert": false})
            }),
        _ => None,
    };
    let partir = match fijo {
        Some(r) => Partir::Fijo(r),
        None => Partir::Pasos(
            pasos
                .iter()
                .map(paso)
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| {
                    Error::NoSoportado(format!("pre_tokenizer = {}", raiz["pre_tokenizer"]))
                })?,
        ),
    };
    let qwen2 = matches!(partir, Partir::Fijo(Regex::Qwen2));
    let sin_normalizador = raiz["normalizer"].is_null()
        || raiz["normalizer"] == json!({"type": "Sequence", "normalizers": []});
    let nfc = match &raiz["normalizer"] {
        v if *v == json!({"type": "NFC"}) && qwen2 => true,
        _ if sin_normalizador && !qwen2 => false,
        _ => return no(raiz, "normalizer"),
    };
    let ignorar_fusiones = modelo["ignore_merges"] == true;
    if ignorar_fusiones && qwen2 {
        return Err(Error::NoSoportado(
            "model.ignore_merges con el regex de Qwen2".into(),
        ));
    }
    // El post-procesador que agrega el token de inicio: Llama 3 y otros byte-level, pero no Qwen2.
    if qwen2 && Tuberia::nombre_inicio(raiz).is_some() {
        return no(raiz, "post_processor");
    }
    Ok(Tuberia {
        esquema: Esquema::ByteLevel { nfc, partir },
        ignorar_fusiones,
        inicio: None,
    })
}

/// Un paso de la secuencia genérica: `Split` con un regex que el crate `regex` acepta (sin lookahead) o `Digits`.
fn paso(v: &Value) -> Option<Paso> {
    match v["type"].as_str()? {
        "Split" if v["behavior"] == "Isolated" && v["invert"] == false => {
            regex::Regex::new(v["pattern"]["Regex"].as_str()?)
                .ok()
                .map(Paso::Partir)
        }
        "Digits" => Some(Paso::Digitos {
            individual: v["individual_digits"].as_bool()?,
        }),
        _ => None,
    }
}

fn sentencepiece(raiz: &Value) -> Resultado<Tuberia> {
    let modelo = &raiz["model"];
    if !(modelo["unk_token"].is_null() || modelo["unk_token"].is_string())
        || !modelo["fuse_unk"].is_boolean()
    {
        return Err(Error::NoSoportado(
            "model.unk_token o model.fuse_unk".into(),
        ));
    }
    if modelo["ignore_merges"] == true {
        return Err(Error::NoSoportado(
            "model.ignore_merges con byte_fallback".into(),
        ));
    }
    let reemplazo =
        json!({"type": "Replace", "pattern": {"String": " "}, "content": ESPACIO.to_string()});
    let normalizador = &raiz["normalizer"];
    let pre = &raiz["pre_tokenizer"];
    let prefijo = if *normalizador
        == json!({"type": "Sequence", "normalizers": [{"type": "Prepend", "prepend": ESPACIO.to_string()}, reemplazo]})
        && pre.is_null()
    {
        Prefijo::Siempre
    } else if *normalizador == reemplazo
        && (pre.is_null()
            || *pre
                == json!({"type": "Split", "pattern": {"String": " "}, "behavior": "MergedWithPrevious", "invert": false}))
    {
        // Después del reemplazo ya no quedan espacios: el `Split` por " " de Gemma no parte nada.
        Prefijo::Nunca
    } else if normalizador.is_null()
        && pre["type"] == "Metaspace"
        && pre["replacement"] == ESPACIO.to_string()
        && pre["split"] == false
    {
        match pre["prepend_scheme"].as_str() {
            Some("first") => Prefijo::AlPrincipio,
            Some("always") => Prefijo::SiFalta,
            Some("never") => Prefijo::Nunca,
            _ => return no(raiz, "pre_tokenizer"),
        }
    } else {
        return Err(Error::NoSoportado(format!(
            "normalizer = {normalizador}, pre_tokenizer = {pre}"
        )));
    };
    let base = [
        json!({"type": "Replace", "pattern": {"String": ESPACIO.to_string()}, "content": " "}),
        json!({"type": "ByteFallback"}),
        json!({"type": "Fuse"}),
    ];
    let strip = json!({"type": "Strip", "content": " ", "start": 1, "stop": 0});
    let decoders = raiz["decoder"]["decoders"].as_array().map(Vec::as_slice);
    let quitar_espacio_inicial = match decoders {
        Some(d) if raiz["decoder"]["type"] == "Sequence" && d == base => false,
        Some([a, b, c, s])
            if raiz["decoder"]["type"] == "Sequence"
                && [a, b, c] == base.each_ref()
                && *s == strip =>
        {
            true
        }
        _ => return no(raiz, "decoder"),
    };
    Ok(Tuberia {
        esquema: Esquema::SentencePiece {
            prefijo,
            quitar_espacio_inicial,
        },
        ignorar_fusiones: false,
        inicio: None,
    })
}

/// Parte `texto` con los pasos genéricos, en orden: cada paso parte cada trozo que dejó el anterior.
pub fn partir_con_pasos<'a>(texto: &'a str, pasos: &[Paso]) -> Vec<&'a str> {
    let mut trozos = vec![texto];
    for p in pasos {
        let mut nuevos = Vec::with_capacity(trozos.len());
        for t in trozos {
            let mut corte = 0;
            let mut cortar = |desde: usize, hasta: usize, nuevos: &mut Vec<&'a str>| {
                if corte < desde {
                    nuevos.push(&t[corte..desde]);
                }
                if desde < hasta {
                    nuevos.push(&t[desde..hasta]);
                }
                corte = hasta;
            };
            match p {
                Paso::Partir(r) => {
                    for m in r.find_iter(t) {
                        cortar(m.start(), m.end(), &mut nuevos);
                    }
                }
                Paso::Digitos { individual } => {
                    let mut racha: Option<usize> = None;
                    for (i, c) in t.char_indices() {
                        let digito = c.is_numeric();
                        match (digito, racha) {
                            (true, _) if *individual => cortar(i, i + c.len_utf8(), &mut nuevos),
                            (true, None) => racha = Some(i),
                            (false, Some(r)) => {
                                cortar(r, i, &mut nuevos);
                                racha = None;
                            }
                            _ => {}
                        }
                    }
                    if let Some(r) = racha {
                        cortar(r, t.len(), &mut nuevos);
                    }
                }
            }
            if corte < t.len() {
                nuevos.push(&t[corte..]);
            }
        }
        trozos = nuevos;
    }
    trozos
}

/// Lo que SentencePiece hace con un tramo antes del BPE: espacios a `▁` y el prefijo que corresponda. `al_principio`: el tramo
/// empieza el texto (no viene después de un token agregado).
pub fn metaspace(tramo: &str, prefijo: Prefijo, al_principio: bool) -> String {
    let mut s = tramo.replace(' ', &ESPACIO.to_string());
    let agregar = match prefijo {
        Prefijo::Nunca => false,
        Prefijo::Siempre => !tramo.is_empty(),
        Prefijo::SiFalta => !s.starts_with(ESPACIO),
        Prefijo::AlPrincipio => al_principio && !s.starts_with(ESPACIO),
    };
    if agregar {
        s.insert(0, ESPACIO);
    }
    s
}

