//! Encabezados y pies de página de DOCX. Viven en partes propias (`word/headerN.xml`, `word/footerN.xml`) a las que apunta la sección
//! (`w:sectPr`) mediante `w:headerReference`/`w:footerReference`. Se crean su relación y su tipo de contenido, y se conservan las partes
//! que no se tocan. También se convierten a HTML para que Chromium los repita en cada página del PDF.
use crate::documento::{es_w, escapar, etiqueta_en, fin_apertura, Documento, NS_W};
use crate::lista::agregar_a_raiz;
use crate::paquete::{xml_seguro, Paquete};
use crate::R;
use std::fmt::Write as _;

const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const RELS: &str = "word/_rels/document.xml.rels";
const TIPOS: &str = "[Content_Types].xml";

/// Texto visible de un encabezado o pie, con su alineación y si contiene un campo de número de página.
#[derive(Clone, Debug, PartialEq)]
pub struct InfoCab {
    pub texto: String,
    pub alineacion: Option<String>,
    pub pagina: bool,
}

/// `true` = pie de página; `false` = encabezado.
fn nombre(pie: bool) -> &'static str {
    if pie {
        "footer"
    } else {
        "header"
    }
}
fn etiqueta(pie: bool) -> &'static str {
    if pie {
        "footerReference"
    } else {
        "headerReference"
    }
}
fn raiz(pie: bool) -> &'static str {
    if pie {
        "ftr"
    } else {
        "hdr"
    }
}
fn tipo_rel(pie: bool) -> &'static str {
    if pie {
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer"
    } else {
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header"
    }
}
fn tipo_contenido(pie: bool) -> &'static str {
    if pie {
        "application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"
    } else {
        "application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"
    }
}

/// Referencia `default` de la última sección y la parte a la que apunta.
fn referencia(p: &Paquete, pie: bool) -> Option<(String, String)> {
    let xml = xml_seguro(&p.parte("word/document.xml")?.datos).ok()?;
    let d = roxmltree::Document::parse(xml).ok()?;
    let sect = d.descendants().rfind(|n| es_w(n, "sectPr"))?;
    let r = sect
        .children()
        .find(|n| es_w(n, etiqueta(pie)) && n.attribute((NS_W, "type")) == Some("default"))?;
    let rid = r.attribute((NS_R, "id"))?.to_string();
    let rels = xml_seguro(&p.parte(RELS)?.datos).ok()?;
    let rd = roxmltree::Document::parse(rels).ok()?;
    let rel = rd
        .descendants()
        .find(|n| n.attribute("Id") == Some(rid.as_str()))?;
    let destino = rel.attribute("Target")?;
    let parte = match destino.strip_prefix('/') {
        Some(abs) => abs.to_string(),
        None => format!("word/{}", destino.trim_start_matches("./")),
    };
    Some((rid, parte))
}

fn es_campo_pagina(n: &roxmltree::Node) -> bool {
    es_w(n, "fldSimple")
        && n.attribute((NS_W, "instr"))
            .is_some_and(|i| i.contains("PAGE"))
        || es_w(n, "instrText") && n.text().is_some_and(|i| i.contains("PAGE"))
}

fn recorrer_texto(n: roxmltree::Node, txt: &mut String, pagina: &mut bool) {
    for c in n.children() {
        if !c.is_element() {
            continue;
        }
        if es_campo_pagina(&c) {
            *pagina = true;
            continue;
        }
        if es_w(&c, "t") {
            txt.extend(
                c.children()
                    .filter(|x| x.is_text())
                    .filter_map(|x| x.text()),
            );
        } else if es_w(&c, "tab") {
            txt.push('\t');
        } else if es_w(&c, "br") || es_w(&c, "cr") {
            txt.push('\n');
        }
        recorrer_texto(c, txt, pagina);
    }
}

fn recorrer_html(n: roxmltree::Node, s: &mut String) {
    for c in n.children() {
        if !c.is_element() {
            continue;
        }
        if es_campo_pagina(&c) {
            s.push_str("<span class=\"of-num\"></span>");
            continue;
        }
        if es_w(&c, "t") {
            for x in c
                .children()
                .filter(|x| x.is_text())
                .filter_map(|x| x.text())
            {
                s.push_str(&escapar(x));
            }
        } else if es_w(&c, "tab") {
            s.push_str("&nbsp;&nbsp;&nbsp;&nbsp;");
        } else if es_w(&c, "br") || es_w(&c, "cr") {
            s.push_str("<br>");
        }
        recorrer_html(c, s);
    }
}

/// Contenido de la parte (texto visible, alineación, si tiene campo `PAGE` y su XML), o `None` si no hay referencia.
fn contenido(p: &Paquete, pie: bool) -> Option<(String, Option<String>, bool, String)> {
    let (_, parte) = referencia(p, pie)?;
    let xml = xml_seguro(&p.parte(&parte)?.datos).ok()?.to_string();
    let d = roxmltree::Document::parse(&xml).ok()?;
    let raiz_nodo = d.root_element();
    if raiz_nodo.tag_name().name() != raiz(pie) {
        return None;
    }
    let jc = raiz_nodo
        .children()
        .find(|n| es_w(n, "p"))
        .and_then(|p| p.children().find(|n| es_w(n, "pPr")))
        .and_then(|p| p.children().find(|n| es_w(n, "jc")))
        .and_then(|n| n.attribute((NS_W, "val")))
        .map(str::to_string);
    let (mut txt, mut pagina) = (String::new(), false);
    recorrer_texto(raiz_nodo, &mut txt, &mut pagina);
    Some((txt, jc, pagina, xml))
}

impl InfoCab {
    pub fn leer(p: &Paquete, pie: bool) -> Option<Self> {
        let (texto, alineacion, pagina, _) = contenido(p, pie)?;
        Some(Self {
            texto,
            alineacion,
            pagina,
        })
    }
}

/// HTML de la parte, para repetirlo en cada página impresa. Los campos `PAGE` se dejan como marcador para el CSS.
pub fn a_html(p: &Paquete, pie: bool) -> Option<String> {
    let (_, _, pagina, xml) = contenido(p, pie)?;
    let d = roxmltree::Document::parse(&xml).ok()?;
    let raiz = d.root_element();
    let mut s = String::new();
    for par in raiz.children().filter(|n| es_w(n, "p")) {
        let jc = par
            .children()
            .find(|n| es_w(n, "pPr"))
            .and_then(|x| x.children().find(|n| es_w(n, "jc")))
            .and_then(|n| n.attribute((NS_W, "val")))
            .unwrap_or("left");
        let align = match jc {
            "center" => "center",
            "right" | "end" => "right",
            "both" | "distribute" => "justify",
            _ => "left",
        };
        let mut txt = String::new();
        recorrer_html(par, &mut txt);
        let _ = write!(s, "<p style=\"text-align:{align}\">{txt}</p>");
    }
    if pagina && !s.contains("of-num") {
        s.push_str("<span class=\"of-num\"></span>");
    }
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Siguiente nombre libre de parte, y siguiente identificador de relación.
fn siguiente(p: &Paquete, pie: bool) -> (String, u32) {
    let prefijo = format!("word/{}", nombre(pie));
    let n = p
        .partes
        .iter()
        .filter_map(|x| x.nombre.strip_prefix(&prefijo))
        .filter_map(|x| x.strip_suffix(".xml"))
        .filter_map(|x| x.parse::<u32>().ok())
        .max()
        .map_or(1, |m| m + 1);
    let id = p
        .parte(RELS)
        .and_then(|r| xml_seguro(&r.datos).ok())
        .and_then(|x| roxmltree::Document::parse(x).ok())
        .map(|d| {
            d.descendants()
                .filter_map(|n| n.attribute("Id")?.strip_prefix("rId")?.parse::<u32>().ok())
                .max()
                .map_or(1, |m| m + 1)
        })
        .unwrap_or(1);
    (format!("{prefijo}{n}.xml"), id)
}

/// Escribe o quita el encabezado/pie `default`. `None` quita la referencia sin borrar la parte. `pagina` reinserta el campo `PAGE`.
pub fn escribir(d: &mut Documento, pie: bool, texto: Option<String>, pagina: bool) -> R<()> {
    let (rid_viejo, parte_vieja) =
        referencia(&d.paquete, pie).map_or((None, None), |(r, p)| (Some(r), Some(p)));
    let (parte, rid) = match (&texto, parte_vieja.clone()) {
        (Some(_), Some(p)) => (p, rid_viejo.clone().expect("la referencia trae id")),
        (Some(_), None) => {
            let (p, id) = siguiente(&d.paquete, pie);
            let rel = format!(
                "<Relationship Id=\"rId{id}\" Type=\"{}\" Target=\"{}\"/>",
                tipo_rel(pie),
                &p["word/".len()..]
            );
            match d.paquete.parte(RELS) {
                Some(r) => {
                    let x = xml_seguro(&r.datos)?.to_string();
                    let nuevo = agregar_a_raiz(&x, "Relationships", &rel)?;
                    d.paquete.poner(RELS, nuevo.into_bytes())?;
                }
                None => d.paquete.agregar(RELS, format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rel}</Relationships>").into_bytes())?,
            }
            let ct = format!(
                "<Override PartName=\"/{p}\" ContentType=\"{}\"/>",
                tipo_contenido(pie)
            );
            let x = xml_seguro(
                &d.paquete
                    .parte(TIPOS)
                    .ok_or("Falta [Content_Types].xml.")?
                    .datos,
            )?
            .to_string();
            let nuevo = agregar_a_raiz(&x, "Types", &ct)?;
            d.paquete.poner(TIPOS, nuevo.into_bytes())?;
            (p, format!("rId{id}"))
        }
        (None, _) => (
            parte_vieja.unwrap_or_default(),
            rid_viejo.clone().unwrap_or_default(),
        ),
    };

    if let Some(ref t) = texto {
        let pre = {
            let x = xml_seguro(
                &d.paquete
                    .parte("word/document.xml")
                    .ok_or("Falta word/document.xml.")?
                    .datos,
            )?;
            let raiz_doc = roxmltree::Document::parse(x).map_err(|e| e.to_string())?;
            etiqueta_en(x, raiz_doc.root_element().range().start)
                .rsplit_once(':')
                .map(|(a, _)| format!("{a}:"))
                .unwrap_or_default()
        };
        let mut cuerpo = String::new();
        if let Some(a) = InfoCab::leer(&d.paquete, pie).and_then(|c| c.alineacion) {
            let _ = write!(
                cuerpo,
                "<{pre}pPr><{pre}jc {pre}val=\"{}\"/></{pre}pPr>",
                escapar(&a)
            );
        }
        let _ = write!(cuerpo, "<{pre}r><{pre}t>{}</{pre}t></{pre}r>", escapar(t));
        if pagina {
            let _ = write!(cuerpo, "<{pre}fldSimple {pre}instr=\"PAGE\"><{pre}r><{pre}t>1</{pre}t></{pre}r></{pre}fldSimple>");
        }
        let xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<{pre}{} xmlns:{}=\"{NS_W}\" xmlns:r=\"{NS_R}\"><{pre}p>{cuerpo}</{pre}p></{pre}{}>", raiz(pie), pre.trim_end_matches(':'), raiz(pie));
        roxmltree::Document::parse(&xml)
            .map_err(|e| format!("El {}: no es válido: {e}", nombre(pie)))?;
        if d.paquete.parte(&parte).is_some() {
            d.paquete.poner(&parte, xml.into_bytes())?;
        } else {
            d.paquete.agregar(&parte, xml.into_bytes())?;
        }
    }

    // La referencia usa `r:id`: si el documento no lo declaró (puede pasar en DOCX mínimos), lo añadimos a la raíz.
    let mut xml = d.xml.clone();
    let raiz_doc = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    if raiz_doc
        .root_element()
        .lookup_namespace_uri(Some("r"))
        .is_none()
    {
        let fin = fin_apertura(&xml, raiz_doc.root_element().range().start);
        xml.insert_str(fin, &format!(" xmlns:r=\"{NS_R}\""));
    }
    // La referencia va al principio del `sectPr` (primero las de encabezado, luego las de pie, según el esquema).
    let doc = roxmltree::Document::parse(&xml).map_err(|e| e.to_string())?;
    let sect = doc
        .descendants()
        .rfind(|n| es_w(n, "sectPr"))
        .ok_or("El documento no tiene sección.")?;
    let mut cortes: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    if texto.is_none() {
        for r in sect
            .children()
            .filter(|n| es_w(n, etiqueta(pie)) && n.attribute((NS_W, "type")) == Some("default"))
        {
            cortes.push((r.range(), String::new()));
        }
        if let Some(r) = d.paquete.parte(RELS) {
            let x = xml_seguro(&r.datos)?.to_string();
            let rd = roxmltree::Document::parse(&x).map_err(|e| e.to_string())?;
            if let Some(n) = rd
                .descendants()
                .find(|n| n.attribute("Id") == Some(rid.as_str()))
            {
                let y = format!("{}{}", &x[..n.range().start], &x[n.range().end..]);
                d.paquete.poner(RELS, y.into_bytes())?;
            }
        }
    } else if rid_viejo.is_none() {
        let fin = fin_apertura(&xml, sect.range().start) + 1;
        let refn = format!(
            "<{pre}{} {pre}type=\"default\" r:id=\"{}\"/>",
            etiqueta(pie),
            rid,
            pre = etiqueta_en(&xml, sect.range().start)
                .rsplit_once(':')
                .map(|(a, _)| format!("{a}:"))
                .unwrap_or_default()
        );
        let hueco = if pie {
            let despues = sect
                .children()
                .rfind(|n| es_w(n, etiqueta(false)))
                .map(|n| n.range().end);
            despues.unwrap_or(fin)
        } else {
            fin
        };
        cortes.push((hueco..hueco, refn));
    }
    if cortes.is_empty() {
        if texto.is_none() {
            d.xml = xml.clone();
            d.paquete.poner("word/document.xml", xml.into_bytes())?;
        }
        return Ok(());
    }
    let mut nuevo = xml.clone();
    cortes.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    for (r, t) in cortes {
        nuevo.replace_range(r, &t);
    }
    roxmltree::Document::parse(&nuevo).map_err(|e| format!("El documento quedó inválido: {e}"))?;
    d.xml = nuevo.clone();
    d.paquete.poner("word/document.xml", nuevo.into_bytes())
}

