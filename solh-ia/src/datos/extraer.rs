//! `solh-ia datos extraer`: los ejemplos de código de la documentación oficial bajada en `docsentre/` (`herramientas/descargar-docs.sh`)
//! a `docsentre/datos/ejemplos.jsonl`, uno por línea, cada uno con su origen (fuente, archivo, commit) y su licencia.
//!
//! - **Manual de PHP** (`php-en`, DocBook): cada `<programlisting role="php">`, con el título del ejemplo, la función o el tema de la
//!   página (`refname` y `refpurpose`) y la salida esperada (`<screen>` después de `&example.outputs;`) si la tiene.
//! - **MDN** (`mdn-en`, Markdown): cada bloque ```` ```js ````, ```` ```css ```` o ```` ```html ````, con el título de la página, la
//!   sección y el párrafo de antes. Los marcados `example-bad` son código que la página muestra como incorrecto. Los `-nolint` son
//!   sintaxis, no código: quedan afuera.
//!
//! Lo que sale es determinista: los archivos se recorren en orden y el id sale de la fuente, el archivo y el número de bloque.
use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Líneas de un ejemplo que se usa (los muy cortos no enseñan nada y los largos no entran en una tarea chica).
const MIN_LINEAS: usize = 3;
const MAX_LINEAS: usize = 60;
const MAX_CONTEXTO: usize = 600;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ejemplo {
    pub id: String,
    /// `php-en`, `mdn-en`.
    pub fuente: String,
    /// Archivo dentro de la fuente.
    pub ruta: String,
    pub commit: String,
    pub licencia: String,
    /// `php`, `js`, `css` o `html`.
    pub lenguaje: String,
    /// La función, propiedad o elemento de la página (`str_contains`, `Array.prototype.includes()`).
    pub tema: String,
    /// La palabra que una tarea sobre este ejemplo tiene que usar (`str_contains`, `includes`); vacía si la página no es de una
    /// sola cosa (guías).
    pub clave: String,
    pub titulo: String,
    pub contexto: String,
    pub codigo: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub salida: Option<String>,
    /// La página lo muestra como código incorrecto.
    #[serde(default)]
    pub malo: bool,
}

pub fn ejecutar(docs: &Path) -> Result<String, String> {
    let fuentes: Value =
        serde_json::from_slice(&std::fs::read(docs.join("FUENTES.json")).map_err(|e| {
            format!(
                "{}: {e} (¿corriste herramientas/descargar-docs.sh?)",
                docs.join("FUENTES.json").display()
            )
        })?)
        .map_err(|e| format!("FUENTES.json: {e}"))?;
    let commit = |f: &str| fuentes[f]["commit"].as_str().unwrap_or("").to_owned();
    let mut ejemplos = Vec::new();
    let php = docs.join("php-en");
    for sub in ["reference", "language", "features"] {
        for a in archivos(&php.join(sub), "xml") {
            let texto = std::fs::read_to_string(&a).map_err(|e| format!("{}: {e}", a.display()))?;
            let ruta = relativa(&php, &a);
            ejemplos.extend(de_php(&texto, &ruta, &commit("php-en")));
        }
    }
    let mdn = docs.join("mdn-en");
    for sub in [
        "files/en-us/web/javascript",
        "files/en-us/web/css",
        "files/en-us/web/html",
        "files/en-us/web/api",
        "files/en-us/learn_web_development",
    ] {
        for a in archivos(&mdn.join(sub), "md") {
            let texto = std::fs::read_to_string(&a).map_err(|e| format!("{}: {e}", a.display()))?;
            let ruta = relativa(&mdn, &a);
            ejemplos.extend(de_mdn(&texto, &ruta, &commit("mdn-en")));
        }
    }
    // el mismo código en dos páginas (pasa en MDN) es un solo ejemplo: los duplicados empeoran el entrenamiento
    let mut vistos = HashSet::new();
    ejemplos.retain(|e| vistos.insert(huella(&normalizar(&e.codigo))));
    let salida = docs.join("datos");
    std::fs::create_dir_all(&salida).map_err(|e| e.to_string())?;
    let destino = salida.join("ejemplos.jsonl");
    let mut f =
        std::io::BufWriter::new(std::fs::File::create(&destino).map_err(|e| e.to_string())?);
    for e in &ejemplos {
        serde_json::to_writer(&mut f, e).map_err(|e| e.to_string())?;
        f.write_all(b"\n").map_err(|e| e.to_string())?;
    }
    f.flush().map_err(|e| e.to_string())?;
    let mut por: std::collections::BTreeMap<String, (usize, usize)> = Default::default();
    for e in &ejemplos {
        let c = por
            .entry(format!("{} {}", e.fuente, e.lenguaje))
            .or_default();
        c.0 += 1;
        c.1 += usize::from(!e.clave.is_empty());
    }
    let mut s = format!("{} ejemplos en {}\n", ejemplos.len(), destino.display());
    for (k, (n, con_clave)) in por {
        s.push_str(&format!("  {k}: {n} ({con_clave} con clave)\n"));
    }
    Ok(s)
}

/// Los archivos con extensión `ext` debajo de `dir`, ordenados.
fn archivos(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let mut pila = vec![dir.to_path_buf()];
    while let Some(d) = pila.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            match e.file_type() {
                Ok(t) if t.is_dir() => pila.push(p),
                Ok(t) if t.is_file() && p.extension().is_some_and(|x| x == ext) => v.push(p),
                _ => {}
            }
        }
    }
    v.sort();
    v
}

fn relativa(base: &Path, p: &Path) -> String {
    p.strip_prefix(base)
        .unwrap_or(p)
        .to_string_lossy()
        .into_owned()
}

/// FNV-1a de 64 bits: estable entre versiones de Rust (el `Hasher` de la biblioteca no lo es).
pub fn huella(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn normalizar(codigo: &str) -> String {
    codigo.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn lineas_ok(codigo: &str) -> bool {
    (MIN_LINEAS..=MAX_LINEAS).contains(&codigo.lines().filter(|l| !l.trim().is_empty()).count())
}

/// El texto entre `<etiqueta…>` y `</etiqueta>`, sin etiquetas internas ni espacios de más.
fn etiqueta(xml: &str, nombre: &str) -> Option<String> {
    let i = xml.find(&format!("<{nombre}"))?;
    let i = i + xml[i..].find('>')? + 1;
    let j = i + xml[i..].find(&format!("</{nombre}>"))?;
    Some(sin_etiquetas(&xml[i..j]))
}

fn sin_etiquetas(s: &str) -> String {
    let mut r = String::new();
    let mut dentro = false;
    for c in s.chars() {
        match c {
            '<' => dentro = true,
            '>' if dentro => dentro = false,
            _ if !dentro => r.push(c),
            _ => {}
        }
    }
    let r = r
        .replace("&null;", "null")
        .replace("&true;", "true")
        .replace("&false;", "false");
    // las demás entidades del manual (`&reftitle.examples;`…) no aportan
    let r = regex::Regex::new(r"&[A-Za-z0-9_.\-]+;")
        .map(|re| re.replace_all(&r, "").into_owned())
        .unwrap_or(r);
    r.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cdata(s: &str) -> Option<&str> {
    let i = s.find("<![CDATA[")? + 9;
    let j = i + s[i..].find("]]>")?;
    Some(&s[i..j])
}

fn recortar(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut r: String = s.chars().take(max).collect();
    r.push('…');
    r
}

/// Marcas del manual de PHP de lo que no se enseña: obsoleto, quitado, experimental o sin documentar.
const PHP_FUERA: &[&str] = &[
    "&warn.deprecated",
    "&warn.removed",
    "&warn.feature.removed",
    "&warn.experimental",
    "&warn.undocumented",
];
/// Lo mismo en MDN (`status:` del encabezado).
const MDN_FUERA: &[&str] = &["experimental", "deprecated", "non-standard"];

fn de_php(xml: &str, ruta: &str, commit: &str) -> Vec<Ejemplo> {
    if PHP_FUERA.iter().any(|m| xml.contains(m)) {
        return Vec::new();
    }
    let refname = etiqueta(xml, "refname").unwrap_or_default();
    let proposito = etiqueta(xml, "refpurpose").unwrap_or_default();
    let titulo_pagina = etiqueta(xml, "title").unwrap_or_default();
    let tema = if refname.is_empty() {
        titulo_pagina.clone()
    } else {
        refname.clone()
    };
    // `ClaseX::metodo` → `metodo`: es lo que aparece en el código
    let clave = refname.rsplit("::").next().unwrap_or("").to_owned();
    let mut v = Vec::new();
    let marca = "<programlisting role=\"php\">";
    let mut desde = 0;
    let mut n = 0;
    while let Some(i) = xml[desde..].find(marca).map(|i| desde + i) {
        let Some(fin) = xml[i..].find("</programlisting>").map(|j| i + j) else {
            break;
        };
        desde = fin;
        n += 1;
        let Some(codigo) = cdata(&xml[i..fin]) else {
            continue;
        };
        let codigo = codigo.trim_matches('\n').to_owned();
        if !codigo.contains("<?php") || !lineas_ok(&codigo) {
            continue;
        }
        // el título del <example> que lo contiene, si hay
        let antes = &xml[..i];
        let titulo = antes
            .rfind("<example")
            .filter(|&k| !antes[k..].contains("</example>"))
            .and_then(|k| etiqueta(&antes[k..], "title"))
            .unwrap_or_default();
        // la salida: un <screen> antes del siguiente ejemplo
        let resto = &xml[fin..];
        let corte = resto.find("<programlisting").unwrap_or(resto.len());
        let salida = resto[..corte]
            .find("&example.outputs")
            .and_then(|k| resto[k..corte].find("<screen").map(|s| k + s))
            .and_then(|s| cdata(&resto[s..corte]))
            .map(|s| s.trim_matches('\n').to_owned());
        let contexto = if proposito.is_empty() {
            titulo_pagina.clone()
        } else {
            format!("{refname} — {proposito}")
        };
        v.push(Ejemplo {
            id: huella(&format!("php-en/{ruta}#{n}")),
            fuente: "php-en".into(),
            ruta: ruta.to_owned(),
            commit: commit.to_owned(),
            licencia: "CC-BY-3.0 (Manual de PHP, The PHP Documentation Group)".into(),
            lenguaje: "php".into(),
            tema: tema.clone(),
            clave: if clave.chars().all(|c| c.is_alphanumeric() || c == '_') {
                clave.clone()
            } else {
                String::new()
            },
            titulo,
            contexto: recortar(&contexto, MAX_CONTEXTO),
            codigo,
            salida,
            malo: false,
        });
    }
    v
}

fn de_mdn(md: &str, ruta: &str, commit: &str) -> Vec<Ejemplo> {
    let mut lineas = md.lines();
    let mut titulo_pagina = String::new();
    let mut tipo = String::new();
    // front matter
    if md.starts_with("---") {
        lineas.next();
        for l in lineas.by_ref() {
            if l.trim() == "---" {
                break;
            }
            if l.strip_prefix("  - ")
                .is_some_and(|s| MDN_FUERA.contains(&s.trim()))
            {
                return Vec::new();
            }
            if let Some(t) = l.strip_prefix("title:") {
                titulo_pagina = t.trim().trim_matches('"').to_owned();
            } else if let Some(t) = l.strip_prefix("page-type:") {
                tipo = t.trim().to_owned();
            }
        }
    }
    let clave = clave_mdn(&titulo_pagina, &tipo);
    // `{{cssxref("minmax", "minmax()")}}` → `minmax()`; `{{jsxref("Array")}}` → `Array`; los demás (`{{optional_inline}}`) se van
    let referencia =
        regex::Regex::new(r#"\{\{\s*\w+\(\s*"([^"]*)"(?:\s*,\s*"([^"]*)")?[^}]*\)\s*\}\}"#).ok();
    let macros = regex::Regex::new(r"\{\{[^}]*\}\}").ok();
    let limpiar = |s: &str| {
        let s = referencia.as_ref().map_or(s.to_owned(), |re| {
            re.replace_all(s, |c: &regex::Captures| {
                c.get(2).or(c.get(1)).map_or("", |m| m.as_str()).to_owned()
            })
            .into_owned()
        });
        let s = macros
            .as_ref()
            .map_or(s.clone(), |re| re.replace_all(&s, "").into_owned());
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    let mut v = Vec::new();
    let (mut seccion, mut parrafo) = (String::new(), String::new());
    let mut n = 0;
    while let Some(l) = lineas.next() {
        if let Some(h) = l.strip_prefix("## ").or_else(|| l.strip_prefix("### ")) {
            seccion = h.trim().to_owned();
            parrafo.clear();
            continue;
        }
        let Some(info) = l.trim_start().strip_prefix("```") else {
            if l.trim().is_empty() {
                // el párrafo de antes del bloque es el último que no está vacío
            } else if !l.starts_with('{') && !l.starts_with('|') {
                if l.starts_with(' ') || parrafo.ends_with(':') {
                    parrafo.push(' ');
                    parrafo.push_str(l.trim());
                } else {
                    parrafo = l.trim().to_owned();
                }
            }
            continue;
        };
        let mut codigo = String::new();
        for c in lineas.by_ref() {
            if c.trim_start().starts_with("```") {
                break;
            }
            codigo.push_str(c);
            codigo.push('\n');
        }
        n += 1;
        let mut partes = info.split_whitespace();
        let lenguaje = match partes.next() {
            Some("js" | "javascript") => "js",
            Some("css") => "css",
            Some("html") => "html",
            _ => continue,
        };
        let marcas: Vec<&str> = partes.collect();
        let codigo = codigo.trim_matches('\n').to_owned();
        if !lineas_ok(&codigo)
            || seccion.eq_ignore_ascii_case("syntax")
            || seccion.eq_ignore_ascii_case("formal syntax")
        {
            continue;
        }
        let contexto = [titulo_pagina.as_str(), seccion.as_str(), &limpiar(&parrafo)]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" — ");
        v.push(Ejemplo {
            id: huella(&format!("mdn-en/{ruta}#{n}")),
            fuente: "mdn-en".into(),
            ruta: ruta.to_owned(),
            commit: commit.to_owned(),
            licencia: "CC0 o MIT (ejemplos de código de MDN, Mozilla Contributors)".into(),
            lenguaje: lenguaje.into(),
            tema: titulo_pagina.clone(),
            clave: clave.clone(),
            titulo: seccion.clone(),
            contexto: recortar(&contexto, MAX_CONTEXTO),
            codigo,
            salida: None,
            malo: marcas.contains(&"example-bad"),
        });
    }
    v
}

/// La palabra que tiene que aparecer en el código: `Array.prototype.includes()` → `includes`, `grid-template-columns` → la misma,
/// `<input>: The HTML Input element` → `input`. Las guías no tienen una.
fn clave_mdn(titulo: &str, tipo: &str) -> String {
    let es_referencia = tipo.starts_with("javascript-")
        || tipo.starts_with("css-")
        || tipo.starts_with("html-")
        || tipo.starts_with("web-api-");
    // en las páginas de una interfaz (`Element`, `CanvasRenderingContext2D`) el código casi nunca escribe su nombre
    if !es_referencia
        || tipo.ends_with("-guide")
        || tipo.ends_with("overview")
        || tipo.ends_with("-interface")
        || tipo.ends_with("-class")
    {
        return String::new();
    }
    let t = titulo.trim();
    // `<meta name="text-scale">` → `meta`
    if let Some(resto) = t.strip_prefix('<') {
        return resto
            .split(|c: char| c == '>' || c.is_whitespace())
            .next()
            .unwrap_or("")
            .to_owned();
    }
    // `Element: setAttribute() method` → `setAttribute`; `HTMLElement: beforetoggle event` → `beforetoggle`
    let t = match t.split_once(": ") {
        Some((_, resto)) => resto.split_whitespace().next().unwrap_or(""),
        None => t,
    };
    let t = t.trim_end_matches("()");
    let ultimo = t.rsplit('.').next().unwrap_or(t);
    let ultimo = ultimo.trim_start_matches('@').trim_start_matches(':');
    if !ultimo.is_empty()
        && ultimo
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
    {
        ultimo.to_owned()
    } else {
        String::new()
    }
}

