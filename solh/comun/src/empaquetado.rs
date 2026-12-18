//! Empaqueta los CSS del shell de SOLH en un solo archivo para la imagen (antes `scripts/empaquetar-shell.py`).
//!
//! Se ejecuta sobre la copia ya instalada en el invitado (`usr/share/solh/shell`) o sobre la preparada para el paquete, no sobre `profiles/kiosk/shell`, así que el modo
//! `--dev` sigue leyendo los archivos sueltos y no cambia.
//!
//! Los `<link rel="stylesheet">` del `index.html` bloquean el primer pintado: con 18 archivos el navegador hace 18 peticiones antes de dibujar. Concatenarlos en orden (igual
//! que el cascado original) deja una sola petición. Las `url()` relativas siguen resolviendo porque el paquete se escribe en la misma carpeta que los originales. Los demás
//! `<link>` (icono, `modulepreload`) no se tocan.
use std::fs;
use std::path::{Component, Path};

pub const PAQUETE: &str = "shell-pack.css";

/// Un `<link …>` del HTML: dónde empieza y termina (en bytes) y, si lo tiene, el rango del valor de su `href`.
#[derive(Debug, PartialEq)]
struct Enlace {
    inicio: usize,
    fin: usize,
    es_css: bool,
    href: Option<(usize, usize)>,
}

fn es_palabra(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Rango (en bytes, dentro de `etiqueta`) del valor de `nombre="…"` o `nombre='…'`, con espacios opcionales alrededor del `=`. El nombre debe empezar en un límite de palabra.
fn atributo(etiqueta: &str, nombre: &str) -> Option<(usize, usize)> {
    let minus = etiqueta.to_ascii_lowercase();
    let b = etiqueta.as_bytes();
    let mut desde = 0;
    while let Some(p) = minus[desde..].find(nombre) {
        let i = desde + p;
        desde = i + nombre.len();
        if i > 0 && es_palabra(b[i - 1]) {
            continue;
        }
        let mut j = i + nombre.len();
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= b.len() || b[j] != b'=' {
            continue;
        }
        j += 1;
        while j < b.len() && b[j].is_ascii_whitespace() {
            j += 1;
        }
        if j >= b.len() || (b[j] != b'"' && b[j] != b'\'') {
            continue;
        }
        let comilla = b[j];
        let ini = j + 1;
        let fin = ini + b[ini..].iter().position(|&c| c == comilla)?;
        return Some((ini, fin));
    }
    None
}

fn enlaces(html: &str) -> Vec<Enlace> {
    let minus = html.to_ascii_lowercase();
    let b = html.as_bytes();
    let mut v = Vec::new();
    let mut desde = 0;
    while let Some(p) = minus[desde..].find("<link") {
        let inicio = desde + p;
        let tras = inicio + 5;
        desde = tras;
        if tras < b.len() && es_palabra(b[tras]) {
            continue; // `<linkfoo`
        }
        let Some(cierre) = html[tras..].find('>') else {
            break;
        };
        let fin = tras + cierre + 1;
        let etiqueta = &html[inicio..fin];
        let es_css = atributo(etiqueta, "rel")
            .is_some_and(|(i, f)| etiqueta[i..f].eq_ignore_ascii_case("stylesheet"));
        let href = atributo(etiqueta, "href").map(|(i, f)| (inicio + i, inicio + f));
        v.push(Enlace {
            inicio,
            fin,
            es_css,
            href,
        });
        desde = fin;
    }
    v
}

/// Concatena los CSS enlazados en `shell/shell-pack.css` y reescribe `shell/index.html`: el primer enlace apunta al paquete y los demás CSS se quitan. Es idempotente.
pub fn empaquetar(shell: &Path) -> Result<String, String> {
    let indice = shell.join("index.html");
    let html = fs::read_to_string(&indice)
        .map_err(|e| format!("No se pudo leer {}: {e}", indice.display()))?;
    let css: Vec<Enlace> = enlaces(&html).into_iter().filter(|l| l.es_css).collect();
    let rutas: Vec<Option<&str>> = css
        .iter()
        .map(|l| l.href.map(|(i, f)| html[i..f].trim()))
        .collect();

    // Ya empaquetado (segunda ejecución): no tocar nada.
    if rutas == [Some(PAQUETE)] {
        return Ok(format!("{PAQUETE} ya está empaquetado; nada que hacer."));
    }
    if css.is_empty() || rutas.iter().any(Option::is_none) {
        return Err("index.html no tiene enlaces CSS utilizables".into());
    }

    let mut trozos = Vec::new();
    for ruta in rutas.iter().flatten() {
        if ruta.starts_with("http://")
            || ruta.starts_with("https://")
            || ruta.starts_with('/')
            || Path::new(ruta).components().any(|c| {
                matches!(
                    c,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err(format!(
                "CSS remoto, absoluto o fuera de la raíz del shell: {ruta}"
            ));
        }
        let archivo = shell.join(ruta);
        if !archivo.is_file() {
            return Err(format!("Falta el CSS enlazado {ruta}"));
        }
        let contenido =
            fs::read_to_string(&archivo).map_err(|e| format!("No se pudo leer {ruta}: {e}"))?;
        trozos.push(format!("/* {ruta} */\n{contenido}\n"));
    }
    fs::write(shell.join(PAQUETE), trozos.join("\n"))
        .map_err(|e| format!("No se pudo escribir {PAQUETE}: {e}"))?;

    // El primer enlace pasa a apuntar al paquete y los demás CSS desaparecen; lo que hay entre ellos se conserva.
    let mut nuevo = String::with_capacity(html.len());
    let mut anterior = 0;
    for (n, l) in css.iter().enumerate() {
        nuevo.push_str(&html[anterior..l.inicio]);
        if n == 0 {
            let (i, f) = l
                .href
                .ok_or("index.html no tiene enlaces CSS utilizables")?;
            nuevo.push_str(&html[l.inicio..i]);
            nuevo.push_str(PAQUETE);
            nuevo.push_str(&html[f..l.fin]);
        }
        anterior = l.fin;
    }
    nuevo.push_str(&html[anterior..]);
    fs::write(&indice, nuevo)
        .map_err(|e| format!("No se pudo escribir {}: {e}", indice.display()))?;
    Ok(format!("{} CSS empaquetados en {PAQUETE}.", css.len()))
}

