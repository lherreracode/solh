//! Listas de DOCX: cada párrafo apunta (`w:numPr`) a una definición de `numbering.xml`. Aquí se leen esas definiciones para dar a cada
//! párrafo su nivel y su etiqueta («•», «1.», «a.», «ii.»…) y se crean o reutilizan definiciones cuando el usuario activa una lista.
//! No se interpretan `lvlOverride` ni listas que vengan de un estilo de párrafo: solo `numPr` directo.
use crate::documento::{es_w, escapar, etiqueta_en, NS_W};
use crate::paquete::{xml_seguro, Paquete};
use crate::R;

/// Una lista del documento para la interfaz: `(numId, [(formato, texto, inicio); 9])`.
pub type DefinicionLista = (u32, Vec<(String, String, u32)>);
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoLista {
    Vineta,
    Numerada,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InfoLista {
    pub nivel: u8,
    pub tipo: TipoLista,
    pub etiqueta: String,
    /// Lista (`numId`) a la que pertenece.
    pub num: u32,
}

#[derive(Clone, Debug)]
struct Nivel {
    formato: String,
    texto: String,
    inicio: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Numeracion {
    nums: Vec<(u32, u32)>,
    abstractas: Vec<(u32, Vec<Nivel>)>,
}

const REL_NUMERACION: &str = "/numbering";

/// Nombre de la parte de numeración según las relaciones del documento (normalmente `word/numbering.xml`).
fn ruta_numeracion(p: &Paquete) -> Option<String> {
    let rels = p.parte("word/_rels/document.xml.rels")?;
    let d = roxmltree::Document::parse(xml_seguro(&rels.datos).ok()?).ok()?;
    let r = d.descendants().find(|n| {
        n.is_element()
            && n.tag_name().name() == "Relationship"
            && n.attribute("Type")
                .is_some_and(|t| t.ends_with(REL_NUMERACION))
    })?;
    let t = r.attribute("Target")?;
    Some(match t.strip_prefix('/') {
        Some(abs) => abs.to_string(),
        None => format!("word/{t}"),
    })
}

fn val_u32(n: &roxmltree::Node, nombre: &str) -> Option<u32> {
    n.children()
        .find(|c| es_w(c, nombre))?
        .attribute((NS_W, "val"))?
        .parse()
        .ok()
}

impl Numeracion {
    pub fn leer(p: &Paquete) -> Numeracion {
        let Some(ruta) = ruta_numeracion(p) else {
            return Numeracion::default();
        };
        let Some(parte) = p.parte(&ruta) else {
            return Numeracion::default();
        };
        let Ok(x) = xml_seguro(&parte.datos) else {
            return Numeracion::default();
        };
        let Ok(d) = roxmltree::Document::parse(x) else {
            return Numeracion::default();
        };
        let mut n = Numeracion::default();
        for a in d.descendants().filter(|n| es_w(n, "abstractNum")) {
            let Some(id) = a
                .attribute((NS_W, "abstractNumId"))
                .and_then(|v| v.parse().ok())
            else {
                continue;
            };
            let mut niveles = vec![
                Nivel {
                    formato: "decimal".into(),
                    texto: "%1.".into(),
                    inicio: 1
                };
                9
            ];
            for l in a.children().filter(|c| es_w(c, "lvl")) {
                let Some(i) = l
                    .attribute((NS_W, "ilvl"))
                    .and_then(|v| v.parse::<usize>().ok())
                    .filter(|i| *i < 9)
                else {
                    continue;
                };
                niveles[i] = Nivel {
                    formato: l
                        .children()
                        .find(|c| es_w(c, "numFmt"))
                        .and_then(|c| c.attribute((NS_W, "val")))
                        .unwrap_or("decimal")
                        .to_string(),
                    texto: l
                        .children()
                        .find(|c| es_w(c, "lvlText"))
                        .and_then(|c| c.attribute((NS_W, "val")))
                        .unwrap_or("")
                        .to_string(),
                    inicio: val_u32(&l, "start").unwrap_or(1),
                };
            }
            n.abstractas.push((id, niveles));
        }
        for m in d.descendants().filter(|n| es_w(n, "num")) {
            if let (Some(id), Some(a)) = (
                m.attribute((NS_W, "numId")).and_then(|v| v.parse().ok()),
                val_u32(&m, "abstractNumId"),
            ) {
                n.nums.push((id, a));
            }
        }
        n
    }

    fn niveles(&self, num: u32) -> Option<&Vec<Nivel>> {
        let a = self.nums.iter().find(|(i, _)| *i == num)?.1;
        self.abstractas
            .iter()
            .find(|(i, _)| *i == a)
            .map(|(_, v)| v)
    }

    pub fn tipo_de(&self, num: u32) -> Option<TipoLista> {
        let f = &self.niveles(num)?[0].formato;
        match f.as_str() {
            "none" => None,
            "bullet" => Some(TipoLista::Vineta),
            _ => Some(TipoLista::Numerada),
        }
    }

    /// Una definición ya existente de ese tipo, para reutilizarla.
    pub fn num_para(&self, tipo: TipoLista) -> Option<u32> {
        self.nums
            .iter()
            .map(|(i, _)| *i)
            .filter(|i| *i != 0)
            .find(|i| self.tipo_de(*i) == Some(tipo))
    }

    /// Definiciones de cada lista del documento, para que la interfaz recalcule las etiquetas al editar:
    /// `(numId, [(formato, texto, inicio); 9])`, en el orden en que aparecen.
    pub fn definiciones(&self) -> Vec<DefinicionLista> {
        self.nums
            .iter()
            .filter(|(i, _)| *i != 0)
            .filter_map(|(i, _)| {
                Some((
                    *i,
                    self.niveles(*i)?
                        .iter()
                        .map(|n| (n.formato.clone(), n.texto.clone(), n.inicio))
                        .collect(),
                ))
            })
            .collect()
    }

    /// Lista (`numId`) de ese tipo que se reutiliza al activar una lista, o `None` si hay que crearla.
    pub fn reutilizable(&self, tipo: TipoLista) -> Option<u32> {
        self.num_para(tipo)
    }

    fn siguiente_ids(&self) -> (u32, u32) {
        (
            self.abstractas
                .iter()
                .map(|(i, _)| *i)
                .max()
                .map_or(0, |m| m + 1),
            self.nums.iter().map(|(i, _)| *i).max().map_or(1, |m| m + 1),
        )
    }

    /// Etiqueta y nivel de cada párrafo, en orden de documento, llevando la cuenta por lista. `refs[i]` = (numId, nivel) del párrafo `i`.
    pub fn etiquetas(&self, refs: &[Option<(u32, u8)>]) -> Vec<Option<InfoLista>> {
        let mut cuentas: HashMap<u32, [u32; 9]> = HashMap::new();
        refs.iter()
            .map(|r| {
                let (num, lvl) = (*r)?;
                let niveles = self.niveles(num)?;
                let tipo = self.tipo_de(num)?;
                let lvl = (lvl as usize).min(8);
                let c = cuentas.entry(num).or_insert([0; 9]);
                c[lvl] = if c[lvl] == 0 {
                    niveles[lvl].inicio
                } else {
                    c[lvl] + 1
                };
                c[lvl + 1..].fill(0);
                let etiqueta = match tipo {
                    TipoLista::Vineta => ["•", "◦", "▪"][lvl % 3].to_string(),
                    TipoLista::Numerada => {
                        let mut t = niveles[lvl].texto.clone();
                        for k in 0..9 {
                            let marca = format!("%{}", k + 1);
                            if t.contains(&marca) {
                                let v = if c[k] == 0 { niveles[k].inicio } else { c[k] };
                                t = t.replace(&marca, &dar_formato(&niveles[k].formato, v));
                            }
                        }
                        t
                    }
                };
                Some(InfoLista {
                    nivel: lvl as u8,
                    tipo,
                    etiqueta,
                    num,
                })
            })
            .collect()
    }
}

fn romano(mut n: u32) -> String {
    let t = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut s = String::new();
    for (v, r) in t {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

fn letras(n: u32) -> String {
    let (mut n, mut s) = (n.max(1) - 1, Vec::new());
    loop {
        s.push((b'a' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s.iter().rev().collect()
}

fn dar_formato(f: &str, v: u32) -> String {
    match f {
        "lowerLetter" => letras(v),
        "upperLetter" => letras(v).to_uppercase(),
        "lowerRoman" => romano(v),
        "upperRoman" => romano(v).to_uppercase(),
        "decimalZero" => format!("{v:02}"),
        _ => v.to_string(),
    }
}

/// Agrega `trozo` al final del elemento raíz `etiqueta` (`Types`, `Relationships`), también si viene autocerrado (`<Types …/>`).
pub(crate) fn agregar_a_raiz(xml: &str, etiqueta: &str, trozo: &str) -> R<String> {
    let cierre = format!("</{etiqueta}>");
    if let Some(pos) = xml.rfind(&cierre) {
        let mut n = xml.to_string();
        n.insert_str(pos, trozo);
        return Ok(n);
    }
    let t = xml.trim_end();
    let ini = t
        .rfind(&format!("<{etiqueta}"))
        .ok_or_else(|| format!("{etiqueta} mal formado."))?;
    let resto = &t[ini..];
    resto
        .ends_with("/>")
        .then(|| {
            format!(
                "{}{}>{trozo}{cierre}{}",
                &t[..ini],
                resto[..resto.len() - 2].trim_end(),
                &xml[t.len()..]
            )
        })
        .ok_or_else(|| format!("{etiqueta} mal formado."))
}

fn definicion(tipo: TipoLista, pre: &str, abs: u32) -> String {
    let mut niveles = String::new();
    for i in 0..3u32 {
        let (fmt, texto) = match tipo {
            TipoLista::Vineta => ("bullet", ["•", "◦", "▪"][i as usize].to_string()),
            TipoLista::Numerada => (
                ["decimal", "lowerLetter", "lowerRoman"][i as usize],
                format!("%{}.", i + 1),
            ),
        };
        niveles.push_str(&format!(
            "<{pre}lvl {pre}ilvl=\"{i}\"><{pre}start {pre}val=\"1\"/><{pre}numFmt {pre}val=\"{fmt}\"/><{pre}lvlText {pre}val=\"{}\"/><{pre}lvlJc {pre}val=\"left\"/><{pre}pPr><{pre}ind {pre}left=\"{}\" {pre}hanging=\"360\"/></{pre}pPr></{pre}lvl>",
            escapar(&texto), 720 * (i + 1)));
    }
    format!("<{pre}abstractNum {pre}abstractNumId=\"{abs}\"><{pre}multiLevelType {pre}val=\"hybridMultilevel\"/>{niveles}</{pre}abstractNum>")
}

/// Devuelve el `numId` de una lista de ese tipo: reutiliza una del documento o agrega una (creando `numbering.xml`, su relación y su
/// tipo de contenido si el documento no tenía numeración).
pub fn asegurar(p: &mut Paquete, tipo: TipoLista) -> R<u32> {
    let n = Numeracion::leer(p);
    if let Some(id) = n.num_para(tipo) {
        return Ok(id);
    }
    let (abs, num) = n.siguiente_ids();
    match ruta_numeracion(p) {
        Some(ruta) if p.parte(&ruta).is_some() => {
            let xml = xml_seguro(&p.parte(&ruta).unwrap().datos)?.to_string();
            let d = roxmltree::Document::parse(&xml)
                .map_err(|e| format!("{ruta} no es válido: {e}"))?;
            let raiz = d.root_element();
            let pre = etiqueta_en(&xml, raiz.range().start)
                .rsplit_once(':')
                .map(|(a, _)| format!("{a}:"))
                .unwrap_or_default();
            let primera_num = raiz
                .children()
                .find(|c| es_w(c, "num"))
                .map(|c| c.range().start);
            let cierre = xml.rfind("</").ok_or("numbering.xml mal formado.")?;
            let mut nuevo = xml.clone();
            // el esquema pide las `abstractNum` antes que las `num`; la `num` nueva va al final
            nuevo.insert_str(cierre, &format!("<{pre}num {pre}numId=\"{num}\"><{pre}abstractNumId {pre}val=\"{abs}\"/></{pre}num>"));
            let pos = primera_num.unwrap_or(cierre);
            nuevo.insert_str(pos, &definicion(tipo, &pre, abs));
            roxmltree::Document::parse(&nuevo)
                .map_err(|e| format!("La numeración quedó inválida: {e}"))?;
            p.poner(&ruta, nuevo.into_bytes())?;
        }
        _ => {
            let pre = "w:";
            let xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{NS_W}\">{}<w:num w:numId=\"{num}\"><w:abstractNumId w:val=\"{abs}\"/></w:num></w:numbering>", definicion(tipo, pre, abs));
            p.agregar("word/numbering.xml", xml.into_bytes())?;
            // relación del documento
            let rel_tipo =
                "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";
            match p.parte("word/_rels/document.xml.rels") {
                Some(r) => {
                    let x = xml_seguro(&r.datos)?.to_string();
                    let ids: Vec<u32> = roxmltree::Document::parse(&x).map_err(|e| e.to_string())?.descendants()
                        .filter_map(|n| n.attribute("Id")?.strip_prefix("rId")?.parse().ok()).collect();
                    let id = ids.iter().max().map_or(1, |m| m + 1);
                    let nuevo = agregar_a_raiz(&x, "Relationships", &format!("<Relationship Id=\"rId{id}\" Type=\"{rel_tipo}\" Target=\"numbering.xml\"/>"))?;
                    p.poner("word/_rels/document.xml.rels", nuevo.into_bytes())?;
                }
                None => p.agregar("word/_rels/document.xml.rels", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{rel_tipo}\" Target=\"numbering.xml\"/></Relationships>").into_bytes())?,
            }
            // tipo de contenido
            let t = xml_seguro(
                &p.parte("[Content_Types].xml")
                    .ok_or("Falta [Content_Types].xml.")?
                    .datos,
            )?
            .to_string();
            let nuevo = agregar_a_raiz(&t, "Types", "<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>")?;
            p.poner("[Content_Types].xml", nuevo.into_bytes())?;
        }
    }
    Ok(num)
}

