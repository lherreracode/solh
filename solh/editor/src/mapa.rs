//! Mapa del proyecto para el Editor: qué define cada archivo de código (funciones, clases, tipos) y quién importa a quién.
//! Análisis liviano línea por línea (sin compilar ni ejecutar nada) para JS/TS, Python, Rust, Go, PHP y C/C++.
//! Solo lee archivos dentro de la carpeta pedida, con topes de cantidad y tamaño; las dependencias que no se resuelven a un
//! archivo del proyecto (paquetes externos) se descartan.
use crate::archivos::normalizar;
use crate::editor::recorrer;
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::respuesta_valor;
use serde_json::json;
use std::collections::{BTreeSet, HashMap};
use std::io::Read;

const MAX_NODOS: usize = 1500;
const MAX_BYTES: u64 = 512 * 1024;
const MAX_SIMBOLOS: usize = 40;

pub(crate) fn rutas(p: &Peticion) -> Option<Respuesta> {
    match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/editor/mapa") => Some(respuesta_valor(mapa(p.param("raiz").unwrap_or("")))),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Lenguaje {
    Js,
    Py,
    Rs,
    Go,
    Php,
    C,
}

fn lenguaje(rel: &str) -> Option<Lenguaje> {
    let ext = rel.rsplit_once('.').map(|x| x.1.to_ascii_lowercase())?;
    Some(match ext.as_str() {
        "js" | "mjs" | "cjs" | "jsx" | "ts" | "mts" | "tsx" | "vue" => Lenguaje::Js,
        "py" => Lenguaje::Py,
        "rs" => Lenguaje::Rs,
        "go" => Lenguaje::Go,
        "php" => Lenguaje::Php,
        "c" | "h" | "cc" | "cpp" | "hpp" | "cxx" | "hh" => Lenguaje::C,
        _ => return None,
    })
}

#[derive(Debug, PartialEq)]
struct Simbolo {
    nombre: String,
    tipo: &'static str,
    linea: usize,
}

/// Identificador al principio de `s` (letras, números, `_`, `$`).
fn ident(s: &str) -> Option<&str> {
    let fin = s
        .find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
        .unwrap_or(s.len());
    (fin > 0 && !s.as_bytes()[0].is_ascii_digit()).then(|| &s[..fin])
}
/// Texto entre las primeras comillas (simples, dobles o invertidas) de `s`.
fn entre_comillas(s: &str) -> Option<&str> {
    let i = s.find(['"', '\'', '`'])?;
    let q = s.as_bytes()[i] as char;
    let resto = &s[i + 1..];
    resto.find(q).map(|f| &resto[..f])
}
fn quitar_prefijos<'a>(mut l: &'a str, prefijos: &[&str]) -> &'a str {
    loop {
        let antes = l;
        for p in prefijos {
            if let Some(r) = l.strip_prefix(p) {
                l = r.trim_start();
            }
        }
        if l == antes {
            return l;
        }
    }
}

fn leer_codigo(ruta: &std::path::Path) -> String {
    let Ok(archivo) = std::fs::File::open(ruta) else {
        return String::new();
    };
    if archivo.metadata().map_or(true, |m| m.len() > MAX_BYTES) {
        return String::new();
    }
    let mut bytes = Vec::new();
    if archivo.take(MAX_BYTES + 1).read_to_end(&mut bytes).is_err()
        || bytes.len() as u64 > MAX_BYTES
    {
        return String::new();
    }
    String::from_utf8(bytes).unwrap_or_default()
}

/// Símbolos, importaciones y cantidad de líneas de un archivo.
fn analizar(texto: &str, len: Lenguaje) -> (Vec<Simbolo>, Vec<String>, usize) {
    let mut simbolos = Vec::new();
    let mut imports = Vec::new();
    let mut en_bloque_go = false;
    let sim = |n: &str, t: &'static str, i: usize, v: &mut Vec<Simbolo>| {
        if v.len() < MAX_SIMBOLOS && !n.is_empty() {
            v.push(Simbolo {
                nombre: n.to_string(),
                tipo: t,
                linea: i + 1,
            });
        }
    };
    let mut lineas = 0;
    for (i, crudo) in texto.lines().enumerate() {
        lineas = i + 1;
        let l = crudo.trim();
        if l.is_empty()
            || l.starts_with("//")
            || l.starts_with('#') && len != Lenguaje::C && len != Lenguaje::Py
            || l.starts_with('*')
        {
            continue;
        }
        match len {
            Lenguaje::Js => {
                if l.starts_with("import ") || l.starts_with("export ") && l.contains(" from ") {
                    if let Some(desde) = l
                        .rsplit_once(" from ")
                        .map(|x| x.1)
                        .or_else(|| l.strip_prefix("import "))
                    {
                        if let Some(m) = entre_comillas(desde) {
                            imports.push(m.to_string());
                        }
                    }
                }
                for clave in ["require(", "import("] {
                    if let Some(p) = l.find(clave) {
                        if let Some(m) = entre_comillas(&l[p + clave.len()..]) {
                            imports.push(m.to_string());
                        }
                    }
                }
                let d = quitar_prefijos(
                    l,
                    &["export ", "default ", "async ", "declare ", "abstract "],
                );
                if let Some(r) = d.strip_prefix("function") {
                    let r = r.trim_start_matches('*').trim_start();
                    if let Some(n) = ident(r) {
                        sim(n, "función", i, &mut simbolos);
                    }
                } else if let Some(r) = d.strip_prefix("class ") {
                    if let Some(n) = ident(r) {
                        sim(n, "clase", i, &mut simbolos);
                    }
                } else if let Some(r) = d.strip_prefix("interface ") {
                    if let Some(n) = ident(r) {
                        sim(n, "interfaz", i, &mut simbolos);
                    }
                } else if let Some(r) = d.strip_prefix("type ").filter(|_| l.starts_with("export"))
                {
                    if let Some(n) = ident(r) {
                        sim(n, "tipo", i, &mut simbolos);
                    }
                } else if l.starts_with("export ") {
                    for k in ["const ", "let "] {
                        if let Some(r) = d.strip_prefix(k) {
                            if let Some(n) = ident(r) {
                                sim(
                                    n,
                                    if r.contains("=>") {
                                        "función"
                                    } else {
                                        "constante"
                                    },
                                    i,
                                    &mut simbolos,
                                );
                            }
                        }
                    }
                }
            }
            Lenguaje::Py => {
                if let Some(r) = l.strip_prefix("import ") {
                    for m in r.split(',') {
                        if let Some(n) = m.split_whitespace().next() {
                            imports.push(n.to_string());
                        }
                    }
                } else if let Some(r) = l.strip_prefix("from ") {
                    if let Some(m) = r.split_whitespace().next() {
                        let nombres = r.split_once(" import ").map(|x| x.1).unwrap_or("");
                        imports.push(format!("{m}|{nombres}"));
                    }
                }
                // solo las definiciones de primer nivel o de clase (sangría ≤ 4)
                let sangria = crudo.len() - crudo.trim_start().len();
                if sangria <= 4 {
                    let d = l.strip_prefix("async ").unwrap_or(l);
                    if let Some(r) = d.strip_prefix("def ") {
                        if let Some(n) = ident(r) {
                            sim(
                                n,
                                if sangria == 0 { "función" } else { "método" },
                                i,
                                &mut simbolos,
                            );
                        }
                    } else if let Some(r) = d.strip_prefix("class ") {
                        if let Some(n) = ident(r) {
                            sim(n, "clase", i, &mut simbolos);
                        }
                    }
                }
            }
            Lenguaje::Rs => {
                let d = quitar_prefijos(
                    l,
                    &[
                        "pub(crate) ",
                        "pub(super) ",
                        "pub ",
                        "async ",
                        "unsafe ",
                        "const fn",
                        "extern \"C\" ",
                    ],
                );
                if let Some(r) = d.strip_prefix("mod ") {
                    if r.trim_end().ends_with(';') {
                        if let Some(n) = ident(r) {
                            imports.push(format!("mod:{n}"));
                        }
                    } else if let Some(n) = ident(r) {
                        sim(n, "módulo", i, &mut simbolos);
                    }
                } else if let Some(r) = d.strip_prefix("use ") {
                    imports.push(format!("use:{}", r.trim_end_matches(';')));
                } else if let Some(r) = d.strip_prefix("fn ") {
                    if let Some(n) = ident(r) {
                        sim(n, "función", i, &mut simbolos);
                    }
                } else {
                    for (k, t) in [
                        ("struct ", "estructura"),
                        ("enum ", "enum"),
                        ("trait ", "trait"),
                        ("type ", "tipo"),
                    ] {
                        if let Some(r) = d.strip_prefix(k) {
                            if let Some(n) = ident(r) {
                                sim(n, t, i, &mut simbolos);
                            }
                        }
                    }
                }
            }
            Lenguaje::Go => {
                if en_bloque_go {
                    if l.starts_with(')') {
                        en_bloque_go = false;
                    } else if let Some(m) = entre_comillas(l) {
                        imports.push(m.to_string());
                    }
                    continue;
                }
                if let Some(r) = l.strip_prefix("import") {
                    if r.trim_start().starts_with('(') {
                        en_bloque_go = true;
                    } else if let Some(m) = entre_comillas(r) {
                        imports.push(m.to_string());
                    }
                } else if let Some(r) = l.strip_prefix("func ") {
                    let r = if r.starts_with('(') {
                        r.split_once(')').map(|x| x.1.trim_start()).unwrap_or("")
                    } else {
                        r
                    };
                    if let Some(n) = ident(r) {
                        sim(n, "función", i, &mut simbolos);
                    }
                } else if let Some(r) = l.strip_prefix("type ") {
                    if let Some(n) = ident(r) {
                        sim(
                            n,
                            if r.contains(" interface") {
                                "interfaz"
                            } else {
                                "tipo"
                            },
                            i,
                            &mut simbolos,
                        );
                    }
                }
            }
            Lenguaje::Php => {
                for k in ["require_once", "include_once", "require", "include"] {
                    if l.starts_with(k) {
                        if let Some(m) = entre_comillas(l) {
                            imports.push(m.to_string());
                        }
                        break;
                    }
                }
                let d = quitar_prefijos(
                    l,
                    &[
                        "final ",
                        "abstract ",
                        "public ",
                        "private ",
                        "protected ",
                        "static ",
                    ],
                );
                if let Some(r) = d.strip_prefix("function ") {
                    if let Some(n) = ident(r.trim_start_matches('&')) {
                        sim(n, "función", i, &mut simbolos);
                    }
                } else {
                    for (k, t) in [
                        ("class ", "clase"),
                        ("interface ", "interfaz"),
                        ("trait ", "trait"),
                    ] {
                        if let Some(r) = d.strip_prefix(k) {
                            if let Some(n) = ident(r) {
                                sim(n, t, i, &mut simbolos);
                            }
                        }
                    }
                }
            }
            Lenguaje::C => {
                if let Some(r) = l.strip_prefix("#include") {
                    let r = r.trim_start();
                    if r.starts_with('"') {
                        if let Some(m) = entre_comillas(r) {
                            imports.push(m.to_string());
                        }
                    }
                    continue;
                }
                for (k, t) in [
                    ("struct ", "estructura"),
                    ("class ", "clase"),
                    ("enum ", "enum"),
                ] {
                    if let Some(r) = l.strip_prefix(k) {
                        if l.contains('{') || r.trim_end().ends_with('{') || !l.contains(';') {
                            if let Some(n) = ident(r) {
                                sim(n, t, i, &mut simbolos);
                            }
                        }
                    }
                }
                // definición de función en una línea: «tipo nombre(…) {» sin sangría
                if crudo.starts_with(|c: char| c.is_alphabetic())
                    && l.ends_with('{')
                    && l.contains('(')
                    && !l.starts_with("if")
                    && !l.starts_with("for")
                    && !l.starts_with("while")
                    && !l.starts_with("switch")
                {
                    if let Some(antes) = l.split('(').next() {
                        if let Some(n) = antes
                            .split(|c: char| c.is_whitespace() || c == '*' || c == '&')
                            .rfind(|x| !x.is_empty())
                        {
                            if let Some(n) = ident(n.rsplit("::").next().unwrap_or(n)) {
                                sim(n, "función", i, &mut simbolos);
                            }
                        }
                    }
                }
            }
        }
    }
    (simbolos, imports, lineas)
}

/// Normaliza `a/b/../c` → `a/c` (rutas relativas al proyecto). None si se sale de la raíz.
fn juntar(dir: &str, rel: &str) -> Option<String> {
    let mut partes: Vec<&str> = if rel.starts_with('/') {
        Vec::new()
    } else {
        dir.split('/').filter(|x| !x.is_empty()).collect()
    };
    for p in rel.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                partes.pop()?;
            }
            x => partes.push(x),
        }
    }
    Some(partes.join("/"))
}
fn dir_de(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |x| x.0)
}

/// Archivo del proyecto al que apunta una importación, si se resuelve.
fn resolver(
    origen: &str,
    imp: &str,
    len: Lenguaje,
    existe: &dyn Fn(&str) -> bool,
    modulo_go: Option<&str>,
    archivos_go: &HashMap<String, Vec<String>>,
) -> Vec<String> {
    let primero = |cands: Vec<String>| {
        cands
            .into_iter()
            .find(|c| existe(c))
            .into_iter()
            .collect::<Vec<_>>()
    };
    let dir = dir_de(origen);
    match len {
        Lenguaje::Js => {
            if !imp.starts_with('.') {
                return Vec::new();
            }
            let Some(ruta) = juntar(dir, imp) else {
                return Vec::new();
            };
            if existe(&ruta) {
                return vec![ruta];
            }
            // TS permite importar «./a.js» para «a.ts».
            let base = ruta.trim_end_matches(".js");
            if base != ruta && existe(base) {
                return vec![base.to_owned()];
            }
            for sufijo in [
                ".ts",
                ".tsx",
                ".js",
                ".jsx",
                ".mjs",
                ".cjs",
                ".mts",
                ".vue",
                "/index.ts",
                "/index.tsx",
                "/index.js",
                "/index.jsx",
            ] {
                let candidata = format!("{base}{sufijo}");
                if candidata != ruta && existe(&candidata) {
                    return vec![candidata];
                }
            }
            Vec::new()
        }
        Lenguaje::Py => {
            let (m, nombres) = imp.split_once('|').unwrap_or((imp, ""));
            let puntos = m.chars().take_while(|c| *c == '.').count();
            let ruta = m[puntos..].replace('.', "/");
            let base = if puntos > 0 {
                let mut d = dir.to_string();
                for _ in 1..puntos {
                    d = dir_de(&d).to_string();
                }
                d
            } else {
                String::new()
            };
            let b = [base.as_str(), ruta.as_str()]
                .iter()
                .filter(|x| !x.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join("/");
            let mut c = vec![format!("{b}.py"), format!("{b}/__init__.py")];
            // «from . import x» o «from pkg import modulo»: cada nombre puede ser un archivo
            for n in nombres
                .split(',')
                .map(|x| x.split_whitespace().next().unwrap_or(""))
                .filter(|x| !x.is_empty() && *x != "*" && *x != "(")
            {
                c.push(if b.is_empty() {
                    format!("{n}.py")
                } else {
                    format!("{b}/{n}.py")
                });
            }
            if puntos == 0 {
                let local = if dir.is_empty() {
                    format!("{ruta}.py")
                } else {
                    format!("{dir}/{ruta}.py")
                };
                c.push(local);
            }
            c.into_iter()
                .filter(|x| existe(x))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        }
        Lenguaje::Rs => {
            if let Some(m) = imp.strip_prefix("mod:") {
                let nombre_archivo = origen.rsplit('/').next().unwrap_or(origen);
                let base = if ["main.rs", "lib.rs", "mod.rs"].contains(&nombre_archivo) {
                    dir.to_string()
                } else {
                    origen.trim_end_matches(".rs").to_string()
                };
                let p = |x: String| {
                    if base.is_empty() {
                        x
                    } else {
                        format!("{base}/{x}")
                    }
                };
                primero(vec![p(format!("{m}.rs")), p(format!("{m}/mod.rs"))])
            } else if let Some(u) = imp.strip_prefix("use:crate::") {
                // raíz del crate: la carpeta src más cercana hacia arriba
                let mut d = dir.to_string();
                while !d.is_empty() && !d.ends_with("src") && d != "src" {
                    d = dir_de(&d).to_string();
                }
                let seg = u.split("::").next().unwrap_or("");
                let Some(seg) = ident(seg) else {
                    return Vec::new();
                };
                let p = |x: String| if d.is_empty() { x } else { format!("{d}/{x}") };
                primero(vec![p(format!("{seg}.rs")), p(format!("{seg}/mod.rs"))])
            } else {
                Vec::new()
            }
        }
        Lenguaje::Go => {
            let Some(m) = modulo_go else {
                return Vec::new();
            };
            let Some(sub) = imp.strip_prefix(m) else {
                return Vec::new();
            };
            archivos_go
                .get(sub.trim_start_matches('/'))
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .take(20)
                .collect()
        }
        Lenguaje::Php | Lenguaje::C => {
            let mut c = Vec::new();
            if let Some(x) = juntar(dir, imp) {
                c.push(x);
            }
            if let Some(x) = juntar("", imp) {
                c.push(x);
            }
            if len == Lenguaje::Php {
                if let Some(x) = imp.strip_prefix("__DIR__ . ") {
                    c.push(juntar(dir, x).unwrap_or_default());
                }
            }
            primero(c)
        }
    }
}

pub fn mapa(raiz: &str) -> Resultado {
    let r = normalizar(raiz)?;
    if !r.is_dir() {
        return Err(Error::Http(400, "No es una carpeta.".into()));
    }
    let mut codigo = Vec::new();
    let truncado = recorrer(&r, |ruta| {
        if let Some(lenguaje) = lenguaje(&ruta) {
            if codigo.len() == MAX_NODOS {
                return false;
            }
            codigo.push((ruta, lenguaje));
        }
        true
    });
    let indice: HashMap<&str, usize> = codigo
        .iter()
        .enumerate()
        .map(|(i, (f, _))| (f.as_str(), i))
        .collect();
    let existe = |x: &str| indice.contains_key(x);
    // Go: módulo de go.mod y archivos por carpeta
    let modulo_go = std::fs::read_to_string(r.join("go.mod"))
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("module ").map(|m| m.trim().to_string()))
        });
    let mut archivos_go: HashMap<String, Vec<String>> = HashMap::new();
    for (f, l) in &codigo {
        if *l == Lenguaje::Go && !f.ends_with("_test.go") {
            archivos_go
                .entry(dir_de(f).to_string())
                .or_default()
                .push(f.clone());
        }
    }
    let mut nodos = Vec::with_capacity(codigo.len());
    let mut aristas = BTreeSet::new();
    for (i, (f, len)) in codigo.iter().enumerate() {
        let ruta = r.join(f);
        let texto = leer_codigo(&ruta);
        let (simbolos, imports, lineas) = analizar(&texto, *len);
        for imp in &imports {
            for destino in resolver(f, imp, *len, &existe, modulo_go.as_deref(), &archivos_go) {
                if let Some(&j) = indice.get(destino.as_str()) {
                    if j != i {
                        aristas.insert((i, j));
                    }
                }
            }
        }
        nodos.push(json!({
            "ruta": f,
            "lenguaje": format!("{len:?}").to_lowercase(),
            "lineas": lineas,
            "simbolos": simbolos.iter().map(|s| json!({ "nombre": s.nombre, "tipo": s.tipo, "linea": s.linea })).collect::<Vec<_>>(),
        }));
    }
    Ok(
        json!({ "raiz": r.display().to_string(), "nodos": nodos, "aristas": aristas.into_iter().map(|(a, b)| [a, b]).collect::<Vec<_>>(), "truncado": truncado }),
    )
}

