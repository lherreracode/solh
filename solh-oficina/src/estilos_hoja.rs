//! Formato visual de las celdas de una hoja XLSX, solo para mostrarlo (relleno, fuente, alineación, bordes, celdas combinadas, color de pestaña).
//! Es de solo lectura: el archivo no se modifica y al guardar todo esto queda byte a byte como estaba.
//!
//! Se lee `xl/styles.xml` (fuentes, rellenos, bordes y `cellXfs`), los colores del tema y, de cada hoja, el estilo `s` de cada celda y `mergeCells`.
//! Solo se envían los estilos que algo dibujan y que la hoja usa, con sus índices renumerados.
use crate::{
    hoja::{rutas_de_hojas, separar_datos},
    paquete::{xml_seguro, Paquete},
    R,
};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub(crate) const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
/// Tramos de estilo por hoja y estilos distintos como máximo: más allá, la hoja se muestra sin formato.
const MAX_TRAMOS: usize = 400_000;
const MAX_ESTILOS: usize = 5_000;

type Rgb = (u8, u8, u8);

pub(crate) fn hijo<'a, 'b>(
    n: roxmltree::Node<'a, 'b>,
    local: &str,
) -> Option<roxmltree::Node<'a, 'b>> {
    n.children()
        .find(|c| c.is_element() && c.has_tag_name((NS, local)))
}

pub(crate) fn hex(c: Rgb) -> String {
    format!("{:02X}{:02X}{:02X}", c.0, c.1, c.2)
}

pub(crate) fn de_hex(t: &str) -> Option<Rgb> {
    let t = t.trim_start_matches('#');
    let t = if t.len() == 8 { &t[2..] } else { t };
    if t.len() != 6 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
    Some((n(0)?, n(2)?, n(4)?))
}

/// Aplica el «tint» de Excel (aclarar u oscurecer) en HLS.
fn con_tint(c: Rgb, tint: f64) -> Rgb {
    if tint == 0.0 {
        return c;
    }
    let (r, g, b) = (c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    let (mut h, s) = if d == 0.0 {
        (0.0, 0.0)
    } else {
        let s = if l > 0.5 {
            d / (2.0 - mx - mn)
        } else {
            d / (mx + mn)
        };
        let h = if mx == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if mx == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        (h / 6.0, s)
    };
    let l = if tint < 0.0 {
        l * (1.0 + tint)
    } else {
        l * (1.0 - tint) + tint
    };
    h = h.rem_euclid(1.0);
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let canal = |mut t: f64| {
        t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    if s == 0.0 {
        let v = (l * 255.0).round().clamp(0.0, 255.0) as u8;
        return (v, v, v);
    }
    (canal(h + 1.0 / 3.0), canal(h), canal(h - 1.0 / 3.0))
}

/// Los 12 colores del tema en el orden de los índices `theme="n"` de Excel (lt1, dk1, lt2, dk2, acentos, vínculos).
pub(crate) fn colores_del_tema(p: &Paquete) -> Vec<Rgb> {
    let defecto: Vec<Rgb> = vec![
        (255, 255, 255),
        (0, 0, 0),
        (231, 230, 230),
        (68, 84, 106),
        (68, 114, 196),
        (237, 125, 49),
        (165, 165, 165),
        (255, 192, 0),
        (91, 155, 213),
        (112, 173, 71),
        (5, 99, 193),
        (149, 79, 114),
    ];
    let Some(xml) = p
        .parte("xl/theme/theme1.xml")
        .and_then(|t| xml_seguro(&t.datos).ok())
    else {
        return defecto;
    };
    let Ok(d) = roxmltree::Document::parse(xml) else {
        return defecto;
    };
    let Some(esquema) = d
        .descendants()
        .find(|n| n.has_tag_name((NS_A, "clrScheme")))
    else {
        return defecto;
    };
    let color = |nombre: &str| -> Option<Rgb> {
        let n = esquema
            .children()
            .find(|c| c.has_tag_name((NS_A, nombre)))?;
        let h = n.children().find(|c| c.is_element())?;
        de_hex(h.attribute("val").or_else(|| h.attribute("lastClr"))?)
    };
    let orden = [
        "lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ];
    orden
        .iter()
        .enumerate()
        .map(|(i, n)| color(n).unwrap_or(defecto[i]))
        .collect()
}

/// El color de un `<color>`/`<fgColor>`: `rgb`, `theme` (con `tint`) o `indexed` (solo los 8 primeros). `None` = automático o desconocido.
pub(crate) fn color_de(n: roxmltree::Node, tema: &[Rgb]) -> Option<Rgb> {
    if let Some(c) = n.attribute("rgb").and_then(de_hex) {
        return Some(c);
    }
    let tint = n
        .attribute("tint")
        .and_then(|t| t.parse::<f64>().ok())
        .unwrap_or(0.0);
    if let Some(i) = n.attribute("theme").and_then(|t| t.parse::<usize>().ok()) {
        return tema.get(i).map(|c| con_tint(*c, tint));
    }
    if let Some(i) = n.attribute("indexed").and_then(|t| t.parse::<usize>().ok()) {
        return [
            (0, 0, 0),
            (255, 255, 255),
            (255, 0, 0),
            (0, 255, 0),
            (0, 0, 255),
            (255, 255, 0),
            (255, 0, 255),
            (0, 255, 255),
        ]
        .get(i)
        .copied();
    }
    None
}

/// Un estilo de celda ya resuelto: solo las propiedades que dibujan algo.
fn estilo_json(
    xf: roxmltree::Node,
    fuentes: &[roxmltree::Node],
    rellenos: &[roxmltree::Node],
    bordes: &[roxmltree::Node],
    tema: &[Rgb],
) -> Map<String, Value> {
    let mut m = Map::new();
    let indice = |a: &str| xf.attribute(a).and_then(|t| t.parse::<usize>().ok());
    if let Some(rel) = indice("fillId")
        .and_then(|i| rellenos.get(i))
        .and_then(|f| hijo(*f, "patternFill"))
    {
        if rel.attribute("patternType") == Some("solid") {
            if let Some(c) = hijo(rel, "fgColor").and_then(|c| color_de(c, tema)) {
                m.insert("fondo".into(), json!(hex(c)));
            }
        }
    }
    if let Some(f) = indice("fontId").and_then(|i| fuentes.get(i)) {
        fuente_json(*f, &mut m, tema);
    }
    if let Some(a) = hijo(xf, "alignment") {
        if let Some(h) = a.attribute("horizontal").filter(|h| {
            matches!(
                *h,
                "left" | "center" | "right" | "centerContinuous" | "justify"
            )
        }) {
            m.insert(
                "h".into(),
                json!(if h == "centerContinuous" { "center" } else { h }),
            );
        }
        if let Some(v) = a
            .attribute("vertical")
            .filter(|v| matches!(*v, "top" | "center" | "bottom"))
        {
            m.insert("v".into(), json!(v));
        }
        if matches!(a.attribute("wrapText"), Some("1" | "true")) {
            m.insert("ajuste".into(), json!(1));
        }
        if let Some(n) = a
            .attribute("indent")
            .and_then(|t| t.parse::<u32>().ok())
            .filter(|n| (1..=15).contains(n))
        {
            m.insert("sangria".into(), json!(n));
        }
    }
    if let Some(b) = indice("borderId").and_then(|i| bordes.get(i)) {
        bordes_json(*b, &mut m, tema);
    }
    m
}

/// Negrita, cursiva, subrayado, tachado, tamaño y color de un `<font>` (de un estilo de celda o de un dxf).
pub(crate) fn fuente_json(f: roxmltree::Node, m: &mut Map<String, Value>, tema: &[Rgb]) {
    let f = &f;
    if hijo(*f, "b").is_some_and(|b| b.attribute("val") != Some("0")) {
        m.insert("b".into(), json!(1));
    }
    if hijo(*f, "i").is_some_and(|b| b.attribute("val") != Some("0")) {
        m.insert("i".into(), json!(1));
    }
    if hijo(*f, "u").is_some_and(|b| b.attribute("val") != Some("none")) {
        m.insert("u".into(), json!(1));
    }
    if hijo(*f, "strike").is_some_and(|b| b.attribute("val") != Some("0")) {
        m.insert("tachado".into(), json!(1));
    }
    if let Some(sz) = hijo(*f, "sz")
        .and_then(|s| s.attribute("val"))
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|s| (1.0..=409.0).contains(s))
    {
        if sz != 11.0 {
            m.insert("sz".into(), json!(sz));
        }
    }
    // El negro «de siempre» (tema 1 o automático) no se manda: el texto sigue el tema claro u oscuro del escritorio.
    if let Some(c) = hijo(*f, "color") {
        let negro_por_omision = c.attribute("theme") == Some("1") && c.attribute("tint").is_none();
        if !negro_por_omision {
            if let Some(c) = color_de(c, tema) {
                m.insert("color".into(), json!(hex(c)));
            }
        }
    }
}

/// Bordes de un `<border>`.
pub(crate) fn bordes_json(b: roxmltree::Node, m: &mut Map<String, Value>, tema: &[Rgb]) {
    let b = &b;
    let mut lados = Map::new();
    for (lado, clave) in [("top", "t"), ("right", "r"), ("bottom", "b"), ("left", "l")] {
        let Some(n) = hijo(*b, lado) else { continue };
        let Some(estilo) = n.attribute("style").filter(|e| *e != "none") else {
            continue;
        };
        let ancho = if matches!(estilo, "medium" | "thick" | "mediumDashed" | "double") {
            2
        } else {
            1
        };
        let color = hijo(n, "color")
            .and_then(|c| color_de(c, tema))
            .map_or_else(|| "000000".to_string(), hex);
        lados.insert(clave.into(), json!([ancho, color]));
    }
    if !lados.is_empty() {
        m.insert("bordes".into(), Value::Object(lados));
    }
}

pub(crate) fn col_de_letras(t: &str) -> Option<u32> {
    let mut c = 0u32;
    if t.is_empty() || t.len() > 3 {
        return None;
    }
    for b in t.bytes() {
        if !b.is_ascii_alphabetic() {
            return None;
        }
        c = c * 26 + (b.to_ascii_uppercase() - b'A' + 1) as u32;
    }
    (c <= 16_384).then_some(c - 1)
}

/// «B3» → (fila 2, columna 1).
pub(crate) fn celda_a1(t: &str) -> Option<(u32, u32)> {
    let i = t.find(|c: char| c.is_ascii_digit())?;
    let fila = t[i..]
        .parse::<u32>()
        .ok()
        .filter(|f| (1..=1_048_576).contains(f))?;
    Some((fila - 1, col_de_letras(&t[..i])?))
}

fn atributo<'a>(etiqueta: &'a str, nombre: &str) -> Option<&'a str> {
    let patron = format!(" {nombre}=\"");
    let i = etiqueta.find(&patron)? + patron.len();
    let f = etiqueta[i..].find('"')?;
    Some(&etiqueta[i..i + f])
}

/// Estilo `s` de cada celda de `<sheetData>`: `fila → [(columna, xf)]`.
/// Estilos por fila `(columna, xf)` y alturas de fila en puntos.
type PorFila = (BTreeMap<u32, Vec<(u32, u32)>>, BTreeMap<u32, f64>);

fn estilos_de_celdas(datos: &str) -> PorFila {
    let mut filas: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
    let mut alturas: BTreeMap<u32, f64> = BTreeMap::new();
    let (mut fila, mut col, mut hay_fila) = (0u32, 0u32, false);
    let mut pos = 0;
    while let Some(i) = datos[pos..].find('<') {
        let i = pos + i;
        pos = i + 1;
        let resto = &datos[i..];
        let es_fila =
            resto.starts_with("<row") && matches!(resto.as_bytes().get(4), Some(b' ' | b'>'));
        let es_celda =
            resto.starts_with("<c") && matches!(resto.as_bytes().get(2), Some(b' ' | b'>' | b'/'));
        if !es_fila && !es_celda {
            continue;
        }
        let Some(fin) = resto.find('>') else { break };
        let etiqueta = &resto[..fin];
        if es_fila {
            fila = match atributo(etiqueta, "r").and_then(|r| r.parse::<u32>().ok()) {
                Some(r) if r >= 1 => r - 1,
                _ if hay_fila => fila + 1,
                _ => 0,
            };
            hay_fila = true;
            col = 0;
            if let Some(ht) = atributo(etiqueta, "ht").and_then(|h| h.parse::<f64>().ok()) {
                alturas.insert(fila, ht);
            }
        } else {
            let (f, c) = atributo(etiqueta, "r")
                .and_then(celda_a1)
                .unwrap_or((fila, col));
            col = c + 1;
            if let Some(s) = atributo(etiqueta, "s").and_then(|s| s.parse::<u32>().ok()) {
                filas.entry(f).or_default().push((c, s));
            }
        }
    }
    (filas, alturas)
}

/// El formato visual de la hoja `hoja`: `{alturas: {"fila": px}, cuadricula, estilos: [{fondo, color, b, i, u, sz, h, v, ajuste, bordes}…], filas: {"fila": [[c0, c1, estilo]…]}, combinadas: [[f0,c0,f1,c1]…], pestana}`.
pub fn leer(p: &Paquete, hoja: usize) -> R<Value> {
    let vacio = json!({ "estilos": [], "filas": {}, "combinadas": [], "pestana": null, "alturas": {}, "cuadricula": true });
    let Some(styles) = p.parte("xl/styles.xml") else {
        return Ok(vacio);
    };
    let Ok(styles) = xml_seguro(&styles.datos) else {
        return Ok(vacio);
    };
    let Ok(d) = roxmltree::Document::parse(styles) else {
        return Ok(vacio);
    };
    let raiz = d.root_element();
    let lista = |grupo: &str, elemento: &str| -> Vec<roxmltree::Node> {
        hijo(raiz, grupo)
            .map(|g| {
                g.children()
                    .filter(|c| c.is_element() && c.has_tag_name((NS, elemento)))
                    .collect()
            })
            .unwrap_or_default()
    };
    let (fuentes, rellenos, bordes) = (
        lista("fonts", "font"),
        lista("fills", "fill"),
        lista("borders", "border"),
    );
    let xfs = lista("cellXfs", "xf");
    if xfs.len() > MAX_ESTILOS * 10 {
        return Ok(vacio);
    }
    let tema = colores_del_tema(p);

    let ruta = rutas_de_hojas(p)?
        .get(hoja)
        .ok_or("Hoja desconocida.")?
        .1
        .clone();
    let completo = xml_seguro(&p.parte(&ruta).ok_or("Falta la parte de la hoja.")?.datos)?;
    let (reducido, datos) = separar_datos(completo);

    let mut combinadas = Vec::new();
    let mut pestana = Value::Null;
    let (mut cuadricula, mut ht_defecto) = (true, 15.0);
    if let Ok(doc) = roxmltree::Document::parse(&reducido) {
        let r = doc.root_element();
        if let Some(mc) = hijo(r, "mergeCells") {
            for m in mc
                .children()
                .filter(|c| c.is_element() && c.has_tag_name((NS, "mergeCell")))
                .take(20_000)
            {
                let Some((a, b)) = m.attribute("ref").and_then(|r| r.split_once(':')) else {
                    continue;
                };
                if let (Some((f0, c0)), Some((f1, c1))) = (celda_a1(a), celda_a1(b)) {
                    if f1 >= f0 && c1 >= c0 && (f1 > f0 || c1 > c0) {
                        combinadas.push(json!([f0, c0, f1, c1]));
                    }
                }
            }
        }
        cuadricula = !hijo(r, "sheetViews")
            .and_then(|v| hijo(v, "sheetView"))
            .is_some_and(|v| matches!(v.attribute("showGridLines"), Some("0" | "false")));
        if let Some(h) = hijo(r, "sheetFormatPr")
            .and_then(|f| f.attribute("defaultRowHeight"))
            .and_then(|h| h.parse::<f64>().ok())
            .filter(|h| *h > 0.0)
        {
            ht_defecto = h;
        }
        if let Some(c) = hijo(r, "sheetPr")
            .and_then(|s| hijo(s, "tabColor"))
            .and_then(|c| color_de(c, &tema))
        {
            pestana = json!(hex(c));
        }
    }

    // Estilos que dibujan algo y que la hoja usa, renumerados desde 0 en el orden en que aparecen.
    let mut nuevos: Vec<Value> = Vec::new();
    let mut destino: BTreeMap<u32, Option<usize>> = BTreeMap::new();
    let mut filas = Map::new();
    let mut tramos = 0usize;
    let (por_fila, alturas_pt) = estilos_de_celdas(&datos);
    for (fila, celdas) in por_fila {
        let mut celdas = celdas;
        celdas.sort_by_key(|x| x.0);
        let mut salida: Vec<Value> = Vec::new();
        let mut abierto: Option<(u32, u32, usize)> = None;
        for (c, s) in celdas {
            let nuevo = *destino.entry(s).or_insert_with(|| {
                let m = xfs
                    .get(s as usize)
                    .map(|xf| estilo_json(*xf, &fuentes, &rellenos, &bordes, &tema))?;
                if m.is_empty() || nuevos.len() >= MAX_ESTILOS {
                    return None;
                }
                nuevos.push(Value::Object(m));
                Some(nuevos.len() - 1)
            });
            let Some(nuevo) = nuevo else {
                if let Some((a, b, e)) = abierto.take() {
                    salida.push(json!([a, b, e]));
                }
                continue;
            };
            abierto = match abierto {
                Some((a, b, e)) if e == nuevo && b + 1 == c => Some((a, c, e)),
                otro => {
                    if let Some((a, b, e)) = otro {
                        salida.push(json!([a, b, e]));
                    }
                    Some((c, c, nuevo))
                }
            };
        }
        if let Some((a, b, e)) = abierto {
            salida.push(json!([a, b, e]));
        }
        tramos += salida.len();
        if tramos > MAX_TRAMOS {
            return Ok(vacio);
        }
        if !salida.is_empty() {
            filas.insert(fila.to_string(), Value::Array(salida));
        }
    }
    // Alturas propias (px de CSS, de los puntos del archivo): solo las filas que no miden lo de por omisión.
    let mut alturas = Map::new();
    for (fila, pt) in alturas_pt {
        if pt > 0.0 && (pt - ht_defecto).abs() > 0.5 && alturas.len() < 100_000 {
            alturas.insert(
                fila.to_string(),
                json!(((pt * 4.0 / 3.0).round()).clamp(12.0, 600.0)),
            );
        }
    }
    Ok(
        json!({ "estilos": nuevos, "filas": filas, "combinadas": combinadas, "pestana": pestana, "alturas": alturas, "cuadricula": cuadricula }),
    )
}

/// Búsqueda rápida del estilo de una celda en lo que devuelven `leer` y `condicionales_hoja::leer` (`{estilos, filas}`).
pub struct IndiceEstilos<'a> {
    estilos: &'a [Value],
    filas: BTreeMap<u32, Vec<(u32, u32, usize)>>,
}

impl<'a> IndiceEstilos<'a> {
    pub fn de(v: &'a Value) -> Self {
        let estilos = v["estilos"].as_array().map_or(&[][..], |a| a.as_slice());
        let mut filas = BTreeMap::new();
        for (f, tramos) in v["filas"].as_object().into_iter().flatten() {
            let (Ok(f), Some(tramos)) = (f.parse::<u32>(), tramos.as_array()) else {
                continue;
            };
            let t = tramos
                .iter()
                .filter_map(|t| {
                    Some((
                        t[0].as_u64()? as u32,
                        t[1].as_u64()? as u32,
                        t[2].as_u64()? as usize,
                    ))
                })
                .collect();
            filas.insert(f, t);
        }
        IndiceEstilos { estilos, filas }
    }

    pub fn estilo(&self, fila: u32, col: u32) -> Option<&'a Value> {
        self.filas
            .get(&fila)?
            .iter()
            .find(|t| col >= t.0 && col <= t.1)
            .and_then(|t| self.estilos.get(t.2))
    }
}

/// El estilo de `base` con lo del formato condicional (`extra`) encima.
pub fn unir(base: Option<&Value>, extra: Option<&Value>) -> Option<Map<String, Value>> {
    let mut m = base.and_then(|b| b.as_object()).cloned();
    if let Some(e) = extra.and_then(|e| e.as_object()) {
        let m = m.get_or_insert_with(Map::new);
        for (k, v) in e {
            if k == "bordes" {
                if let (Some(Value::Object(a)), Value::Object(b)) = (m.get_mut("bordes"), v) {
                    a.extend(b.clone());
                    continue;
                }
            }
            m.insert(k.clone(), v.clone());
        }
    }
    m
}

