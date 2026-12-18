//! Libros XLSX (lectura): hojas y celdas dispersas, con cadenas compartidas, fórmulas (como texto, sin calcular) y errores. La escritura está en `escribir_hoja`.
//! Nunca se abre un vínculo externo ni se ejecuta nada del archivo.
use crate::paquete::{xml_seguro, Paquete, Tipo};
use crate::R;
use std::collections::BTreeMap;

const NS_S: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Tope de celdas leídas por libro (memoria acotada); si se supera, se avisa en `truncado`.
pub const MAX_CELDAS: usize = 2_000_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Valor {
    Vacio,
    Num(f64),
    Texto(String),
    Bool(bool),
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Celda {
    pub valor: Valor,
    /// Fórmula tal como está en el archivo (sin el «=»), si la celda es una fórmula.
    pub formula: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Hoja {
    pub nombre: String,
    /// (fila, columna), ambas desde 0.
    pub celdas: BTreeMap<(u32, u32), Celda>,
}

impl Hoja {
    pub fn celda(&self, fila: u32, col: u32) -> Option<&Celda> {
        self.celdas.get(&(fila, col))
    }
    /// (filas, columnas) que ocupan los datos.
    pub fn dimensiones(&self) -> (u32, u32) {
        self.celdas
            .keys()
            .fold((0, 0), |(f, c), (rf, rc)| (f.max(rf + 1), c.max(rc + 1)))
    }
}

#[derive(Clone, Debug)]
pub struct Libro {
    pub hojas: Vec<Hoja>,
    pub truncado: bool,
}

/// «B3» → (fila 2, columna 1). Solo mayúsculas A–Z y números desde 1.
pub fn referencia(r: &str) -> Option<(u32, u32)> {
    let letras = r.bytes().take_while(u8::is_ascii_uppercase).count();
    let (l, n) = r.split_at(letras);
    if l.is_empty() || l.len() > 3 || n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let col = l.bytes().fold(0u32, |a, b| a * 26 + (b - b'A' + 1) as u32) - 1;
    let fila: u32 = n.parse().ok().filter(|f| (1..=1_048_576).contains(f))?;
    (col < 16_384).then_some((fila - 1, col))
}

fn es_s(n: &roxmltree::Node, local: &str) -> bool {
    n.is_element() && n.tag_name().name() == local && n.tag_name().namespace() == Some(NS_S)
}

fn texto_rico(si: &roxmltree::Node) -> String {
    // <t> directo o varios <r><t>…</t></r> (formato mixto); se ignoran los fonéticos (<rPh>).
    let mut s = String::new();
    for n in si.descendants().filter(|n| es_s(n, "t")) {
        if n.ancestors().any(|a| es_s(&a, "rPh")) {
            continue;
        }
        s.extend(
            n.children()
                .filter(|c| c.is_text())
                .filter_map(|c| c.text()),
        );
    }
    s
}

fn parsear<'a>(p: &'a Paquete, nombre: &str) -> R<Option<(String, &'a str)>> {
    let Some(parte) = p.parte(nombre) else {
        return Ok(None);
    };
    let t = xml_seguro(&parte.datos)?;
    Ok(Some((nombre.to_string(), t)))
}

/// Fin (índice del `>`) de la etiqueta que empieza en `desde`, sin contar los `>` que estén entre comillas.
pub(crate) fn fin_de_etiqueta(t: &str, desde: usize) -> Option<usize> {
    let mut comilla: Option<u8> = None;
    for (i, b) in t.as_bytes().iter().enumerate().skip(desde) {
        match (comilla, *b) {
            (Some(c), x) if x == c => comilla = None,
            (None, b'"' | b'\'') => comilla = Some(*b),
            (None, b'>') => return Some(i),
            _ => {}
        }
    }
    None
}

/// La hoja SIN el contenido de `<sheetData>` (que es lo que pesa: 35 MB de XML en una hoja de 600.000 celdas) y ese contenido aparte. Lo que solo
/// mira o edita otras partes de la hoja (paneles, anchos, formato condicional) analiza la versión reducida, que es chica, y después reinserta el contenido
/// con `juntar_datos`. Si la hoja no tiene la estructura esperada (o `<sheetData/>` está vacío) devuelve la hoja tal cual y el contenido vacío.
pub(crate) fn separar_datos(xml: &str) -> (String, String) {
    let entera = || (xml.to_string(), String::new());
    let Some(a) = xml.match_indices("<sheetData").map(|(i, _)| i).find(|&i| {
        matches!(
            xml.as_bytes().get(i + 10),
            Some(b'>' | b'/' | b' ' | b'\t' | b'\n' | b'\r')
        )
    }) else {
        return entera();
    };
    let Some(fin) = fin_de_etiqueta(xml, a) else {
        return entera();
    };
    if xml[..fin].ends_with('/') {
        return entera();
    }
    let Some(c) = xml[fin..].find("</sheetData>") else {
        return entera();
    };
    let b = fin + c + "</sheetData>".len();
    (
        format!("{}<sheetData/>{}", &xml[..a], &xml[b..]),
        xml[a..b].to_string(),
    )
}

/// Deshace `separar_datos` sobre el texto ya editado.
pub(crate) fn juntar_datos(reducido: &str, datos: &str) -> String {
    if datos.is_empty() {
        reducido.to_string()
    } else {
        reducido.replacen("<sheetData/>", datos, 1)
    }
}

/// La etiqueta raíz de un XML (con todas sus declaraciones de espacios de nombres), su nombre calificado y dónde termina.
pub(crate) struct Raiz {
    pub etiqueta: String,
    pub qname: String,
    pub fin: usize,
}

pub(crate) fn raiz_de(xml: &str) -> Option<Raiz> {
    // la primera etiqueta que no es declaración, comentario ni instrucción
    let mut i = 0;
    let a = loop {
        let a = i + xml[i..].find('<')?;
        if xml[a..].starts_with("<?") || xml[a..].starts_with("<!") {
            i = a + 2;
            continue;
        }
        break a;
    };
    let fin = fin_de_etiqueta(xml, a)?;
    let etiqueta = xml[a..=fin].to_string();
    let qname = etiqueta[1..]
        .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .next()
        .unwrap_or("")
        .to_string();
    Some(Raiz {
        etiqueta,
        qname,
        fin,
    })
}

impl Raiz {
    /// Un trozo de la hoja (p. ej. una fila) como documento completo, con los mismos espacios de nombres.
    pub(crate) fn mini(&self, trozo: &str) -> String {
        format!("{}{}</{}>", self.etiqueta, trozo, self.qname)
    }
}

/// Llama a `f` con cada elemento `nombre` (de los que no se anidan: `row`, `si`) de un XML grande, SIN armar el árbol de todo el documento: cada elemento
/// se analiza como un mini-documento que trae la etiqueta raíz original (así conserva los espacios de nombres). La memoria es la de una fila, no la de
/// la hoja entera: con el árbol completo, una hoja de 600.000 celdas (35 MB de XML) no cabía en los 512 MiB del ayudante. `f` recibe el nodo, el texto
/// del documento en el que está (para cortar con las posiciones del nodo) y el desfase que convierte esas posiciones en las del XML original; devuelve
/// `false` para parar. Con `completo` (o si la estructura no es la esperada) se analiza el documento entero y se recorren sus elementos, que da lo mismo.
pub(crate) fn por_elementos(
    xml: &str,
    nombre: &str,
    completo: bool,
    mut f: impl FnMut(&roxmltree::Node, &str, isize) -> R<bool>,
) -> R<()> {
    let entero = |f: &mut dyn FnMut(&roxmltree::Node, &str, isize) -> R<bool>| -> R<()> {
        let d = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
        for n in d.descendants().filter(|n| es_s(n, nombre)) {
            if !f(&n, xml, 0)? {
                break;
            }
        }
        Ok(())
    };
    if completo {
        return entero(&mut f);
    }
    let Some(raiz) = raiz_de(xml) else {
        return entero(&mut f);
    };
    if xml[..raiz.fin].ends_with('/') {
        return Ok(());
    } // raíz vacía
    let q = match raiz.qname.split_once(':') {
        Some((pref, _)) => format!("{pref}:{nombre}"),
        None => nombre.to_string(),
    };
    let (abre, cierra) = (format!("<{q}"), format!("</{q}>"));
    let mut pos = raiz.fin + 1;
    while let Some(m) = xml[pos..].find(&abre) {
        let a = pos + m;
        let tras = xml.as_bytes().get(a + abre.len()).copied();
        if !matches!(tras, Some(b' ' | b'>' | b'/' | b'\t' | b'\n' | b'\r')) {
            pos = a + abre.len();
            continue;
        } // otro elemento con el mismo comienzo
        let Some(fin) = fin_de_etiqueta(xml, a) else {
            return entero(&mut f);
        };
        let fin_elemento = if xml[..fin].ends_with('/') {
            fin
        } else {
            let Some(c) = xml[fin..].find(&cierra) else {
                return entero(&mut f);
            };
            fin + c + cierra.len() - 1
        };
        let mini = raiz.mini(&xml[a..=fin_elemento]);
        let d = roxmltree::Document::parse(&mini).map_err(|e| e.to_string())?;
        if let Some(n) = d.root_element().children().find(|n| es_s(n, nombre)) {
            // el elemento empieza tras la etiqueta raíz en el mini-documento y en `a` en el original
            if !f(&n, &mini, a as isize - raiz.etiqueta.len() as isize)? {
                return Ok(());
            }
        }
        pos = fin_elemento + 1;
    }
    Ok(())
}

/// Hojas del libro en su orden, con la parte del paquete que guarda sus celdas (las que no se pueden resolver se omiten).
pub(crate) fn rutas_de_hojas(p: &Paquete) -> R<Vec<(String, String)>> {
    let (_, wb_xml) = parsear(p, "xl/workbook.xml")?.ok_or("Falta xl/workbook.xml.")?;
    let wb = roxmltree::Document::parse(wb_xml)
        .map_err(|e| format!("xl/workbook.xml no es válido: {e}"))?;
    // relaciones: id → destino (relativo a xl/)
    let mut destinos = std::collections::HashMap::new();
    if let Some((_, t)) = parsear(p, "xl/_rels/workbook.xml.rels")? {
        let d = roxmltree::Document::parse(t).map_err(|e| e.to_string())?;
        for r in d.descendants().filter(|n| n.has_tag_name("Relationship")) {
            if let (Some(id), Some(dest)) = (r.attribute("Id"), r.attribute("Target")) {
                if r.attribute("TargetMode") != Some("External") {
                    destinos.insert(id.to_string(), dest.to_string());
                }
            }
        }
    }
    let mut v = Vec::new();
    for h in wb.descendants().filter(|n| es_s(n, "sheet")) {
        let nombre = h.attribute("name").unwrap_or("Hoja").to_string();
        let Some(id) = h.attribute((NS_R, "id")).or_else(|| h.attribute("id")) else {
            continue;
        };
        let Some(dest) = destinos.get(id) else {
            continue;
        };
        v.push((
            nombre,
            if let Some(abs) = dest.strip_prefix('/') {
                abs.to_string()
            } else {
                format!("xl/{dest}")
            },
        ));
    }
    Ok(v)
}

/// «B3» ← (fila 2, columna 1).
pub fn a1(fila: u32, col: u32) -> String {
    format!("{}{}", crate::formula::letras_de(col), fila + 1)
}

impl Libro {
    pub fn abrir(p: &Paquete) -> R<Libro> {
        Libro::abrir_con(p, false)
    }

    /// `completo`: arma el árbol de cada parte entera (solo lo usan las pruebas, como referencia de lo que debe dar el recorrido por elementos).
    pub(crate) fn abrir_con(p: &Paquete, completo: bool) -> R<Libro> {
        if p.tipo() != Some(Tipo::Xlsx) {
            return Err("No es una hoja de cálculo (XLSX).".into());
        }
        let mut compartidas: Vec<String> = Vec::new();
        if let Some((_, t)) = parsear(p, "xl/sharedStrings.xml")? {
            por_elementos(t, "si", completo, |si, _, _| {
                compartidas.push(texto_rico(si));
                Ok(true)
            })
            .map_err(|e| format!("sharedStrings no es válido: {e}"))?;
        }
        let (mut hojas, mut total, mut truncado) = (Vec::new(), 0usize, false);
        for (nombre, ruta) in rutas_de_hojas(p)? {
            let mut celdas = BTreeMap::new();
            let mut maestras: std::collections::HashMap<String, ((u32, u32), String)> =
                Default::default();
            if let Some((_, t)) = parsear(p, &ruta)? {
                por_elementos(t, "row", completo, |fila, _, _| {
                    for c in fila.descendants().filter(|n| es_s(n, "c")) {
                        let Some(pos) = c.attribute("r").and_then(referencia) else {
                            continue;
                        };
                        if total >= MAX_CELDAS {
                            truncado = true;
                            return Ok(false);
                        }
                        let hijo = |l: &str| c.children().find(|n| es_s(n, l));
                        let crudo = hijo("v").and_then(|v| v.text()).unwrap_or("");
                        let valor = match c.attribute("t").unwrap_or("n") {
                            "s" => crudo
                                .parse::<usize>()
                                .ok()
                                .and_then(|i| compartidas.get(i))
                                .map_or(Valor::Vacio, |s| Valor::Texto(s.clone())),
                            "str" => Valor::Texto(crudo.to_string()),
                            "inlineStr" => {
                                Valor::Texto(hijo("is").map(|n| texto_rico(&n)).unwrap_or_default())
                            }
                            "b" => Valor::Bool(crudo == "1"),
                            "e" => Valor::Error(crudo.to_string()),
                            _ => {
                                if crudo.is_empty() {
                                    Valor::Vacio
                                } else {
                                    crudo.parse::<f64>().map_or_else(
                                        |_| Valor::Texto(crudo.to_string()),
                                        Valor::Num,
                                    )
                                }
                            }
                        };
                        // Fórmulas compartidas: la maestra trae el texto y las hijas solo el `si`; cada hija es la maestra movida a su lugar.
                        let formula = match hijo("f") {
                            Some(f) if f.attribute("t") == Some("shared") => {
                                let si = f.attribute("si").unwrap_or("").to_string();
                                match f.text().filter(|t| !t.is_empty()) {
                                    Some(t) => {
                                        maestras.insert(si, (pos, t.to_string()));
                                        Some(t.to_string())
                                    }
                                    None => maestras.get(&si).and_then(|(mp, t)| {
                                        crate::formula::analizar(t).ok().map(|e| {
                                            e.desplazar(
                                                pos.0 as i64 - mp.0 as i64,
                                                pos.1 as i64 - mp.1 as i64,
                                            )
                                            .texto()
                                        })
                                    }),
                                }
                            }
                            Some(f) => f.text().filter(|t| !t.is_empty()).map(str::to_string),
                            None => None,
                        };
                        if valor != Valor::Vacio || formula.is_some() {
                            celdas.insert(pos, Celda { valor, formula });
                            total += 1;
                        }
                    }
                    Ok(true)
                })
                .map_err(|e| format!("{ruta} no es válido: {e}"))?;
            }
            hojas.push(Hoja { nombre, celdas });
        }
        if hojas.is_empty() {
            return Err("El libro no tiene hojas.".into());
        }
        Ok(Libro { hojas, truncado })
    }
}

