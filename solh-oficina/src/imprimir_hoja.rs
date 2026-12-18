//! Hojas a HTML imprimible (el PDF lo genera `solhd` con el Chromium de la imagen, igual que el de Documentos). Se ve como en la pantalla de Hojas:
//! los mismos formatos de número (fecha, moneda, porcentaje), los mismos rellenos y los mismos anchos de columna. Las filas congeladas se repiten en
//! cada página. Solo toca el HTML: no cambia ningún archivo.
use crate::documento::escapar;
use crate::estilos_hoja::{unir, IndiceEstilos};
use crate::hoja::{a1, referencia, Hoja, Valor};
use crate::R;
use std::collections::{HashMap, HashSet};

/// Celdas máximas que se imprimen de una vez (Chromium tarda mucho con tablas enormes): para más, se elige un rango.
pub const MAX_CELDAS_PDF: u64 = 150_000;
/// Ancho de una columna sin ancho propio, en px (el mismo que dibuja la grilla).
const ANCHO_PRED: u32 = 96;
const ANCHO_NUMEROS: u32 = 40;

/// Una hoja lista para imprimir: sus celdas y lo que la pantalla le agrega.
pub struct HojaImprimible<'a> {
    pub hoja: &'a Hoja,
    /// Reglas de formato de la más vieja a la más nueva: (rango «A1:C9», `fecha`/`moneda`/`porcentaje`/`relleno:RRGGBB`/`relleno:ninguno`).
    pub reglas: Vec<(String, String)>,
    /// Anchos propios en px: (columna desde, columna hasta, ancho).
    pub anchos: Vec<(u32, u32, u32)>,
    /// Filas congeladas: se repiten en cada página.
    pub filas_fijas: u32,
    /// Gráficos de la hoja, cada uno como el JSON que arma el servicio (`{"tipo","titulo","series":[{"nombre","cat","val"}]}`); salen debajo de la tabla.
    pub graficos: Vec<String>,
    /// El formato visual del archivo (`estilos_hoja::leer`: estilos, combinadas, alturas de fila, cuadrícula) o `Null`.
    pub formato: serde_json::Value,
    /// El formato condicional del archivo ya evaluado (`condicionales_hoja`) o `Null`.
    pub condicional: serde_json::Value,
}

/// El dibujo de los gráficos es el mismo código que usa la pantalla (`solh-hojas/ui/oficina/graficos-hoja.js`), incrustado al compilar: Chromium, que imprime el PDF, lo ejecuta
/// al cargar la página. Así el PDF y la pantalla no pueden dibujar distinto y no hay un segundo dibujante que mantener.
const DIBUJANTE_GRAFICOS: &str = include_str!("../solh-hojas/ui/oficina/graficos-hoja.js");
/// Tamaño de cada gráfico impreso, en px de CSS.
const ANCHO_GRAFICO: u32 = 560;
const ALTO_GRAFICO: u32 = 300;

/// Escapa texto para ponerlo en un atributo HTML entre comillas dobles (`escapar` es para contenido y no toca las comillas).
fn escapar_atributo(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn graficos_html(graficos: &[String]) -> String {
    if graficos.is_empty() {
        return String::new();
    }
    let celdas: String = graficos
        .iter()
        .map(|g| format!("<div class=\"g\" data-g=\"{}\"></div>", escapar_atributo(g)))
        .collect();
    format!("<div class=\"graficos\">{celdas}</div>")
}

/// El script que dibuja los gráficos: el dibujante de la pantalla y un recorrido que pone el SVG de cada uno. El módulo no tiene acceso a la red ni a nada más que su página.
fn script_graficos() -> String {
    // El dibujante es un módulo con `export`; en línea sirve igual. Nada de lo que contiene puede cerrar la etiqueta <script>.
    format!("<script type=\"module\">{DIBUJANTE_GRAFICOS}\nfor (const el of document.querySelectorAll('.g')) {{ try {{ el.innerHTML = svgGrafico(JSON.parse(el.dataset.g), {ANCHO_GRAFICO}, {ALTO_GRAFICO}); }} catch (e) {{ el.textContent = 'No se pudo dibujar el gráfico.'; }} }}\n</script>")
}

#[derive(Clone, Debug)]
pub struct Opciones {
    pub horizontal: bool,
    /// Reduce la tabla para que entre en el ancho de la página (nunca la agranda).
    pub ajustar_ancho: bool,
    pub cuadricula: bool,
    /// Letras de columna y números de fila.
    pub encabezados: bool,
    /// Un rango (fila0, col0, fila1, col1, desde 0); sin él, todo lo que tiene datos.
    pub rango: Option<(u32, u32, u32, u32)>,
}

impl Default for Opciones {
    fn default() -> Self {
        Opciones {
            horizontal: false,
            ajustar_ancho: true,
            cuadricula: true,
            encabezados: false,
            rango: None,
        }
    }
}

// ------------------------------------------------------------------ formato de números (igual que la pantalla)

fn agrupar(entero: &str, desde_digitos: usize) -> String {
    if entero.len() < desde_digitos {
        return entero.to_string();
    }
    let mut s = String::new();
    for (i, c) in entero.chars().enumerate() {
        if i > 0 && (entero.len() - i).is_multiple_of(3) {
            s.push('.');
        }
        s.push(c);
    }
    s
}

/// `abs` con `dec` decimales. Rust redondea los empates exactos (0,125 con dos decimales) al par y `Intl` hacia afuera: solo esos casos se corrigen, y el
/// resto se formatea directamente (sin multiplicar, que perdería precisión en los números grandes).
fn redondeado(abs: f64, dec: usize) -> String {
    let escala = 10f64.powi(dec as i32);
    let t = abs * escala;
    if t < 4.0e15 && t.fract() == 0.5 {
        format!("{:.dec$}", (t.floor() + 1.0) / escala)
    } else {
        format!("{abs:.dec$}")
    }
}

/// `n` con `dec` decimales fijos y coma decimal; el signo aparte. `grupo`: desde cuántos dígitos enteros se agrupan los miles con punto.
fn con_coma(n: f64, dec: usize, grupo: usize) -> (bool, String) {
    let t = redondeado(n.abs(), dec);
    let (e, d) = t.split_once('.').map_or((t.as_str(), ""), |(e, d)| (e, d));
    let negativo = n < 0.0 && t.bytes().any(|b| b.is_ascii_digit() && b != b'0');
    (
        negativo,
        if d.is_empty() {
            agrupar(e, grupo)
        } else {
            format!("{},{d}", agrupar(e, grupo))
        },
    )
}

/// Número sin formato: hasta 10 decimales, coma decimal y puntos de miles desde 5 dígitos (como `toLocaleString('es')`).
pub fn texto_numero(n: f64) -> String {
    if !n.is_finite() {
        return "#NUM!".into();
    }
    let (neg, t) = con_coma(n, 10, 5);
    let t = if t.contains(',') {
        t.trim_end_matches('0').trim_end_matches(',').to_string()
    } else {
        t
    };
    format!("{}{t}", if neg { "-" } else { "" })
}

/// Fecha de una serie de Excel como dd/mm/aaaa (con el 29/02/1900 que Excel inventa).
fn texto_fecha(valor: f64, fecha1904: bool) -> String {
    let dias = valor.floor() as i64;
    if !fecha1904 && dias == 60 {
        return "29/02/1900".into();
    }
    // Días desde 1970-01-01, igual que la pantalla: en el sistema 1904 la serie 0 es el 01/01/1904; en el de 1900 la serie 1 es el 01/01/1900 y, como Excel
    // cuenta un 29/02/1900 que no existió, desde la serie 61 hay que restar un día.
    let d = if fecha1904 {
        dias - 24107
    } else {
        dias - 25568 - i64::from(dias > 60)
    };
    let z = d + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let anio = if mes <= 2 { y + 1 } else { y };
    if !(1..=9999).contains(&anio) {
        return texto_numero(valor);
    }
    format!("{dia:02}/{mes:02}/{anio:04}")
}

/// El texto que muestra la grilla para un número con un formato de SOLH (`moneda`, `porcentaje`, `fecha`).
pub fn texto_formateado(n: f64, formato: &str, fecha1904: bool) -> String {
    match formato {
        "moneda" => {
            let (neg, t) = con_coma(n, 2, 4);
            format!("{}$\u{a0}{t}", if neg { "-" } else { "" })
        }
        "porcentaje" => {
            let (neg, t) = con_coma(n * 100.0, 2, 4);
            format!("{}{t}\u{a0}%", if neg { "-" } else { "" })
        }
        "fecha" => texto_fecha(n, fecha1904),
        _ => texto_numero(n),
    }
}

fn texto_valor(v: &Valor) -> String {
    match v {
        Valor::Vacio => String::new(),
        Valor::Num(n) => texto_numero(*n),
        Valor::Texto(t) => t.clone(),
        Valor::Bool(b) => if *b { "VERDADERO" } else { "FALSO" }.into(),
        Valor::Error(e) => e.clone(),
    }
}

// ------------------------------------------------------------------ HTML

/// Un rango de celdas: (fila inicial, columna inicial, fila final, columna final).
type Rango = (u32, u32, u32, u32);

fn rango_de(r: &str) -> Option<Rango> {
    let (a, b) = r.split_once(':')?;
    let ((f0, c0), (f1, c1)) = (referencia(a)?, referencia(b)?);
    Some((f0.min(f1), c0.min(c1), f0.max(f1), c0.max(c1)))
}

fn ancho_de(anchos: &[(u32, u32, u32)], c: u32) -> u32 {
    anchos
        .iter()
        .find(|(a, b, _)| c >= *a && c <= *b)
        .map_or(ANCHO_PRED, |x| x.2)
}

/// El origen (arriba a la izquierda) de la combinada que contiene (f, c).
fn origen_de(m: &HashMap<(u32, u32), Rango>, f: u32, c: u32) -> Option<(u32, u32)> {
    m.values()
        .find(|r| f >= r.0 && f <= r.2 && c >= r.1 && c <= r.3)
        .map(|r| (r.0, r.1))
}

/// El CSS en línea de una celda: relleno, fuente, alineación, bordes y alto de la fila.
fn css_de(
    est: Option<&serde_json::Map<String, serde_json::Value>>,
    fondo: Option<&str>,
    alto: Option<f64>,
) -> String {
    let hex = |t: &str| t.len() == 6 && t.bytes().all(|b| b.is_ascii_hexdigit());
    let mut s = String::new();
    if let Some(f) = fondo.filter(|f| hex(f)) {
        s.push_str(&format!("background:#{f};"));
    }
    if let Some(px) = alto {
        s.push_str(&format!("height:{}px;", px as u32));
    }
    let Some(e) = est else { return s };
    let texto = |k: &str| e.get(k).and_then(|v| v.as_str());
    if let Some(c) = texto("color").filter(|c| hex(c)) {
        s.push_str(&format!("color:#{c};"));
    } else if fondo.is_some() {
        s.push_str("color:#1b1f24;");
    }
    if e.contains_key("b") {
        s.push_str("font-weight:700;");
    }
    if e.contains_key("i") {
        s.push_str("font-style:italic;");
    }
    let deco = [("u", "underline"), ("tachado", "line-through")]
        .iter()
        .filter(|(k, _)| e.contains_key(*k))
        .map(|(_, v)| *v)
        .collect::<Vec<_>>()
        .join(" ");
    if !deco.is_empty() {
        s.push_str(&format!("text-decoration:{deco};"));
    }
    if let Some(sz) = e
        .get("sz")
        .and_then(|v| v.as_f64())
        .filter(|z| (1.0..=409.0).contains(z))
    {
        s.push_str(&format!(
            "font-size:{}%;",
            (sz / 11.0 * 100.0).round() as u32
        ));
    }
    if let Some(h) = texto("h").filter(|h| matches!(*h, "left" | "center" | "right" | "justify")) {
        s.push_str(&format!("text-align:{h};"));
    }
    if let Some(n) = e
        .get("sangria")
        .and_then(|v| v.as_u64())
        .filter(|n| (1..=15).contains(n))
    {
        s.push_str(&format!("padding-left:{}px;", 6 + n * 9));
    }
    let tall = alto.is_some_and(|a| a > 30.0);
    let v = match texto("v") {
        Some("top") => "top",
        Some("bottom") => "bottom",
        Some(_) => "middle",
        None if tall => "bottom",
        None => "middle",
    };
    s.push_str(&format!("vertical-align:{v};"));
    if e.contains_key("ajuste") {
        s.push_str("white-space:normal;overflow-wrap:anywhere;line-height:1.25;");
    }
    if let Some(b) = e.get("bordes").and_then(|b| b.as_object()) {
        for (k, lado) in [("t", "top"), ("r", "right"), ("b", "bottom"), ("l", "left")] {
            let (Some(ancho), Some(color)) = (
                b.get(k)
                    .and_then(|x| x[0].as_u64())
                    .filter(|a| (1..=3).contains(a)),
                b.get(k).and_then(|x| x[1].as_str()).filter(|c| hex(c)),
            ) else {
                continue;
            };
            s.push_str(&format!("border-{lado}:{ancho}px solid #{color};"));
        }
    }
    s
}

fn tabla(
    h: &HojaImprimible,
    rango: (u32, u32, u32, u32),
    fecha1904: bool,
    op: &Opciones,
) -> (String, u32) {
    let (f0, c0, f1, c1) = rango;
    let reglas: Vec<(&str, Rango)> = h
        .reglas
        .iter()
        .rev()
        .filter_map(|(r, f)| rango_de(r).map(|g| (f.as_str(), g)))
        .collect(); // la más nueva primero
    let cubre = |g: &Rango, f: u32, c: u32| f >= g.0 && f <= g.2 && c >= g.1 && c <= g.3;
    let base = IndiceEstilos::de(&h.formato);
    let cond = IndiceEstilos::de(&h.condicional);
    let cuadricula = op.cuadricula && h.formato["cuadricula"] != false;
    // celdas combinadas: la de arriba a la izquierda abarca el resto, que no se escribe
    let mut origen_fusion: HashMap<(u32, u32), Rango> = HashMap::new();
    let mut cubiertas: HashSet<(u32, u32)> = HashSet::new();
    let mut area = 0u64;
    for m in h.formato["combinadas"].as_array().into_iter().flatten() {
        let n = |i: usize| m[i].as_u64().map(|x| x as u32);
        let (Some(a), Some(b), Some(c), Some(d)) = (n(0), n(1), n(2), n(3)) else {
            continue;
        };
        area += (c - a + 1) as u64 * (d - b + 1) as u64;
        if area > 200_000 {
            break;
        }
        origen_fusion.insert((a, b), (a, b, c, d));
        for f in a..=c {
            for col in b..=d {
                if (f, col) != (a, b) {
                    cubiertas.insert((f, col));
                }
            }
        }
    }
    let mut ancho_total = if op.encabezados { ANCHO_NUMEROS } else { 0 };
    let mut s = String::from(if cuadricula {
        "<table><colgroup>"
    } else {
        "<table class=\"sc\"><colgroup>"
    });
    if op.encabezados {
        s.push_str(&format!("<col style=\"width:{ANCHO_NUMEROS}px\">"));
    }
    for c in c0..=c1 {
        let w = ancho_de(&h.anchos, c);
        ancho_total += w;
        s.push_str(&format!("<col style=\"width:{w}px\">"));
    }
    s.push_str("</colgroup>");
    // las filas fijas (y las letras de columna) forman el encabezado que se repite en cada página
    let fijas = if f0 == 0 {
        h.filas_fijas.min(f1 + 1)
    } else {
        0
    };
    s.push_str("<thead>");
    if op.encabezados {
        s.push_str("<tr><th class=\"e\"></th>");
        for c in c0..=c1 {
            s.push_str(&format!(
                "<th class=\"e\">{}</th>",
                crate::formula::letras_de(c)
            ));
        }
        s.push_str("</tr>");
    }
    let fila = |f: u32| -> String {
        let mut r = String::from("<tr>");
        if op.encabezados {
            r.push_str(&format!("<th class=\"e\">{}</th>", f + 1));
        }
        let alto_fila = h.formato["alturas"][f.to_string()].as_f64();
        for c in c0..=c1 {
            // dentro de una combinada cuyo origen también se imprime: ya la cubre la celda de arriba a la izquierda
            if cubiertas.contains(&(f, c))
                && !matches!(origen_de(&origen_fusion, f, c), Some(o) if o.0 < f0 || o.1 < c0)
            {
                continue;
            }
            let celda = h.hoja.celda(f, c);
            let valor = celda.map_or(&Valor::Vacio, |x| &x.valor);
            let numerico = matches!(valor, Valor::Num(_));
            let mut clase = String::new();
            let mut texto = String::new();
            match valor {
                Valor::Num(n) => {
                    // el formato numérico más nuevo que cubre la celda
                    let f = reglas
                        .iter()
                        .find(|(nombre, g)| !nombre.starts_with("relleno:") && cubre(g, f, c))
                        .map(|(nombre, _)| *nombre);
                    texto = f.map_or_else(
                        || texto_numero(*n),
                        |nombre| texto_formateado(*n, nombre, fecha1904),
                    );
                    clase.push('n');
                }
                Valor::Bool(_) => {
                    texto = texto_valor(valor);
                    clase.push('c');
                }
                Valor::Error(_) => {
                    texto = texto_valor(valor);
                    clase.push('x');
                }
                Valor::Texto(_) => texto = texto_valor(valor),
                Valor::Vacio => {}
            }
            let _ = numerico;
            // el relleno que se puso en pantalla gana al del formato condicional, y este al de la celda
            let est = unir(base.estilo(f, c), cond.estilo(f, c));
            let mut fondo: Option<String> = est
                .as_ref()
                .and_then(|e| e["fondo"].as_str())
                .map(str::to_string);
            if let Some((nombre, _)) = reglas
                .iter()
                .find(|(nombre, g)| nombre.starts_with("relleno:") && cubre(g, f, c))
            {
                fondo = nombre
                    .strip_prefix("relleno:")
                    .filter(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))
                    .map(str::to_string);
            }
            let mut css = css_de(est.as_ref(), fondo.as_deref(), alto_fila);
            let mut atributos = String::new();
            if let Some(&(a, b, fin_f, fin_c)) = origen_fusion.get(&(f, c)) {
                let tope_f = if f < f0 + fijas {
                    (f0 + fijas - 1).min(f1)
                } else {
                    f1
                };
                let (filas_f, cols_c) = (fin_f.min(tope_f) - a + 1, fin_c.min(c1) - b + 1);
                if filas_f > 1 {
                    atributos.push_str(&format!(" rowspan=\"{filas_f}\""));
                }
                if cols_c > 1 {
                    atributos.push_str(&format!(" colspan=\"{cols_c}\""));
                }
                if filas_f > 1 {
                    if let Some(px) = alto_fila {
                        css.push_str(&format!("height:{}px;", (px * filas_f as f64) as u32));
                    }
                }
            }
            let clase = if clase.is_empty() {
                String::new()
            } else {
                format!(" class=\"{clase}\"")
            };
            let estilo = if css.is_empty() {
                String::new()
            } else {
                format!(" style=\"{}\"", css.trim_end_matches(';'))
            };
            r.push_str(&format!(
                "<td{clase}{atributos}{estilo}>{}</td>",
                escapar(&texto)
            ));
        }
        r.push_str("</tr>");
        r
    };
    for f in f0..f0 + fijas {
        s.push_str(&fila(f));
    }
    s.push_str("</thead><tbody>");
    for f in f0 + fijas..=f1 {
        s.push_str(&fila(f));
    }
    s.push_str("</tbody></table>");
    (s, ancho_total)
}

/// El HTML de las hojas dadas, cada una en su(s) página(s). Falla si lo que se imprime es demasiado grande.
pub fn a_html(hojas: &[HojaImprimible], fecha1904: bool, op: &Opciones) -> R<String> {
    if hojas.is_empty() {
        return Err("No hay hojas para imprimir.".into());
    }
    // zona imprimible de la página A4 (mm → px a 96 ppp), sin los márgenes de 12 mm
    let util = if op.horizontal {
        297.0 - 24.0
    } else {
        210.0 - 24.0
    } * 96.0
        / 25.4;
    let mut cuerpo = String::new();
    let mut peor_zoom: f64 = 1.0;
    let mut hay_graficos = false;
    for (i, h) in hojas.iter().enumerate() {
        let (filas, cols) = h.hoja.dimensiones();
        let rango = match op.rango {
            Some((f0, c0, f1, c1)) if hojas.len() == 1 => {
                (f0.min(f1), c0.min(c1), f0.max(f1), c0.max(c1))
            }
            _ => (0, 0, filas.max(1) - 1, cols.max(1) - 1),
        };
        if (rango.2 - rango.0 + 1) as u64 * (rango.3 - rango.1 + 1) as u64 > MAX_CELDAS_PDF {
            return Err(format!("«{}» es muy grande para imprimirla de una vez (más de {MAX_CELDAS_PDF} celdas): elige un rango.", h.hoja.nombre));
        }
        let (t, ancho) = tabla(h, rango, fecha1904, op);
        if op.ajustar_ancho && ancho as f64 > util {
            peor_zoom = peor_zoom.min(util / ancho as f64);
        }
        let titulo = if hojas.len() > 1 {
            format!("<h2>{}</h2>", escapar(&h.hoja.nombre))
        } else {
            String::new()
        };
        // Los gráficos son de la hoja entera: si se imprime solo un rango no se incluyen (no se sabría qué parte les corresponde).
        let graficos = if op.rango.is_none() {
            graficos_html(&h.graficos)
        } else {
            String::new()
        };
        hay_graficos |= !graficos.is_empty();
        cuerpo.push_str(&format!(
            "<section{}>{titulo}{t}{graficos}</section>",
            if i > 0 { " class=\"p\"" } else { "" }
        ));
    }
    let (primera, rango_celdas) = (
        &hojas[0],
        op.rango
            .map(|(f0, c0, f1, c1)| format!("{}:{}", a1(f0, c0), a1(f1, c1))),
    );
    let _ = rango_celdas;
    let papel = if op.horizontal { "297 210" } else { "210 297" };
    Ok(format!(
        "<!doctype html><html lang=\"es\"><head><meta charset=\"utf-8\"><meta name=\"solh-papel\" content=\"{papel}\"><title>{}</title><style>\
@page{{size:A4 {};margin:12mm}}\
body{{margin:0;font:11px/22px \"DejaVu Sans\",sans-serif;color:#1b1f24;zoom:{:.4}}}\
h2{{font:600 13px \"DejaVu Sans\",sans-serif;margin:0 0 6px}}\
table{{border-collapse:collapse;table-layout:fixed}}\
td,th{{box-sizing:border-box;height:24px;padding:0 6px;overflow:hidden;white-space:nowrap;{}}}\
table.sc td{{border:0}}td.n{{text-align:right}}td.c{{text-align:center}}td.x{{color:#b3261e;text-align:center}}\
th.e{{background:#eef1f5;color:#4b5563;font-weight:500;text-align:center;border:1px solid #c5ccd6}}\
thead{{display:table-header-group}}tr{{break-inside:avoid}}section.p{{break-before:page}}\
.graficos{{margin-top:16px}}.g{{width:{ANCHO_GRAFICO}px;height:{ALTO_GRAFICO}px;margin:0 0 14px;break-inside:avoid}}\
</style></head><body>{cuerpo}{script}</body></html>",
        escapar(&primera.hoja.nombre), if op.horizontal { "landscape" } else { "portrait" }, peor_zoom,
        if op.cuadricula { "border:1px solid #d0d5dc;" } else { "border:0;" },
        script = if hay_graficos { script_graficos() } else { String::new() }
    ))
}

