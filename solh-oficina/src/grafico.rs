//! Gráficos básicos de una hoja XLSX (PLAN-OFICINA.md, etapa 2): columnas, barras, líneas y torta a partir de un rango. Se escriben como partes
//! estándar de OOXML (`xl/charts/chartN.xml` + `xl/drawings/drawingN.xml` con sus relaciones y tipos de contenido), así que se abren igual en otras
//! suites. Se pueden listar (para dibujarlos en la pantalla), agregar y quitar; lo demás del libro queda como estaba.
use crate::{
    hoja::{juntar_datos, referencia, rutas_de_hojas, separar_datos, Libro, Valor},
    paquete::{xml_seguro, Paquete},
    R,
};
use roxmltree::{Document, Node};

const NS_HOJA: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_PAQ: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const NS_DIB: &str = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
const NS_GRAF: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const TIPO_GRAFICO: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
const TIPO_DIBUJO: &str = "application/vnd.openxmlformats-officedocument.drawing+xml";
const REL_GRAFICO: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
const REL_DIBUJO: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
/// Colores de las series, los mismos que usa la pantalla.
pub const PALETA: [&str; 8] = [
    "4472C4", "ED7D31", "A5A5A5", "FFC000", "5B9BD5", "70AD47", "264478", "9E480E",
];
/// Gráficos por hoja y series por gráfico que se aceptan.
pub const MAX_GRAFICOS: usize = 50;
pub const MAX_SERIES: usize = 32;
const MAX_PUNTOS: u32 = 5_000;
const EMU_COL: u64 = 609_600;
const EMU_FILA: u64 = 190_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Columnas,
    Barras,
    Lineas,
    Torta,
}

impl Tipo {
    pub fn de(t: &str) -> Option<Tipo> {
        Some(match t {
            "columnas" => Tipo::Columnas,
            "barras" => Tipo::Barras,
            "lineas" => Tipo::Lineas,
            "torta" => Tipo::Torta,
            _ => return None,
        })
    }
    pub fn nombre(self) -> &'static str {
        match self {
            Tipo::Columnas => "columnas",
            Tipo::Barras => "barras",
            Tipo::Lineas => "lineas",
            Tipo::Torta => "torta",
        }
    }
}

/// Un gráfico nuevo. `rango` = (fila0, col0, fila1, col1): si tiene más de una columna, la primera son las categorías y cada una de las demás una
/// serie; con `encabezado` la primera fila trae los nombres. `ancla` = (fila, columna, columnas de ancho, filas de alto).
#[derive(Clone, Debug)]
pub struct Nuevo {
    pub tipo: Tipo,
    pub titulo: String,
    pub rango: (u32, u32, u32, u32),
    pub encabezado: bool,
    pub ancla: (u32, u32, u32, u32),
}

/// Lo que dicen las referencias de una serie: nombre, categorías y valores (`Hoja!$B$2:$B$6`), o un nombre literal.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Serie {
    pub nombre: Option<String>,
    pub nombre_literal: Option<String>,
    pub categorias: Option<String>,
    pub valores: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    /// «columnas», «barras», «lineas», «torta» u «otro» (un tipo que solo se conserva).
    pub tipo: String,
    pub titulo: String,
    pub series: Vec<Serie>,
    /// (fila0, col0, fila1, col1) que cubre en la hoja.
    pub ancla: (u32, u32, u32, u32),
}

fn esc(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn texto_de(p: &Paquete, nombre: &str) -> R<String> {
    Ok(xml_seguro(
        &p.parte(nombre)
            .ok_or_else(|| format!("Falta la parte {nombre}."))?
            .datos,
    )?
    .to_string())
}

/// «xl/worksheets/_rels/sheet1.xml.rels» para «xl/worksheets/sheet1.xml».
fn rels_de(parte: &str) -> String {
    match parte.rsplit_once('/') {
        Some((d, n)) => format!("{d}/_rels/{n}.rels"),
        None => format!("_rels/{parte}.rels"),
    }
}

/// Resuelve un destino relativo a la parte que lo nombra («../drawings/drawing1.xml» desde «xl/worksheets/sheet1.xml»).
fn resolver(desde: &str, destino: &str) -> Option<String> {
    if let Some(abs) = destino.strip_prefix('/') {
        return Some(abs.to_string());
    }
    let mut partes: Vec<&str> = desde.split('/').collect();
    partes.pop();
    for t in destino.split('/') {
        match t {
            "." | "" => {}
            ".." => {
                partes.pop()?;
            }
            x => partes.push(x),
        }
    }
    Some(partes.join("/"))
}

/// `(Id, Tipo, Destino)` de las relaciones de una parte (vacío si no tiene archivo de relaciones).
fn relaciones(p: &Paquete, parte: &str) -> R<Vec<(String, String, String)>> {
    let Some(r) = p.parte(&rels_de(parte)) else {
        return Ok(Vec::new());
    };
    let xml = xml_seguro(&r.datos)?;
    let doc = Document::parse(xml).map_err(|e| format!("Relaciones no válidas: {e}"))?;
    Ok(doc
        .root_element()
        .children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "Relationship"
                && n.attribute("TargetMode") != Some("External")
        })
        .filter_map(|n| {
            Some((
                n.attribute("Id")?.to_string(),
                n.attribute("Type")?.to_string(),
                n.attribute("Target")?.to_string(),
            ))
        })
        .collect())
}

fn id_libre(usados: &[(String, String, String)]) -> String {
    (1..)
        .map(|n| format!("rId{n}"))
        .find(|id| !usados.iter().any(|u| &u.0 == id))
        .unwrap()
}

/// Agrega una relación (crea el archivo si no existe) y devuelve su Id.
fn agregar_relacion(p: &mut Paquete, parte: &str, tipo: &str, destino: &str) -> R<String> {
    let actuales = relaciones(p, parte)?;
    let id = id_libre(&actuales);
    let nueva = format!(
        r#"<Relationship Id="{id}" Type="{tipo}" Target="{}"/>"#,
        esc(destino)
    );
    let nombre = rels_de(parte);
    match p.parte(&nombre) {
        Some(_) => {
            let mut xml = texto_de(p, &nombre)?;
            if let Some(i) = xml.rfind("</Relationships>") { xml.insert_str(i, &nueva); }
            else if xml.trim_end().ends_with("/>") {
                let fin = xml.rfind("/>").unwrap();
                xml.replace_range(fin..fin + 2, &format!(">{nueva}</Relationships>"));
            } else { return Err("Archivo de relaciones no válido.".into()); }
            Document::parse(&xml).map_err(|e| format!("Relaciones no válidas: {e}"))?;
            p.poner(&nombre, xml.into_bytes())?;
        }
        None => p.agregar(&nombre, format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="{NS_PAQ}">{nueva}</Relationships>"#).into_bytes())?,
    }
    Ok(id)
}

fn quitar_relacion(p: &mut Paquete, parte: &str, id: &str) -> R<()> {
    let nombre = rels_de(parte);
    let xml = texto_de(p, &nombre)?;
    let doc = Document::parse(&xml).map_err(|e| format!("Relaciones no válidas: {e}"))?;
    let Some(n) = doc
        .root_element()
        .children()
        .find(|n| n.is_element() && n.attribute("Id") == Some(id))
    else {
        return Ok(());
    };
    let mut nuevo = xml.clone();
    nuevo.replace_range(n.range(), "");
    p.poner(&nombre, nuevo.into_bytes())
}

/// Declara el tipo de contenido de una parte nueva.
fn declarar_tipo(p: &mut Paquete, parte: &str, tipo: &str) -> R<()> {
    let mut xml = texto_de(p, "[Content_Types].xml")?;
    let nuevo = format!(
        r#"<Override PartName="/{}" ContentType="{tipo}"/>"#,
        esc(parte)
    );
    if let Some(i) = xml.rfind("</Types>") {
        xml.insert_str(i, &nuevo);
    } else {
        // raíz vacía («<Types …/>»): se abre y se cierra
        let doc =
            Document::parse(&xml).map_err(|e| format!("[Content_Types].xml no es válido: {e}"))?;
        let r = doc.root_element().range();
        if !xml[r.clone()].ends_with("/>") {
            return Err("[Content_Types].xml no es válido.".into());
        }
        xml.replace_range(r.end - 2..r.end, &format!(">{nuevo}</Types>"));
    }
    Document::parse(&xml).map_err(|e| format!("[Content_Types].xml no es válido: {e}"))?;
    p.poner("[Content_Types].xml", xml.into_bytes())
}

fn olvidar_tipo(p: &mut Paquete, parte: &str) -> R<()> {
    let xml = texto_de(p, "[Content_Types].xml")?;
    let doc = Document::parse(&xml).map_err(|e| e.to_string())?;
    let nombre = format!("/{parte}");
    let Some(n) = doc.root_element().children().find(|n| {
        n.is_element()
            && n.tag_name().name() == "Override"
            && n.attribute("PartName") == Some(&nombre)
    }) else {
        return Ok(());
    };
    let mut nuevo = xml.clone();
    nuevo.replace_range(n.range(), "");
    p.poner("[Content_Types].xml", nuevo.into_bytes())
}

fn nombre_libre(p: &Paquete, plantilla: &str) -> String {
    (1..)
        .map(|n| plantilla.replace('#', &n.to_string()))
        .find(|n| p.parte(n).is_none())
        .unwrap()
}

// ------------------------------------------------------------------ referencias a celdas

/// `Hoja!$B$2:$B$6` (con o sin comillas simples en el nombre) → (hoja, fila0, col0, fila1, col1).
pub fn analizar_ref(r: &str) -> Option<(String, u32, u32, u32, u32)> {
    let r = r.trim().trim_start_matches('(').trim_end_matches(')');
    let (nombre, rango) = r.rsplit_once('!')?;
    let nombre = match nombre.strip_prefix('\'') {
        Some(n) => n.strip_suffix('\'')?.replace("''", "'"),
        None => nombre.to_string(),
    };
    let sin = rango.replace('$', "").to_ascii_uppercase();
    let (a, b) = sin.split_once(':').unwrap_or((&sin, &sin));
    let ((f0, c0), (f1, c1)) = (referencia(a)?, referencia(b)?);
    (f0 <= f1 && c0 <= c1).then_some((nombre, f0, c0, f1, c1))
}

/// Los valores de una referencia, por filas. Una hoja desconocida o un rango enorme es un error.
pub fn valores(libro: &Libro, r: &str) -> R<Vec<Valor>> {
    let (nombre, f0, c0, f1, c1) =
        analizar_ref(r).ok_or_else(|| format!("Referencia no válida: {r}"))?;
    let hoja = libro
        .hojas
        .iter()
        .find(|h| h.nombre == nombre)
        .ok_or_else(|| format!("No existe la hoja «{nombre}»."))?;
    if (f1 - f0 + 1) as u64 * (c1 - c0 + 1) as u64 > MAX_PUNTOS as u64 {
        return Err("El gráfico usa demasiadas celdas.".into());
    }
    let mut v = Vec::new();
    for f in f0..=f1 {
        for c in c0..=c1 {
            v.push(hoja.celda(f, c).map_or(Valor::Vacio, |x| x.valor.clone()));
        }
    }
    Ok(v)
}

fn nombre_de_hoja(n: &str) -> String {
    format!("'{}'", n.replace('\'', "''"))
}

fn rango_abs(hoja: &str, f0: u32, c0: u32, f1: u32, c1: u32) -> String {
    let c = |f: u32, c: u32| format!("${}${}", crate::hoja::a1(0, c).trim_end_matches('1'), f + 1);
    if (f0, c0) == (f1, c1) {
        format!("{}!{}", nombre_de_hoja(hoja), c(f0, c0))
    } else {
        format!("{}!{}:{}", nombre_de_hoja(hoja), c(f0, c0), c(f1, c1))
    }
}

fn texto_valor(v: &Valor) -> Option<String> {
    match v {
        Valor::Vacio => None,
        Valor::Num(n) => Some(n.to_string()),
        Valor::Texto(t) => Some(t.clone()),
        Valor::Bool(b) => Some(if *b { "TRUE" } else { "FALSE" }.into()),
        Valor::Error(e) => Some(e.clone()),
    }
}

fn cache_texto(v: &[Valor]) -> String {
    let pts: String = v
        .iter()
        .enumerate()
        .filter_map(|(i, x)| {
            texto_valor(x).map(|t| format!(r#"<c:pt idx="{i}"><c:v>{}</c:v></c:pt>"#, esc(&t)))
        })
        .collect();
    format!(
        r#"<c:strCache><c:ptCount val="{}"/>{pts}</c:strCache>"#,
        v.len()
    )
}

fn cache_numeros(v: &[Valor]) -> String {
    let pts: String = v
        .iter()
        .enumerate()
        .filter_map(|(i, x)| match x {
            Valor::Num(n) if n.is_finite() => {
                Some(format!(r#"<c:pt idx="{i}"><c:v>{n}</c:v></c:pt>"#))
            }
            _ => None,
        })
        .collect();
    format!(
        r#"<c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="{}"/>{pts}</c:numCache>"#,
        v.len()
    )
}

/// Lo que `listar` devolvería para este gráfico una vez guardado (para mostrarlo en pantalla antes de guardar).
pub fn info_de(n: &Nuevo, hoja: &str) -> R<Info> {
    let (f0, c0, f1, c1) = n.rango;
    if f1 < f0 || c1 < c0 {
        return Err("Rango no válido.".into());
    }
    let primera = f0 + u32::from(n.encabezado);
    if primera > f1 {
        return Err("El rango no tiene datos para graficar.".into());
    }
    if (f1 - f0 + 1) as u64 * (c1 - c0 + 1) as u64 > MAX_PUNTOS as u64 {
        return Err("Son demasiadas celdas para un gráfico.".into());
    }
    let (col_ini, cat) = if c1 > c0 {
        (c0 + 1, Some(rango_abs(hoja, primera, c0, f1, c0)))
    } else {
        (c0, None)
    };
    let total = (c1 - col_ini + 1) as usize;
    if total > MAX_SERIES {
        return Err("Son demasiadas series para un gráfico.".into());
    }
    let series = (0..if n.tipo == Tipo::Torta { 1 } else { total })
        .map(|i| {
            let col = col_ini + i as u32;
            Serie {
                nombre: n.encabezado.then(|| rango_abs(hoja, f0, col, f0, col)),
                nombre_literal: (!n.encabezado).then(|| format!("Serie {}", i + 1)),
                categorias: cat.clone(),
                valores: Some(rango_abs(hoja, primera, col, f1, col)),
            }
        })
        .collect();
    let (fa, ca, w, h) = n.ancla;
    Ok(Info {
        tipo: n.tipo.nombre().into(),
        titulo: n.titulo.clone(),
        series,
        ancla: (fa, ca, fa + h, ca + w),
    })
}

// ------------------------------------------------------------------ escribir

fn xml_grafico(n: &Nuevo, hoja: &str, libro: &Libro) -> R<String> {
    let (f0, c0, f1, c1) = n.rango;
    if f1 < f0 || c1 < c0 {
        return Err("Rango no válido.".into());
    }
    let primera_datos = f0 + u32::from(n.encabezado);
    if primera_datos > f1 {
        return Err("El rango no tiene datos para graficar.".into());
    }
    if (f1 - f0 + 1) as u64 * (c1 - c0 + 1) as u64 > MAX_PUNTOS as u64 {
        return Err("Son demasiadas celdas para un gráfico.".into());
    }
    let con_categorias = c1 > c0;
    let (col_ini, cat) = if con_categorias {
        (c0 + 1, Some(rango_abs(hoja, primera_datos, c0, f1, c0)))
    } else {
        (c0, None)
    };
    let n_series = (c1 - col_ini + 1) as usize;
    if n_series > MAX_SERIES {
        return Err("Son demasiadas series para un gráfico.".into());
    }
    let n_series = if n.tipo == Tipo::Torta { 1 } else { n_series };
    let cats = match &cat {
        Some(r) => Some(valores(libro, r)?),
        None => None,
    };
    let mut series = String::new();
    for i in 0..n_series {
        let col = col_ini + i as u32;
        let vref = rango_abs(hoja, primera_datos, col, f1, col);
        let vals = valores(libro, &vref)?;
        let color = PALETA[i % PALETA.len()];
        let nombre = if n.encabezado {
            let r = rango_abs(hoja, f0, col, f0, col);
            let t = valores(libro, &r)?;
            format!(
                r#"<c:tx><c:strRef><c:f>{}</c:f>{}</c:strRef></c:tx>"#,
                esc(&r),
                cache_texto(&t)
            )
        } else {
            format!(r#"<c:tx><c:v>Serie {}</c:v></c:tx>"#, i + 1)
        };
        let estilo = match n.tipo {
            Tipo::Lineas => format!(r#"<c:spPr><a:ln w="28575" cap="rnd"><a:solidFill><a:srgbClr val="{color}"/></a:solidFill><a:round/></a:ln></c:spPr><c:marker><c:symbol val="circle"/><c:size val="5"/><c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></c:spPr></c:marker>"#),
            Tipo::Torta => (0..vals.len()).map(|k| format!(r#"<c:dPt><c:idx val="{k}"/><c:bubble3D val="0"/><c:spPr><a:solidFill><a:srgbClr val="{}"/></a:solidFill></c:spPr></c:dPt>"#, PALETA[k % PALETA.len()])).collect::<String>(),
            _ => format!(r#"<c:spPr><a:solidFill><a:srgbClr val="{color}"/></a:solidFill></c:spPr><c:invertIfNegative val="0"/>"#),
        };
        let categorias = match (&cat, &cats) {
            (Some(r), Some(c)) => {
                // categorías numéricas o de texto: el caché de texto sirve para ambas
                format!(
                    r#"<c:cat><c:strRef><c:f>{}</c:f>{}</c:strRef></c:cat>"#,
                    esc(r),
                    cache_texto(c)
                )
            }
            _ => String::new(),
        };
        let suave = if n.tipo == Tipo::Lineas {
            r#"<c:smooth val="0"/>"#
        } else {
            ""
        };
        series.push_str(&format!(r#"<c:ser><c:idx val="{i}"/><c:order val="{i}"/>{nombre}{estilo}{categorias}<c:val><c:numRef><c:f>{}</c:f>{}</c:numRef></c:val>{suave}</c:ser>"#, esc(&vref), cache_numeros(&vals)));
    }
    let ejes = r#"<c:axId val="111111111"/><c:axId val="222222222"/>"#;
    let (cuerpo, ejes_xml) = match n.tipo {
        Tipo::Columnas | Tipo::Barras => (
            format!(
                r#"<c:barChart><c:barDir val="{}"/><c:grouping val="clustered"/><c:varyColors val="0"/>{series}<c:gapWidth val="150"/>{ejes}</c:barChart>"#,
                if n.tipo == Tipo::Barras { "bar" } else { "col" }
            ),
            true,
        ),
        Tipo::Lineas => (
            format!(
                r#"<c:lineChart><c:grouping val="standard"/><c:varyColors val="0"/>{series}<c:marker val="1"/>{ejes}</c:lineChart>"#
            ),
            true,
        ),
        Tipo::Torta => (
            format!(
                r#"<c:pieChart><c:varyColors val="1"/>{series}<c:firstSliceAng val="0"/></c:pieChart>"#
            ),
            false,
        ),
    };
    let (pos_cat, pos_val) = if n.tipo == Tipo::Barras {
        ("l", "b")
    } else {
        ("b", "l")
    };
    let ejes_def = if ejes_xml {
        format!(
            r#"<c:catAx><c:axId val="111111111"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="{pos_cat}"/><c:numFmt formatCode="General" sourceLinked="0"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="222222222"/><c:crosses val="autoZero"/><c:auto val="1"/><c:lblAlgn val="ctr"/><c:lblOffset val="100"/><c:noMultiLvlLbl val="0"/></c:catAx><c:valAx><c:axId val="222222222"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="{pos_val}"/><c:majorGridlines><c:spPr><a:ln w="9525"><a:solidFill><a:srgbClr val="D9D9D9"/></a:solidFill></a:ln></c:spPr></c:majorGridlines><c:numFmt formatCode="General" sourceLinked="1"/><c:majorTickMark val="none"/><c:minorTickMark val="none"/><c:tickLblPos val="nextTo"/><c:crossAx val="111111111"/><c:crosses val="autoZero"/><c:crossBetween val="between"/></c:valAx>"#
        )
    } else {
        String::new()
    };
    let titulo = if n.titulo.is_empty() {
        r#"<c:autoTitleDeleted val="1"/>"#.to_string()
    } else {
        format!(
            r#"<c:title><c:tx><c:rich><a:bodyPr/><a:p><a:pPr><a:defRPr sz="1400" b="0"/></a:pPr><a:r><a:rPr lang="es-AR" sz="1400" b="0"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title><c:autoTitleDeleted val="0"/>"#,
            esc(&n.titulo)
        )
    };
    let leyenda = if n_series > 1 || n.tipo == Tipo::Torta {
        r#"<c:legend><c:legendPos val="b"/><c:overlay val="0"/></c:legend>"#
    } else {
        ""
    };
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="{NS_GRAF}" xmlns:a="{NS_A}" xmlns:r="{NS_REL}"><c:roundedCorners val="0"/><c:chart>{titulo}<c:plotArea><c:layout/>{cuerpo}{ejes_def}</c:plotArea>{leyenda}<c:plotVisOnly val="1"/><c:dispBlanksAs val="gap"/></c:chart><c:spPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:ln w="9525"><a:solidFill><a:srgbClr val="D9D9D9"/></a:solidFill></a:ln></c:spPr></c:chartSpace>"#
    ))
}

fn ancla_xml(n: &Nuevo, rid: &str, id: usize) -> String {
    let (f, c, w, h) = n.ancla;
    format!(
        r#"<xdr:twoCellAnchor><xdr:from><xdr:col>{c}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{f}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>{}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="{id}" name="Gráfico {}"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="{NS_GRAF}"><c:chart xmlns:c="{NS_GRAF}" xmlns:r="{NS_REL}" r:id="{rid}"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>"#,
        c + w,
        f + h,
        id - 1
    )
}

/// La parte del dibujo de una hoja, si ya tiene (y el Id de su relación en la hoja).
fn dibujo_de_hoja(p: &Paquete, ruta_hoja: &str, xml: &str) -> R<Option<String>> {
    let doc = Document::parse(xml).map_err(|e| format!("La hoja no es válida: {e}"))?;
    let Some(d) = doc
        .root_element()
        .children()
        .find(|n| n.is_element() && n.has_tag_name((NS_HOJA, "drawing")))
    else {
        return Ok(None);
    };
    let Some(id) = d.attribute((NS_REL, "id")) else {
        return Ok(None);
    };
    let rel = relaciones(p, ruta_hoja)?
        .into_iter()
        .find(|r| r.0 == id)
        .ok_or("La hoja nombra un dibujo que no existe.")?;
    Ok(Some(
        resolver(ruta_hoja, &rel.2).ok_or("Ruta de dibujo no válida.")?,
    ))
}

/// Agrega un gráfico a la hoja `h`. `libro` trae los valores calculados que se guardan en el caché del gráfico.
pub fn agregar(p: &mut Paquete, h: usize, n: &Nuevo, libro: &Libro) -> R<()> {
    let ruta = rutas_de_hojas(p)?
        .get(h)
        .ok_or("Hoja desconocida.")?
        .1
        .clone();
    let hoja = libro
        .hojas
        .get(h)
        .ok_or("Hoja desconocida.")?
        .nombre
        .clone();
    let grafico = xml_grafico(n, &hoja, libro)?;
    let completo =
        xml_seguro(&p.parte(&ruta).ok_or("Falta la parte de la hoja.")?.datos)?.to_string();
    let (xml, datos) = separar_datos(&completo);
    let existente = dibujo_de_hoja(p, &ruta, &xml)?;
    if let Some(d) = &existente {
        if listar_dibujo(p, d)?.len() >= MAX_GRAFICOS {
            return Err("La hoja ya tiene demasiados gráficos.".into());
        }
    }
    let parte_grafico = nombre_libre(p, "xl/charts/chart#.xml");
    p.agregar(&parte_grafico, grafico.into_bytes())?;
    declarar_tipo(p, &parte_grafico, TIPO_GRAFICO)?;
    match existente {
        Some(d) => {
            let rid = agregar_relacion(
                p,
                &d,
                REL_GRAFICO,
                &format!("../charts/{}", parte_grafico.rsplit('/').next().unwrap()),
            )?;
            let mut dx = texto_de(p, &d)?;
            let doc = Document::parse(&dx).map_err(|e| format!("El dibujo no es válido: {e}"))?;
            let raiz = doc.root_element();
            let pref = raiz.lookup_prefix(NS_DIB).map(str::to_string);
            let id = raiz.children().filter(|c| c.is_element()).count() + 2;
            let fin = raiz.range().end;
            let cierre = match &pref {
                Some(x) if !x.is_empty() => format!("</{x}:wsDr>"),
                _ => "</wsDr>".to_string(),
            };
            if pref.as_deref() != Some("xdr") {
                return Err(
                    "El dibujo de la hoja usa una estructura que no se puede ampliar.".into(),
                );
            }
            let pos = dx[..fin].rfind(&cierre).ok_or("El dibujo no es válido.")?;
            dx.insert_str(pos, &ancla_xml(n, &rid, id));
            Document::parse(&dx).map_err(|e| format!("El resultado no es válido: {e}"))?;
            p.poner(&d, dx.into_bytes())?;
        }
        None => {
            let parte_dibujo = nombre_libre(p, "xl/drawings/drawing#.xml");
            p.agregar(&parte_dibujo, format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="{NS_DIB}" xmlns:a="{NS_A}">{}</xdr:wsDr>"#, "").into_bytes())?;
            declarar_tipo(p, &parte_dibujo, TIPO_DIBUJO)?;
            let rid = agregar_relacion(
                p,
                &parte_dibujo,
                REL_GRAFICO,
                &format!("../charts/{}", parte_grafico.rsplit('/').next().unwrap()),
            )?;
            let mut dx = texto_de(p, &parte_dibujo)?;
            let pos = dx.rfind("</xdr:wsDr>").ok_or("El dibujo no es válido.")?;
            dx.insert_str(pos, &ancla_xml(n, &rid, 2));
            p.poner(&parte_dibujo, dx.into_bytes())?;
            let rid_hoja = agregar_relacion(
                p,
                &ruta,
                REL_DIBUJO,
                &format!("../drawings/{}", parte_dibujo.rsplit('/').next().unwrap()),
            )?;
            // el elemento <drawing> va antes de legacyDrawing, tableParts, extLst… (o al final)
            let doc = Document::parse(&xml).map_err(|e| format!("La hoja no es válida: {e}"))?;
            let raiz = doc.root_element();
            if !(raiz.tag_name().namespace() == Some(NS_HOJA)
                && xml[raiz.range()].starts_with("<worksheet"))
            {
                return Err("La hoja usa una estructura que no se puede editar (prefijos de espacio de nombres).".into());
            }
            let siguiente = [
                "legacyDrawing",
                "legacyDrawingHF",
                "drawingHF",
                "picture",
                "oleObjects",
                "controls",
                "webPublishItems",
                "tableParts",
                "extLst",
            ];
            let pos = raiz
                .children()
                .filter(|c| c.is_element() && siguiente.contains(&c.tag_name().name()))
                .map(|c| c.range().start)
                .min()
                .unwrap_or_else(|| xml.rfind("</worksheet>").unwrap_or(xml.len()));
            let mut nuevo = xml.clone();
            nuevo.insert_str(pos, &format!(r#"<drawing r:id="{rid_hoja}"/>"#));
            if raiz.lookup_prefix(NS_REL).is_none() {
                let abre =
                    nuevo.find("<worksheet").ok_or("La hoja no es válida.")? + "<worksheet".len();
                nuevo.insert_str(abre, &format!(r#" xmlns:r="{NS_REL}""#));
            }
            Document::parse(&nuevo).map_err(|e| format!("El resultado no es válido: {e}"))?;
            p.poner(&ruta, juntar_datos(&nuevo, &datos).into_bytes())?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ leer

fn hijo<'a, 'b>(n: Node<'a, 'b>, ns: &str, local: &str) -> Option<Node<'a, 'b>> {
    n.children()
        .find(|c| c.is_element() && c.has_tag_name((ns, local)))
}

fn entero(n: Option<Node>, tope: u32) -> u32 {
    n.and_then(|n| n.text())
        .and_then(|t| t.trim().parse::<u64>().ok())
        .map_or(0, |v| v.min(tope as u64) as u32)
}

/// Texto de un `<c:tx>`: la referencia, o el texto literal.
fn serie_de(s: Node) -> Serie {
    let f = |n: Option<Node>| {
        n.and_then(|x| {
            x.descendants()
                .find(|d| d.is_element() && d.has_tag_name((NS_GRAF, "f")))
        })
        .and_then(|f| f.text())
        .map(|t| t.trim().to_string())
    };
    let tx = hijo(s, NS_GRAF, "tx");
    let literal = tx
        .and_then(|t| hijo(t, NS_GRAF, "v"))
        .and_then(|v| v.text())
        .map(str::to_string);
    Serie {
        nombre: f(tx),
        nombre_literal: literal,
        categorias: f(hijo(s, NS_GRAF, "cat")),
        valores: f(hijo(s, NS_GRAF, "val")),
    }
}

fn info_de_grafico(p: &Paquete, parte: &str, ancla: (u32, u32, u32, u32)) -> R<Info> {
    let xml = texto_de(p, parte)?;
    let doc = Document::parse(&xml).map_err(|e| format!("Gráfico no válido: {e}"))?;
    let chart = hijo(doc.root_element(), NS_GRAF, "chart").ok_or("Gráfico sin contenido.")?;
    let titulo = hijo(chart, NS_GRAF, "title")
        .map(|t| {
            t.descendants()
                .filter(|d| d.is_element() && d.has_tag_name((NS_A, "t")))
                .filter_map(|d| d.text())
                .collect::<String>()
        })
        .unwrap_or_default();
    let area = hijo(chart, NS_GRAF, "plotArea").ok_or("Gráfico sin área de trazado.")?;
    let (mut tipo, mut series) = ("otro".to_string(), Vec::new());
    for g in area
        .children()
        .filter(|c| c.is_element() && c.tag_name().namespace() == Some(NS_GRAF))
    {
        let nombre = g.tag_name().name();
        let t = match nombre {
            "barChart" => {
                if hijo(g, NS_GRAF, "barDir").and_then(|d| d.attribute("val")) == Some("bar") {
                    "barras"
                } else {
                    "columnas"
                }
            }
            "lineChart" => "lineas",
            "pieChart" => "torta",
            _ => continue,
        };
        // solo se dibuja un grupo simple: con varios tipos mezclados queda como «otro»
        if tipo != "otro" {
            tipo = "otro".into();
            series.clear();
            break;
        }
        // apilado o porcentual no se reproduce fielmente: se conserva pero no se dibuja
        let agrupado = hijo(g, NS_GRAF, "grouping").and_then(|x| x.attribute("val"));
        if nombre != "pieChart" && !matches!(agrupado, None | Some("clustered" | "standard")) {
            break;
        }
        tipo = t.to_string();
        series = g
            .children()
            .filter(|c| c.is_element() && c.has_tag_name((NS_GRAF, "ser")))
            .map(serie_de)
            .collect();
    }
    Ok(Info {
        tipo,
        titulo,
        series,
        ancla,
    })
}

fn listar_dibujo(p: &Paquete, d: &str) -> R<Vec<Info>> {
    let xml = texto_de(p, d)?;
    let doc = Document::parse(&xml).map_err(|e| format!("El dibujo no es válido: {e}"))?;
    let rels = relaciones(p, d)?;
    let mut v = Vec::new();
    for a in doc.root_element().children().filter(|c| {
        c.is_element()
            && matches!(
                c.tag_name().name(),
                "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor"
            )
    }) {
        let Some(c) = a
            .descendants()
            .find(|n| n.is_element() && n.has_tag_name((NS_GRAF, "chart")))
        else {
            continue;
        };
        let Some(id) = c.attribute((NS_REL, "id")) else {
            continue;
        };
        let Some(rel) = rels.iter().find(|r| r.0 == id && r.1 == REL_GRAFICO) else {
            continue;
        };
        let Some(parte) = resolver(d, &rel.2) else {
            continue;
        };
        let punto = |n: Option<Node>| {
            n.map(|n| {
                (
                    entero(hijo(n, NS_DIB, "row"), 1_048_575),
                    entero(hijo(n, NS_DIB, "col"), 16_383),
                )
            })
            .unwrap_or((0, 0))
        };
        let (f0, c0) = punto(hijo(a, NS_DIB, "from"));
        let (f1, c1) = match a.tag_name().name() {
            "twoCellAnchor" => punto(hijo(a, NS_DIB, "to")),
            "oneCellAnchor" => match hijo(a, NS_DIB, "ext") {
                Some(e) => {
                    let m = |k: &str, un: u64| {
                        (e.attribute(k)
                            .and_then(|t| t.parse::<u64>().ok())
                            .unwrap_or(un * 8)
                            / un)
                            .clamp(1, 200) as u32
                    };
                    (
                        f0 + m("cy", EMU_FILA).saturating_sub(0),
                        c0 + m("cx", EMU_COL),
                    )
                }
                None => (f0 + 15, c0 + 8),
            },
            _ => (f0 + 15, c0 + 8),
        };
        if p.parte(&parte).is_none() {
            continue;
        }
        v.push(info_de_grafico(
            p,
            &parte,
            (f0, c0, f1.max(f0), c1.max(c0)),
        )?);
    }
    Ok(v)
}

/// Los gráficos de la hoja `h`, en el orden del dibujo.
pub fn listar(p: &Paquete, h: usize) -> R<Vec<Info>> {
    let ruta = rutas_de_hojas(p)?
        .get(h)
        .ok_or("Hoja desconocida.")?
        .1
        .clone();
    let completo =
        xml_seguro(&p.parte(&ruta).ok_or("Falta la parte de la hoja.")?.datos)?.to_string();
    let (xml, _) = separar_datos(&completo);
    match dibujo_de_hoja(p, &ruta, &xml)? {
        Some(d) => listar_dibujo(p, &d),
        None => Ok(Vec::new()),
    }
}

/// Quita el gráfico número `n` (en el orden de `listar`) de la hoja `h`, con su parte y su relación.
pub fn quitar(p: &mut Paquete, h: usize, n: usize) -> R<()> {
    let ruta = rutas_de_hojas(p)?
        .get(h)
        .ok_or("Hoja desconocida.")?
        .1
        .clone();
    let completo =
        xml_seguro(&p.parte(&ruta).ok_or("Falta la parte de la hoja.")?.datos)?.to_string();
    let (xml, _) = separar_datos(&completo);
    let d = dibujo_de_hoja(p, &ruta, &xml)?.ok_or("La hoja no tiene gráficos.")?;
    let dx = texto_de(p, &d)?;
    let doc = Document::parse(&dx).map_err(|e| format!("El dibujo no es válido: {e}"))?;
    let rels = relaciones(p, &d)?;
    let mut vistos = 0;
    for a in doc.root_element().children().filter(|c| {
        c.is_element()
            && matches!(
                c.tag_name().name(),
                "twoCellAnchor" | "oneCellAnchor" | "absoluteAnchor"
            )
    }) {
        let Some(c) = a
            .descendants()
            .find(|x| x.is_element() && x.has_tag_name((NS_GRAF, "chart")))
        else {
            continue;
        };
        let Some(id) = c.attribute((NS_REL, "id")) else {
            continue;
        };
        let Some(rel) = rels.iter().find(|r| r.0 == id && r.1 == REL_GRAFICO) else {
            continue;
        };
        let Some(parte) = resolver(&d, &rel.2) else {
            continue;
        };
        if p.parte(&parte).is_none() {
            continue;
        }
        if vistos != n {
            vistos += 1;
            continue;
        }
        let mut nuevo = dx.clone();
        nuevo.replace_range(a.range(), "");
        Document::parse(&nuevo).map_err(|e| format!("El resultado no es válido: {e}"))?;
        p.poner(&d, nuevo.into_bytes())?;
        quitar_relacion(p, &d, id)?;
        // la parte del gráfico y lo suyo, salvo que otro anclaje la siga usando
        let otras = relaciones(p, &d)?;
        if !otras
            .iter()
            .any(|r| resolver(&d, &r.2).as_deref() == Some(parte.as_str()))
        {
            p.quitar(&rels_de(&parte));
            p.quitar(&parte);
            olvidar_tipo(p, &parte)?;
        }
        return Ok(());
    }
    Err("No existe ese gráfico.".into())
}

