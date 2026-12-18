//! Vista de una hoja XLSX: paneles congelados y anchos de columna (PLAN-OFICINA.md, etapa 2). Se editan solo `sheetViews/pane` y `cols` de la parte de la
//! hoja; todo lo demás (celdas, estilos, otras hojas) queda byte a byte igual. Una estructura que no se entiende (prefijos de espacio de nombres,
//! columnas superpuestas) se rechaza sin tocar nada.
use crate::{
    hoja::{a1, juntar_datos, rutas_de_hojas, separar_datos},
    paquete::{xml_seguro, Paquete},
    R,
};

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const MAX_FILAS: u32 = 1_048_576;
const MAX_COLS: u32 = 16_384;
/// Ancho máximo de una columna en «caracteres» de Excel.
pub const MAX_ANCHO: f64 = 255.0;

/// Lo que se muestra al abrir una hoja: filas y columnas congeladas, y los anchos propios `(columna_desde, columna_hasta, ancho)` (columnas desde 0).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VistaHoja {
    pub congelar_filas: u32,
    pub congelar_cols: u32,
    pub anchos: Vec<(u32, u32, f64)>,
}

/// La parte de la hoja sin el contenido de `<sheetData>` y ese contenido aparte (ver `separar_datos`): aquí no hace falta ver las celdas.
fn cargar(p: &Paquete, hoja: usize) -> R<(String, String, String)> {
    let ruta = rutas_de_hojas(p)?
        .get(hoja)
        .ok_or("Hoja desconocida.")?
        .1
        .clone();
    let completo = xml_seguro(&p.parte(&ruta).ok_or("Falta la parte de la hoja.")?.datos)?;
    let (xml, datos) = separar_datos(completo);
    Ok((ruta, xml, datos))
}

fn raiz_sin_prefijo(xml: &str, doc: &roxmltree::Document) -> R<()> {
    let r = doc.root_element();
    if r.tag_name().namespace() == Some(NS) && xml[r.range()].starts_with("<worksheet") {
        Ok(())
    } else {
        Err(
            "La hoja usa una estructura que no se puede editar (prefijos de espacio de nombres)."
                .into(),
        )
    }
}

fn hijo<'a, 'b>(n: roxmltree::Node<'a, 'b>, local: &str) -> Option<roxmltree::Node<'a, 'b>> {
    n.children()
        .find(|c| c.is_element() && c.has_tag_name((NS, local)))
}

pub fn leer(p: &Paquete, hoja: usize) -> R<VistaHoja> {
    let (_, xml, _) = cargar(p, hoja)?;
    let doc = roxmltree::Document::parse(&xml).map_err(|e| format!("La hoja no es válida: {e}"))?;
    let raiz = doc.root_element();
    let mut v = VistaHoja::default();
    if let Some(pane) = hijo(raiz, "sheetViews")
        .and_then(|s| hijo(s, "sheetView"))
        .and_then(|s| hijo(s, "pane"))
    {
        if matches!(pane.attribute("state"), Some("frozen" | "frozenSplit")) {
            let n = |a: &str, tope: u32| {
                pane.attribute(a)
                    .and_then(|t| t.parse::<f64>().ok())
                    .filter(|x| *x >= 0.0 && *x < tope as f64)
                    .map_or(0, |x| x as u32)
            };
            v.congelar_cols = n("xSplit", MAX_COLS);
            v.congelar_filas = n("ySplit", MAX_FILAS);
        }
    }
    if let Some(cols) = hijo(raiz, "cols") {
        for c in cols
            .children()
            .filter(|c| c.is_element() && c.has_tag_name((NS, "col")))
        {
            let g = |a: &str| c.attribute(a).and_then(|t| t.parse::<f64>().ok());
            if let (Some(min), Some(max), Some(w)) = (g("min"), g("max"), g("width")) {
                if min >= 1.0 && max >= min && max <= MAX_COLS as f64 && w > 0.0 {
                    v.anchos
                        .push((min as u32 - 1, max as u32 - 1, w.min(MAX_ANCHO)));
                }
            }
        }
    }
    Ok(v)
}

fn aplicar(xml: &str, mut cambios: Vec<(std::ops::Range<usize>, String)>) -> String {
    cambios.sort_by_key(|c| std::cmp::Reverse(c.0.start));
    let mut s = xml.to_owned();
    for (r, t) in cambios {
        s.replace_range(r, &t);
    }
    s
}

/// Congela las primeras `filas` filas y `cols` columnas (0 y 0 quita la congelación).
pub fn congelar(p: &mut Paquete, hoja: usize, filas: u32, cols: u32) -> R<()> {
    if filas >= MAX_FILAS || cols >= MAX_COLS {
        return Err("Cantidad de filas o columnas no válida.".into());
    }
    let (ruta, xml, datos) = cargar(p, hoja)?;
    let doc = roxmltree::Document::parse(&xml).map_err(|e| format!("La hoja no es válida: {e}"))?;
    raiz_sin_prefijo(&xml, &doc)?;
    let raiz = doc.root_element();
    let panel = if filas == 0 && cols == 0 {
        String::new()
    } else {
        let activo = match (filas > 0, cols > 0) {
            (true, true) => "bottomRight",
            (true, false) => "bottomLeft",
            _ => "topRight",
        };
        format!(
            "<pane{}{} topLeftCell=\"{}\" activePane=\"{activo}\" state=\"frozen\"/>",
            if cols > 0 {
                format!(" xSplit=\"{cols}\"")
            } else {
                String::new()
            },
            if filas > 0 {
                format!(" ySplit=\"{filas}\"")
            } else {
                String::new()
            },
            a1(filas, cols)
        )
    };
    let mut cambios = Vec::new();
    match hijo(raiz, "sheetViews") {
        Some(vistas) => {
            let vista = hijo(vistas, "sheetView").ok_or("La hoja no tiene vista.")?;
            // fuera el panel anterior y las selecciones que dependían de él
            for c in vista.children().filter(|c| {
                c.is_element()
                    && (c.has_tag_name((NS, "pane"))
                        || (c.has_tag_name((NS, "selection")) && c.attribute("pane").is_some()))
            }) {
                cambios.push((c.range(), String::new()));
            }
            if !panel.is_empty() {
                let r = vista.range();
                if xml[r.clone()].ends_with("/>") && vista.children().next().is_none() {
                    cambios.push((r.end - 2..r.end, format!(">{panel}</sheetView>")));
                } else {
                    let abre = xml[r.clone()].find('>').ok_or("Vista no válida.")? + r.start + 1;
                    cambios.push((abre..abre, panel));
                }
            }
        }
        None => {
            if panel.is_empty() {
                return Ok(());
            }
            let antes = ["sheetFormatPr", "cols", "sheetData"]
                .iter()
                .filter_map(|l| hijo(raiz, l))
                .map(|n| n.range().start)
                .min()
                .ok_or("La hoja no tiene datos.")?;
            cambios.push((
                antes..antes,
                format!(
                    "<sheetViews><sheetView workbookViewId=\"0\">{panel}</sheetView></sheetViews>"
                ),
            ));
        }
    }
    let nuevo = aplicar(&xml, cambios);
    roxmltree::Document::parse(&nuevo).map_err(|e| format!("El resultado no es válido: {e}"))?;
    p.poner(&ruta, juntar_datos(&nuevo, &datos).into_bytes())
}

#[derive(Clone, Debug)]
/// `ancho` y `custom` son los textos originales del archivo: las columnas que no se tocan se reescriben idénticas.
struct Col {
    min: u32,
    max: u32,
    otros: Vec<(String, String)>,
    ancho: Option<String>,
    custom: Option<String>,
}

fn escapar(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn a_xml(c: &Col) -> String {
    let mut s = format!("<col min=\"{}\" max=\"{}\"", c.min, c.max);
    if let Some(w) = &c.ancho {
        s.push_str(&format!(" width=\"{}\"", escapar(w)));
    }
    if let Some(w) = &c.custom {
        s.push_str(&format!(" customWidth=\"{}\"", escapar(w)));
    }
    for (k, v) in &c.otros {
        s.push_str(&format!(" {k}=\"{}\"", escapar(v)));
    }
    s.push_str("/>");
    s
}

/// Fija el ancho de una columna (en caracteres de Excel, 0 < ancho ≤ 255), o lo quita con `None` (vuelve al ancho por omisión). Si la columna
/// estaba dentro de un rango de `<col>`, el rango se parte y las demás columnas conservan todo lo suyo.
pub fn ancho_columna(p: &mut Paquete, hoja: usize, col: u32, ancho: Option<f64>) -> R<()> {
    if col >= MAX_COLS {
        return Err("Columna no válida.".into());
    }
    if let Some(w) = ancho {
        if !(w > 0.0 && w <= MAX_ANCHO) {
            return Err("El ancho debe estar entre 0 y 255 caracteres.".into());
        }
    }
    let (ruta, xml, datos) = cargar(p, hoja)?;
    let doc = roxmltree::Document::parse(&xml).map_err(|e| format!("La hoja no es válida: {e}"))?;
    raiz_sin_prefijo(&xml, &doc)?;
    let raiz = doc.root_element();
    let existente = hijo(raiz, "cols");
    let mut cols: Vec<Col> = Vec::new();
    if let Some(e) = existente {
        for c in e.children().filter(|c| c.is_element()) {
            if !c.has_tag_name((NS, "col")) {
                return Err(
                    "Las columnas de la hoja tienen una estructura que no se entiende.".into(),
                );
            }
            let n = |a: &str| c.attribute(a).and_then(|t| t.parse::<u32>().ok());
            let (Some(min), Some(max)) = (n("min"), n("max")) else {
                return Err("Una columna de la hoja no es válida.".into());
            };
            if min < 1 || max < min || max > MAX_COLS {
                return Err("Una columna de la hoja no es válida.".into());
            }
            if cols.last().is_some_and(|u| u.max >= min) {
                return Err("Las columnas de la hoja se superponen.".into());
            }
            if c.attributes().any(|a| a.namespace().is_some()) {
                return Err("Una columna de la hoja trae atributos que no se entienden.".into());
            }
            let otros = c
                .attributes()
                .filter(|a| !matches!(a.name(), "min" | "max" | "width" | "customWidth"))
                .map(|a| (a.name().to_string(), a.value().to_string()))
                .collect();
            cols.push(Col {
                min,
                max,
                otros,
                ancho: c.attribute("width").map(str::to_string),
                custom: c.attribute("customWidth").map(str::to_string),
            });
        }
    }
    let n = col + 1;
    let mut nuevas: Vec<Col> = Vec::new();
    let mut cubierto = false;
    for c in cols {
        if c.min <= n && n <= c.max {
            cubierto = true;
            if c.min < n {
                nuevas.push(Col {
                    max: n - 1,
                    ..c.clone()
                });
            }
            let medio = match ancho {
                Some(w) => Col {
                    min: n,
                    max: n,
                    ancho: Some(format!("{}", (w * 100.0).round() / 100.0)),
                    custom: Some("1".into()),
                    ..c.clone()
                },
                None => Col {
                    min: n,
                    max: n,
                    ancho: None,
                    custom: None,
                    ..c.clone()
                },
            };
            if medio.ancho.is_some() || !medio.otros.is_empty() {
                nuevas.push(medio);
            }
            if n < c.max {
                nuevas.push(Col { min: n + 1, ..c });
            }
        } else {
            nuevas.push(c);
        }
    }
    if !cubierto {
        if let Some(w) = ancho {
            let lugar = nuevas
                .iter()
                .position(|c| c.min > n)
                .unwrap_or(nuevas.len());
            nuevas.insert(
                lugar,
                Col {
                    min: n,
                    max: n,
                    otros: Vec::new(),
                    ancho: Some(format!("{}", (w * 100.0).round() / 100.0)),
                    custom: Some("1".into()),
                },
            );
        }
    }
    let bloque = if nuevas.is_empty() {
        String::new()
    } else {
        format!(
            "<cols>{}</cols>",
            nuevas.iter().map(a_xml).collect::<String>()
        )
    };
    let cambio = match existente {
        Some(e) => (e.range(), bloque),
        None => {
            if bloque.is_empty() {
                return Ok(());
            }
            let antes = hijo(raiz, "sheetData")
                .ok_or("La hoja no tiene datos.")?
                .range()
                .start;
            (antes..antes, bloque)
        }
    };
    let nuevo = aplicar(&xml, vec![cambio]);
    roxmltree::Document::parse(&nuevo).map_err(|e| format!("El resultado no es válido: {e}"))?;
    p.poner(&ruta, juntar_datos(&nuevo, &datos).into_bytes())
}

