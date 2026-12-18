//! Archivos nuevos desde plantillas («Nuevo» en Documentos y en Hojas). Se arman desde cero con las partes mínimas de OOXML, así que después se abren,
//! se editan y se guardan como cualquier otro archivo (misma ruta de guardado, mismo motor). Nada se descarga ni se ejecuta.
use crate::documento::escapar;
use crate::paquete::{Paquete, Parte};
use crate::R;

const NS_S: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const NS_TIPOS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const REL_RAIZ: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";

/// Plantillas de Hojas y de Documentos: (identificador, nombre para mostrar, descripción).
pub const PLANTILLAS_HOJA: [(&str, &str, &str); 3] = [
    ("vacia", "Libro en blanco", "Una hoja vacía."),
    (
        "presupuesto",
        "Presupuesto",
        "Concepto, cantidad, precio y total con fórmulas, y una fila de total.",
    ),
    (
        "lista",
        "Lista con encabezados",
        "Una tabla con encabezados, la primera fila fija y anchos de columna.",
    ),
];
pub const PLANTILLAS_DOCUMENTO: [(&str, &str, &str); 3] = [
    ("vacio", "Documento en blanco", "Una página vacía (A4)."),
    (
        "carta",
        "Carta",
        "Lugar y fecha, destinatario, saludo, cuerpo y firma.",
    ),
    (
        "informe",
        "Informe",
        "Título, resumen, desarrollo y próximos pasos.",
    ),
];

fn paquete(partes: Vec<(&str, String)>) -> Paquete {
    Paquete {
        partes: partes
            .into_iter()
            .map(|(n, d)| Parte {
                nombre: n.to_string(),
                datos: d.into_bytes(),
            })
            .collect(),
    }
}

fn tipos(overrides: &[(&str, &str)]) -> String {
    let o: String = overrides
        .iter()
        .map(|(p, t)| format!(r#"<Override PartName="{p}" ContentType="{t}"/>"#))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="{NS_TIPOS}"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{o}</Types>"#
    )
}

fn rels(destino: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{NS_REL}"><Relationship Id="rId1" Type="{REL_RAIZ}" Target="{destino}"/></Relationships>"#
    )
}

// ------------------------------------------------------------------ hojas

/// Estilos de celda de las plantillas: 0 normal y 1 negrita. El fondo del encabezado y el formato de importe NO son estilos de celda sino las mismas
/// reglas que aplica la interfaz de Hojas (`formato_numero`): así SOLH las dibuja igual que cualquier otra suite (la grilla no interpreta los estilos
/// de celda de un archivo, solo esas reglas).
const ESTILOS_HOJA: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="NS"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#;

pub(crate) fn texto(ref_: &str, t: &str, estilo: u32) -> String {
    format!(
        r#"<c r="{ref_}" s="{estilo}" t="inlineStr"><is><t>{}</t></is></c>"#,
        escapar(t)
    )
}
pub(crate) fn numero(ref_: &str, n: f64, estilo: u32) -> String {
    format!(r#"<c r="{ref_}" s="{estilo}"><v>{n}</v></c>"#)
}
fn formula(ref_: &str, f: &str, valor: f64, estilo: u32) -> String {
    format!(
        r#"<c r="{ref_}" s="{estilo}"><f>{}</f><v>{valor}</v></c>"#,
        escapar(f)
    )
}

pub(crate) fn hoja_xml(vista_fija: bool, anchos: &[(u32, u32, f64)], filas: &str) -> String {
    let vistas = if vista_fija {
        r#"<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>"#
    } else {
        r#"<sheetViews><sheetView workbookViewId="0"/></sheetViews>"#
    };
    let cols = if anchos.is_empty() {
        String::new()
    } else {
        format!(
            "<cols>{}</cols>",
            anchos
                .iter()
                .map(|(a, b, w)| format!(
                    r#"<col min="{a}" max="{b}" width="{w}" customWidth="1"/>"#
                ))
                .collect::<String>()
        )
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{NS_S}">{vistas}{cols}<sheetData>{filas}</sheetData><pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/></worksheet>"#
    )
}

/// Un libro nuevo (`vacia`, `presupuesto` o `lista`) como XLSX.
pub fn nuevo_xlsx(plantilla: &str) -> R<Vec<u8>> {
    let hoja = match plantilla {
        "vacia" => hoja_xml(false, &[], ""),
        "presupuesto" => {
            let items = [
                ("Servicio de diseño", 1.0, 45000.0),
                ("Hosting anual", 1.0, 18000.0),
                ("Mantenimiento mensual", 12.0, 3500.0),
                ("Dominio", 2.0, 4200.0),
                ("Capacitación", 3.0, 7500.0),
            ];
            let mut filas = format!(
                "<row r=\"1\">{}{}{}{}</row>",
                texto("A1", "Concepto", 1),
                texto("B1", "Cantidad", 1),
                texto("C1", "Precio", 1),
                texto("D1", "Total", 1)
            );
            let mut total = 0.0;
            for (i, (c, q, p)) in items.iter().enumerate() {
                let f = i + 2;
                total += q * p;
                filas.push_str(&format!(
                    "<row r=\"{f}\">{}{}{}{}</row>",
                    texto(&format!("A{f}"), c, 0),
                    numero(&format!("B{f}"), *q, 0),
                    numero(&format!("C{f}"), *p, 0),
                    formula(&format!("D{f}"), &format!("B{f}*C{f}"), q * p, 0)
                ));
            }
            filas.push_str(&format!(
                "<row r=\"8\">{}{}</row>",
                texto("A8", "Total", 1),
                formula("D8", "SUM(D2:D6)", total, 1)
            ));
            hoja_xml(true, &[(1, 1, 32.0), (2, 2, 10.0), (3, 4, 16.0)], &filas)
        }
        "lista" => {
            let enc = ["Nombre", "Detalle", "Fecha", "Estado"];
            let celdas: String = enc
                .iter()
                .enumerate()
                .map(|(i, t)| texto(&format!("{}1", (b'A' + i as u8) as char), t, 1))
                .collect();
            hoja_xml(
                true,
                &[(1, 1, 24.0), (2, 2, 40.0), (3, 4, 14.0)],
                &format!("<row r=\"1\">{celdas}</row>"),
            )
        }
        _ => return Err("Plantilla de hoja desconocida.".into()),
    };
    let mut p = armar_xlsx(vec![("Hoja1".to_string(), hoja)]);
    match plantilla {
        "presupuesto" => {
            crate::formato_numero::aplicar_relleno(&mut p, 0, "A1:D1", Some("D9E2F3"))?;
            crate::formato_numero::aplicar(&mut p, 0, "C2:D8", "moneda")?;
        }
        "lista" => crate::formato_numero::aplicar_relleno(&mut p, 0, "A1:D1", Some("D9E2F3"))?,
        _ => {}
    }
    p.a_bytes()
}

/// Un libro con esas hojas (nombre ya válido y XML de la hoja), con los estilos de las plantillas.
pub(crate) fn armar_xlsx(hojas: Vec<(String, String)>) -> Paquete {
    let n = hojas.len();
    let mut over: Vec<(String, &str)> = vec![
        (
            "/xl/workbook.xml".into(),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
        ),
        (
            "/xl/styles.xml".into(),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml",
        ),
    ];
    over.extend((1..=n).map(|i| {
        (
            format!("/xl/worksheets/sheet{i}.xml"),
            "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml",
        )
    }));
    let over: Vec<(&str, &str)> = over.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    let hojas_wb: String = hojas
        .iter()
        .enumerate()
        .map(|(i, (nombre, _))| {
            format!(
                r#"<sheet name="{}" sheetId="{}" r:id="rId{}"/>"#,
                escapar(nombre),
                i + 1,
                i + 1
            )
        })
        .collect();
    let rels_wb: String = (1..=n).map(|i| format!(r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>"#)).collect();
    let mut partes = vec![
        ("[Content_Types].xml".to_string(), tipos(&over)),
        ("_rels/.rels".into(), rels("xl/workbook.xml")),
        (
            "xl/workbook.xml".into(),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="{NS_S}" xmlns:r="{NS_R}"><bookViews><workbookView/></bookViews><sheets>{hojas_wb}</sheets><calcPr calcId="191029" fullCalcOnLoad="1"/></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels".into(),
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{NS_REL}">{rels_wb}<Relationship Id="rId{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
                n + 1
            ),
        ),
        (
            "xl/styles.xml".into(),
            ESTILOS_HOJA.replace("\"NS\"", &format!("\"{NS_S}\"")),
        ),
    ];
    partes.extend(
        hojas
            .into_iter()
            .enumerate()
            .map(|(i, (_, xml))| (format!("xl/worksheets/sheet{}.xml", i + 1), xml)),
    );
    Paquete {
        partes: partes
            .into_iter()
            .map(|(n, d)| Parte {
                nombre: n,
                datos: d.into_bytes(),
            })
            .collect(),
    }
}

// ------------------------------------------------------------------ documentos

const ESTILOS_DOC: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="NS"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:lang w:val="es-AR"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style><w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="240"/></w:pPr><w:rPr><w:b/><w:sz w:val="48"/><w:szCs w:val="48"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="240" w:after="120"/><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/><w:szCs w:val="32"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading2"><w:name w:val="heading 2"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="200" w:after="100"/><w:outlineLvl w:val="1"/></w:pPr><w:rPr><w:b/><w:sz w:val="26"/><w:szCs w:val="26"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Heading3"><w:name w:val="heading 3"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="160" w:after="80"/><w:outlineLvl w:val="2"/></w:pPr><w:rPr><w:b/><w:sz w:val="24"/><w:szCs w:val="24"/></w:rPr></w:style></w:styles>"#;

pub(crate) fn parrafo(estilo: Option<&str>, t: &str) -> String {
    let ppr = estilo
        .map(|e| format!(r#"<w:pPr><w:pStyle w:val="{e}"/></w:pPr>"#))
        .unwrap_or_default();
    if t.is_empty() {
        return format!("<w:p>{ppr}</w:p>");
    }
    format!(
        r#"<w:p>{ppr}<w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
        escapar(t)
    )
}

/// Un documento nuevo (`vacio`, `carta` o `informe`) como DOCX, en hoja A4.
pub fn nuevo_docx(plantilla: &str) -> R<Vec<u8>> {
    let cuerpo: String = match plantilla {
        "vacio" => parrafo(None, ""),
        "carta" => [
            "[Lugar], [fecha]",
            "",
            "[Nombre del destinatario]",
            "[Cargo y organización]",
            "[Dirección]",
            "",
            "Estimado/a [nombre]:",
            "",
            "[Escribe aquí el cuerpo de la carta.]",
            "",
            "Saludos cordiales,",
            "",
            "[Tu nombre]",
        ]
        .iter()
        .map(|t| parrafo(None, t))
        .collect(),
        "informe" => [
            (Some("Title"), "Título del informe"),
            (Some("Heading1"), "Resumen"),
            (None, "[Escribe aquí la conclusión en pocas líneas.]"),
            (Some("Heading1"), "Desarrollo"),
            (None, "[Escribe aquí el detalle.]"),
            (Some("Heading1"), "Próximos pasos"),
            (None, "[Lista aquí lo que sigue.]"),
        ]
        .iter()
        .map(|(e, t)| parrafo(*e, t))
        .collect(),
        _ => return Err("Plantilla de documento desconocida.".into()),
    };
    armar_docx(&cuerpo)
}

/// Un DOCX en hoja A4 con ese cuerpo (párrafos ya armados) y los estilos de las plantillas.
pub(crate) fn armar_docx(cuerpo: &str) -> R<Vec<u8>> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{NS_W}"><w:body>{cuerpo}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1417" w:right="1701" w:bottom="1417" w:left="1701" w:header="708" w:footer="708" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    paquete(vec![
        ("[Content_Types].xml", tipos(&[("/word/document.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"), ("/word/styles.xml", "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml")])),
        ("_rels/.rels", rels("word/document.xml")),
        ("word/document.xml", doc),
        ("word/_rels/document.xml.rels", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{NS_REL}"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#)),
        ("word/styles.xml", ESTILOS_DOC.replace("\"NS\"", &format!("\"{NS_W}\""))),
    ]).a_bytes()
}

