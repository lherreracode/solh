//! Imágenes de DOCX: en línea (`wp:inline`) o flotantes (`wp:anchor`) con envoltura y posición. Se muestran, se pueden insertar (PNG,
//! JPEG o GIF, con su parte de medios, relación y tipo de contenido), redimensionar, mover, anclar y eliminar. Solo imágenes internas del
//! paquete: nunca se sigue un vínculo externo.
use crate::documento::{es_w, escapar, etiqueta_en, fin_apertura, Documento};
use crate::paquete::{xml_seguro, Paquete};
use crate::R;
use roxmltree::Node;

const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_WP: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
pub const MAX_IMAGEN: usize = 20 * 1024 * 1024;
/// Unidades EMU por píxel CSS (96 dpi).
const EMU_PX: u64 = 9525;

/// Cómo se reparte el texto alrededor de una imagen flotante.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Envoltura {
    Ninguna,
    Cuadrada,
    ArribaAbajo,
}

impl Envoltura {
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Ninguna => "ninguna",
            Self::Cuadrada => "cuadrada",
            Self::ArribaAbajo => "arriba-abajo",
        }
    }
    pub fn de_nombre(s: &str) -> Option<Self> {
        match s {
            "ninguna" => Some(Self::Ninguna),
            "cuadrada" => Some(Self::Cuadrada),
            "arriba-abajo" => Some(Self::ArribaAbajo),
            _ => None,
        }
    }
}

/// Propiedades de anclaje de una imagen flotante. Las posiciones son desplazamientos en píxeles CSS desde el margen y el párrafo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anclaje {
    pub detras: bool,
    pub envoltura: Envoltura,
    pub x: i32,
    pub y: i32,
}

/// Cambio parcial de una imagen: `None` = dejar lo que había.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CambioImagen {
    pub ancho: Option<u32>,
    pub alto: Option<u32>,
    pub flotante: Option<bool>,
    pub detras: Option<bool>,
    pub envoltura: Option<Envoltura>,
    pub x: Option<i32>,
    pub y: Option<i32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InfoImagen {
    /// Nombre de la parte dentro del paquete (`word/media/image1.png`).
    pub parte: String,
    /// Tamaño en píxeles CSS (`wp:extent`); 0 si el documento no lo dice.
    pub ancho: u32,
    pub alto: u32,
    pub texto_alt: String,
    /// `true` si está anclada al párrafo (`wp:anchor`) en vez de ir en la línea de texto (`wp:inline`).
    pub flotante: bool,
    /// `true` si el anclaje va detrás del texto.
    pub detras: bool,
    pub envoltura: Envoltura,
    /// Desplazamiento horizontal y vertical en píxeles CSS (solo para imágenes flotantes).
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug)]
pub struct ImagenNueva {
    pub bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formato {
    Png,
    Jpeg,
    Gif,
}

impl Formato {
    pub fn extension(self) -> &'static str {
        match self {
            Formato::Png => "png",
            Formato::Jpeg => "jpeg",
            Formato::Gif => "gif",
        }
    }
    pub fn mime(self) -> &'static str {
        match self {
            Formato::Png => "image/png",
            Formato::Jpeg => "image/jpeg",
            Formato::Gif => "image/gif",
        }
    }
}

/// Formato y dimensiones (píxeles) leídos de la cabecera. `None` si no es un PNG, JPEG o GIF reconocible.
pub fn sondear(b: &[u8]) -> Option<(Formato, u32, u32)> {
    if b.len() > 24
        && b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A])
        && &b[12..16] == b"IHDR"
    {
        return Some((
            Formato::Png,
            u32::from_be_bytes(b[16..20].try_into().ok()?),
            u32::from_be_bytes(b[20..24].try_into().ok()?),
        ));
    }
    if b.len() > 10 && (b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")) {
        return Some((
            Formato::Gif,
            u16::from_le_bytes([b[6], b[7]]) as u32,
            u16::from_le_bytes([b[8], b[9]]) as u32,
        ));
    }
    if b.len() > 4 && b[0] == 0xFF && b[1] == 0xD8 {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            if m == 0xFF {
                i += 1;
                continue;
            }
            if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                return Some((
                    Formato::Jpeg,
                    u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32,
                    u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32,
                ));
            }
            if m == 0xD8 || m == 0x01 || (0xD0..=0xD7).contains(&m) {
                i += 2;
                continue;
            }
            i += 2 + u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        }
    }
    None
}

fn formato_de_parte(nombre: &str) -> Option<Formato> {
    match nombre.rsplit('.').next()?.to_lowercase().as_str() {
        "png" => Some(Formato::Png),
        "jpg" | "jpeg" => Some(Formato::Jpeg),
        "gif" => Some(Formato::Gif),
        _ => None,
    }
}

/// Relaciones internas del documento: `Id → nombre de parte` (solo destinos dentro del paquete).
fn relaciones(p: &Paquete) -> Vec<(String, String)> {
    let Some(r) = p.parte("word/_rels/document.xml.rels") else {
        return Vec::new();
    };
    let Ok(x) = xml_seguro(&r.datos) else {
        return Vec::new();
    };
    let Ok(d) = roxmltree::Document::parse(x) else {
        return Vec::new();
    };
    d.descendants()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "Relationship"
                && n.attribute("TargetMode") != Some("External")
        })
        .filter_map(|n| {
            let t = n.attribute("Target")?;
            let nombre = match t.strip_prefix('/') {
                Some(a) => a.to_string(),
                None => format!("word/{t}"),
            };
            let id = n.attribute("Id")?.to_string();
            crate::paquete::nombre_valido(&nombre).then_some((id, nombre))
        })
        .collect()
}

fn dibujos<'a>(p: &Node<'a, 'a>) -> Vec<Node<'a, 'a>> {
    p.descendants().filter(|n| es_w(n, "drawing")).collect()
}

fn blip_de(dib: &Node) -> Option<String> {
    dib.descendants()
        .find(|n| {
            n.is_element()
                && n.tag_name().name() == "blip"
                && n.tag_name().namespace() == Some(NS_A)
        })?
        .attribute((NS_R, "embed"))
        .map(String::from)
}

/// El contenedor de dibujo (`wp:inline` o `wp:anchor`) de un `w:drawing`.
fn contenedor<'a>(dib: &Node<'a, 'a>) -> Option<Node<'a, 'a>> {
    dib.children().find(|n| {
        n.is_element()
            && n.tag_name().namespace() == Some(NS_WP)
            && matches!(n.tag_name().name(), "inline" | "anchor")
    })
}

fn hijo_wp<'a>(n: &Node<'a, 'a>, nombre: &str) -> Option<Node<'a, 'a>> {
    n.children()
        .find(|c| c.tag_name().namespace() == Some(NS_WP) && c.tag_name().name() == nombre)
}

/// Imágenes de cada párrafo, en orden de documento, con su anclaje y tamaño.
pub(crate) fn de_parrafos(d: &roxmltree::Document, p: &Paquete) -> Vec<Vec<InfoImagen>> {
    let rels = relaciones(p);
    d.descendants()
        .filter(|n| es_w(n, "p"))
        .map(|par| {
            dibujos(&par)
                .iter()
                .filter_map(|dib| {
                    let id = blip_de(dib)?;
                    let parte = rels.iter().find(|(i, _)| *i == id)?.1.clone();
                    formato_de_parte(&parte)?;
                    p.parte(&parte)?;
                    let ext = dib.descendants().find(|n| {
                        n.is_element()
                            && n.tag_name().name() == "extent"
                            && n.tag_name().namespace() == Some(NS_WP)
                    });
                    let px = |a: &str| {
                        ext.and_then(|e| e.attribute(a)?.parse::<u64>().ok())
                            .map_or(0, |v| (v / EMU_PX).min(20_000) as u32)
                    };
                    let alt = dib
                        .descendants()
                        .find(|n| {
                            n.is_element()
                                && n.tag_name().name() == "docPr"
                                && n.tag_name().namespace() == Some(NS_WP)
                        })
                        .and_then(|e| e.attribute("descr"))
                        .unwrap_or("")
                        .to_string();
                    let ancla = contenedor(dib).filter(|n| n.tag_name().name() == "anchor");
                    let detras = ancla
                        .and_then(|a| a.attribute("behindDoc"))
                        .is_some_and(|v| v == "1" || v == "true");
                    let envoltura = match ancla
                        .and_then(|a| {
                            a.children().find(|c| {
                                c.tag_name().namespace() == Some(NS_WP)
                                    && c.tag_name().name().starts_with("wrap")
                            })
                        })
                        .map(|w| w.tag_name().name())
                    {
                        Some("wrapTopAndBottom") => Envoltura::ArribaAbajo,
                        Some("wrapNone") => Envoltura::Ninguna,
                        None => Envoltura::Cuadrada,
                        _ => Envoltura::Cuadrada,
                    };
                    let offset = |e: &str| {
                        ancla
                            .and_then(|a| hijo_wp(&a, e))
                            .and_then(|n| hijo_wp(&n, "posOffset"))
                            .and_then(|o| o.text()?.trim().parse::<i64>().ok())
                            .map_or(0, |v| (v / EMU_PX as i64).clamp(-20_000, 20_000) as i32)
                    };
                    Some(InfoImagen {
                        parte,
                        ancho: px("cx"),
                        alto: px("cy"),
                        texto_alt: alt,
                        flotante: ancla.is_some(),
                        detras,
                        envoltura,
                        x: offset("positionH"),
                        y: offset("positionV"),
                    })
                })
                .collect()
        })
        .collect()
}

/// Distancias al texto que traía el contenedor original, para no perderlas al cambiar entre `inline` y `anchor`.
fn distancias(n: Option<Node>) -> [String; 4] {
    let d = |k: &str| {
        n.and_then(|x| x.attribute((NS_WP, k)))
            .unwrap_or("0")
            .to_string()
    };
    [d("distT"), d("distB"), d("distL"), d("distR")]
}

/// Etiqueta de apertura del contenedor del dibujo, con sus espacios de nombres.
fn apertura(flotante: bool, dist: &[String; 4], ancla: Option<&Anclaje>) -> String {
    let namespaces = format!("xmlns:wp=\"{NS_WP}\" xmlns:a=\"{NS_A}\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\" xmlns:r=\"{NS_R}\"");
    let [dt, db, dl, dr] = dist;
    if !flotante {
        format!(
            "<wp:inline {namespaces} distT=\"{dt}\" distB=\"{db}\" distL=\"{dl}\" distR=\"{dr}\">"
        )
    } else {
        let a = ancla.expect("una imagen flotante tiene anclaje");
        format!("<wp:anchor {namespaces} distT=\"{dt}\" distB=\"{db}\" distL=\"{dl}\" distR=\"{dr}\" simplePos=\"0\" relativeHeight=\"251658240\" behindDoc=\"{}\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\">", i32::from(a.detras))
    }
}

/// Hijos que solo tiene un anclaje: posición y envoltura. Van justo después de la apertura y antes de `wp:extent`.
fn hijos_anclaje(a: &Anclaje) -> String {
    let wrap = match a.envoltura {
        Envoltura::Ninguna => "<wp:wrapNone/>".to_string(),
        Envoltura::Cuadrada => "<wp:wrapSquare wrapText=\"bothSides\"/>".to_string(),
        Envoltura::ArribaAbajo => "<wp:wrapTopAndBottom/>".to_string(),
    };
    format!("<wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"margin\"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>{}</wp:posOffset></wp:positionV>{wrap}",
        a.x as i64 * EMU_PX as i64, a.y as i64 * EMU_PX as i64)
}

/// Aplica cortes solapados en orden inverso (de atrás hacia adelante) sin tocar el resto del XML.
fn aplicar_cortes(xml: &str, mut cortes: Vec<(std::ops::Range<usize>, String)>) -> R<String> {
    let mut s = xml.to_string();
    cortes.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    for (r, t) in cortes {
        s.replace_range(r, &t);
    }
    roxmltree::Document::parse(&s)
        .map_err(|e| format!("La edición produjo un XML no válido: {e}"))?;
    Ok(s)
}

impl Documento {
    /// Bytes de una imagen del documento. Solo partes a las que el documento apunta y cuyo contenido es de verdad una imagen del formato
    /// que dice su nombre: no se sirve cualquier parte del paquete.
    pub fn imagen(&self, parte: &str) -> R<(Formato, &[u8])> {
        let d = self.parsear();
        let conocidas: Vec<String> = de_parrafos(&d, &self.paquete)
            .into_iter()
            .flatten()
            .map(|i| i.parte)
            .collect();
        if !conocidas.iter().any(|c| c == parte) {
            return Err("Ese documento no tiene esa imagen.".into());
        }
        let datos = &self.paquete.parte(parte).ok_or("Falta la imagen.")?.datos;
        match (sondear(datos), formato_de_parte(parte)) {
            (Some((f, _, _)), Some(g)) if f == g => Ok((f, datos)),
            _ => Err("La imagen no es un PNG, JPEG o GIF válido.".into()),
        }
    }

    fn rel_id_libre(&self) -> u32 {
        relaciones(&self.paquete)
            .iter()
            .filter_map(|(i, _)| i.strip_prefix("rId")?.parse::<u32>().ok())
            .max()
            .map_or(1, |m| m + 1)
    }

    /// Inserta una imagen en un párrafo nuevo, justo después del párrafo `i`. Se achica para caber en el ancho del área de texto si hace falta.
    pub(crate) fn insertar_imagen(
        &mut self,
        i: usize,
        img: &ImagenNueva,
        ancla: Option<&Anclaje>,
    ) -> R<()> {
        if img.bytes.len() > MAX_IMAGEN {
            return Err("La imagen es demasiado grande (máximo 20 MiB).".into());
        }
        let (formato, w, h) =
            sondear(&img.bytes).ok_or("Solo se pueden insertar imágenes PNG, JPEG o GIF.")?;
        if w == 0 || h == 0 || w > 20_000 || h > 20_000 {
            return Err("Las dimensiones de la imagen no son válidas.".into());
        }
        // posición del párrafo y prefijo, antes de tocar nada
        let (pos, pre, id_dib, ancho_max_px) = {
            let d = self.parsear();
            let p = d
                .descendants()
                .filter(|n| es_w(n, "p"))
                .nth(i)
                .ok_or_else(|| format!("No existe el párrafo {i}."))?;
            let pre = etiqueta_en(&self.xml, p.range().start)
                .rsplit_once(':')
                .map(|(a, _)| format!("{a}:"))
                .unwrap_or_default();
            let id = d
                .descendants()
                .filter(|n| n.is_element() && n.tag_name().name() == "docPr")
                .filter_map(|n| n.attribute("id")?.parse::<u32>().ok())
                .max()
                .map_or(1, |m| m + 1);
            (
                p.range().end,
                pre,
                id,
                (crate::tabla::ancho_util(&d) / 15).max(100),
            )
        };
        let (cw, ch) = if w > ancho_max_px {
            (
                ancho_max_px as u64,
                (h as u64 * ancho_max_px as u64 / w as u64).max(1),
            )
        } else {
            (w as u64, h as u64)
        };
        // parte de medios, relación y tipo de contenido
        let mut n = 1;
        let nombre = loop {
            let c = format!("word/media/solh{n}.{}", formato.extension());
            if self.paquete.parte(&c).is_none() {
                break c;
            }
            n += 1;
        };
        let rid = format!("rId{}", self.rel_id_libre());
        self.paquete.agregar(&nombre, img.bytes.clone())?;
        let rel = format!(
            "<Relationship Id=\"{rid}\" Type=\"{NS_R}/image\" Target=\"media/{}\"/>",
            &nombre["word/media/".len()..]
        );
        match self.paquete.parte("word/_rels/document.xml.rels") {
            Some(r) => {
                let x = xml_seguro(&r.datos)?.to_string();
                let nuevo = agregar_a_raiz(&x, "Relationships", &rel)?;
                self.paquete.poner("word/_rels/document.xml.rels", nuevo.into_bytes())?;
            }
            None => self.paquete.agregar("word/_rels/document.xml.rels", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rel}</Relationships>").into_bytes())?,
        }
        let tipos = xml_seguro(
            &self
                .paquete
                .parte("[Content_Types].xml")
                .ok_or("Falta [Content_Types].xml.")?
                .datos,
        )?
        .to_string();
        let ext = formato.extension();
        if !tipos.contains(&format!("Extension=\"{ext}\"")) {
            let nuevo = agregar_a_raiz(
                &tipos,
                "Types",
                &format!(
                    "<Default Extension=\"{ext}\" ContentType=\"{}\"/>",
                    formato.mime()
                ),
            )?;
            self.paquete
                .poner("[Content_Types].xml", nuevo.into_bytes())?;
        }
        let (cx, cy) = (cw * EMU_PX, ch * EMU_PX);
        let nom = escapar(&nombre["word/media/".len()..]);
        let apertura = apertura(
            ancla.is_some(),
            &["0".into(), "0".into(), "0".into(), "0".into()],
            ancla,
        );
        let hijos_ancla = ancla.map(hijos_anclaje).unwrap_or_default();
        let cierre = if ancla.is_some() {
            "</wp:anchor>"
        } else {
            "</wp:inline>"
        };
        let dibujo = format!(
            "<{pre}p><{pre}r><{pre}drawing>{apertura}{hijos_ancla}\
<wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{id_dib}\" name=\"Imagen {id_dib}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:pic><pic:nvPicPr><pic:cNvPr id=\"0\" name=\"{nom}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic>{cierre}</{pre}drawing></{pre}r></{pre}p>");
        let mut nuevo = self.xml.clone();
        nuevo.insert_str(pos, &dibujo);
        roxmltree::Document::parse(&nuevo)
            .map_err(|e| format!("La edición produjo un XML no válido: {e}"))?;
        self.xml = nuevo;
        self.paquete
            .poner("word/document.xml", self.xml.clone().into_bytes())
    }

    /// Quita la imagen número `k` (en orden) del párrafo `i`. La parte de medios queda en el paquete.
    pub(crate) fn eliminar_imagen(&mut self, i: usize, k: usize) -> R<()> {
        let rango = {
            let d = self.parsear();
            let p = d
                .descendants()
                .filter(|n| es_w(n, "p"))
                .nth(i)
                .ok_or_else(|| format!("No existe el párrafo {i}."))?;
            // solo las que se muestran (las mismas que cuenta la interfaz)
            let rels = relaciones(&self.paquete);
            let visibles: Vec<_> = dibujos(&p)
                .into_iter()
                .filter(|dib| {
                    blip_de(dib)
                        .and_then(|id| rels.iter().find(|(r, _)| *r == id))
                        .is_some_and(|(_, n)| {
                            formato_de_parte(n).is_some() && self.paquete.parte(n).is_some()
                        })
                })
                .collect();
            visibles
                .get(k)
                .ok_or("Ese párrafo no tiene esa imagen.")?
                .range()
        };
        let mut nuevo = self.xml.clone();
        nuevo.replace_range(rango, "");
        roxmltree::Document::parse(&nuevo)
            .map_err(|e| format!("La edición produjo un XML no válido: {e}"))?;
        self.xml = nuevo;
        self.paquete
            .poner("word/document.xml", self.xml.clone().into_bytes())
    }

    /// Cambia el tamaño, el anclaje, la envoltura o la posición de la imagen visible número `k` del párrafo `i`.
    /// Lo que no se pide queda como estaba, incluidos los atributos y el contenido que no se entiende.
    pub(crate) fn cambiar_imagen(&mut self, i: usize, k: usize, cambio: &CambioImagen) -> R<()> {
        if *cambio == CambioImagen::default() {
            return Ok(());
        }
        let info = self
            .parrafos_ricos()
            .get(i)
            .and_then(|p| p.imagenes.get(k))
            .cloned()
            .ok_or("Ese párrafo no tiene esa imagen.")?;
        let (ancho, alto) = (
            cambio.ancho.unwrap_or(info.ancho),
            cambio.alto.unwrap_or(info.alto),
        );
        if !(1..=20_000).contains(&ancho) || !(1..=20_000).contains(&alto) {
            return Err("El tamaño de la imagen no es válido.".into());
        }
        let flotante = cambio.flotante.unwrap_or(
            info.flotante
                || cambio.detras.is_some()
                || cambio.envoltura.is_some()
                || cambio.x.is_some()
                || cambio.y.is_some(),
        );
        let ancla = Anclaje {
            detras: cambio.detras.unwrap_or(info.detras),
            envoltura: cambio.envoltura.unwrap_or(info.envoltura),
            x: cambio.x.unwrap_or(info.x).clamp(-20_000, 20_000),
            y: cambio.y.unwrap_or(info.y).clamp(-20_000, 20_000),
        };
        let toca_tamano = cambio.ancho.is_some() || cambio.alto.is_some();
        let toca_anclaje = flotante != info.flotante
            || cambio.detras.is_some()
            || cambio.envoltura.is_some()
            || cambio.x.is_some()
            || cambio.y.is_some();

        let (apertura_rango, cierre_rango, extensiones, viejas_anclas, dist) = {
            let d = self.parsear();
            let p = d
                .descendants()
                .filter(|n| es_w(n, "p"))
                .nth(i)
                .ok_or_else(|| format!("No existe el párrafo {i}."))?;
            let rels = relaciones(&self.paquete);
            let visibles: Vec<_> = dibujos(&p)
                .into_iter()
                .filter(|dib| {
                    blip_de(dib)
                        .and_then(|id| rels.iter().find(|(r, _)| *r == id))
                        .is_some_and(|(_, n)| {
                            formato_de_parte(n).is_some() && self.paquete.parte(n).is_some()
                        })
                })
                .collect();
            let dib = *visibles.get(k).ok_or("Ese párrafo no tiene esa imagen.")?;
            let cont = contenedor(&dib).ok_or("Esa imagen no se puede cambiar.")?;
            let era_anchor = cont.tag_name().name() == "anchor";
            let etiqueta_cierre = if era_anchor {
                "</wp:anchor>"
            } else {
                "</wp:inline>"
            };
            let apertura_fin = fin_apertura(&self.xml, cont.range().start);
            let extensiones: Vec<_> = dib
                .descendants()
                .filter(|n| n.is_element() && matches!(n.tag_name().name(), "extent" | "ext"))
                .filter(|n| {
                    n.tag_name().namespace() == Some(NS_WP)
                        || n.tag_name().namespace() == Some(NS_A)
                })
                .map(|n| n.range())
                .collect();
            let viejas_anclas: Vec<_> = cont
                .children()
                .filter(|n| {
                    let nombre = n.tag_name().name();
                    n.tag_name().namespace() == Some(NS_WP)
                        && (matches!(
                            nombre,
                            "simplePos" | "positionH" | "positionV" | "effectExtent"
                        ) || nombre.starts_with("wrap"))
                })
                .map(|n| n.range())
                .collect();
            (
                cont.range().start..apertura_fin + 1,
                cont.range().end - etiqueta_cierre.len()..cont.range().end,
                extensiones,
                viejas_anclas,
                distancias(Some(cont)),
            )
        };

        let mut cortes: Vec<(std::ops::Range<usize>, String)> = Vec::new();
        if toca_tamano {
            let (cx, cy) = (ancho as u64 * EMU_PX, alto as u64 * EMU_PX);
            for r in extensiones {
                let etiqueta = etiqueta_en(&self.xml, r.start);
                cortes.push((r, format!("<{etiqueta} cx=\"{cx}\" cy=\"{cy}\"/>")));
            }
        }
        if toca_anclaje {
            // se aplica antes que la apertura porque empieza justo después de ella
            let fin = apertura_rango.end;
            let nuevo = if flotante {
                hijos_anclaje(&ancla)
            } else {
                String::new()
            };
            cortes.push((fin..fin, nuevo));
            for r in viejas_anclas {
                cortes.push((r, String::new()));
            }
            cortes.push((apertura_rango, apertura(flotante, &dist, Some(&ancla))));
            cortes.push((
                cierre_rango,
                if flotante {
                    "</wp:anchor>".into()
                } else {
                    "</wp:inline>".into()
                },
            ));
        }
        let nuevo = aplicar_cortes(&self.xml, cortes)?;
        self.xml = nuevo;
        self.paquete
            .poner("word/document.xml", self.xml.clone().into_bytes())
    }
}

fn agregar_a_raiz(xml: &str, etiqueta: &str, trozo: &str) -> R<String> {
    crate::lista::agregar_a_raiz(xml, etiqueta, trozo)
}
