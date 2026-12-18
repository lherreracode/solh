//! Formato numérico de un rango mediante reglas OOXML. Conserva el estilo base de cada celda.
use crate::{
    hoja::{juntar_datos, rutas_de_hojas, separar_datos},
    paquete::{xml_seguro, Paquete},
    R,
};

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const FORMATOS: [(&str, &str, u32); 3] = [
    ("fecha", "dd/mm/yyyy", 14),
    ("moneda", "&quot;$&quot;#,##0.00", 7),
    ("porcentaje", "0.00%", 10),
];

fn contenido(p: &Paquete, ruta: &str) -> R<String> {
    Ok(xml_seguro(&p.parte(ruta).ok_or("Falta una parte del libro.")?.datos)?.to_owned())
}

fn insertar(xml: &mut String, nodo: roxmltree::Node, hijo: &str) {
    let r = nodo.range();
    let cierre = xml[r.clone()].rfind("</");
    if xml[..r.end].ends_with("/>") && cierre.is_none() {
        let tag = crate::documento::etiqueta_en(xml, r.start).to_owned();
        xml.replace_range(r.end - 2..r.end, &format!(">{hijo}</{tag}>"));
    } else if let Some(i) = cierre {
        xml.insert_str(r.start + i, hijo);
    }
}

/// Un rango de celdas «A1:C9» (solo letras y números: va dentro de un atributo XML).
fn rango_valido(r: &str) -> bool {
    let celda = |c: &str| {
        let l = c.bytes().take_while(u8::is_ascii_uppercase).count();
        (1..=3).contains(&l)
            && c.len() > l
            && c[l..].bytes().all(|b| b.is_ascii_digit())
            && !c[l..].starts_with('0')
    };
    r.split_once(':').is_some_and(|(a, b)| celda(a) && celda(b))
}

pub fn aplicar(p: &mut Paquete, hoja: usize, rango: &str, formato: &str) -> R<()> {
    let (_, codigo, id) = FORMATOS
        .iter()
        .find(|x| x.0 == formato)
        .ok_or("Formato desconocido.")?;
    aplicar_dxf(
        p,
        hoja,
        rango,
        &format!(r#"<dxf xmlns="{NS}"><numFmt numFmtId="{id}" formatCode="{codigo}"/></dxf>"#),
    )
}

/// Color de fondo del rango (`RRGGBB`), o sin fondo con `None`. Igual que los formatos numéricos es una regla de formato condicional siempre verdadera
/// que prevalece sobre las anteriores: no toca ninguna celda, así que sirve en hojas enormes y conserva todo lo demás. El color va en el fondo y en el
/// primer plano a la vez porque Excel y LibreOffice no coinciden en cuál leen de un `dxf`.
pub fn aplicar_relleno(p: &mut Paquete, hoja: usize, rango: &str, color: Option<&str>) -> R<()> {
    let dxf = match color {
        Some(c) if c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()) => {
            let c = c.to_ascii_uppercase();
            format!(
                r#"<dxf xmlns="{NS}"><fill><patternFill patternType="solid"><fgColor rgb="FF{c}"/><bgColor rgb="FF{c}"/></patternFill></fill></dxf>"#
            )
        }
        Some(_) => return Err("El color debe ser de seis dígitos hexadecimales.".into()),
        None => {
            format!(r#"<dxf xmlns="{NS}"><fill><patternFill patternType="none"/></fill></dxf>"#)
        }
    };
    aplicar_dxf(p, hoja, rango, &dxf)
}

fn aplicar_dxf(p: &mut Paquete, hoja: usize, rango: &str, dxf: &str) -> R<()> {
    if !rango_valido(rango) {
        return Err("Rango no válido.".into());
    }
    let dxf = dxf.to_string();
    let ruta = rutas_de_hojas(p)?
        .get(hoja)
        .ok_or("Hoja desconocida.")?
        .1
        .clone();
    if p.parte("xl/styles.xml").is_none() {
        p.agregar("xl/styles.xml", format!(r#"<styleSheet xmlns="{NS}"><cellXfs count="1"><xf numFmtId="0"/></cellXfs></styleSheet>"#).into_bytes())?;
        for (parte, hijo) in [
            (
                "xl/_rels/workbook.xml.rels",
                r#"<Relationship xmlns="http://schemas.openxmlformats.org/package/2006/relationships" Id="solhNumStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
            ),
            (
                "[Content_Types].xml",
                r#"<Override xmlns="http://schemas.openxmlformats.org/package/2006/content-types" PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
            ),
        ] {
            let orig = contenido(p, parte)?;
            let doc = roxmltree::Document::parse(&orig).map_err(|e| e.to_string())?;
            let mut xml = orig.clone();
            insertar(&mut xml, doc.root_element(), hijo);
            p.poner(parte, xml.into_bytes())?;
        }
    }
    let orig = contenido(p, "xl/styles.xml")?;
    let doc = roxmltree::Document::parse(&orig).map_err(|e| e.to_string())?;
    let mut xml = orig.clone();
    let mut indice = 0;
    if let Some(n) = doc
        .root_element()
        .children()
        .find(|n| n.has_tag_name((NS, "dxfs")))
    {
        let items: Vec<_> = n
            .children()
            .filter(|x| x.has_tag_name((NS, "dxf")))
            .collect();
        if let Some(i) = items.iter().position(|x| orig[x.range()] == dxf) {
            indice = i;
        } else {
            indice = items.len();
            insertar(&mut xml, n, &dxf);
            if let Some(a) = n.attribute_node("count") {
                xml.replace_range(a.range(), &format!("count=\"{}\"", indice + 1));
            }
        }
    } else {
        let hijos = format!(r#"<dxfs xmlns="{NS}" count="1">{dxf}</dxfs>"#);
        if let Some(n) = doc.root_element().children().find(|n| {
            n.is_element() && matches!(n.tag_name().name(), "tableStyles" | "colors" | "extLst")
        }) {
            xml.insert_str(n.range().start, &hijos);
        } else {
            insertar(&mut xml, doc.root_element(), &hijos);
        }
    }
    p.poner("xl/styles.xml", xml.into_bytes())?;
    // La hoja sin el contenido de <sheetData>: aquí solo se toca el formato condicional.
    let (orig, datos) = separar_datos(&contenido(p, &ruta)?);
    let doc = roxmltree::Document::parse(&orig).map_err(|e| e.to_string())?;
    let mut xml = orig.clone();
    // Las reglas nuevas prevalecen sobre formatos anteriores de SOLH.
    let regla = format!(
        r#"<conditionalFormatting xmlns="{NS}" sqref="{rango}"><cfRule type="expression" priority="1" dxfId="{indice}"><formula>TRUE()</formula></cfRule></conditionalFormatting>"#
    );
    let pos = doc
        .root_element()
        .children()
        .rfind(|n| {
            n.is_element()
                && matches!(
                    n.tag_name().name(),
                    "sheetData"
                        | "sheetCalcPr"
                        | "sheetProtection"
                        | "protectedRanges"
                        | "scenarios"
                        | "autoFilter"
                        | "sortState"
                        | "dataConsolidate"
                        | "customSheetViews"
                        | "mergeCells"
                        | "phoneticPr"
                        | "conditionalFormatting"
                )
        })
        .ok_or("Falta sheetData.")?
        .range()
        .end;
    xml.insert_str(pos, &regla);
    for n in doc
        .descendants()
        .filter(|n| n.has_tag_name((NS, "cfRule")))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        if let Some(a) = n.attribute_node("priority") {
            let v = a
                .value()
                .parse::<u32>()
                .map_err(|_| "Prioridad inválida.")?
                .checked_add(1)
                .ok_or("Demasiadas reglas.")?;
            xml.replace_range(a.range(), &format!("priority=\"{v}\""));
        }
    }
    p.poner(&ruta, juntar_datos(&xml, &datos).into_bytes())
}

pub fn leer(p: &Paquete, hoja: usize) -> R<Vec<(String, String)>> {
    if p.parte("xl/styles.xml").is_none() {
        return Ok(Vec::new());
    }
    let estilos = contenido(p, "xl/styles.xml")?;
    let d = roxmltree::Document::parse(&estilos).map_err(|e| e.to_string())?;
    let dxfs: Vec<_> = d
        .descendants()
        .filter(|n| n.has_tag_name((NS, "dxf")))
        .collect();
    let ruta = rutas_de_hojas(p)?[hoja].1.clone();
    let (xml, _) = separar_datos(&contenido(p, &ruta)?);
    let doc = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let mut reglas = Vec::new();
    for n in doc.descendants().filter(|n| n.has_tag_name((NS, "cfRule"))) {
        if !n
            .children()
            .any(|x| x.has_tag_name((NS, "formula")) && x.text() == Some("TRUE()"))
        {
            continue;
        }
        let Some(estilo) = n
            .attribute("dxfId")
            .and_then(|v| v.parse::<usize>().ok())
            .and_then(|i| dxfs.get(i))
        else {
            continue;
        };
        let Some(r) = n.parent().and_then(|x| x.attribute("sqref")) else {
            continue;
        };
        let prioridad = n
            .attribute("priority")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(u32::MAX);
        // formato numérico conocido
        if let Some(num) = estilo.children().find(|x| x.has_tag_name((NS, "numFmt"))) {
            if let Some((nombre, _, _)) = FORMATOS
                .iter()
                .find(|x| Some(x.1.replace("&quot;", "\"").as_str()) == num.attribute("formatCode"))
            {
                reglas.push((prioridad, r.to_owned(), nombre.to_string()));
            }
        }
        // relleno: `relleno:RRGGBB` o `relleno:ninguno`
        if let Some(rel) = estilo
            .children()
            .find(|x| x.has_tag_name((NS, "fill")))
            .and_then(|f| f.children().find(|x| x.has_tag_name((NS, "patternFill"))))
        {
            let color = ["bgColor", "fgColor"]
                .iter()
                .find_map(|t| {
                    rel.children()
                        .find(|x| x.has_tag_name((NS, *t)))
                        .and_then(|c| c.attribute("rgb"))
                })
                .filter(|c| c.len() == 8 && c.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(|c| c[2..].to_ascii_uppercase());
            if rel.attribute("patternType") == Some("none") {
                reglas.push((prioridad, r.to_owned(), "relleno:ninguno".to_string()));
            } else if let Some(c) = color {
                reglas.push((prioridad, r.to_owned(), format!("relleno:{c}")));
            }
        }
    }
    reglas.sort_by_key(|x| std::cmp::Reverse(x.0));
    Ok(reglas.into_iter().map(|(_, r, f)| (r, f)).collect())
}

