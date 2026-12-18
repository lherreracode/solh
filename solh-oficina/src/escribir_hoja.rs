//! Escritura de celdas en un XLSX. Se compara el libro original con el editado y solo se reescriben las filas con celdas distintas: de cada
//! fila se cambia lo que cambió y el resto de sus celdas se copia tal cual (con sus estilos). Las demás filas, hojas y partes del paquete
//! no se tocan. Los valores guardados de las fórmulas quedan al día y se pide a Excel que recalcule al abrir.
use crate::documento::{escapar, etiqueta_en};
use crate::hoja::{
    a1, fin_de_etiqueta, por_elementos, raiz_de, referencia, rutas_de_hojas, separar_datos, Celda,
    Hoja, Libro, Valor,
};
use crate::paquete::{xml_seguro, Paquete};
use crate::R;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

const NS_S: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
/// Largo máximo del texto de una celda en Excel.
pub const MAX_TEXTO: usize = 32_767;

fn es_s(n: &roxmltree::Node, local: &str) -> bool {
    n.is_element() && n.tag_name().name() == local && n.tag_name().namespace() == Some(NS_S)
}

/// Texto apto para XML 1.0: sin los caracteres de control que el formato no admite.
fn limpio(t: &str) -> String {
    escapar(
        &t.chars()
            .filter(|c| !c.is_control() || matches!(c, '\t' | '\n'))
            .collect::<String>(),
    )
}

fn celda_xml(pre: &str, fila: u32, col: u32, c: &Celda, estilo: Option<&str>) -> String {
    let mut s = format!("<{pre}c r=\"{}\"", a1(fila, col));
    if let Some(e) = estilo {
        s.push_str(&format!(" s=\"{e}\""));
    }
    let (tipo, v): (&str, Option<String>) = match &c.valor {
        Valor::Vacio => ("", None),
        Valor::Num(n) if n.is_finite() => {
            ("", Some(if *n == 0.0 { "0".into() } else { n.to_string() }))
        } // sin «-0»
        Valor::Num(_) => ("e", Some("#NUM!".into())),
        Valor::Texto(t) => (
            if c.formula.is_some() {
                "str"
            } else {
                "inlineStr"
            },
            Some(limpio(t)),
        ),
        Valor::Bool(b) => ("b", Some(if *b { "1" } else { "0" }.into())),
        Valor::Error(e) => ("e", Some(limpio(e))),
    };
    if !tipo.is_empty() {
        s.push_str(&format!(" t=\"{tipo}\""));
    }
    s.push('>');
    if let Some(f) = &c.formula {
        s.push_str(&format!("<{pre}f>{}</{pre}f>", limpio(f)));
    }
    match (tipo, v) {
        ("inlineStr", Some(t)) => s.push_str(&format!(
            "<{pre}is><{pre}t xml:space=\"preserve\">{t}</{pre}t></{pre}is>"
        )),
        (_, Some(v)) => s.push_str(&format!("<{pre}v>{v}</{pre}v>")),
        _ => {}
    }
    s.push_str(&format!("</{pre}c>"));
    s
}

struct CeldaX {
    col: u32,
    rango: Range<usize>,
    estilo: Option<String>,
}
#[cfg_attr(not(test), allow(dead_code))] // lo lee el escritor de referencia de las pruebas
struct FilaX {
    num: u32,
    rango: Range<usize>,
    celdas: Vec<CeldaX>,
    abre: String,
    cierra: String,
}

/// Cuántas celdas se rehacen como máximo de una vez (evita un archivo hostil con millones de cambios).
const MAX_CAMBIOS: usize = 1_000_000;

/// Lee una fila ya analizada como mini-documento: `texto` es el de ese documento (con él se cortan las posiciones del nodo) y `delta` convierte las
/// posiciones en las del XML de la hoja, que son las que se guardan.
fn leer_fila(fila: &roxmltree::Node, texto: &str, delta: isize, num: u32) -> R<FilaX> {
    let abs = |r: Range<usize>| {
        ((r.start as isize + delta) as usize)..((r.end as isize + delta) as usize)
    };
    let rng = fila.range();
    let desde = fila
        .attributes()
        .next_back()
        .map_or(rng.start + 1, |a| a.range().end);
    let gt = desde + texto[desde..rng.end].find('>').ok_or("Fila mal formada.")?;
    let autocierre = texto[..gt].ends_with('/');
    let mut abre = texto[rng.start..if autocierre { gt - 1 } else { gt }].to_string();
    for comilla in ['"', '\''] {
        if let Some(i) = abre.find(&format!(" spans={comilla}")) {
            let resto = &abre[i + 8..];
            if let Some(f) = resto.find(comilla) {
                abre.replace_range(i..i + 8 + f + 1, "");
            }
        }
    }
    abre.push('>');
    let cierra = if autocierre {
        format!("</{}>", etiqueta_en(texto, rng.start))
    } else {
        texto[texto[..rng.end].rfind("</").ok_or("Fila mal formada.")?..rng.end].to_string()
    };
    let mut celdas = Vec::new();
    for c in fila.children().filter(|n| n.is_element()) {
        if !es_s(&c, "c") {
            return Err("Estructura de fila no admitida.".into());
        }
        let (_, col) = c
            .attribute("r")
            .and_then(referencia)
            .filter(|(f, _)| f + 1 == num)
            .ok_or("Una celda no tiene referencia válida.")?;
        let estilo = c
            .attribute("s")
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .map(str::to_string);
        celdas.push(CeldaX {
            col,
            rango: abs(c.range()),
            estilo,
        });
    }
    Ok(FilaX {
        num,
        rango: abs(rng),
        celdas,
        abre,
        cierra,
    })
}

/// Reescribe las filas con celdas cambiadas. Dos pasadas SIN armar el árbol de toda la hoja (una hoja de 600.000 celdas pesa 35 MB de XML y su árbol no
/// cabía en memoria): la primera recorre las filas en flujo y solo anota dónde está cada una y los grupos de fórmulas compartidas; la segunda vuelve a
/// leer únicamente las filas que cambian. El resultado se arma de una sola pasada, copiando lo que no cambia tal cual.
fn reescribir_hoja(xml: &str, nueva: &Hoja, cambiadas: &BTreeSet<(u32, u32)>) -> R<String> {
    // lo que no es el contenido de <sheetData> es chico: se valida entero, como antes
    let (reducida, _) = separar_datos(xml);
    roxmltree::Document::parse(&reducida).map_err(|e| format!("Una hoja no es válida: {e}"))?;
    let raiz = raiz_de(xml).ok_or("Una hoja no es válida.")?;
    let pre = match raiz.qname.split_once(':') {
        Some((p, _)) => format!("{p}:"),
        None => String::new(),
    };
    let q_sd = format!("{pre}sheetData");
    let sd_ini = xml
        .match_indices(&format!("<{q_sd}"))
        .map(|(i, _)| i)
        .find(|&i| {
            matches!(
                xml.as_bytes().get(i + 1 + q_sd.len()),
                Some(b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r')
            )
        })
        .ok_or("Una hoja no tiene sheetData.")?;
    let sd_tag_fin = fin_de_etiqueta(xml, sd_ini).ok_or("sheetData mal formado.")?;
    let vacia = xml[..sd_tag_fin].ends_with('/');
    let sd_fin = if vacia {
        sd_tag_fin + 1
    } else {
        sd_tag_fin
            + xml[sd_tag_fin..]
                .find(&format!("</{q_sd}>"))
                .ok_or("sheetData mal formado.")?
            + q_sd.len()
            + 3
    };

    // primera pasada: dónde está cada fila y los grupos de fórmulas compartidas (si cambia la celda maestra, las demás se escriben con su fórmula propia)
    let mut indice: Vec<(u32, Range<usize>)> = Vec::new();
    let mut maestras: HashMap<String, (u32, u32)> = HashMap::new();
    let mut hijas: HashMap<String, Vec<(u32, u32)>> = HashMap::new();
    por_elementos(xml, "row", false, |fila, _, delta| {
        let num: u32 = fila
            .attribute("r")
            .and_then(|r| r.parse().ok())
            .filter(|n| (1..=1_048_576).contains(n))
            .ok_or("Una fila no tiene número.")?;
        let r = fila.range();
        indice.push((
            num,
            ((r.start as isize + delta) as usize)..((r.end as isize + delta) as usize),
        ));
        for c in fila.children().filter(|n| n.is_element()) {
            if !es_s(&c, "c") {
                return Err("Estructura de fila no admitida.".into());
            }
            let (f, col) = c
                .attribute("r")
                .and_then(referencia)
                .filter(|(f, _)| f + 1 == num)
                .ok_or("Una celda no tiene referencia válida.")?;
            if let Some(fx) = c
                .children()
                .find(|n| es_s(n, "f"))
                .filter(|f| f.attribute("t") == Some("shared"))
            {
                let si = fx.attribute("si").unwrap_or("").to_string();
                if fx.text().is_some_and(|t| !t.is_empty()) {
                    maestras.insert(si, (f, col));
                } else {
                    hijas.entry(si).or_default().push((f, col));
                }
            }
        }
        Ok(true)
    })?;
    let mut cambiadas = cambiadas.clone();
    for (si, pos) in &maestras {
        if cambiadas.contains(pos) {
            cambiadas.extend(hijas.get(si).into_iter().flatten().copied());
        }
    }
    if cambiadas.len() > MAX_CAMBIOS {
        return Err("Son demasiados cambios para guardarlos juntos.".into());
    }
    let mut por_fila: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (f, c) in &cambiadas {
        por_fila.entry(*f + 1).or_default().push(*c);
    }
    indice.sort_by_key(|x| x.0);
    let rango_de: HashMap<u32, Range<usize>> =
        indice.iter().map(|(n, r)| (*n, r.clone())).collect();

    // segunda pasada: solo las filas que cambian
    let mut filas: HashMap<u32, FilaX> = HashMap::new();
    for num in por_fila.keys() {
        let Some(r) = rango_de.get(num) else { continue };
        let mini = raiz.mini(&xml[r.clone()]);
        let d =
            roxmltree::Document::parse(&mini).map_err(|e| format!("Una hoja no es válida: {e}"))?;
        let nodo = d
            .root_element()
            .children()
            .find(|n| es_s(n, "row"))
            .ok_or("Fila mal formada.")?;
        filas.insert(
            *num,
            leer_fila(
                &nodo,
                &mini,
                r.start as isize - raiz.etiqueta.len() as isize,
                *num,
            )?,
        );
    }

    // (inicio, fin, texto): un reemplazo si fin > inicio, una inserción si no
    let mut ops: Vec<(usize, usize, String)> = Vec::new();
    let mut nuevas: BTreeMap<u32, String> = BTreeMap::new();
    for (num, cols) in &por_fila {
        match filas.get(num) {
            Some(fx) => {
                let mut todas: BTreeMap<u32, Option<&CeldaX>> =
                    fx.celdas.iter().map(|c| (c.col, Some(c))).collect();
                for c in cols {
                    todas.entry(*c).or_insert(None);
                }
                let mut s = fx.abre.clone();
                for (col, viejo) in todas {
                    if cols.contains(&col) {
                        let estilo = viejo.and_then(|v| v.estilo.as_deref());
                        match nueva.celdas.get(&(num - 1, col)) {
                            Some(c) => s.push_str(&celda_xml(&pre, num - 1, col, c, estilo)),
                            None if estilo.is_some() => s.push_str(&format!(
                                "<{pre}c r=\"{}\" s=\"{}\"/>",
                                a1(num - 1, col),
                                estilo.unwrap_or("")
                            )),
                            None => {}
                        }
                    } else if let Some(v) = viejo {
                        s.push_str(&xml[v.rango.clone()]);
                    }
                }
                s.push_str(&fx.cierra);
                ops.push((fx.rango.start, fx.rango.end, s));
            }
            None => {
                let mut s = format!("<{pre}row r=\"{num}\">");
                let mut hay = false;
                for col in cols {
                    if let Some(c) = nueva.celdas.get(&(num - 1, *col)) {
                        s.push_str(&celda_xml(&pre, num - 1, *col, c, None));
                        hay = true;
                    }
                }
                if !hay {
                    continue;
                } // solo había borrados de celdas que no existían
                s.push_str(&format!("</{pre}row>"));
                nuevas.insert(*num, s);
            }
        }
    }
    if !nuevas.is_empty() {
        if vacia && indice.is_empty() {
            ops.push((
                sd_ini,
                sd_fin,
                format!(
                    "<{q_sd}>{}</{q_sd}>",
                    nuevas.values().cloned().collect::<String>()
                ),
            ));
        } else {
            let fin = sd_fin - (q_sd.len() + 3); // donde empieza </sheetData>
            let mut por_posicion: BTreeMap<usize, String> = BTreeMap::new();
            for (num, s) in &nuevas {
                let pos = indice
                    .iter()
                    .find(|f| f.0 > *num)
                    .map_or(fin, |f| f.1.start);
                por_posicion.entry(pos).or_default().push_str(s);
            }
            for (pos, s) in por_posicion {
                ops.push((pos, pos, s));
            }
        }
    }
    // Se arma de adelante hacia atrás en una sola pasada (cuesta lo que pesa el XML, no las filas cambiadas); con el mismo inicio, primero la inserción
    // y después el reemplazo.
    ops.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut salida =
        String::with_capacity(xml.len() + ops.iter().map(|o| o.2.len()).sum::<usize>());
    let mut actual = 0;
    for (i, f, t) in ops {
        if i < actual {
            return Err("Cambios que se superponen.".into());
        }
        salida.push_str(&xml[actual..i]);
        salida.push_str(&t);
        actual = f;
    }
    salida.push_str(&xml[actual..]);
    Ok(salida)
}

/// Quita del XML los elementos que cumplan `quitar` (todo el elemento, con su contenido). Devuelve `None` si no había ninguno.
fn sin_elementos(xml: &str, quitar: impl Fn(&roxmltree::Node) -> bool) -> R<Option<String>> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    let mut rangos: Vec<Range<usize>> = doc
        .descendants()
        .filter(|n| n.is_element() && quitar(n))
        .map(|n| n.range())
        .collect();
    if rangos.is_empty() {
        return Ok(None);
    }
    rangos.sort_by_key(|r| std::cmp::Reverse(r.start));
    let mut s = xml.to_string();
    for r in rangos {
        s.replace_range(r, "");
    }
    Ok(Some(s))
}

/// Tras cambiar fórmulas: el índice de cálculo (`calcChain`) ya no es fiable y se quita, y se pide a Excel que recalcule al abrir.
fn ajustar_calculo(p: &mut Paquete) -> R<()> {
    if p.quitar("xl/calcChain.xml") {
        if let Some(t) = p
            .parte("[Content_Types].xml")
            .map(|x| xml_seguro(&x.datos).map(str::to_string))
            .transpose()?
        {
            if let Some(n) = sin_elementos(&t, |n| {
                n.tag_name().name() == "Override"
                    && n.attribute("PartName") == Some("/xl/calcChain.xml")
            })? {
                p.poner("[Content_Types].xml", n.into_bytes())?;
            }
        }
        if let Some(t) = p
            .parte("xl/_rels/workbook.xml.rels")
            .map(|x| xml_seguro(&x.datos).map(str::to_string))
            .transpose()?
        {
            if let Some(n) = sin_elementos(&t, |n| {
                n.tag_name().name() == "Relationship"
                    && n.attribute("Target")
                        .is_some_and(|d| d.ends_with("calcChain.xml"))
            })? {
                p.poner("xl/_rels/workbook.xml.rels", n.into_bytes())?;
            }
        }
    }
    let t = xml_seguro(
        &p.parte("xl/workbook.xml")
            .ok_or("Falta xl/workbook.xml.")?
            .datos,
    )?
    .to_string();
    let doc = roxmltree::Document::parse(&t).map_err(|e| e.to_string())?;
    let nuevo = if let Some(c) = doc.descendants().find(|n| es_s(n, "calcPr")) {
        match c.attributes().find(|a| a.name() == "fullCalcOnLoad") {
            Some(a) => {
                let mut s = t.clone();
                s.replace_range(a.range_value(), "1");
                s
            }
            None => {
                let mut s = t.clone();
                s.insert_str(
                    c.range().start + 1 + etiqueta_en(&t, c.range().start).len(),
                    " fullCalcOnLoad=\"1\"",
                );
                s
            }
        }
    } else {
        let raiz = doc.root_element();
        let pre = {
            let q = etiqueta_en(&t, raiz.range().start);
            q.rsplit_once(':')
                .map(|(p, _)| format!("{p}:"))
                .unwrap_or_default()
        };
        let tras = raiz
            .children()
            .filter(|n| {
                [
                    "sheets",
                    "functionGroups",
                    "externalReferences",
                    "definedNames",
                ]
                .iter()
                .any(|x| es_s(n, x))
            })
            .map(|n| n.range().end)
            .max()
            .ok_or("El libro no tiene hojas.")?;
        let mut s = t.clone();
        s.insert_str(tras, &format!("<{pre}calcPr fullCalcOnLoad=\"1\"/>"));
        s
    };
    p.poner("xl/workbook.xml", nuevo.into_bytes())
}

/// Escribe en `p` las diferencias entre `original` (como se abrió de `p`) y `nuevo`. Las hojas sin cambios no se tocan.
pub fn guardar_cambios(p: &mut Paquete, original: &Libro, nuevo: &Libro) -> R<()> {
    if original.truncado {
        return Err("El libro es demasiado grande para editarlo: se leyó solo una parte.".into());
    }
    let rutas = rutas_de_hojas(p)?;
    if rutas.len() != original.hojas.len() || nuevo.hojas.len() != original.hojas.len() {
        return Err("El libro no coincide con el archivo.".into());
    }
    let (mut partes, mut con_formulas) = (Vec::new(), false);
    for (i, (_, ruta)) in rutas.iter().enumerate() {
        let (a, b) = (&original.hojas[i], &nuevo.hojas[i]);
        let cambiadas: BTreeSet<(u32, u32)> = a
            .celdas
            .keys()
            .chain(b.celdas.keys())
            .copied()
            .filter(|k| a.celdas.get(k) != b.celdas.get(k))
            .collect();
        if cambiadas.is_empty() {
            continue;
        }
        for k in &cambiadas {
            if a.celdas.get(k).is_some_and(|c| c.formula.is_some())
                || b.celdas.get(k).is_some_and(|c| c.formula.is_some())
            {
                con_formulas = true;
            }
        }
        for c in b.celdas.values() {
            if let Valor::Texto(t) = &c.valor {
                if t.chars().count() > MAX_TEXTO {
                    return Err(format!(
                        "Un texto supera los {MAX_TEXTO} caracteres que admite una celda."
                    ));
                }
            }
        }
        let xml = xml_seguro(
            &p.parte(ruta)
                .ok_or_else(|| format!("Falta la parte {ruta}."))?
                .datos,
        )?;
        partes.push((ruta.clone(), reescribir_hoja(xml, b, &cambiadas)?));
    }
    for (ruta, xml) in partes {
        p.poner(&ruta, xml.into_bytes())?;
    }
    if con_formulas {
        ajustar_calculo(p)?;
    }
    Ok(())
}

