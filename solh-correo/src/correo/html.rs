//! Limpieza de HTML de correo. Se conserva solo una lista corta de etiquetas y atributos: sin scripts,
//! sin formularios, sin hojas de estilo y sin recursos remotos. El resultado se muestra dentro de un marco
//! aislado, así que un fallo del filtro no puede ejecutar código en el escritorio.

const ETIQUETAS: &[&str] = &[
    "p",
    "br",
    "div",
    "span",
    "a",
    "ul",
    "ol",
    "li",
    "b",
    "strong",
    "i",
    "em",
    "u",
    "s",
    "strike",
    "del",
    "ins",
    "blockquote",
    "pre",
    "code",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "td",
    "th",
    "hr",
    "img",
    "dl",
    "dt",
    "dd",
    "sup",
    "sub",
    "small",
    "big",
    "center",
    "font",
];
const VACIAS: &[&str] = &["br", "hr", "img"];

/// Etiquetas cuyo contenido no es texto del mensaje (hojas de estilo, scripts, título): se descartan con todo lo que llevan dentro.
const CRUDAS: &[&str] = &["style", "script", "title"];

/// Si `nombre` es una de [`CRUDAS`], salta hasta después de su cierre (o hasta el final si no lo tiene). `resto` empieza justo tras la etiqueta de apertura.
pub(super) fn saltar_contenido<'a>(nombre: &str, resto: &'a str) -> &'a str {
    if !CRUDAS.contains(&nombre) {
        return resto;
    }
    // `to_ascii_lowercase` no cambia la longitud: las posiciones sirven para el original.
    let minusculas = resto.to_ascii_lowercase();
    let Some(i) = minusculas.find(&format!("</{nombre}")) else {
        return "";
    };
    resto[i..].find('>').map_or("", |j| &resto[i + j + 1..])
}

pub struct Limpio {
    pub html: String,
    pub imagenes: usize,
}

/// Filtra un documento HTML. `imagenes` cuenta las imágenes remotas bloqueadas para que la interfaz pueda
/// ofrecer «mostrar imágenes».
pub fn sanear(html: &str) -> Limpio {
    let mut salida = String::with_capacity(html.len().min(1 << 20));
    let mut imagenes = 0;
    let mut resto = html;
    while let Some(pos) = resto.find('<') {
        salida.push_str(&texto(&resto[..pos]));
        resto = &resto[pos..];
        if let Some(tras) = resto.strip_prefix("<!--") {
            // Los comentarios condicionales de Outlook pueden contener etiquetas: se descartan enteros.
            resto = tras.find("-->").map(|f| &tras[f + 3..]).unwrap_or("");
            continue;
        }
        if resto.starts_with("<!") || resto.starts_with("<?") || resto.starts_with("</>") {
            resto = resto.find('>').map(|f| &resto[f + 1..]).unwrap_or("");
            continue;
        }
        let Some(fin) = resto.find('>') else {
            // Un «<» suelto se muestra como texto.
            salida.push_str("&lt;");
            resto = &resto[1..];
            continue;
        };
        let etiqueta = &resto[1..fin];
        resto = &resto[fin + 1..];
        if let Some(cuerpo) = etiqueta.strip_prefix('/') {
            let nombre = cuerpo.trim().to_ascii_lowercase();
            if ETIQUETAS.contains(&nombre.as_str()) && !VACIAS.contains(&nombre.as_str()) {
                salida.push_str("</");
                salida.push_str(&nombre);
                salida.push('>');
            }
            continue;
        }
        let (nombre, atributos) = match etiqueta.find(char::is_whitespace) {
            Some(p) => (etiqueta[..p].to_ascii_lowercase(), &etiqueta[p..]),
            None => (etiqueta.trim_end_matches('/').to_ascii_lowercase(), ""),
        };
        if !ETIQUETAS.contains(&nombre.as_str()) {
            if !etiqueta.ends_with('/') {
                resto = saltar_contenido(&nombre, resto);
            }
            continue;
        }
        let attrs = atributos_limpios(&nombre, atributos);
        if nombre == "img" && attrs.remotas > 0 {
            imagenes += attrs.remotas;
        }
        salida.push('<');
        salida.push_str(&nombre);
        for (k, v) in attrs.lista {
            salida.push(' ');
            salida.push_str(&k);
            salida.push_str("=\"");
            salida.push_str(&escapar(&v));
            salida.push('"');
        }
        if nombre == "img" {
            salida.push_str(" style=\"max-width:100%;height:auto\"");
        }
        salida.push('>');
    }
    // Las imágenes remotas quedan en `data-src`: la interfaz las activa si el usuario lo pide, y así el
    // servidor del remitente no sabe que el correo se abrió.
    Limpio {
        html: documento(&salida),
        imagenes,
    }
}

struct Atributos {
    lista: Vec<(String, String)>,
    remotas: usize,
}

fn atributos_limpios(etiqueta: &str, texto: &str) -> Atributos {
    let mut lista = Vec::new();
    let mut remotas = 0;
    let mut resto = texto.trim();
    while !resto.is_empty() {
        resto = resto.trim_start();
        if resto.is_empty() || resto.starts_with('/') {
            break;
        }
        let Some(fin) = resto.find(|c: char| c.is_whitespace() || c == '=' || c == '/') else {
            break;
        };
        let nombre = resto[..fin].to_ascii_lowercase();
        resto = resto[fin..].trim_start();
        let mut valor = String::new();
        if let Some(sin_igual) = resto.strip_prefix('=') {
            let sin_igual = sin_igual.trim_start();
            if let Some(comilla) = sin_igual.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let cuerpo = &sin_igual[comilla.len_utf8()..];
                match cuerpo.find(comilla) {
                    Some(f) => {
                        valor = cuerpo[..f].to_string();
                        resto = &cuerpo[f + comilla.len_utf8()..];
                    }
                    None => break,
                }
            } else {
                let fin = sin_igual
                    .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                    .unwrap_or(sin_igual.len());
                valor = sin_igual[..fin].to_string();
                resto = &sin_igual[fin..];
            }
        }
        let valor = decodificar_entidades(&valor);
        match (etiqueta, nombre.as_str()) {
            ("a", "href") => {
                if enlace_seguro(&valor) {
                    lista.push(("href".into(), valor));
                    lista.push(("target".into(), "_blank".into()));
                    lista.push(("rel".into(), "noopener noreferrer".into()));
                }
            }
            ("img", "src") => {
                let minuscula = valor.trim().to_ascii_lowercase();
                if minuscula.starts_with("data:image/") && valor.len() <= 512 * 1024 {
                    lista.push(("src".into(), valor));
                } else if minuscula.starts_with("cid:") {
                    // Las imágenes incrustadas no se resuelven en esta versión: se conserva la referencia.
                    lista.push(("data-cid".into(), valor));
                } else if minuscula.starts_with("https://") || minuscula.starts_with("http://") {
                    lista.push(("data-src".into(), valor));
                    remotas += 1;
                }
            }
            ("img", "alt") | ("img", "title") | ("img", "width") | ("img", "height") => {
                if valor.len() <= 300 && valor.chars().all(|c| !c.is_control()) {
                    lista.push((nombre, valor));
                }
            }
            (_, "title") => {
                if valor.len() <= 300 && valor.chars().all(|c| !c.is_control()) {
                    lista.push(("title".into(), valor));
                }
            }
            (_, "colspan")
            | (_, "rowspan")
            | (_, "width")
            | (_, "height")
            | (_, "align")
            | (_, "valign")
                if valor.len() <= 12
                    && valor
                        .chars()
                        .all(|c| c.is_ascii_digit() || c == '%' || c.is_ascii_alphabetic()) =>
            {
                lista.push((nombre, valor));
            }
            _ => {}
        }
    }
    Atributos { lista, remotas }
}

fn enlace_seguro(valor: &str) -> bool {
    let v = valor.trim().to_ascii_lowercase();
    (v.starts_with("https://") || v.starts_with("http://") || v.starts_with("mailto:"))
        && !v.contains(|c: char| c.is_control())
}

/// Escapa el texto visible, conservando las entidades válidas (`&nbsp;`, `&#8212;`…).
fn texto(valor: &str) -> String {
    let mut salida = String::with_capacity(valor.len());
    let mut resto = valor;
    while let Some(p) = resto.find('&') {
        salida.push_str(&escapar(&resto[..p]));
        resto = &resto[p..];
        let fin = resto.find(';').filter(|f| *f <= 10);
        let entidad = fin.map(|f| &resto[1..f]).filter(|e| {
            (!e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric()))
                || e.strip_prefix('#').is_some_and(|n| {
                    n.chars().all(|c| c.is_ascii_digit())
                        || n.to_ascii_lowercase().starts_with('x')
                            && n[1..].chars().all(|c| c.is_ascii_hexdigit())
                })
        });
        match (fin, entidad) {
            (Some(f), Some(_)) => {
                salida.push_str(&resto[..=f]);
                resto = &resto[f + 1..];
            }
            _ => {
                salida.push_str("&amp;");
                resto = &resto[1..];
            }
        }
    }
    salida.push_str(&escapar(resto));
    salida
}

fn escapar(valor: &str) -> String {
    let mut s = String::with_capacity(valor.len());
    for c in valor.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            '\'' => s.push_str("&#39;"),
            c => s.push(c),
        }
    }
    s
}

fn decodificar_entidades(valor: &str) -> String {
    let mut s = String::with_capacity(valor.len());
    let mut resto = valor;
    while let Some(p) = resto.find('&') {
        s.push_str(&resto[..p]);
        resto = &resto[p..];
        let Some(fin) = resto.find(';').filter(|f| *f <= 10) else {
            s.push('&');
            resto = &resto[1..];
            continue;
        };
        let e = &resto[1..fin];
        let reemplazo = match e {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => {
                if let Some(n) = e.strip_prefix('#') {
                    let codigo =
                        if let Some(h) = n.strip_prefix('x').or_else(|| n.strip_prefix('X')) {
                            u32::from_str_radix(h, 16).ok()
                        } else {
                            n.parse::<u32>().ok()
                        };
                    codigo.and_then(char::from_u32)
                } else {
                    None
                }
            }
        };
        match reemplazo {
            Some(c) => {
                s.push(c);
                resto = &resto[fin + 1..];
            }
            None => {
                s.push('&');
                resto = &resto[1..];
            }
        }
    }
    s.push_str(resto);
    s
}

fn documento(cuerpo: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data: https: http:; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'\">\
<meta name=\"referrer\" content=\"no-referrer\">\
<style>\
html{{color-scheme:light}}body{{margin:0;padding:2px 4px;font:15px/1.5 system-ui,'DejaVu Sans',sans-serif;color:#1b1b1b;word-wrap:break-word;overflow-wrap:anywhere}}\
a{{color:#1452a8}}blockquote{{margin:.6em 0 .6em 1em;padding-left:.8em;border-left:3px solid #c9d3e3;color:#39445a}}\
pre{{white-space:pre-wrap;font:13px/1.45 'DejaVu Sans Mono',monospace;background:#f2f4f8;padding:.6em;border-radius:6px;overflow:auto}}\
table{{border-collapse:collapse;max-width:100%}}td,th{{padding:2px 6px}}img{{max-width:100%;height:auto}}\
h1,h2,h3{{line-height:1.2}}hr{{border:0;border-top:1px solid #d6dbe6}}\
</style></head><body>{cuerpo}</body></html>"
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const CORREO: &str = "<html><head><title>Asunto</title>\
<STYLE type=\"text/css\">#outlook a { padding:0; } body { margin:0 }</STYLE>\
<script>alert('x')</script></head>\
<body><p>Hola <b>mundo</b></p><style>p{color:red}</style><br/><p>Chau</p></body></html>";

    #[test]
    fn el_contenido_de_style_script_y_title_no_se_muestra_como_texto() {
        let l = sanear(CORREO);
        for fuera in [
            "#outlook a",
            "alert(",
            "Asunto",
            "color:red",
            "body { margin:0 }",
        ] {
            assert!(!l.html.contains(fuera), "se coló «{fuera}»");
        }
        assert!(l.html.contains("<p>Hola <b>mundo</b></p>"));
        assert!(l.html.contains("Chau"));
    }

    #[test]
    fn el_extracto_y_el_texto_citado_tampoco_llevan_hojas_de_estilo() {
        let t = crate::correo::mime::sin_html(CORREO);
        assert_eq!(t, "Hola mundo\nChau");
    }

    #[test]
    fn una_hoja_de_estilo_sin_cierre_descarta_el_resto_sin_fallar() {
        assert_eq!(saltar_contenido("style", "a{} <p>texto"), "");
        assert_eq!(saltar_contenido("p", "<p>texto"), "<p>texto");
        assert!(!sanear("<p>antes</p><style>x{").html.contains("x{"));
    }
}
