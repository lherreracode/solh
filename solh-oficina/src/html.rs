//! DOCX → HTML con CSS de página, para imprimir a PDF con Chromium (`--print-to-pdf`). Se apoya en el mismo modelo que usa el editor
//! (formato, listas, tablas, imágenes) y agrega lo que solo importa al imprimir: tamaño y márgenes del archivo, alineación, sangrías,
//! interlineado, saltos de página y números de página. Las imágenes van incrustadas (data:), así que el HTML no necesita servidor.
//! No se ejecuta ni se carga nada del documento; los vínculos externos no se siguen.
use crate::documento::{es_w, Documento, ParrafoRico, NS_W};
use crate::fuentes;
use crate::lista::TipoLista;
use crate::paquete::xml_seguro;
use crate::tabla::ancho_util;
use crate::R;
use roxmltree::Node;
use std::collections::HashMap;
use std::fmt::Write;

fn esc(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for t in b.chunks(3) {
        let n = (t[0] as u32) << 16
            | (*t.get(1).unwrap_or(&0) as u32) << 8
            | *t.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= t.len() {
                s.push(T[(n >> (18 - 6 * k)) as usize & 63] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

pub(crate) fn val<'a>(n: &Node<'a, 'a>, nombre: &str) -> Option<&'a str> {
    n.children()
        .find(|c| es_w(c, nombre))?
        .attribute((NS_W, "val"))
}

fn twips(n: Option<&Node>, attr: &str) -> Option<f64> {
    n?.attribute((NS_W, attr))?.parse::<f64>().ok()
}

/// Fuente, tamaño y color de una corrida a partir de sus propiedades (`w:rPr` como texto). Solo valores seguros.
fn estilo_de(props: &[String]) -> String {
    let mut css = String::new();
    for x in props {
        let envuelto = format!("<r xmlns:w=\"{NS_W}\">{x}</r>");
        let Ok(d) = roxmltree::Document::parse(&envuelto) else {
            continue;
        };
        let Some(e) = d.root_element().first_element_child() else {
            continue;
        };
        match e.tag_name().name() {
            "strike" if !matches!(e.attribute((NS_W, "val")), Some("false" | "off" | "0")) => {
                css.push_str("text-decoration:line-through;")
            }
            "vertAlign" => match e.attribute((NS_W, "val")) {
                Some("subscript") => css.push_str("vertical-align:sub;font-size:smaller;"),
                Some("superscript") => css.push_str("vertical-align:super;font-size:smaller;"),
                _ => {}
            },
            "highlight" => {
                let color = match e.attribute((NS_W, "val")) {
                    Some("green") => "lime",
                    Some("darkYellow") => "olive",
                    Some("darkMagenta") => "purple",
                    Some("darkCyan") => "teal",
                    Some("lightGray") => "silver",
                    Some("darkGray") => "gray",
                    Some(
                        v @ ("yellow" | "cyan" | "magenta" | "blue" | "red" | "darkBlue"
                        | "darkGreen" | "darkRed" | "black" | "white"),
                    ) => v,
                    _ => continue,
                };
                let _ = write!(css, "background-color:{color};");
            }
            "rFonts" => {
                if let Some(f) = e.attribute((NS_W, "ascii")).filter(|f| {
                    !f.is_empty()
                        && f.len() <= 60
                        && f.chars()
                            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
                }) {
                    let _ = write!(css, "font-family:{};", fuentes::pila(f));
                }
            }
            "sz" => {
                if let Some(v) = e
                    .attribute((NS_W, "val"))
                    .and_then(|v| v.parse::<u32>().ok())
                    .filter(|v| (2..=400).contains(v))
                {
                    let _ = write!(css, "font-size:{}pt;", v as f64 / 2.0);
                }
            }
            "color" => {
                if let Some(c) = e
                    .attribute((NS_W, "val"))
                    .filter(|c| c.len() == 6 && c.chars().all(|x| x.is_ascii_hexdigit()))
                {
                    let _ = write!(css, "color:#{c};");
                }
            }
            _ => {}
        }
    }
    css
}

/// Propiedades de párrafo que importan al imprimir, más las de texto (como pares CSS) que trae un estilo.
/// Formato de un párrafo ya resuelto (estilo + formato directo). Las longitudes están en puntos.
#[derive(Default, Clone, Debug, PartialEq)]
pub struct PP {
    pub antes: Option<f64>,
    pub despues: Option<f64>,
    /// (valor, exacta): en veinteavos de punto si es exacta o mínima; en 240avos de la altura de línea si es automática.
    pub linea: Option<(f64, bool)>,
    pub jc: Option<String>,
    pub izq: Option<f64>,
    pub der: Option<f64>,
    pub primera: Option<f64>,
    pub texto: Vec<(String, String)>,
}

impl PP {
    /// Lo que define `otro` pisa lo que había.
    pub(crate) fn pisar(&mut self, otro: &PP) {
        macro_rules! t {
            ($c:ident) => {
                if otro.$c.is_some() {
                    self.$c = otro.$c.clone();
                }
            };
        }
        t!(antes);
        t!(despues);
        t!(linea);
        t!(jc);
        t!(izq);
        t!(der);
        t!(primera);
        for (k, v) in &otro.texto {
            match self.texto.iter_mut().find(|(c, _)| c == k) {
                Some(e) => e.1 = v.clone(),
                None => self.texto.push((k.clone(), v.clone())),
            }
        }
    }
}

pub(crate) fn leer_ppr(ppr: &Node) -> PP {
    let mut p = PP {
        jc: val(ppr, "jc").map(String::from),
        ..Default::default()
    };
    if let Some(sp) = ppr.children().find(|c| es_w(c, "spacing")) {
        p.antes = twips(Some(&sp), "before").map(|v| v / 20.0);
        p.despues = twips(Some(&sp), "after").map(|v| v / 20.0);
        p.linea = twips(Some(&sp), "line").map(|l| {
            (
                l,
                matches!(
                    sp.attribute((NS_W, "lineRule")),
                    Some("exact") | Some("atLeast")
                ),
            )
        });
    }
    if let Some(ind) = ppr.children().find(|c| es_w(c, "ind")) {
        p.izq = twips(Some(&ind), "left")
            .or(twips(Some(&ind), "start"))
            .map(|v| v / 20.0);
        p.der = twips(Some(&ind), "right")
            .or(twips(Some(&ind), "end"))
            .map(|v| v / 20.0);
        let (f, h) = (twips(Some(&ind), "firstLine"), twips(Some(&ind), "hanging"));
        if f.is_some() || h.is_some() {
            p.primera = Some((f.unwrap_or(0.0) - h.unwrap_or(0.0)) / 20.0);
        }
    }
    p
}

fn activa(r: &Node, n: &str) -> bool {
    r.children().find(|c| es_w(c, n)).is_some_and(|e| {
        !matches!(
            e.attribute((NS_W, "val")),
            Some("0") | Some("false") | Some("none")
        )
    })
}

/// Propiedades de texto de un `w:rPr` (de estilo) como pares CSS.
fn leer_rpr(r: &Node) -> Vec<(String, String)> {
    let mut v = Vec::new();
    if let Some(f) = r
        .children()
        .find(|c| es_w(c, "rFonts"))
        .and_then(|f| f.attribute((NS_W, "ascii")))
        .filter(|f| {
            !f.is_empty()
                && f.len() <= 60
                && f.chars()
                    .all(|c| c.is_alphanumeric() || c == ' ' || c == '-')
        })
    {
        v.push(("font-family".into(), fuentes::pila(f)));
    }
    if let Some(sz) = val(r, "sz")
        .and_then(|x| x.parse::<f64>().ok())
        .filter(|x| (2.0..=400.0).contains(x))
    {
        v.push(("font-size".into(), format!("{}pt", sz / 2.0)));
    }
    if let Some(c) =
        val(r, "color").filter(|c| c.len() == 6 && c.chars().all(|x| x.is_ascii_hexdigit()))
    {
        v.push(("color".into(), format!("#{c}")));
    }
    if r.children().any(|c| es_w(&c, "b")) {
        v.push((
            "font-weight".into(),
            if activa(r, "b") { "700" } else { "400" }.into(),
        ));
    }
    if r.children().any(|c| es_w(&c, "i")) {
        v.push((
            "font-style".into(),
            if activa(r, "i") { "italic" } else { "normal" }.into(),
        ));
    }
    if activa(r, "u") {
        v.push(("text-decoration".into(), "underline".into()));
    }
    v
}

/// Estilos de párrafo del documento, resueltos con su herencia (`basedOn`) y sobre los valores por omisión del documento.
pub(crate) struct Estilos {
    por_omision: PP,
    mapa: HashMap<String, (Option<String>, PP)>,
}

impl Estilos {
    pub(crate) fn de(d: &Documento) -> Estilos {
        let mut e = Estilos {
            por_omision: PP::default(),
            mapa: HashMap::new(),
        };
        let Some(parte) = d.paquete.parte("word/styles.xml") else {
            return e;
        };
        let Ok(x) = xml_seguro(&parte.datos) else {
            return e;
        };
        let Ok(doc) = roxmltree::Document::parse(x) else {
            return e;
        };
        let de_estilo = |n: &Node| {
            let mut p = n
                .children()
                .find(|c| es_w(c, "pPr"))
                .map(|x| leer_ppr(&x))
                .unwrap_or_default();
            p.texto = n
                .children()
                .find(|c| es_w(c, "rPr"))
                .map(|x| leer_rpr(&x))
                .unwrap_or_default();
            p
        };
        if let Some(dd) = doc.descendants().find(|n| es_w(n, "docDefaults")) {
            let mut p = dd
                .children()
                .find(|c| es_w(c, "pPrDefault"))
                .and_then(|c| c.children().find(|x| es_w(x, "pPr")))
                .map(|x| leer_ppr(&x))
                .unwrap_or_default();
            p.texto = dd
                .children()
                .find(|c| es_w(c, "rPrDefault"))
                .and_then(|c| c.children().find(|x| es_w(x, "rPr")))
                .map(|x| leer_rpr(&x))
                .unwrap_or_default();
            e.por_omision = p;
        }
        for st in doc
            .descendants()
            .filter(|n| es_w(n, "style") && n.attribute((NS_W, "type")) == Some("paragraph"))
        {
            let Some(id) = st.attribute((NS_W, "styleId")) else {
                continue;
            };
            e.mapa.insert(
                id.to_string(),
                (val(&st, "basedOn").map(String::from), de_estilo(&st)),
            );
            if st.attribute((NS_W, "default")) == Some("1") {
                e.mapa.insert("".into(), (None, de_estilo(&st)));
            }
        }
        e
    }

    fn cadena(&self, id: &str, prof: u8, p: &mut PP) {
        if prof > 10 {
            return;
        }
        let Some((base, este)) = self.mapa.get(id) else {
            return;
        };
        if let Some(b) = base {
            self.cadena(b, prof + 1, p);
        }
        p.pisar(este);
    }

    /// Valores por omisión + estilo predeterminado + el estilo `id` (con sus bases).
    pub(crate) fn resolver(&self, id: Option<&str>) -> PP {
        let mut p = self.por_omision.clone();
        if let Some((_, normal)) = self.mapa.get("") {
            p.pisar(normal);
        }
        if let Some(id) = id {
            self.cadena(id, 0, &mut p);
        }
        p
    }
}

struct Ctx<'a> {
    doc: &'a Documento,
    ricos: Vec<ParrafoRico>,
    indice: HashMap<roxmltree::NodeId, usize>,
    estilos: Estilos,
}

impl Ctx<'_> {
    fn parrafo(&self, p: &Node, s: &mut String) {
        let Some(&k) = self.indice.get(&p.id()) else {
            return;
        };
        let r = &self.ricos[k];
        let ppr = p.children().find(|c| es_w(c, "pPr"));
        let id_estilo = ppr.and_then(|x| val(&x, "pStyle"));
        let mut pp = self.estilos.resolver(id_estilo);
        if let Some(x) = ppr {
            pp.pisar(&leer_ppr(&x));
        }
        let mut css = String::new();
        let mut clase = match r.titulo {
            Some(0) => "t0".to_string(),
            Some(n) => format!("h{}", n.min(9)),
            None => String::new(),
        };
        match pp.jc.as_deref() {
            Some("center") => css += "text-align:center;",
            Some("right") | Some("end") => css += "text-align:right;",
            Some("both") | Some("distribute") => css += "text-align:justify;",
            _ => {}
        }
        if r.lista.is_none() {
            if let Some(v) = pp.izq.filter(|v| *v != 0.0) {
                let _ = write!(css, "margin-left:{v}pt;");
            }
            if let Some(v) = pp.der.filter(|v| *v != 0.0) {
                let _ = write!(css, "margin-right:{v}pt;");
            }
            if let Some(v) = pp.primera.filter(|v| *v != 0.0) {
                let _ = write!(css, "text-indent:{v}pt;");
            }
        }
        // Word suma el espacio de después de un párrafo y el de antes del siguiente (el margen CSS se fundiría): el de antes va como relleno.
        if let Some(v) = pp.antes.filter(|v| *v > 0.0) {
            let _ = write!(css, "padding-top:{v}pt;");
        }
        let _ = write!(css, "margin-bottom:{}pt;", pp.despues.unwrap_or(0.0));
        match pp.linea {
            Some((l, true)) => {
                let _ = write!(css, "line-height:{}pt;", l / 20.0);
            }
            // «sencillo» (240) es la altura natural de la fuente; otros valores multiplican la altura típica de una línea (~1,15)
            Some((l, false)) if (l - 240.0).abs() > 1.0 => {
                let _ = write!(
                    css,
                    "line-height:{:.3};",
                    (l / 240.0 * 1.15).clamp(0.9, 4.0)
                );
            }
            _ => {}
        }
        for (k, v) in pp.texto.iter().filter(|(k, _)| {
            matches!(
                k.as_str(),
                "font-size"
                    | "font-weight"
                    | "font-style"
                    | "color"
                    | "font-family"
                    | "text-decoration"
            )
        }) {
            let _ = write!(css, "{k}:{v};");
        }
        if ppr.is_some_and(|x| x.children().any(|c| es_w(&c, "pageBreakBefore"))) {
            css += "break-before:page;";
        }
        if p.descendants()
            .any(|n| es_w(&n, "br") && n.attribute((NS_W, "type")) == Some("page"))
        {
            css += "break-before:page;";
        }
        let mut marca = String::new();
        if let Some(l) = &r.lista {
            clase = if clase.is_empty() {
                "li".into()
            } else {
                format!("{clase} li")
            };
            let _ = write!(css, "--n:{};", l.nivel);
            let _ = write!(marca, " data-m=\"{}\"", esc(&l.etiqueta));
            let _ = l.tipo == TipoLista::Vineta;
        }
        let _ = write!(
            s,
            "<p{}{}{}>",
            if clase.is_empty() {
                String::new()
            } else {
                format!(" class=\"{clase}\"")
            },
            if css.is_empty() {
                String::new()
            } else {
                format!(" style=\"{css}\"")
            },
            marca
        );
        for im in &r.imagenes {
            if let Ok((f, bytes)) = self.doc.imagen(&im.parte) {
                let mut dim = if im.ancho > 0 && im.alto > 0 {
                    format!("width:{}px;height:{}px;", im.ancho, im.alto)
                } else {
                    String::new()
                };
                if im.flotante {
                    use crate::imagen::Envoltura;
                    match im.envoltura {
                        Envoltura::Ninguna => {
                            let _ = write!(
                                dim,
                                "float:left;position:relative;left:{}px;top:{}px;z-index:{};",
                                im.x,
                                im.y,
                                if im.detras { -1 } else { 1 }
                            );
                        }
                        Envoltura::Cuadrada => {
                            let _ = write!(
                                dim,
                                "float:left;margin:{}px {}px 0 0;z-index:{};",
                                im.y.max(0),
                                im.x.max(0),
                                if im.detras { -1 } else { 1 }
                            );
                        }
                        Envoltura::ArribaAbajo => {
                            let _ = write!(
                                dim,
                                "display:block;clear:both;margin:{}px 0 0 {}px;",
                                im.y.max(0),
                                im.x.max(0)
                            );
                        }
                    }
                }
                let _ = write!(
                    s,
                    "<img alt=\"{}\" style=\"{dim}max-width:100%\" src=\"data:{};base64,{}\">",
                    esc(&im.texto_alt),
                    f.mime(),
                    base64(bytes)
                );
            }
        }
        for c in &r.corridas {
            if c.texto.is_empty() {
                continue;
            }
            let estilo = estilo_de(&c.props);
            let texto = esc(&c.texto).replace('\n', "<br>");
            let (a, z) = (if c.b { "<b>" } else { "" }, if c.b { "</b>" } else { "" });
            let (ia, iz) = (if c.i { "<i>" } else { "" }, if c.i { "</i>" } else { "" });
            let (ua, uz) = (if c.u { "<u>" } else { "" }, if c.u { "</u>" } else { "" });
            if estilo.is_empty() {
                let _ = write!(s, "{a}{ia}{ua}{texto}{uz}{iz}{z}");
            } else {
                let _ = write!(
                    s,
                    "<span style=\"{estilo}\">{a}{ia}{ua}{texto}{uz}{iz}{z}</span>"
                );
            }
        }
        if r.corridas.iter().all(|c| c.texto.is_empty()) && r.imagenes.is_empty() {
            s.push_str("&nbsp;");
        }
        s.push_str("</p>\n");
    }

    fn bloques(&self, padre: &Node, s: &mut String) {
        for n in padre.children().filter(|c| c.is_element()) {
            if es_w(&n, "p") {
                self.parrafo(&n, s);
            } else if es_w(&n, "tbl") {
                self.tabla(&n, s);
            } else if es_w(&n, "sdt") || es_w(&n, "sdtContent") {
                self.bloques(&n, s);
            }
        }
    }

    fn tabla(&self, t: &Node, s: &mut String) {
        let rejilla: Vec<f64> = t
            .children()
            .find(|c| es_w(c, "tblGrid"))
            .map(|g| {
                g.children()
                    .filter(|c| es_w(c, "gridCol"))
                    .map(|c| {
                        c.attribute((NS_W, "w"))
                            .and_then(|v| v.parse::<f64>().ok())
                            .unwrap_or(0.0)
                            / 20.0
                    })
                    .collect()
            })
            .unwrap_or_default();
        let total: f64 = rejilla.iter().sum();
        let (bordes, somb_tabla) = crate::tabla::estilo_de_tabla(t);
        const LADOS: [&str; 6] = ["top", "left", "bottom", "right", "bottom", "right"];
        let borde = |k: usize| {
            bordes[k].as_ref().map(|(sz, c)| {
                let color = if c == "auto" {
                    "#000".to_string()
                } else {
                    format!("#{c}")
                };
                format!("border-{}:{}pt solid {}", LADOS[k], *sz as f64 / 8.0, color)
            })
        };
        let con_bordes = bordes.iter().any(Option::is_some)
            || t.descendants().any(|n| {
                es_w(&n, "tcBorders")
                    && n.children().any(|b| {
                        b.is_element()
                            && b.attribute((NS_W, "val"))
                                .is_some_and(|v| v != "nil" && v != "none")
                    })
            })
            || t.children()
                .find(|c| es_w(c, "tblPr"))
                .and_then(|p| val(&p, "tblStyle"))
                .is_some_and(|e| {
                    e.to_lowercase().contains("grid") || e.to_lowercase().contains("cuadr")
                });
        let estilo_tabla = if total > 0.0 {
            format!("width:{total}pt;")
        } else {
            String::new()
        };
        let _ = write!(
            s,
            "<table{}>",
            if estilo_tabla.is_empty() {
                String::new()
            } else {
                format!(" style=\"{estilo_tabla}\"")
            }
        );
        if total > 0.0 {
            s.push_str("<colgroup>");
            for w in &rejilla {
                let _ = write!(s, "<col style=\"width:{w}pt\">");
            }
            s.push_str("</colgroup>");
        }
        let filas: Vec<_> = t.children().filter(|c| es_w(c, "tr")).collect();
        for (fi, tr) in filas.iter().enumerate() {
            s.push_str("<tr>");
            let mut gc = 0usize;
            for tc in tr.children().filter(|c| es_w(c, "tc")) {
                let pr = tc.children().find(|c| es_w(c, "tcPr"));
                let ancho = pr
                    .and_then(|p| val(&p, "gridSpan"))
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|n| (1..=63).contains(n))
                    .unwrap_or(1);
                let vm = pr
                    .and_then(|p| p.children().find(|c| es_w(c, "vMerge")))
                    .map(|v| {
                        if v.attribute((NS_W, "val")) == Some("restart") {
                            1
                        } else {
                            2
                        }
                    });
                if vm != Some(2) {
                    let mut alto = 1;
                    if vm == Some(1) {
                        while filas.get(fi + alto).is_some_and(|f| {
                            celda_en(f, gc).is_some_and(|c| {
                                c.children()
                                    .find(|x| es_w(x, "tcPr"))
                                    .and_then(|p| p.children().find(|x| es_w(x, "vMerge")))
                                    .is_some_and(|v| v.attribute((NS_W, "val")) != Some("restart"))
                            })
                        }) {
                            alto += 1;
                        }
                    }
                    let mut est: Vec<String> = Vec::new();
                    if bordes.iter().any(Option::is_some) {
                        est.push("border:0".into());
                        if fi == 0 {
                            if let Some(b) = borde(0) {
                                est.push(b);
                            }
                        }
                        if gc == 0 {
                            if let Some(b) = borde(1) {
                                est.push(b);
                            }
                        }
                        if fi + 1 == filas.len() {
                            if let Some(b) = borde(2) {
                                est.push(b);
                            } else if let Some(b) = borde(4) {
                                est.push(b);
                            }
                        } else if let Some(b) = borde(4) {
                            est.push(b);
                        }
                        if gc + ancho >= rejilla.len() {
                            if let Some(b) = borde(3) {
                                est.push(b);
                            } else if let Some(b) = borde(5) {
                                est.push(b);
                            }
                        } else if let Some(b) = borde(5) {
                            est.push(b);
                        }
                    } else if con_bordes {
                        est.push("border:.5pt solid #000".into());
                    }
                    if let Some(c) = crate::tabla::sombreado_de(&tc).or_else(|| somb_tabla.clone())
                    {
                        if c.len() == 6 && c.bytes().all(|x| x.is_ascii_hexdigit()) {
                            est.push(format!("background-color:#{c}"));
                        }
                    }
                    let atributos = [
                        if ancho > 1 {
                            format!(" colspan=\"{ancho}\"")
                        } else {
                            String::new()
                        },
                        if alto > 1 {
                            format!(" rowspan=\"{alto}\"")
                        } else {
                            String::new()
                        },
                        if est.is_empty() {
                            String::new()
                        } else {
                            format!(" style=\"{}\"", est.join(";"))
                        },
                    ]
                    .concat();
                    let _ = write!(s, "<td{atributos}>");
                    self.bloques(&tc, s);
                    s.push_str("</td>");
                } else {
                    // la celda «continúa» no se dibuja, pero sus párrafos (vacíos) se saltan igual
                }
                gc += ancho;
            }
            s.push_str("</tr>\n");
        }
        s.push_str("</table>\n");
    }
}

/// La celda de la fila `tr` que empieza en la columna `gc` de la rejilla.
fn celda_en<'a>(tr: &Node<'a, 'a>, gc: usize) -> Option<Node<'a, 'a>> {
    let mut at = 0usize;
    for tc in tr.children().filter(|c| es_w(c, "tc")) {
        if at == gc {
            return Some(tc);
        }
        at += tc
            .children()
            .find(|c| es_w(c, "tcPr"))
            .and_then(|p| val(&p, "gridSpan"))
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1);
    }
    None
}

impl Documento {
    /// El documento como una página HTML lista para imprimir (A4 u otro tamaño según el archivo). Con `numerar`, agrega el número de página.
    pub fn a_html(&self, numerar: bool) -> R<String> {
        let d = self.parsear();
        let ps: Vec<_> = d.descendants().filter(|n| es_w(n, "p")).collect();
        let indice = ps.iter().enumerate().map(|(k, p)| (p.id(), k)).collect();
        let ctx = Ctx {
            doc: self,
            ricos: self.parrafos_ricos(),
            indice,
            estilos: Estilos::de(self),
        };
        let b = ctx.estilos.resolver(None);
        let fuente = b
            .texto
            .iter()
            .find(|(k, _)| k == "font-family")
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| fuentes::BASE.into());
        let tam = b
            .texto
            .iter()
            .find(|(k, _)| k == "font-size")
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| "11pt".into());
        // página: última sección del cuerpo
        let sect = d.descendants().rfind(|n| es_w(n, "sectPr"));
        let dim = |e: &str, a: &str| {
            sect.and_then(|s| s.children().find(|c| es_w(c, e)))
                .and_then(|c| c.attribute((NS_W, a))?.parse::<f64>().ok())
        };
        let mm = |t: f64| t * 25.4 / 1440.0;
        let (w, h) = (
            dim("pgSz", "w").filter(|v| *v > 1000.0).unwrap_or(11906.0),
            dim("pgSz", "h").filter(|v| *v > 1000.0).unwrap_or(16838.0),
        );
        let m = |a: &str, por: f64| {
            mm(dim("pgMar", a)
                .filter(|v| *v >= 0.0 && *v < w / 2.0)
                .unwrap_or(por))
        };
        let _ = ancho_util(&d);
        let (ancho_mm, alto_mm) = (mm(w), mm(h));
        let mut s = String::new();
        let _ = write!(s, "<!doctype html>\n<html lang=\"es\"><head><meta charset=\"utf-8\"><meta name=\"solh-papel\" content=\"{ancho_mm:.2} {alto_mm:.2}\"><title>Documento</title><style>\n@page {{ size: {ancho_mm:.2}mm {alto_mm:.2}mm; margin: {:.2}mm {:.2}mm {:.2}mm {:.2}mm; {} }}\n",
            m("top", 1440.0), m("right", 1440.0), m("bottom", 1440.0), m("left", 1440.0),
            if numerar { "@bottom-center { content: counter(page); font: 9pt sans-serif; color: #555; }" } else { "" });
        let _ = write!(s, "html, body {{ margin: 0; padding: 0; }}\nbody {{ font-size: {tam}; font-family: {fuente}; color: #000; -webkit-print-color-adjust: exact; print-color-adjust: exact; }}\n");
        s.push_str("p { position: relative; margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; orphans: 2; widows: 2; }\n");
        s.push_str("p.t0 { font-size: 2em; font-weight: 700; }\np.h1 { font-size: 1.6em; font-weight: 700; break-after: avoid; }\np.h2 { font-size: 1.35em; font-weight: 700; break-after: avoid; }\np.h3, p.h4, p.h5, p.h6, p.h7, p.h8, p.h9 { font-size: 1.15em; font-weight: 700; break-after: avoid; }\n");
        s.push_str("p.li { margin-left: calc(36pt * (var(--n, 0) + 1)); text-indent: -18pt; }\np.li::before { content: attr(data-m); display: inline-block; width: 18pt; text-indent: 0; }\n");
        s.push_str("table { border-collapse: collapse; table-layout: fixed; max-width: 100%; margin: 0 0 6pt; }\ntr { break-inside: avoid; }\ntd { vertical-align: top; padding: 0 5.4pt; }\nimg { vertical-align: bottom; }\n");
        let cab = crate::cabecera::a_html(&self.paquete, false);
        let pie = crate::cabecera::a_html(&self.paquete, true);
        if cab.is_some() || pie.is_some() {
            let (izq, der) = (m("left", 1440.0), m("right", 1440.0));
            s.push_str(".of-num::after { content: counter(page); }\n");
            if cab.is_some() {
                let _ = writeln!(s, ".of-cab {{ position: fixed; top: {}mm; left: {izq:.2}mm; right: {der:.2}mm; font-size: 9pt; color: #333; }}", (m("top", 1440.0) / 2.0).max(2.0));
            }
            if pie.is_some() {
                let _ = writeln!(s, ".of-pie {{ position: fixed; bottom: {}mm; left: {izq:.2}mm; right: {der:.2}mm; font-size: 9pt; color: #333; }}", (m("bottom", 1440.0) / 2.0).max(2.0));
            }
        }
        s.push_str("</style></head><body>\n");
        if let Some(c) = cab {
            let _ = writeln!(s, "<div class=\"of-cab\">{c}</div>");
        }
        if let Some(p) = pie {
            let _ = writeln!(s, "<div class=\"of-pie\">{p}</div>");
        }
        if let Some(body) = d.root_element().children().find(|c| es_w(c, "body")) {
            ctx.bloques(&body, &mut s);
        }
        s.push_str("</body></html>\n");
        Ok(s)
    }
}

