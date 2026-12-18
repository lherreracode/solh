//! Pre-tokenizador escrito a mano. Reproduce, con la semántica de Oniguruma (alternativas en orden, la primera que encaja gana,
//! cuantificadores codiciosos con vuelta atrás), estos dos regex de `tokenizer.json`, que solo difieren en los números:
//!
//! ```text
//! Qwen2:    (?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+
//! Llama 3:  (?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}{1,3}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+
//! ```
//!
//! El crate `regex` no tiene lookahead (`(?!\S)`), por eso no se usa. Cada carácter cae en una de cuatro clases (letra, número,
//! espacio u otro) y siempre alguna alternativa encaja en la posición actual, así que los trozos cubren el texto sin huecos.
use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

/// Los regex que este módulo reproduce, tal como aparecen en `tokenizer.json`.
pub const REGEX_QWEN2: &str = r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+";
pub const REGEX_LLAMA3: &str = r"(?i:'s|'t|'re|'ve|'m|'ll|'d)|[^\r\n\p{L}\p{N}]?\p{L}+|\p{N}{1,3}| ?[^\s\p{L}\p{N}]+[\r\n]*|\s*[\r\n]+|\s+(?!\S)|\s+";

/// Cuál de los dos regex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regex {
    /// `\p{N}`: un dígito por trozo.
    Qwen2,
    /// `\p{N}{1,3}`: hasta tres dígitos por trozo.
    Llama3,
}

impl Regex {
    pub fn texto(self) -> &'static str {
        match self {
            Self::Qwen2 => REGEX_QWEN2,
            Self::Llama3 => REGEX_LLAMA3,
        }
    }

    /// El que tiene exactamente este texto.
    pub fn de_texto(t: &str) -> Option<Self> {
        [Self::Qwen2, Self::Llama3]
            .into_iter()
            .find(|r| r.texto() == t)
    }

    fn max_digitos(self) -> usize {
        match self {
            Self::Qwen2 => 1,
            Self::Llama3 => 3,
        }
    }
}

fn es_letra(c: char) -> bool {
    c.general_category_group() == GeneralCategoryGroup::Letter
}

/// `\p{N}`: categorías Nd, Nl y No.
fn es_numero(c: char) -> bool {
    c.is_numeric()
}

/// `\s` de Oniguruma: la propiedad Unicode White_Space.
fn es_espacio(c: char) -> bool {
    c.is_whitespace()
}

fn es_salto(c: char) -> bool {
    c == '\r' || c == '\n'
}

/// `[^\s\p{L}\p{N}]`.
fn es_otro(c: char) -> bool {
    !es_espacio(c) && !es_letra(c) && !es_numero(c)
}

/// `(?i:s)` y compañía: Oniguruma usa el plegado de mayúsculas de Unicode, por eso la `s` también acepta `ſ` (U+017F).
fn igual_sin_caso(c: char, minuscula: char) -> bool {
    c.to_ascii_lowercase() == minuscula || (minuscula == 's' && c == 'ſ')
}

/// Divide `texto` en los trozos que produce el regex de Qwen2, en orden y sin huecos.
pub fn pretokenizar(texto: &str) -> Vec<&str> {
    pretokenizar_con(texto, Regex::Qwen2)
}

/// Divide `texto` en los trozos que produce `regex`, en orden y sin huecos.
pub fn pretokenizar_con(texto: &str, regex: Regex) -> Vec<&str> {
    let chars: Vec<(usize, char)> = texto.char_indices().collect();
    let fin = |k: usize| chars.get(k).map_or(texto.len(), |&(b, _)| b);
    let mut trozos = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let largo = coincidencia(&chars, i, regex.max_digitos());
        trozos.push(&texto[fin(i)..fin(i + largo)]);
        i += largo;
    }
    trozos
}

/// Cantidad de caracteres que toma el regex a partir de `i`. Siempre es al menos 1.
fn coincidencia(chars: &[(usize, char)], i: usize, max_digitos: usize) -> usize {
    let c = |k: usize| chars.get(k).map(|&(_, c)| c);
    let racha = |desde: usize, f: fn(char) -> bool| {
        (desde..chars.len())
            .take_while(|&k| c(k).is_some_and(f))
            .count()
    };
    let Some(actual) = c(i) else { return 1 };

    // (?i:'s|'t|'re|'ve|'m|'ll|'d)
    if actual == '\'' {
        for sufijo in ["s", "t", "re", "ve", "m", "ll", "d"] {
            let encaja = sufijo
                .chars()
                .enumerate()
                .all(|(k, m)| c(i + 1 + k).is_some_and(|x| igual_sin_caso(x, m)));
            if encaja {
                return 1 + sufijo.len();
            }
        }
    }

    // [^\r\n\p{L}\p{N}]?\p{L}+
    if !es_salto(actual) && !es_letra(actual) && !es_numero(actual) {
        let letras = racha(i + 1, es_letra);
        if letras > 0 {
            return 1 + letras;
        }
    } else if es_letra(actual) {
        return racha(i, es_letra);
    }

    // \p{N} o \p{N}{1,3}
    if es_numero(actual) {
        return racha(i, es_numero).min(max_digitos);
    }

    // ' ?[^\s\p{L}\p{N}]+[\r\n]*'
    let inicio = if actual == ' ' && c(i + 1).is_some_and(es_otro) {
        i + 1
    } else {
        i
    };
    let otros = racha(inicio, es_otro);
    if otros > 0 {
        let fin = inicio + otros;
        return fin + racha(fin, es_salto) - i;
    }

    // Lo que queda empieza con un espacio: las tres alternativas que siguen trabajan sobre la racha de espacios.
    let espacios = racha(i, es_espacio);

    // \s*[\r\n]+: la vuelta atrás de \s* deja el corte justo después del último salto de la racha.
    if let Some(ultimo) = (i..i + espacios)
        .rev()
        .find(|&k| c(k).is_some_and(es_salto))
    {
        return ultimo + 1 - i;
    }

    // \s+(?!\S): toda la racha si llega al final; si la sigue otro carácter, todos los espacios menos el último.
    if i + espacios == chars.len() {
        return espacios;
    }
    if espacios >= 2 {
        return espacios - 1;
    }

    // \s+
    espacios.max(1)
}
