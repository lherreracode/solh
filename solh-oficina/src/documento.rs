//! Documentos DOCX. Se leen los párrafos como texto y se edita un párrafo a la vez **cortando y pegando solo ese tramo del XML**: todo lo
//! demás (estilos, tablas, imágenes, relaciones, partes que no se entienden) conserva sus bytes exactos.
use crate::html::{leer_ppr, val as val_w, Estilos, PP};
use crate::imagen::{de_parrafos, Anclaje, CambioImagen, ImagenNueva, InfoImagen};
use crate::lista::{asegurar, InfoLista, Numeracion, TipoLista};
use crate::paquete::{xml_seguro, Paquete, Tipo};
use crate::tabla::{referencias, OpTabla, RefCelda};
use crate::R;

pub(crate) const NS_W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

#[derive(Debug)]
pub struct Documento {
    pub paquete: Paquete,
    pub(crate) xml: String,
}

pub(crate) fn es_w(n: &roxmltree::Node, local: &str) -> bool {
    n.is_element() && n.tag_name().name() == local && n.tag_name().namespace() == Some(NS_W)
}

/// Texto de un párrafo: el de sus `w:t`, con tabulaciones y saltos de línea.
fn texto_de(p: &roxmltree::Node) -> String {
    let mut s = String::new();
    for n in p
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().namespace() == Some(NS_W))
    {
        match n.tag_name().name() {
            "t" => s.extend(
                n.children()
                    .filter(|c| c.is_text())
                    .filter_map(|c| c.text()),
            ),
            "tab" => s.push('\t'),
            "br" if es_salto_de_texto(&n) => s.push('\n'),
            "cr" => s.push('\n'),
            _ => {}
        }
    }
    s
}

/// Un `w:br` es un salto de línea de texto salvo que sea de página o de columna.
fn es_salto_de_texto(n: &roxmltree::Node) -> bool {
    !matches!(
        n.attribute((NS_W, "type")).or_else(|| n.attribute("type")),
        Some("page") | Some("column")
    )
}

pub(crate) fn escapar(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Nombre calificado (con prefijo) de la etiqueta que empieza en `desde` del texto fuente.
pub(crate) fn etiqueta_en(fuente: &str, desde: usize) -> &str {
    let r = &fuente[desde + 1..];
    let fin = r
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(r.len());
    &r[..fin]
}

/// Trozo de texto con formato. `props` son las demás propiedades de la corrida (fuente, tamaño, color…) como elementos XML tal cual
/// estaban en el documento: la interfaz no las interpreta, solo las lleva consigo para que no se pierdan al editar.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Corrida {
    pub texto: String,
    pub b: bool,
    pub i: bool,
    pub u: bool,
    pub props: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ParrafoRico {
    /// Solo contiene texto con formato: se puede editar con formato. Si tiene imágenes, vínculos, campos o saltos de página,
    /// solo se edita como texto plano (`editar_parrafo`) para no perder nada.
    pub simple: bool,
    pub titulo: Option<u8>,
    /// Se puede unir con el párrafo siguiente (consecutivos en el mismo bloque y ambos simples).
    pub unible: bool,
    /// Si el párrafo es un elemento de lista: nivel, tipo y etiqueta («•», «1.», «a.»…).
    pub lista: Option<InfoLista>,
    /// Celdas de tabla que contienen el párrafo, de afuera hacia adentro (vacío si no está en una tabla).
    pub tabla: Vec<RefCelda>,
    /// Imágenes en línea del párrafo (se muestran antes del texto).
    pub imagenes: Vec<InfoImagen>,
    /// Alineación, sangrías, espaciado e interlineado resueltos (estilo + formato directo), más las propiedades de texto del estilo.
    pub formato: PP,
    pub corridas: Vec<Corrida>,
}

/// Cambio de formato directo de párrafo. Cada campo: `None` = no tocar; `Some(None)` = quitar el valor directo
/// para que vuelva a heredarse del estilo; `Some(Some(v))` = escribir ese valor.
#[derive(Debug, Clone, Default)]
pub struct Formato {
    pub jc: Option<Option<String>>,
    pub izq: Option<Option<f64>>,
    pub der: Option<Option<f64>>,
    pub primera: Option<Option<f64>>,
    pub antes: Option<Option<f64>>,
    pub despues: Option<Option<f64>>,
    /// `(valor, exacto)`: el valor crudo de `w:spacing/@w:line` (veinteavos de punto si exacto, 240avos si auto).
    pub linea: Option<Option<(f64, bool)>>,
}

#[derive(Debug, Clone)]
pub enum Op {
    /// Reemplaza el contenido del párrafo `i`.
    Texto { i: usize, corridas: Vec<Corrida> },
    /// Convierte el párrafo `i` en dos, con el mismo estilo de párrafo.
    Dividir {
        i: usize,
        a: Vec<Corrida>,
        b: Vec<Corrida>,
    },
    /// Reemplaza los párrafos `i` e `i+1` por uno solo con ese contenido.
    Unir { i: usize, corridas: Vec<Corrida> },
    /// Cambia el estilo del párrafo `i`: `None` = Normal; `Some(0)` = Título; `Some(n)` = Encabezado n. Solo toca `w:pPr`.
    Estilo { i: usize, nivel: Option<u8> },
    /// Cambia el formato directo (alineación, sangrías, espaciado, interlineado) del párrafo `i`. Solo toca `w:pPr`.
    Formato { i: usize, formato: Formato },
    /// Activa (tipo y nivel 0–8) o quita (`None`) la lista del párrafo `i`. Solo toca `w:pPr`; puede agregar `numbering.xml`.
    Lista {
        i: usize,
        lista: Option<(TipoLista, u8)>,
    },
    /// Insertar o eliminar tablas, filas y columnas.
    Tabla(OpTabla),
    /// Inserta una imagen en línea en un párrafo nuevo después del párrafo `i`.
    Imagen { i: usize, imagen: ImagenNueva },
    /// Inserta una imagen flotante anclada al párrafo nuevo detrás de `i`.
    ImagenFlotante {
        i: usize,
        imagen: ImagenNueva,
        anclaje: Anclaje,
    },
    /// Quita la imagen `k` (en orden) del párrafo `i`.
    ImagenEliminar { i: usize, k: usize },
    /// Cambia tamaño, flotación, envoltura o posición de la imagen `k` del párrafo `i`.
    ImagenCambiar {
        i: usize,
        k: usize,
        cambio: CambioImagen,
    },
    /// Escribe (`Some`) o quita (`None`) el encabezado (`pie = false`) o el pie (`pie = true`) de la sección.
    Cabecera {
        pie: bool,
        texto: Option<String>,
        pagina: bool,
    },
}

fn es_simple(p: &roxmltree::Node) -> bool {
    p.children().filter(|c| c.is_element()).all(|c| {
        es_w(&c, "pPr")
            || (es_w(&c, "r")
                && c.children().filter(|x| x.is_element()).all(|x| {
                    es_w(&x, "rPr")
                        || es_w(&x, "t")
                        || es_w(&x, "tab")
                        || es_w(&x, "cr")
                        || (es_w(&x, "br") && es_salto_de_texto(&x))
                }))
    })
}

fn comprobar_simple(p: &roxmltree::Node) -> R<()> {
    if es_simple(p) {
        Ok(())
    } else {
        Err("Ese párrafo tiene imágenes, vínculos o campos: por ahora solo se edita como texto plano.".into())
    }
}

/// Posición del `>` que cierra la etiqueta de apertura que empieza en `desde` (respeta las comillas de los atributos).
pub(crate) fn fin_apertura(fuente: &str, desde: usize) -> usize {
    let mut comilla = None;
    for (k, c) in fuente[desde..].char_indices() {
        match (comilla, c) {
            (None, '"') | (None, '\'') => comilla = Some(c),
            (Some(q), c) if c == q => comilla = None,
            (None, '>') => return desde + k,
            _ => {}
        }
    }
    fuente.len()
}

/// Atributos de un elemento `w:` con el prefijo del documento, para poder reescribirlo sin perder los que no se tocan.
fn atributos_de(n: &roxmltree::Node, pre: &str) -> Vec<(String, String)> {
    n.attributes()
        .map(|a| {
            let nombre = if a.namespace() == Some(NS_W) {
                format!("{pre}{}", a.name())
            } else {
                a.name().to_string()
            };
            (nombre, a.value().to_string())
        })
        .collect()
}

/// Pone o quita un atributo de longitud en puntos (veinteavos de punto en el XML).
fn attr_pt(attrs: &mut Vec<(String, String)>, pre: &str, nombre: &str, valor: Option<f64>) {
    let clave = format!("{pre}{nombre}");
    attrs.retain(|(k, _)| k != &clave);
    if let Some(v) = valor {
        attrs.push((clave, format!("{}", (v * 20.0).round() as i64)));
    }
}

/// Pone o quita un atributo con un valor ya dado en las unidades del esquema.
fn attr_valor(attrs: &mut Vec<(String, String)>, pre: &str, nombre: &str, valor: Option<String>) {
    let clave = format!("{pre}{nombre}");
    attrs.retain(|(k, _)| k != &clave);
    if let Some(v) = valor {
        attrs.push((clave, v));
    }
}

/// Elemento `w:` con sus atributos, respetando el prefijo del documento.
fn elemento(pre: &str, nombre: &str, attrs: &[(String, String)]) -> String {
    let a = attrs
        .iter()
        .map(|(k, v)| format!(" {k}=\"{}\"", escapar(v)))
        .collect::<String>();
    format!("<{pre}{nombre}{a}/>")
}

/// Orden de los hijos de `w:pPr` según el esquema. Los desconocidos se dejan justo antes de `rPr`.
fn rango_ppr(n: &str) -> u32 {
    match n {
        "pStyle" => 0,
        "keepNext" => 1,
        "keepLines" => 2,
        "pageBreakBefore" => 3,
        "framePr" => 4,
        "widowControl" => 5,
        "numPr" => 6,
        "suppressLineNumbers" => 7,
        "pBdr" => 8,
        "shd" => 9,
        "tabs" => 10,
        "suppressAutoHyphens" => 11,
        "kinsoku" => 12,
        "wordWrap" => 13,
        "overflowPunct" => 14,
        "topLinePunct" => 15,
        "autoSpaceDE" => 16,
        "autoSpaceDN" => 17,
        "bidi" => 18,
        "adjustRightInd" => 19,
        "snapToGrid" => 20,
        "spacing" => 21,
        "ind" => 22,
        "contextualSpacing" => 23,
        "mirrorIndents" => 24,
        "suppressOverlap" => 25,
        "jc" => 26,
        "textDirection" => 27,
        "textAlignment" => 28,
        "textboxTightWrap" => 29,
        "outlineLvl" => 30,
        "divId" => 31,
        "cnfStyle" => 32,
        "rPr" => 40,
        "sectPr" => 41,
        "pPrChange" => 42,
        _ => 35,
    }
}

/// Orden de los hijos de `w:rPr` según el esquema (Word no siempre tolera otro orden).
fn rango_rpr(nombre: &str) -> u32 {
    const ORDEN: [&str; 38] = [
        "rStyle",
        "rFonts",
        "b",
        "bCs",
        "i",
        "iCs",
        "caps",
        "smallCaps",
        "strike",
        "dstrike",
        "outline",
        "shadow",
        "emboss",
        "imprint",
        "noProof",
        "snapToGrid",
        "vanish",
        "webHidden",
        "color",
        "spacing",
        "w",
        "kern",
        "position",
        "sz",
        "szCs",
        "highlight",
        "u",
        "effect",
        "bdr",
        "shd",
        "fitText",
        "vertAlign",
        "rtl",
        "cs",
        "em",
        "lang",
        "eastAsianLayout",
        "specVanish",
    ];
    ORDEN
        .iter()
        .position(|n| *n == nombre)
        .map_or(100, |p| p as u32)
}

fn contenido_de_corrida(c: &Corrida, pre: &str) -> R<String> {
    if c.texto
        .contains(|x: char| x.is_control() && x != '\t' && x != '\n')
    {
        return Err("El texto tiene caracteres de control que no se pueden guardar.".into());
    }
    let mut s = String::new();
    let mut tramo = String::new();
    let vaciar = |s: &mut String, t: &mut String| {
        if !t.is_empty() {
            s.push_str(&format!(
                "<{pre}t xml:space=\"preserve\">{}</{pre}t>",
                escapar(t)
            ));
            t.clear();
        }
    };
    for ch in c.texto.chars() {
        match ch {
            '\t' => {
                vaciar(&mut s, &mut tramo);
                s.push_str(&format!("<{pre}tab/>"));
            }
            '\n' => {
                vaciar(&mut s, &mut tramo);
                s.push_str(&format!("<{pre}br/>"));
            }
            _ => tramo.push(ch),
        }
    }
    vaciar(&mut s, &mut tramo);
    Ok(s)
}

/// Escribe el párrafo `p` de nuevo con otras corridas: conserva su etiqueta (con atributos) y su `w:pPr` tal cual.
fn construir(fuente: &str, p: &roxmltree::Node, corridas: &[Corrida]) -> R<String> {
    let ini = p.range().start;
    let fin = fin_apertura(fuente, ini);
    let apertura = fuente[ini..fin].trim_end_matches('/').trim_end();
    let q = etiqueta_en(fuente, ini);
    let pre = q
        .rsplit_once(':')
        .map(|(a, _)| format!("{a}:"))
        .unwrap_or_default();
    let ppr = p
        .children()
        .find(|c| es_w(c, "pPr"))
        .map(|c| &fuente[c.range()])
        .unwrap_or("");
    let mut salida = format!("{apertura}>{ppr}");
    for c in corridas {
        let contenido = contenido_de_corrida(c, &pre)?;
        if contenido.is_empty() {
            continue;
        }
        let mut props: Vec<(u32, String)> = c
            .props
            .iter()
            .map(|x| {
                let nombre = x
                    .trim_start_matches('<')
                    .split(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
                    .next()
                    .unwrap_or("");
                (
                    rango_rpr(nombre.rsplit(':').next().unwrap_or(nombre)),
                    x.clone(),
                )
            })
            .collect();
        if c.b {
            props.push((rango_rpr("b"), format!("<{pre}b/>")));
        }
        if c.i {
            props.push((rango_rpr("i"), format!("<{pre}i/>")));
        }
        if c.u {
            props.push((rango_rpr("u"), format!("<{pre}u {pre}val=\"single\"/>")));
        }
        props.sort_by_key(|(r, _)| *r); // estable: lo desconocido conserva su orden
        let rpr = if props.is_empty() {
            String::new()
        } else {
            format!(
                "<{pre}rPr>{}</{pre}rPr>",
                props.into_iter().map(|(_, x)| x).collect::<String>()
            )
        };
        salida.push_str(&format!("<{pre}r>{rpr}{contenido}</{pre}r>"));
    }
    salida.push_str(&format!("</{q}>"));
    Ok(salida)
}

impl Documento {
    pub fn abrir(paquete: Paquete) -> R<Documento> {
        if paquete.tipo() != Some(Tipo::Docx) {
            return Err("No es un documento de texto (DOCX).".into());
        }
        let xml = xml_seguro(
            &paquete
                .parte("word/document.xml")
                .ok_or("Falta word/document.xml.")?
                .datos,
        )?
        .to_string();
        roxmltree::Document::parse(&xml)
            .map_err(|e| format!("word/document.xml no es válido: {e}"))?;
        Ok(Documento { paquete, xml })
    }

    pub(crate) fn parsear(&self) -> roxmltree::Document<'_> {
        roxmltree::Document::parse(&self.xml).expect("ya se validó al abrir")
    }

    /// Párrafos del cuerpo en orden de aparición (incluye los de las celdas de las tablas), como texto.
    pub fn parrafos(&self) -> Vec<String> {
        let d = self.parsear();
        d.descendants()
            .filter(|n| es_w(n, "p"))
            .map(|p| texto_de(&p))
            .collect()
    }

    /// Cambia el texto del párrafo `indice`: el nuevo texto va en el primer fragmento de texto del párrafo (con su formato) y los demás
    /// fragmentos quedan vacíos. El resto del documento no se toca.
    pub fn editar_parrafo(&mut self, indice: usize, nuevo: &str) -> R<()> {
        if nuevo.contains(|c: char| c.is_control() && c != '\t') {
            return Err("Un párrafo no admite saltos de línea ni caracteres de control.".into());
        }
        let (rango, texto) = {
            let d = self.parsear();
            let p = d
                .descendants()
                .filter(|n| es_w(n, "p"))
                .nth(indice)
                .ok_or_else(|| format!("No existe el párrafo {indice}."))?;
            let rango = p.range();
            let fuente = &self.xml;
            let textos: Vec<_> = p.descendants().filter(|n| es_w(n, "t")).collect();
            let mut cortes: Vec<(std::ops::Range<usize>, String)> = Vec::new();
            // Lo que el texto del párrafo representa con elementos propios (tabulaciones y saltos de línea) también se reemplaza.
            for n in p
                .descendants()
                .filter(|n| n.is_element() && n.tag_name().namespace() == Some(NS_W))
            {
                let es = match n.tag_name().name() {
                    "tab" | "cr" => true,
                    "br" => es_salto_de_texto(&n),
                    _ => false,
                };
                if es {
                    cortes.push((n.range(), String::new()));
                }
            }
            if let Some(primero) = textos.first() {
                let q = etiqueta_en(fuente, primero.range().start).to_string();
                cortes.push((
                    primero.range(),
                    format!("<{q} xml:space=\"preserve\">{}</{q}>", escapar(nuevo)),
                ));
                for otro in &textos[1..] {
                    let q = etiqueta_en(fuente, otro.range().start).to_string();
                    cortes.push((otro.range(), format!("<{q}/>")));
                }
            } else {
                // Sin texto: se agrega un fragmento al final del párrafo (si el párrafo es `<w:p/>`, se abre).
                let trozo = &fuente[rango.clone()];
                let q = etiqueta_en(fuente, rango.start).to_string();
                let prefijo = q
                    .rsplit_once(':')
                    .map(|(p, _)| format!("{p}:"))
                    .unwrap_or_default();
                let corrida = format!(
                    "<{prefijo}r><{prefijo}t xml:space=\"preserve\">{}</{prefijo}t></{prefijo}r>",
                    escapar(nuevo)
                );
                if trozo.ends_with("/>") && !trozo.contains("</") {
                    cortes.push((
                        rango.clone(),
                        format!("{}>{corrida}</{q}>", trozo[..trozo.len() - 2].trim_end()),
                    ));
                } else {
                    let cierre = rango.start + trozo.rfind("</").ok_or("Párrafo mal formado.")?;
                    cortes.push((cierre..cierre, corrida));
                }
            }
            cortes.sort_by_key(|(r, _)| std::cmp::Reverse(r.start)); // de atrás hacia adelante, para no mover los demás cortes
            let mut salida = fuente[rango.clone()].to_owned();
            for (r, t) in cortes {
                salida.replace_range(r.start - rango.start..r.end - rango.start, &t);
            }
            (rango, salida)
        };
        self.reemplazar_tramo(rango, &texto)
    }

    /// Párrafos con formato: estilo de título y trozos de texto con negrita, cursiva y subrayado.
    pub fn parrafos_ricos(&self) -> Vec<ParrafoRico> {
        let titulos = self.titulos();
        let d = self.parsear();
        let ps: Vec<_> = d.descendants().filter(|n| es_w(n, "p")).collect();
        let refs: Vec<Option<(u32, u8)>> = ps
            .iter()
            .map(|p| {
                let np = p
                    .children()
                    .find(|c| es_w(c, "pPr"))?
                    .children()
                    .find(|c| es_w(c, "numPr"))?;
                let num = np
                    .children()
                    .find(|c| es_w(c, "numId"))?
                    .attribute((NS_W, "val"))?
                    .parse::<u32>()
                    .ok()
                    .filter(|n| *n != 0)?;
                let nivel = np
                    .children()
                    .find(|c| es_w(c, "ilvl"))
                    .and_then(|c| c.attribute((NS_W, "val"))?.parse::<u8>().ok())
                    .unwrap_or(0);
                Some((num, nivel))
            })
            .collect();
        let listas = Numeracion::leer(&self.paquete).etiquetas(&refs);
        let mut tablas = referencias(&d);
        let mut imagenes = de_parrafos(&d, &self.paquete);
        let estilos = Estilos::de(self);
        ps.iter()
            .enumerate()
            .map(|(k, p)| {
                let lista = listas[k].clone();
                let tabla = std::mem::take(&mut tablas[k]);
                let imagenes = std::mem::take(&mut imagenes[k]);
                let formato = {
                    let ppr = p.children().find(|c| es_w(c, "pPr"));
                    let mut f = estilos.resolver(ppr.and_then(|x| val_w(&x, "pStyle")));
                    if let Some(x) = ppr {
                        f.pisar(&leer_ppr(&x));
                    }
                    f
                };
                let unible = es_simple(p)
                    && ps
                        .get(k + 1)
                        .is_some_and(|q| es_simple(q) && p.next_sibling_element() == Some(*q));
                let titulo = p
                    .children()
                    .find(|c| es_w(c, "pPr"))
                    .and_then(|pp| pp.children().find(|c| es_w(c, "pStyle")))
                    .and_then(|e| e.attribute((NS_W, "val")))
                    .and_then(|id| titulos.iter().find(|(i, _)| i == id).map(|(_, n)| *n));
                if !es_simple(p) {
                    return ParrafoRico {
                        simple: false,
                        titulo,
                        unible,
                        lista,
                        tabla,
                        imagenes,
                        formato,
                        corridas: vec![Corrida {
                            texto: texto_de(p),
                            ..Corrida::default()
                        }],
                    };
                }
                let corridas = p
                    .children()
                    .filter(|c| es_w(c, "r"))
                    .filter_map(|r| {
                        let texto = texto_de(&r);
                        if texto.is_empty() {
                            return None;
                        }
                        let pr = r.children().find(|c| es_w(c, "rPr"));
                        let activo = |n: &str| {
                            pr.and_then(|x| x.children().find(|c| es_w(c, n)))
                                .is_some_and(|e| {
                                    !matches!(
                                        e.attribute((NS_W, "val")),
                                        Some("0") | Some("false") | Some("none")
                                    )
                                })
                        };
                        let props = pr
                            .map(|x| {
                                x.children()
                                    .filter(|c| {
                                        c.is_element()
                                            && !(c.tag_name().namespace() == Some(NS_W)
                                                && matches!(c.tag_name().name(), "b" | "i" | "u"))
                                    })
                                    .map(|c| self.xml[c.range()].to_string())
                                    .collect()
                            })
                            .unwrap_or_default();
                        Some(Corrida {
                            texto,
                            b: activo("b"),
                            i: activo("i"),
                            u: activo("u"),
                            props,
                        })
                    })
                    .collect();
                ParrafoRico {
                    simple: true,
                    titulo,
                    unible,
                    lista,
                    tabla,
                    imagenes,
                    formato,
                    corridas,
                }
            })
            .collect()
    }

    /// Definiciones de las listas del documento (para recalcular etiquetas al editar).
    pub fn numeraciones(&self) -> Vec<crate::lista::DefinicionLista> {
        Numeracion::leer(&self.paquete).definiciones()
    }

    /// Niveles de título que el documento define (0 = Título).
    pub fn niveles(&self) -> Vec<u8> {
        let mut v: Vec<u8> = self.titulos().into_iter().map(|(_, n)| n).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Estilos que son títulos: (id, nivel). 0 = «Title», 1..9 = «heading N». Sin `styles.xml`, ninguno.
    fn titulos(&self) -> Vec<(String, u8)> {
        let Some(parte) = self.paquete.parte("word/styles.xml") else {
            return Vec::new();
        };
        let Ok(x) = xml_seguro(&parte.datos) else {
            return Vec::new();
        };
        let Ok(d) = roxmltree::Document::parse(x) else {
            return Vec::new();
        };
        d.descendants()
            .filter(|n| es_w(n, "style"))
            .filter_map(|e| {
                let id = e.attribute((NS_W, "styleId"))?;
                let nombre = e
                    .children()
                    .find(|c| es_w(c, "name"))?
                    .attribute((NS_W, "val"))?
                    .to_lowercase();
                let nivel = if nombre == "title" {
                    0
                } else {
                    nombre
                        .strip_prefix("heading ")?
                        .parse::<u8>()
                        .ok()
                        .filter(|n| (1..=9).contains(n))?
                };
                Some((id.to_string(), nivel))
            })
            .collect()
    }

    /// Aplica una operación de edición. Cada una corta y pega solo los párrafos que toca; el resto conserva sus bytes.
    pub fn aplicar(&mut self, op: &Op) -> R<()> {
        if let Op::Tabla(t) = op {
            return self.operar_tabla(t);
        }
        if let Op::Imagen { i, imagen } = op {
            return self.insertar_imagen(*i, imagen, None);
        }
        if let Op::ImagenFlotante { i, imagen, anclaje } = op {
            return self.insertar_imagen(*i, imagen, Some(anclaje));
        }
        if let Op::ImagenEliminar { i, k } = op {
            return self.eliminar_imagen(*i, *k);
        }
        if let Op::ImagenCambiar { i, k, cambio } = op {
            return self.cambiar_imagen(*i, *k, cambio);
        }
        if let Op::Cabecera { pie, texto, pagina } = op {
            return crate::cabecera::escribir(self, *pie, texto.clone(), *pagina);
        }
        // La numeración se agrega antes (si hace falta) y solo después de comprobar que el párrafo existe.
        let num_id = match op {
            Op::Lista {
                i,
                lista: Some((tipo, _)),
            } => {
                let actual = {
                    let d = self.parsear();
                    let p = d
                        .descendants()
                        .filter(|n| es_w(n, "p"))
                        .nth(*i)
                        .ok_or_else(|| format!("No existe el párrafo {i}."))?;
                    p.children()
                        .find(|c| es_w(c, "pPr"))
                        .and_then(|x| x.children().find(|c| es_w(c, "numPr")))
                        .and_then(|np| {
                            np.children()
                                .find(|c| es_w(c, "numId"))?
                                .attribute((NS_W, "val"))?
                                .parse::<u32>()
                                .ok()
                        })
                };
                // Un párrafo que ya está en una lista de ese tipo se queda en ella (p. ej. al cambiar solo de nivel).
                match actual.filter(|n| Numeracion::leer(&self.paquete).tipo_de(*n) == Some(*tipo))
                {
                    Some(n) => Some(n),
                    None => Some(asegurar(&mut self.paquete, *tipo)?),
                }
            }
            _ => None,
        };
        let (rango, texto) = {
            let d = self.parsear();
            let mut parrafos = d.descendants().filter(|n| es_w(n, "p"));
            let mut en = |i: usize| {
                parrafos
                    .nth(i)
                    .ok_or_else(|| format!("No existe el párrafo {i}."))
            };
            match op {
                Op::Texto { i, corridas } => {
                    let p = en(*i)?;
                    comprobar_simple(&p)?;
                    (p.range(), construir(&self.xml, &p, corridas)?)
                }
                Op::Dividir { i, a, b } => {
                    let p = en(*i)?;
                    comprobar_simple(&p)?;
                    (
                        p.range(),
                        construir(&self.xml, &p, a)? + &construir(&self.xml, &p, b)?,
                    )
                }
                Op::Estilo { i, nivel } => {
                    let p = en(*i)?;
                    let id = match nivel {
                        None => None,
                        Some(n) => Some(
                            self.titulos()
                                .into_iter()
                                .find(|(_, k)| k == n)
                                .map(|(id, _)| id)
                                .ok_or("Este documento no define ese estilo.")?,
                        ),
                    };
                    let nuevo = format!(
                        "<w:pStyle w:val=\"{}\"/>",
                        id.as_deref().map(escapar).unwrap_or_default()
                    );
                    let nuevo = if id.is_some() { nuevo } else { String::new() };
                    let pre = etiqueta_en(&self.xml, p.range().start)
                        .rsplit_once(':')
                        .map(|(a, _)| format!("{a}:"))
                        .unwrap_or_default();
                    let nuevo = nuevo
                        .replace("<w:", &format!("<{pre}"))
                        .replace("w:val", &format!("{pre}val"));
                    match p.children().find(|c| es_w(c, "pPr")) {
                        Some(ppr) => {
                            let r = ppr.range();
                            let trozo = &self.xml[r.clone()];
                            if let Some(ps) = ppr.children().find(|c| es_w(c, "pStyle")) {
                                let pr = ps.range();
                                (pr, nuevo)
                            } else if trozo.ends_with("/>") && !trozo.contains("</") {
                                let q = etiqueta_en(&self.xml, r.start);
                                (
                                    r.clone(),
                                    format!(
                                        "{}>{nuevo}</{q}>",
                                        trozo[..trozo.len() - 2].trim_end()
                                    ),
                                )
                            } else {
                                let fin = fin_apertura(&self.xml, r.start) + 1;
                                (fin..fin, nuevo)
                            }
                        }
                        None => {
                            let r = p.range();
                            let trozo = &self.xml[r.clone()];
                            let q = etiqueta_en(&self.xml, r.start);
                            let envuelto = if nuevo.is_empty() {
                                String::new()
                            } else {
                                format!("<{pre}pPr>{nuevo}</{pre}pPr>")
                            };
                            if trozo.ends_with("/>") && !trozo.contains("</") {
                                (
                                    r.clone(),
                                    format!(
                                        "{}>{envuelto}</{q}>",
                                        trozo[..trozo.len() - 2].trim_end()
                                    ),
                                )
                            } else {
                                let fin = fin_apertura(&self.xml, r.start) + 1;
                                (fin..fin, envuelto)
                            }
                        }
                    }
                }
                Op::Formato { i, formato } => {
                    let p = en(*i)?;
                    let pre = etiqueta_en(&self.xml, p.range().start)
                        .rsplit_once(':')
                        .map(|(a, _)| format!("{a}:"))
                        .unwrap_or_default();
                    let ppr = p.children().find(|c| es_w(c, "pPr"));
                    let hijo =
                        |nombre: &str| ppr.and_then(|x| x.children().find(|c| es_w(c, nombre)));
                    let mut quitar: Vec<&str> = Vec::new();
                    let mut nuevos: Vec<(u32, String)> = Vec::new();

                    if let Some(v) = &formato.jc {
                        quitar.push("jc");
                        if let Some(v) = v {
                            nuevos.push((
                                rango_ppr("jc"),
                                elemento(&pre, "jc", &[(format!("{pre}val"), v.clone())]),
                            ));
                        }
                    }

                    if formato.izq.is_some() || formato.der.is_some() || formato.primera.is_some() {
                        quitar.push("ind");
                        let mut a = hijo("ind")
                            .map(|n| atributos_de(&n, &pre))
                            .unwrap_or_default();
                        match formato.izq {
                            Some(Some(v)) => {
                                attr_pt(&mut a, &pre, "left", Some(v));
                                attr_pt(&mut a, &pre, "start", None);
                            }
                            Some(None) => {
                                attr_pt(&mut a, &pre, "left", None);
                                attr_pt(&mut a, &pre, "start", None);
                            }
                            None => {}
                        }
                        match formato.der {
                            Some(Some(v)) => {
                                attr_pt(&mut a, &pre, "right", Some(v));
                                attr_pt(&mut a, &pre, "end", None);
                            }
                            Some(None) => {
                                attr_pt(&mut a, &pre, "right", None);
                                attr_pt(&mut a, &pre, "end", None);
                            }
                            None => {}
                        }
                        match formato.primera {
                            Some(Some(v)) => {
                                attr_pt(&mut a, &pre, "firstLine", (v >= 0.0).then_some(v));
                                attr_pt(&mut a, &pre, "hanging", (v < 0.0).then_some(-v));
                            }
                            Some(None) => {
                                attr_pt(&mut a, &pre, "firstLine", None);
                                attr_pt(&mut a, &pre, "hanging", None);
                            }
                            None => {}
                        }
                        if !a.is_empty() {
                            nuevos.push((rango_ppr("ind"), elemento(&pre, "ind", &a)));
                        }
                    }

                    if formato.antes.is_some()
                        || formato.despues.is_some()
                        || formato.linea.is_some()
                    {
                        quitar.push("spacing");
                        let mut a = hijo("spacing")
                            .map(|n| atributos_de(&n, &pre))
                            .unwrap_or_default();
                        if let Some(v) = formato.antes {
                            attr_pt(&mut a, &pre, "before", v);
                        }
                        if let Some(v) = formato.despues {
                            attr_pt(&mut a, &pre, "after", v);
                        }
                        match formato.linea {
                            Some(Some((v, exacto))) => {
                                attr_valor(
                                    &mut a,
                                    &pre,
                                    "line",
                                    Some(format!("{}", v.round() as i64)),
                                );
                                attr_valor(
                                    &mut a,
                                    &pre,
                                    "lineRule",
                                    Some(if exacto { "exact" } else { "auto" }.into()),
                                );
                            }
                            Some(None) => {
                                attr_valor(&mut a, &pre, "line", None);
                                attr_valor(&mut a, &pre, "lineRule", None);
                            }
                            None => {}
                        }
                        if !a.is_empty() {
                            nuevos.push((rango_ppr("spacing"), elemento(&pre, "spacing", &a)));
                        }
                    }
                    self.ppr_cambiar(&p, &pre, &quitar, &nuevos)
                }
                Op::Lista { i, lista } => {
                    let p = en(*i)?;
                    let pre = etiqueta_en(&self.xml, p.range().start)
                        .rsplit_once(':')
                        .map(|(a, _)| format!("{a}:"))
                        .unwrap_or_default();
                    let num_pr = match (lista, num_id) {
                        (Some((_, nivel)), Some(n)) if *nivel <= 8 => Some(format!("<{pre}numPr><{pre}ilvl {pre}val=\"{nivel}\"/><{pre}numId {pre}val=\"{n}\"/></{pre}numPr>")),
                        (Some(_), _) => return Err("Nivel de lista no válido.".into()),
                        (None, _) => None,
                    };
                    let nuevos = num_pr
                        .map(|n| vec![(rango_ppr("numPr"), n)])
                        .unwrap_or_default();
                    self.ppr_cambiar(&p, &pre, &["numPr"], &nuevos)
                }
                Op::Tabla(_)
                | Op::Imagen { .. }
                | Op::ImagenFlotante { .. }
                | Op::ImagenEliminar { .. }
                | Op::ImagenCambiar { .. }
                | Op::Cabecera { .. } => unreachable!("se atiende al principio"),
                Op::Unir { i, corridas } => {
                    let p = en(*i)?;
                    let q = parrafos
                        .next()
                        .ok_or_else(|| format!("No existe el párrafo {}.", *i + 1))?;
                    comprobar_simple(&p)?;
                    comprobar_simple(&q)?;
                    if p.next_sibling_element() != Some(q) {
                        return Err("Solo se pueden unir dos párrafos seguidos dentro de la misma celda o del mismo texto. No se puede unir una celda de tabla con el texto de afuera.".into());
                    }
                    (
                        p.range().start..q.range().end,
                        construir(&self.xml, &p, corridas)?,
                    )
                }
            }
        };
        self.reemplazar_tramo(rango, &texto)
    }

    fn reemplazar_tramo(&mut self, rango: std::ops::Range<usize>, texto: &str) -> R<()> {
        let mut nuevo = String::with_capacity(self.xml.len() - rango.len() + texto.len());
        nuevo.push_str(&self.xml[..rango.start]);
        nuevo.push_str(texto);
        nuevo.push_str(&self.xml[rango.end..]);
        roxmltree::Document::parse(&nuevo)
            .map_err(|e| format!("La edición produjo un XML no válido: {e}"))?;
        self.paquete
            .poner("word/document.xml", nuevo.into_bytes())?;
        self.xml.replace_range(rango, texto);
        Ok(())
    }

    /// Reescribe el `w:pPr` del párrafo quitando los hijos nombrados en `quitar` y poniendo `nuevos` (con su rango de esquema)
    /// en la posición correcta; los demás hijos conservan su texto y su orden. Devuelve el tramo del documento a reemplazar.
    fn ppr_cambiar(
        &self,
        p: &roxmltree::Node,
        pre: &str,
        quitar: &[&str],
        nuevos: &[(u32, String)],
    ) -> (std::ops::Range<usize>, String) {
        let fuente = &self.xml;
        let ppr = p.children().find(|c| es_w(c, "pPr"));
        let mut hijos: Vec<(u32, String)> = ppr
            .map(|x| {
                x.children()
                    .filter(|c| c.is_element() && !quitar.iter().any(|n| es_w(c, n)))
                    .map(|c| {
                        (
                            if c.tag_name().namespace() == Some(NS_W) {
                                rango_ppr(c.tag_name().name())
                            } else {
                                35
                            },
                            fuente[c.range()].to_string(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (rango, texto) in nuevos {
            let pos = hijos
                .iter()
                .position(|(r, _)| *r > *rango)
                .unwrap_or(hijos.len());
            hijos.insert(pos, (*rango, texto.clone()));
        }
        let cuerpo: String = hijos.into_iter().map(|(_, x)| x).collect();
        match ppr {
            Some(x) => {
                let r = x.range();
                let ap = &fuente[r.start..=fin_apertura(fuente, r.start)];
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
            None => {
                let r = p.range();
                let trozo = &fuente[r.clone()];
                let envuelto = if cuerpo.is_empty() {
                    String::new()
                } else {
                    format!("<{pre}pPr>{cuerpo}</{pre}pPr>")
                };
                if trozo.ends_with("/>") && !trozo.contains("</") {
                    let q = etiqueta_en(fuente, r.start);
                    (
                        r.clone(),
                        format!("{}>{envuelto}</{q}>", trozo[..trozo.len() - 2].trim_end()),
                    )
                } else {
                    let fin = fin_apertura(fuente, r.start) + 1;
                    (fin..fin, envuelto)
                }
            }
        }
    }

    pub fn a_bytes(&self) -> R<Vec<u8>> {
        self.paquete.a_bytes()
    }
}

