//! Contexto automático del agente (R5): las definiciones, en otros archivos del repo, de lo que usa el código que cambió.
//!
//! Medido con el 7B: teniendo herramientas, en la primera pasada no las pide nunca, ni cuando el error depende de otro archivo
//! (contesta «Sin hallazgos» de entrada). Así que no se espera a que pregunte: del código agregado se sacan los nombres que se
//! llaman o se importan y no se definen en el mismo archivo, se busca su definición en el repo con patrones por lenguaje, y lo
//! encontrado va en el mensaje junto al diff. Si un import local nombra algo que el módulo no define, se dice explícito.
//!
//! Todo con las mismas reglas de lectura que las herramientas (`herramientas::Repo`): solo archivos del repo, dentro de la carpeta,
//! sin enlaces ni binarios.
use std::collections::BTreeSet;

use regex::Regex;

use super::herramientas::Repo;
use super::recolectar::Archivo;

/// Nombres que se buscan como mucho por archivo.
const MAX_NOMBRES: usize = 12;
/// Líneas de cada definición (con sus comentarios de documentación).
const MAX_LINEAS_DEF: usize = 14;
/// Caracteres del contexto entero.
const MAX_CONTEXTO: usize = 6000;

/// Palabras que nunca son una función del repo.
const RESERVADAS: &[&str] = &[
    "if",
    "for",
    "while",
    "match",
    "switch",
    "return",
    "fn",
    "def",
    "func",
    "function",
    "await",
    "async",
    "new",
    "typeof",
    "catch",
    "Some",
    "Ok",
    "Err",
    "None",
    "Box",
    "Vec",
    "String",
    "print",
    "println",
    "format",
    "len",
    "range",
    "append",
    "make",
    "panic",
    "assert",
    "assert_eq",
    "str",
    "int",
    "dict",
    "list",
    "set",
    "map",
    "filter",
    "sum",
    "min",
    "max",
    "round",
    "isinstance",
    "require",
    "import",
    "from",
    "else",
    "elif",
    "not",
    "and",
    "or",
    "self",
    "this",
    "super",
];

/// El contexto para `archivo`, o `None` si no hay nada útil.
pub fn para(repo: &Repo, archivo: &Archivo) -> Option<String> {
    let agregado = lineas_agregadas(archivo);
    let propio = &archivo.contenido;
    let mut partes = Vec::new();
    // Imports locales de nombres que el módulo no define (JS y Python): el error más claro de un cambio en dos archivos.
    partes.extend(imports_faltantes(repo, &archivo.ruta, &agregado));
    let mut buscados = 0;
    for nombre in nombres_usados(&agregado) {
        if buscados == MAX_NOMBRES {
            break;
        }
        if definido_en(propio, &nombre) {
            continue;
        }
        buscados += 1;
        if let Some(d) = definicion(repo, &archivo.ruta, &nombre) {
            partes.push(d);
        }
    }
    if partes.is_empty() {
        return None;
    }
    let mut s = partes.join("\n");
    if let Some((i, _)) = s.char_indices().nth(MAX_CONTEXTO) {
        s.truncate(i);
        s.push_str("\n… (recortado)");
    }
    Some(s)
}

/// El código nuevo del cambio: las líneas `+` del diff, o el contenido entero si el archivo es nuevo.
fn lineas_agregadas(a: &Archivo) -> String {
    if a.nuevo || a.diff.is_empty() {
        return a.contenido.clone();
    }
    a.diff
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| &l[1..])
        .collect::<Vec<_>>()
        .join("\n")
}

/// Los nombres que se llaman (`nombre(`, `x.nombre(`, `paquete.Nombre(`) en el código agregado, en orden de aparición.
fn nombres_usados(codigo: &str) -> Vec<String> {
    let llamada = Regex::new(r"([A-Za-z_][A-Za-z0-9_]*)\s*(?:::<[^>]*>)?\(").expect("regex fijo");
    let mut vistos = BTreeSet::new();
    let mut nombres = Vec::new();
    for c in llamada.captures_iter(codigo) {
        let n = &c[1];
        if n.len() < 3 || RESERVADAS.contains(&n) || n.chars().all(|c| c.is_uppercase() || c == '_')
        {
            continue;
        }
        if vistos.insert(n.to_owned()) {
            nombres.push(n.to_owned());
        }
    }
    nombres
}

/// Patrones de definición de `nombre`, en los lenguajes del repo.
fn patron_definicion(nombre: &str) -> Regex {
    let n = regex::escape(nombre);
    Regex::new(&format!(
        r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?(?:(?:async|export|const|default)\s+)*(?:fn\s+{n}\b|def\s+{n}\b|func\s+(?:\([^)]*\)\s*)?{n}\b|function\s*\*?\s*{n}\b|class\s+{n}\b|(?:const|let|var)\s+{n}\s*=)"
    ))
    .expect("regex de definición")
}

fn definido_en(codigo: &str, nombre: &str) -> bool {
    patron_definicion(nombre).is_match(codigo)
}

/// La primera definición de `nombre` en otro archivo, con sus comentarios de documentación de arriba.
fn definicion(repo: &Repo, propio: &str, nombre: &str) -> Option<String> {
    let patron = patron_definicion(nombre);
    for ruta in repo.archivos().iter().filter(|r| r.as_str() != propio) {
        let Ok(contenido) = repo.leer(ruta) else {
            continue;
        };
        let Some(m) = patron.find(&contenido) else {
            continue;
        };
        let lineas: Vec<&str> = contenido.lines().collect();
        let fila = contenido[..m.start()].matches('\n').count()
            + usize::from(contenido[m.start()..m.end()].starts_with('\n'));
        // la documentación de arriba (///, //, #, /** */, docstrings van adentro)
        let mut desde = fila;
        while desde > 0 && desde + 3 > fila {
            let l = lineas[desde - 1].trim_start();
            if l.starts_with("//")
                || l.starts_with('#')
                || l.starts_with('*')
                || l.starts_with("/*")
            {
                desde -= 1;
            } else {
                break;
            }
        }
        let hasta = (fila + MAX_LINEAS_DEF).min(lineas.len());
        let mut s = format!("{ruta} (definición de {nombre}):\n");
        for (i, l) in lineas.iter().enumerate().take(hasta).skip(desde) {
            s.push_str(&format!("{:>5}  {l}\n", i + 1));
        }
        return Some(s);
    }
    None
}

/// `import { a, b } from './x.js'` (JS) y `from paquete.modulo import a, b` (Python) cuyo módulo local no define alguno de los
/// nombres. Devuelve una nota por import con faltantes.
fn imports_faltantes(repo: &Repo, propio: &str, codigo: &str) -> Vec<String> {
    let js = Regex::new(r#"import\s*\{([^}]*)\}\s*from\s*['"](\.{1,2}/[^'"]+)['"]"#)
        .expect("regex fijo");
    let py =
        Regex::new(r"(?m)^\s*from\s+([A-Za-z_][\w.]*)\s+import\s+([\w, ]+)").expect("regex fijo");
    let carpeta = propio.rsplit_once('/').map_or("", |(c, _)| c);
    let mut notas = Vec::new();
    let mut revisar = |modulo: String, nombres: Vec<String>| {
        let Ok(contenido) = repo.leer(&modulo) else {
            return;
        };
        let faltan: Vec<&String> = nombres
            .iter()
            .filter(|n| !definido_en(&contenido, n))
            .collect();
        if faltan.is_empty() {
            return;
        }
        let definidos: Vec<String> = Regex::new(r"(?m)^\s*(?:export\s+)?(?:async\s+)?(?:function\s*\*?|def|class|const|let)\s+([A-Za-z_]\w*)")
            .expect("regex fijo")
            .captures_iter(&contenido)
            .map(|c| c[1].to_owned())
            .collect();
        notas.push(format!(
            "{modulo} no define {} (lo que define: {}).\n",
            faltan
                .iter()
                .map(|n| n.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            if definidos.is_empty() {
                "nada que se reconozca".to_owned()
            } else {
                definidos.join(", ")
            }
        ));
    };
    for c in js.captures_iter(codigo) {
        let nombres = c[1]
            .split(',')
            .map(|n| n.split(" as ").next().unwrap_or("").trim().to_owned())
            .filter(|n| !n.is_empty())
            .collect();
        revisar(normalizar(&format!("{carpeta}/{}", &c[2])), nombres);
    }
    for c in py.captures_iter(codigo) {
        let nombres = c[2]
            .split(',')
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty())
            .collect();
        revisar(format!("{}.py", c[1].replace('.', "/")), nombres);
    }
    notas
}

/// `a/./b/../c` → `a/c`.
fn normalizar(ruta: &str) -> String {
    let mut partes: Vec<&str> = Vec::new();
    for p in ruta.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                partes.pop();
            }
            otro => partes.push(otro),
        }
    }
    partes.join("/")
}

