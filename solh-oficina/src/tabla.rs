//! Tablas de DOCX: estructura (tabla, fila, celda, combinaciones) de cada párrafo, estilos (bordes y sombreado) y operaciones para
//! insertar y eliminar tablas, filas y columnas, combinar y separar celdas, y cambiar bordes y sombreado. Cada operación corta y pega solo
//! lo que toca; el resto del XML conserva sus bytes. Agregar o quitar filas y columnas sigue sin admitirse en tablas con combinaciones.
use crate::documento::{es_w, etiqueta_en, Documento, NS_W};
use crate::R;
use roxmltree::Node;
use std::collections::HashMap;
use std::ops::Range;

/// Dónde está un párrafo dentro de una tabla. Un párrafo en tablas anidadas tiene una referencia por nivel, de afuera hacia adentro.
#[derive(Clone, Debug, PartialEq)]
pub struct RefCelda {
    pub tabla: u32,
    pub fila: u32,
    /// Posición de la celda en su fila (0, 1, 2…).
    pub col: u32,
    /// Columna de la rejilla donde empieza la celda (difiere de `col` si hubo celdas combinadas antes).
    pub inicio: u32,
    /// Columnas de la rejilla que ocupa (`gridSpan`).
    pub ancho: u32,
    /// 0 = normal, 1 = empieza una combinación vertical, 2 = continúa la de arriba.
    pub vmerge: u8,
    /// Relleno de la celda (`w:tcPr/w:shd/@w:fill`) para que la interfaz lo pinte.
    pub sombreado: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InfoTabla {
    pub id: u32,
    /// Ancho de cada columna de la rejilla, en veinteavos de punto.
    pub rejilla: Vec<u32>,
    pub filas: u32,
    pub combinada: bool,
    /// Bordes [arriba, izquierda, abajo, derecha, horizontal interior, vertical interior]; `(grosor, color)` o `None` si no hay.
    pub bordes: [Option<(u32, String)>; 6],
    /// Relleno de la tabla (`w:tblPr/w:shd/@w:fill`) si lo define.
    pub sombreado: Option<String>,
}

#[derive(Clone, Debug)]
pub enum OpTabla {
    /// Agrega una fila vacía antes o después de la que contiene el párrafo `i`.
    FilaNueva {
        i: usize,
        despues: bool,
    },
    FilaEliminar {
        i: usize,
    },
    ColNueva {
        i: usize,
        despues: bool,
    },
    ColEliminar {
        i: usize,
    },
    /// Inserta una tabla vacía (con bordes) justo después del párrafo `i`, seguida de un párrafo vacío.
    Insertar {
        i: usize,
        filas: u32,
        cols: u32,
    },
    /// Elimina la tabla (la más interna) que contiene el párrafo `i`.
    Eliminar {
        i: usize,
    },
    /// Pone o quita los bordes de la tabla que contiene el párrafo `i`. `color: None` los quita (`nil`).
    Bordes {
        i: usize,
        color: Option<String>,
        ancho: u32,
    },
    /// Pone o quita el sombreado de la celda más interna que contiene el párrafo `i`.
    Sombreado {
        i: usize,
        color: Option<String>,
    },
    /// Combina la celda del párrafo `i` con la de al lado (`vertical: false`) o con la de abajo (`vertical: true`).
    Combinar {
        i: usize,
        vertical: bool,
    },
    /// Deshace la combinación (horizontal o vertical) de la celda del párrafo `i`.
    Separar {
        i: usize,
    },
}

pub const MAX_FILAS: u32 = 100;
pub const MAX_COLS: u32 = 20;

fn hijos<'a>(n: &Node<'a, 'a>, nombre: &str) -> Vec<Node<'a, 'a>> {
    n.children().filter(|c| es_w(c, nombre)).collect()
}

fn propiedad<'a>(tc: &Node<'a, 'a>, nombre: &str) -> Option<Node<'a, 'a>> {
    tc.children()
        .find(|c| es_w(c, "tcPr"))?
        .children()
        .find(|c| es_w(c, nombre))
}

fn ancho_de(tc: &Node) -> u32 {
    propiedad(tc, "gridSpan")
        .and_then(|g| g.attribute((NS_W, "val"))?.parse().ok())
        .filter(|n: &u32| (1..=63).contains(n))
        .unwrap_or(1)
}

fn vmerge_de(tc: &Node) -> u8 {
    match propiedad(tc, "vMerge") {
        None => 0,
        Some(v) => {
            if v.attribute((NS_W, "val")) == Some("restart") {
                1
            } else {
                2
            }
        }
    }
}

fn combinada(tbl: &Node) -> bool {
    hijos(tbl, "tr")
        .iter()
        .flat_map(|tr| hijos(tr, "tc"))
        .any(|tc| ancho_de(&tc) > 1 || vmerge_de(&tc) != 0)
}

fn rejilla_de(tbl: &Node) -> Vec<u32> {
    tbl.children()
        .find(|c| es_w(c, "tblGrid"))
        .map(|g| {
            hijos(&g, "gridCol")
                .iter()
                .map(|c| {
                    c.attribute((NS_W, "w"))
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Para cada párrafo (en orden de documento), las celdas de tabla que lo contienen, de afuera hacia adentro.
pub(crate) fn referencias(d: &roxmltree::Document) -> Vec<Vec<RefCelda>> {
    let ids: HashMap<roxmltree::NodeId, u32> = d
        .descendants()
        .filter(|n| es_w(n, "tbl"))
        .enumerate()
        .map(|(k, n)| (n.id(), k as u32))
        .collect();
    d.descendants()
        .filter(|n| es_w(n, "p"))
        .map(|p| {
            let mut cadena: Vec<RefCelda> = p
                .ancestors()
                .filter(|a| es_w(a, "tc"))
                .filter_map(|tc| {
                    let tr = tc.parent().filter(|t| es_w(t, "tr"))?;
                    let tbl = tr.parent().filter(|t| es_w(t, "tbl"))?;
                    let col = hijos(&tr, "tc").iter().position(|c| *c == tc)? as u32;
                    let inicio = hijos(&tr, "tc")
                        .iter()
                        .take(col as usize)
                        .map(ancho_de)
                        .sum();
                    let fila = hijos(&tbl, "tr").iter().position(|r| *r == tr)? as u32;
                    Some(RefCelda {
                        tabla: *ids.get(&tbl.id())?,
                        fila,
                        col,
                        inicio,
                        ancho: ancho_de(&tc),
                        vmerge: vmerge_de(&tc),
                        sombreado: sombreado_de(&tc),
                    })
                })
                .collect();
            cadena.reverse();
            cadena
        })
        .collect()
}

fn aplicar_cortes(fuente: &str, mut cortes: Vec<(Range<usize>, String)>) -> String {
    // De atrás hacia adelante. Si una inserción cae donde empieza otro tramo, primero se reemplaza el tramo (que está después) y luego se inserta.
    cortes.sort_by_key(|(r, _)| (std::cmp::Reverse(r.start), r.is_empty()));
    let mut s = fuente.to_string();
    for (r, t) in cortes {
        s.replace_range(r, &t);
    }
    s
}

/// `w:tcPr` de una celda sin la combinación vertical, para las celdas nuevas que se le parecen.
fn tcpr_limpio(fuente: &str, tc: &Node) -> String {
    let Some(pr) = tc.children().find(|c| es_w(c, "tcPr")) else {
        return String::new();
    };
    let q = etiqueta_en(fuente, pr.range().start);
    let cuerpo: String = pr
        .children()
        .filter(|c| c.is_element() && !es_w(c, "vMerge"))
        .map(|c| &fuente[c.range()])
        .collect();
    if cuerpo.is_empty() {
        String::new()
    } else {
        format!("<{q}>{cuerpo}</{q}>")
    }
}

/// Cambia el atributo `w` (ancho) de un elemento escrito como texto, p. ej. `<w:tcW w:w="3000" w:type="dxa"/>`. Si no lo tiene, queda igual.
fn con_ancho(elemento: &str, pre: &str, ancho: u32) -> String {
    let clave = format!("{pre}w=\"");
    let Some(ini) = elemento.find(&clave).map(|k| k + clave.len()) else {
        return elemento.to_string();
    };
    let Some(fin) = elemento[ini..].find('"') else {
        return elemento.to_string();
    };
    format!("{}{ancho}{}", &elemento[..ini], &elemento[ini + fin..])
}

fn prefijo(fuente: &str, n: &Node) -> String {
    etiqueta_en(fuente, n.range().start)
        .rsplit_once(':')
        .map(|(a, _)| format!("{a}:"))
        .unwrap_or_default()
}

/// Tablas de la propia celda: la celda, fila y tabla más internas que contienen el párrafo.
fn sin_vmerge(tbl: &Node) -> R<()> {
    if hijos(tbl, "tr")
        .iter()
        .flat_map(|r| hijos(r, "tc"))
        .any(|c| vmerge_de(&c) != 0)
    {
        return Err("Esta tabla tiene celdas combinadas verticalmente: por ahora no se agregan ni se quitan filas.".into());
    }
    Ok(())
}

fn celda_de<'a>(p: &Node<'a, 'a>) -> R<(Node<'a, 'a>, Node<'a, 'a>, Node<'a, 'a>)> {
    let tc = p
        .ancestors()
        .find(|a| es_w(a, "tc"))
        .ok_or("El párrafo no está dentro de una tabla.")?;
    let tr = tc
        .parent()
        .filter(|t| es_w(t, "tr"))
        .ok_or("Tabla mal formada.")?;
    let tbl = tr
        .parent()
        .filter(|t| es_w(t, "tbl"))
        .ok_or("Tabla mal formada.")?;
    Ok((tc, tr, tbl))
}

const RANGO_TBLPR: &[(&str, u32)] = &[
    ("tblStyle", 0),
    ("tblpPr", 1),
    ("tblOverlap", 2),
    ("bidiVisual", 3),
    ("tblStyleRowBandSize", 4),
    ("tblStyleColBandSize", 5),
    ("tblW", 6),
    ("jc", 7),
    ("tblCellSpacing", 8),
    ("tblInd", 9),
    ("tblBorders", 10),
    ("shd", 11),
    ("tblLayout", 12),
    ("tblCellMar", 13),
    ("tblLook", 14),
];
const RANGO_TCPR: &[(&str, u32)] = &[
    ("cnfStyle", 0),
    ("tcW", 1),
    ("gridSpan", 2),
    ("hMerge", 3),
    ("vMerge", 4),
    ("tcBorders", 5),
    ("shd", 6),
    ("noWrap", 7),
    ("tcMar", 8),
    ("textDirection", 9),
    ("tcFitText", 10),
    ("vAlign", 11),
    ("hideMark", 12),
];

fn borde_de(n: Option<Node>) -> Option<(u32, String)> {
    let b = n?;
    if matches!(b.attribute((NS_W, "val")), Some("nil") | Some("none")) {
        return None;
    }
    let sz = b
        .attribute((NS_W, "sz"))
        .and_then(|v| v.parse().ok())
        .unwrap_or(4);
    let color = b.attribute((NS_W, "color")).unwrap_or("auto").to_string();
    Some((sz, color))
}

pub(crate) fn estilo_de_tabla(tbl: &Node) -> ([Option<(u32, String)>; 6], Option<String>) {
    let pr = tbl.children().find(|c| es_w(c, "tblPr"));
    let bordes = pr.and_then(|p| p.children().find(|c| es_w(c, "tblBorders")));
    let nombres = ["top", "left", "bottom", "right", "insideH", "insideV"];
    let b = std::array::from_fn(|k| {
        borde_de(bordes.and_then(|x| x.children().find(|c| es_w(c, nombres[k]))))
    });
    let sombreado = pr
        .and_then(|p| p.children().find(|c| es_w(c, "shd")))
        .and_then(|s| s.attribute((NS_W, "fill")))
        .map(String::from);
    (b, sombreado)
}

/// Relleno de una celda (`w:tcPr/w:shd/@w:fill`), para que la interfaz lo pinte.
pub(crate) fn sombreado_de(tc: &Node) -> Option<String> {
    propiedad(tc, "shd")
        .and_then(|s| s.attribute((NS_W, "fill")))
        .map(String::from)
}

fn ancho_tc(tc: &Node) -> u32 {
    propiedad(tc, "tcW")
        .and_then(|w| w.attribute((NS_W, "w"))?.parse().ok())
        .unwrap_or(1000)
}

fn inicio_de(tr: &Node, tc: &Node) -> u32 {
    hijos(tr, "tc")
        .iter()
        .take_while(|c| *c != tc)
        .map(ancho_de)
        .sum()
}

fn color_seguro(c: &str) -> bool {
    c == "auto" || (c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Reescribe los hijos de `w:tblPr` o `w:tcPr` conservando los que no se tocan y ordenando los nuevos según el esquema.
fn cambiar_pr(
    fuente: &str,
    pr: &Node,
    _pre: &str,
    quitar: &[&str],
    nuevos: &[(u32, String)],
    rangos: &[(&str, u32)],
) -> (Range<usize>, String) {
    let rango = |n: &str| {
        rangos
            .iter()
            .find(|(k, _)| *k == n)
            .map(|(_, r)| *r)
            .unwrap_or(30)
    };
    let mut hijos: Vec<(u32, String)> = pr
        .children()
        .filter(|c| c.is_element() && !quitar.iter().any(|q| es_w(c, q)))
        .map(|c| (rango(c.tag_name().name()), fuente[c.range()].to_string()))
        .collect();
    for (r, t) in nuevos {
        let pos = hijos
            .iter()
            .position(|(rr, _)| *rr > *r)
            .unwrap_or(hijos.len());
        hijos.insert(pos, (*r, t.clone()));
    }
    let cuerpo: String = hijos.into_iter().map(|(_, x)| x).collect();
    let r = pr.range();
    let ap = &fuente[r.start..=crate::documento::fin_apertura(fuente, r.start)];
    let q = etiqueta_en(fuente, r.start);
    let ap = if let Some(sin) = ap.strip_suffix("/>") {
        format!("{}>", sin.trim_end())
    } else {
        ap.to_string()
    };
    (
        r,
        if cuerpo.is_empty() {
            format!("{ap}</{q}>")
        } else {
            format!("{ap}{cuerpo}</{q}>")
        },
    )
}

/// `modo`: 0 = quitar `vMerge`, 1 = `restart`, 2 = continúa.
fn con_vmerge(fuente: &str, tc: &Node, pre: &str, modo: u8) -> (Range<usize>, String) {
    let xml = match modo {
        0 => String::new(),
        1 => format!("<{pre}vMerge {pre}val=\"restart\"/>"),
        _ => format!("<{pre}vMerge/>"),
    };
    let nuevos: Vec<(u32, String)> = if xml.is_empty() {
        Vec::new()
    } else {
        vec![(4, xml.clone())]
    };
    match tc.children().find(|c| es_w(c, "tcPr")) {
        Some(pr) => cambiar_pr(fuente, &pr, pre, &["vMerge"], &nuevos, RANGO_TCPR),
        None => {
            let i = crate::documento::fin_apertura(fuente, tc.range().start) + 1;
            (
                i..i,
                if xml.is_empty() {
                    String::new()
                } else {
                    format!("<{pre}tcPr>{xml}</{pre}tcPr>")
                },
            )
        }
    }
}

impl Documento {
    /// Resumen de cada tabla del documento, en orden de aparición.
    pub fn tablas(&self) -> Vec<InfoTabla> {
        let d = self.parsear();
        d.descendants()
            .filter(|n| es_w(n, "tbl"))
            .enumerate()
            .map(|(k, t)| {
                let (bordes, sombreado) = estilo_de_tabla(&t);
                InfoTabla {
                    id: k as u32,
                    rejilla: rejilla_de(&t),
                    filas: hijos(&t, "tr").len() as u32,
                    combinada: combinada(&t),
                    bordes,
                    sombreado,
                }
            })
            .collect()
    }

    fn cortes_de(&self, op: &OpTabla) -> R<Vec<(Range<usize>, String)>> {
        let d = self.parsear();
        let f = self.xml.as_str();
        let ps: Vec<_> = d.descendants().filter(|n| es_w(n, "p")).collect();
        let en = |i: usize| {
            ps.get(i)
                .copied()
                .ok_or_else(|| format!("No existe el párrafo {i}."))
        };
        let mut cortes: Vec<(Range<usize>, String)> = Vec::new();
        match op {
            OpTabla::FilaNueva { i, despues } => {
                let (_, tr, tbl) = celda_de(&en(*i)?)?;
                sin_vmerge(&tbl)?;
                let pre = prefijo(f, &tbl);
                let celdas: String = hijos(&tr, "tc")
                    .iter()
                    .map(|tc| format!("<{pre}tc>{}<{pre}p/></{pre}tc>", tcpr_limpio(f, tc)))
                    .collect();
                let pos = if *despues {
                    tr.range().end
                } else {
                    tr.range().start
                };
                cortes.push((pos..pos, format!("<{pre}tr>{celdas}</{pre}tr>")));
            }
            OpTabla::FilaEliminar { i } => {
                let (_, tr, tbl) = celda_de(&en(*i)?)?;
                sin_vmerge(&tbl)?;
                if hijos(&tbl, "tr").len() < 2 {
                    return Err("Es la única fila: elimina la tabla entera.".into());
                }
                cortes.push((tr.range(), String::new()));
            }
            OpTabla::ColNueva { i, despues } => {
                let (tc, tr, tbl) = celda_de(&en(*i)?)?;
                self.comprobar_rejilla(&tbl)?;
                let k = hijos(&tr, "tc")
                    .iter()
                    .position(|c| *c == tc)
                    .ok_or("Tabla mal formada.")?;
                let pre = prefijo(f, &tbl);
                // Si la tabla es angosta (de primer nivel y le cabe una columna más del ancho promedio), crece; si no, el ancho total no
                // cambia: la columna nueva toma su parte y las demás se achican en proporción.
                let anchos = rejilla_de(&tbl);
                let n = anchos.len() as u32;
                let total: u32 = anchos.iter().sum();
                let reparto = total > 0 && anchos.iter().all(|w| *w > 0);
                let de_primer_nivel = !tbl.ancestors().skip(1).any(|a| es_w(&a, "tc"));
                let crece = reparto && de_primer_nivel && total + total / n <= ancho_util(&d);
                let nueva_w = if !reparto {
                    0
                } else if crece {
                    total / n
                } else {
                    (total / (n + 1)).max(1)
                };
                let escalado: Vec<u32> = anchos
                    .iter()
                    .map(|w| {
                        if reparto && !crece {
                            (*w as u64 * n as u64 / (n as u64 + 1)).max(1) as u32
                        } else {
                            *w
                        }
                    })
                    .collect();
                if crece {
                    if let Some(w) = tbl
                        .children()
                        .find(|c| es_w(c, "tblPr"))
                        .and_then(|x| x.children().find(|c| es_w(c, "tblW")))
                        .filter(|w| w.attribute((NS_W, "type")) == Some("dxa"))
                    {
                        cortes.push((w.range(), con_ancho(&f[w.range()], &pre, total + nueva_w)));
                    }
                }
                for fila in hijos(&tbl, "tr") {
                    let celdas = hijos(&fila, "tc");
                    let c = celdas[k];
                    let mut tcpr = tcpr_limpio(f, &c);
                    if reparto {
                        tcpr = tcpr.replace(
                            &format!("{pre}w=\"{}\"", anchos[k]),
                            &format!("{pre}w=\"{nueva_w}\""),
                        );
                    }
                    let pos = if *despues {
                        c.range().end
                    } else {
                        c.range().start
                    };
                    cortes.push((pos..pos, format!("<{pre}tc>{tcpr}<{pre}p/></{pre}tc>")));
                    if reparto && !crece {
                        for (j, otra) in celdas.iter().enumerate() {
                            if let Some(w) = propiedad(otra, "tcW") {
                                cortes
                                    .push((w.range(), con_ancho(&f[w.range()], &pre, escalado[j])));
                            }
                        }
                    }
                }
                if let Some(g) = tbl.children().find(|c| es_w(c, "tblGrid")) {
                    let cols = hijos(&g, "gridCol");
                    let col = cols[k];
                    let pos = if *despues {
                        col.range().end
                    } else {
                        col.range().start
                    };
                    cortes.push((
                        pos..pos,
                        if reparto {
                            con_ancho(&f[col.range()], &pre, nueva_w)
                        } else {
                            f[col.range()].to_string()
                        },
                    ));
                    if reparto && !crece {
                        for (j, c) in cols.iter().enumerate() {
                            cortes.push((c.range(), con_ancho(&f[c.range()], &pre, escalado[j])));
                        }
                    }
                }
            }
            OpTabla::ColEliminar { i } => {
                let (tc, tr, tbl) = celda_de(&en(*i)?)?;
                self.comprobar_rejilla(&tbl)?;
                let k = hijos(&tr, "tc")
                    .iter()
                    .position(|c| *c == tc)
                    .ok_or("Tabla mal formada.")?;
                if hijos(&tr, "tc").len() < 2 {
                    return Err("Es la única columna: elimina la tabla entera.".into());
                }
                for fila in hijos(&tbl, "tr") {
                    cortes.push((hijos(&fila, "tc")[k].range(), String::new()));
                }
                if let Some(g) = tbl.children().find(|c| es_w(c, "tblGrid")) {
                    cortes.push((hijos(&g, "gridCol")[k].range(), String::new()));
                }
            }
            OpTabla::Bordes { i, color, ancho } => {
                let (_, _, tbl) = celda_de(&en(*i)?)?;
                let pre = prefijo(f, &tbl);
                let bordes = match color {
                    None => String::new(),
                    Some(c) => {
                        if !color_seguro(c) {
                            return Err("Color de borde no válido.".into());
                        }
                        let w = (*ancho).clamp(1, 96);
                        let nombres = ["top", "left", "bottom", "right", "insideH", "insideV"];
                        let trozos: String = nombres.iter().map(|n| format!("<{pre}{n} {pre}val=\"single\" {pre}sz=\"{w}\" {pre}space=\"0\" {pre}color=\"{c}\"/>")).collect();
                        format!("<{pre}tblBorders>{trozos}</{pre}tblBorders>")
                    }
                };
                let nuevos: Vec<(u32, String)> = if bordes.is_empty() {
                    Vec::new()
                } else {
                    vec![(10, bordes.clone())]
                };
                match tbl.children().find(|c| es_w(c, "tblPr")) {
                    Some(pr) => cortes.push(cambiar_pr(
                        f,
                        &pr,
                        &pre,
                        &["tblBorders"],
                        &nuevos,
                        RANGO_TBLPR,
                    )),
                    None => {
                        let pos = crate::documento::fin_apertura(f, tbl.range().start) + 1;
                        cortes.push((
                            pos..pos,
                            if bordes.is_empty() {
                                String::new()
                            } else {
                                format!("<{pre}tblPr>{bordes}</{pre}tblPr>")
                            },
                        ));
                    }
                }
            }
            OpTabla::Sombreado { i, color } => {
                let (tc, _, _) = celda_de(&en(*i)?)?;
                let pre = prefijo(f, &tc);
                let shd = match color {
                    None => String::new(),
                    Some(c) => {
                        if !color_seguro(c) {
                            return Err("Color de sombreado no válido.".into());
                        }
                        format!(
                            "<{pre}shd {pre}val=\"clear\" {pre}color=\"auto\" {pre}fill=\"{c}\"/>"
                        )
                    }
                };
                let nuevos: Vec<(u32, String)> = if shd.is_empty() {
                    Vec::new()
                } else {
                    vec![(6, shd.clone())]
                };
                match tc.children().find(|c| es_w(c, "tcPr")) {
                    Some(pr) => {
                        cortes.push(cambiar_pr(f, &pr, &pre, &["shd"], &nuevos, RANGO_TCPR))
                    }
                    None => {
                        let pos = crate::documento::fin_apertura(f, tc.range().start) + 1;
                        cortes.push((
                            pos..pos,
                            if shd.is_empty() {
                                String::new()
                            } else {
                                format!("<{pre}tcPr>{shd}</{pre}tcPr>")
                            },
                        ));
                    }
                }
            }
            OpTabla::Combinar { i, vertical: false } => {
                let (tc, tr, _) = celda_de(&en(*i)?)?;
                let celdas = hijos(&tr, "tc");
                let k = celdas
                    .iter()
                    .position(|c| *c == tc)
                    .ok_or("Tabla mal formada.")?;
                let sig = *celdas
                    .get(k + 1)
                    .ok_or("No hay celda a la derecha para combinar.")?;
                if vmerge_de(&sig) != 0 {
                    return Err("La celda de al lado forma parte de una combinación vertical; sepárala primero.".into());
                }
                let pre = prefijo(f, &tc);
                let span = ancho_de(&tc) + ancho_de(&sig);
                let ancho = ancho_tc(&tc) + ancho_tc(&sig);
                let mut nuevos = vec![(
                    1,
                    format!("<{pre}tcW {pre}w=\"{ancho}\" {pre}type=\"dxa\"/>"),
                )];
                if span > 1 {
                    nuevos.push((2, format!("<{pre}gridSpan {pre}val=\"{span}\"/>")));
                }
                if let Some(pr) = tc.children().find(|c| es_w(c, "tcPr")) {
                    cortes.push(cambiar_pr(
                        f,
                        &pr,
                        &pre,
                        &["tcW", "gridSpan"],
                        &nuevos,
                        RANGO_TCPR,
                    ));
                } else {
                    let xml: String = nuevos.iter().map(|(_, x)| x.clone()).collect();
                    let pos = crate::documento::fin_apertura(f, tc.range().start) + 1;
                    cortes.push((pos..pos, format!("<{pre}tcPr>{xml}</{pre}tcPr>")));
                }
                cortes.push((sig.range(), String::new()));
            }
            OpTabla::Combinar { i, vertical: true } => {
                let (tc, tr, tbl) = celda_de(&en(*i)?)?;
                let filas = hijos(&tbl, "tr");
                let r = filas
                    .iter()
                    .position(|x| *x == tr)
                    .ok_or("Tabla mal formada.")?;
                let sig_tr = *filas
                    .get(r + 1)
                    .ok_or("No hay fila debajo para combinar.")?;
                let ini = inicio_de(&tr, &tc);
                let sig = hijos(&sig_tr, "tc")
                    .into_iter()
                    .find(|c| inicio_de(&sig_tr, c) == ini)
                    .ok_or("La fila de abajo no tiene una celda en esa columna.")?;
                if ancho_de(&sig) != ancho_de(&tc) {
                    return Err("Las celdas no tienen el mismo ancho: sepáralas primero.".into());
                }
                let pre = prefijo(f, &tc);
                cortes.push(con_vmerge(f, &tc, &pre, 1));
                cortes.push(con_vmerge(f, &sig, &pre, 2));
                for hijo in sig
                    .children()
                    .filter(|c| c.is_element() && !es_w(c, "tcPr"))
                {
                    cortes.push((hijo.range(), String::new()));
                }
                let pos = sig
                    .children()
                    .find(|c| es_w(c, "tcPr"))
                    .map(|p| p.range().end)
                    .unwrap_or_else(|| crate::documento::fin_apertura(f, sig.range().start) + 1);
                cortes.push((pos..pos, format!("<{pre}p/>")));
            }
            OpTabla::Separar { i } => {
                let (tc, tr, tbl) = celda_de(&en(*i)?)?;
                let pre = prefijo(f, &tc);
                if ancho_de(&tc) > 1 {
                    let n = ancho_de(&tc);
                    let w = ancho_tc(&tc) / n;
                    let ancho = format!("<{pre}tcW {pre}w=\"{w}\" {pre}type=\"dxa\"/>");
                    if let Some(pr) = tc.children().find(|c| es_w(c, "tcPr")) {
                        cortes.push(cambiar_pr(
                            f,
                            &pr,
                            &pre,
                            &["tcW", "gridSpan"],
                            &[(1, ancho.clone())],
                            RANGO_TCPR,
                        ));
                    }
                    let shd = propiedad(&tc, "shd")
                        .map(|s| f[s.range()].to_string())
                        .unwrap_or_default();
                    let celda =
                        format!("<{pre}tc><{pre}tcPr>{ancho}{shd}</{pre}tcPr><{pre}p/></{pre}tc>");
                    let pos = tc.range().end;
                    cortes.push((pos..pos, celda.repeat((n - 1) as usize)));
                } else if vmerge_de(&tc) != 0 {
                    let ini = inicio_de(&tr, &tc);
                    let filas = hijos(&tbl, "tr");
                    let r = filas
                        .iter()
                        .position(|x| *x == tr)
                        .ok_or("Tabla mal formada.")?;
                    let mut objetivo = vec![tc];
                    for fr in filas.iter().skip(r + 1) {
                        match hijos(fr, "tc")
                            .into_iter()
                            .find(|c| inicio_de(fr, c) == ini && vmerge_de(c) == 2)
                        {
                            Some(c) => objetivo.push(c),
                            None => break,
                        }
                    }
                    for c in objetivo {
                        cortes.push(con_vmerge(f, &c, &pre, 0));
                    }
                } else {
                    return Err("Esa celda no está combinada.".into());
                }
            }
            OpTabla::Insertar { i, filas, cols } => {
                if !(1..=MAX_FILAS).contains(filas) || !(1..=MAX_COLS).contains(cols) {
                    return Err(format!(
                        "Una tabla tiene de 1 a {MAX_FILAS} filas y de 1 a {MAX_COLS} columnas."
                    ));
                }
                let p = en(*i)?;
                let pre = prefijo(f, &p);
                // Ancho disponible: el de la celda si el párrafo está en una, o el área de texto de la página.
                let total = match p.ancestors().find(|a| es_w(a, "tc")) {
                    Some(tc) => propiedad(&tc, "tcW")
                        .and_then(|w| w.attribute((NS_W, "w"))?.parse::<u32>().ok())
                        .filter(|w| *w >= 600)
                        .map(|w| w.saturating_sub(200))
                        .unwrap_or(4000),
                    None => ancho_util(&d),
                };
                let ancho = (total / cols).max(300);
                let borde = |n: &str| {
                    format!("<{pre}{n} {pre}val=\"single\" {pre}sz=\"4\" {pre}space=\"0\" {pre}color=\"auto\"/>")
                };
                let bordes: String = ["top", "left", "bottom", "right", "insideH", "insideV"]
                    .iter()
                    .map(|n| borde(n))
                    .collect();
                let rejilla: String = (0..*cols)
                    .map(|_| format!("<{pre}gridCol {pre}w=\"{ancho}\"/>"))
                    .collect();
                let celda = format!("<{pre}tc><{pre}tcPr><{pre}tcW {pre}w=\"{ancho}\" {pre}type=\"dxa\"/></{pre}tcPr><{pre}p/></{pre}tc>");
                let fila = format!("<{pre}tr>{}</{pre}tr>", celda.repeat(*cols as usize));
                let tabla = format!("<{pre}tbl><{pre}tblPr><{pre}tblW {pre}w=\"{}\" {pre}type=\"dxa\"/><{pre}tblBorders>{bordes}</{pre}tblBorders><{pre}tblLayout {pre}type=\"fixed\"/></{pre}tblPr><{pre}tblGrid>{rejilla}</{pre}tblGrid>{}</{pre}tbl><{pre}p/>", ancho * cols, fila.repeat(*filas as usize));
                let pos = p.range().end;
                cortes.push((pos..pos, tabla));
            }
            OpTabla::Eliminar { i } => {
                let (_, _, tbl) = celda_de(&en(*i)?)?;
                let padre = tbl.parent().ok_or("Tabla mal formada.")?;
                // Una celda no puede quedar sin párrafos.
                let unico = es_w(&padre, "tc")
                    && padre
                        .children()
                        .filter(|c| c.is_element() && (es_w(c, "p") || es_w(c, "tbl")))
                        .count()
                        == 1;
                cortes.push((
                    tbl.range(),
                    if unico {
                        format!("<{}p/>", prefijo(f, &tbl))
                    } else {
                        String::new()
                    },
                ));
            }
        }
        Ok(cortes)
    }

    fn comprobar_rejilla(&self, tbl: &Node) -> R<()> {
        if combinada(tbl) {
            return Err("Esta tabla tiene celdas combinadas: por ahora no se agregan ni se quitan columnas.".into());
        }
        let n = rejilla_de(tbl).len();
        if hijos(tbl, "tr").iter().any(|r| hijos(r, "tc").len() != n) {
            return Err("La tabla no es regular (filas con distinta cantidad de celdas): no se pueden agregar ni quitar columnas.".into());
        }
        Ok(())
    }

    /// Aplica una operación de tabla al XML del documento.
    pub(crate) fn operar_tabla(&mut self, op: &OpTabla) -> R<()> {
        let cortes = self.cortes_de(op)?;
        let nuevo = aplicar_cortes(&self.xml, cortes);
        roxmltree::Document::parse(&nuevo)
            .map_err(|e| format!("La edición produjo un XML no válido: {e}"))?;
        self.xml = nuevo;
        self.paquete
            .poner("word/document.xml", self.xml.clone().into_bytes())
    }
}

/// Ancho del área de texto según la última sección (`w:sectPr`): ancho de página menos márgenes. 9000 si no se puede saber.
pub(crate) fn ancho_util(d: &roxmltree::Document) -> u32 {
    let Some(s) = d.descendants().rfind(|n| es_w(n, "sectPr")) else {
        return 9000;
    };
    let v = |e: &str, a: &str| {
        s.children()
            .find(|c| es_w(c, e))
            .and_then(|c| c.attribute((NS_W, a))?.parse::<u32>().ok())
    };
    match (v("pgSz", "w"), v("pgMar", "left"), v("pgMar", "right")) {
        (Some(w), Some(l), Some(r)) if w > l + r + 1200 => w - l - r,
        _ => 9000,
    }
}
