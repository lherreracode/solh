//! ODT (OpenDocument Texto) en Documentos: **primer tramo** de la etapa 3. Abre un ODT, muestra sus párrafos y títulos (también dentro de tablas y listas) y permite editar el
//! **texto** de los párrafos que no tienen formato interno; guardar reescribe solo esos párrafos de `content.xml` y deja todas las demás partes, byte a byte, como estaban.
//!
//! Lo que no se entiende no se destruye: un párrafo con negrita u otro formato dentro (`text:span`), vínculos, marcadores, notas, campos o imágenes **se muestra pero no se
//! edita** (cambiar su texto obligaría a rehacer ese formato). Los marcos de dibujo, las notas, las anotaciones y los cambios registrados no se listan y se conservan tal cual.
//! No hay formato, listas ni tablas editables, ni PDF, todavía: el estado exacto está en `docs/COMPATIBILIDAD.md`.
use crate::paquete::{xml_seguro, Paquete};
use crate::R;
use std::collections::BTreeMap;

pub const TIPO_MIME: &str = "application/vnd.oasis.opendocument.text";
const NS_TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const NS_OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const NS_XLINK: &str = "http://www.w3.org/1999/xlink";
/// Tope de párrafos que se listan y de caracteres de un párrafo editado.
pub const MAX_PARRAFOS: usize = 200_000;
pub const MAX_TEXTO: usize = 1_000_000;
/// Tope de los espacios que representa un solo `text:s` al leer (un archivo hostil podría pedir miles de millones).
const MAX_ESPACIOS: usize = 1000;

/// ¿Es un paquete OpenDocument de texto? Se reconoce por su archivo `mimetype`.
pub fn es_texto(p: &Paquete) -> bool {
    p.parte("mimetype")
        .is_some_and(|m| m.datos.trim_ascii() == TIPO_MIME.as_bytes())
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parrafo {
    pub texto: String,
    /// Nivel de título (`text:h`), o `None` en un párrafo normal.
    pub nivel: Option<u32>,
    /// ¿Se puede editar su texto sin perder nada? Solo si no tiene formato, vínculos ni objetos dentro.
    pub editable: bool,
    /// Posición del elemento entero en `content.xml` (bytes).
    inicio: usize,
    fin: usize,
}

#[derive(Debug)]
pub struct Odt {
    pub paquete: Paquete,
    contenido: String,
    parrafos: Vec<Parrafo>,
    cambios: BTreeMap<usize, String>,
}

fn es(n: &roxmltree::Node, nombre: &str, ns: &str) -> bool {
    n.is_element() && n.tag_name().name() == nombre && n.tag_name().namespace() == Some(ns)
}

/// Los párrafos y títulos en orden de documento, sin entrar en marcos de dibujo, anotaciones ni cambios registrados (su contenido no es del cuerpo del texto).
fn recorrer<'a, 'b>(n: roxmltree::Node<'a, 'b>, salida: &mut Vec<roxmltree::Node<'a, 'b>>) {
    for h in n.children().filter(|x| x.is_element()) {
        if es(&h, "p", NS_TEXT) || es(&h, "h", NS_TEXT) {
            salida.push(h); // no se baja dentro de un párrafo: sus notas y marcos son parte de él
        } else if !matches!(
            h.tag_name().name(),
            "frame" | "annotation" | "tracked-changes"
        ) {
            recorrer(h, salida);
        }
    }
}

/// El texto visible de un elemento. `simple` pasa a `false` si hay algo que no sea texto, espacios, tabulaciones o saltos de línea.
fn texto_de(n: roxmltree::Node, s: &mut String, simple: &mut bool) {
    for h in n.children() {
        if h.is_text() {
            s.push_str(h.text().unwrap_or(""));
        } else if h.is_element() {
            let t = h.tag_name();
            if t.namespace() == Some(NS_TEXT) {
                match t.name() {
                    "s" => {
                        s.push_str(
                            &" ".repeat(
                                h.attribute((NS_TEXT, "c"))
                                    .and_then(|c| c.parse::<usize>().ok())
                                    .unwrap_or(1)
                                    .min(MAX_ESPACIOS),
                            ),
                        );
                    }
                    "tab" => s.push('\t'),
                    "line-break" => s.push('\n'),
                    // el cuerpo de una nota o los marcadores no son texto del párrafo
                    "note" | "bookmark" | "bookmark-start" | "bookmark-end" | "soft-page-break" => {
                        *simple = false
                    }
                    _ => {
                        *simple = false;
                        texto_de(h, s, simple);
                    }
                }
            } else {
                *simple = false; // un marco de dibujo u otro objeto: no se edita y su texto no se mezcla con el del párrafo
            }
        } else {
            *simple = false; // comentarios e instrucciones de proceso
        }
    }
}

/// Dónde termina la etiqueta de apertura `<…>` de un elemento (índice del `>`), sin contar los `>` que haya dentro de un valor entre comillas.
fn fin_apertura(src: &str) -> Option<usize> {
    let mut comilla: Option<char> = None;
    for (i, c) in src.char_indices() {
        match (comilla, c) {
            (None, '"') | (None, '\'') => comilla = Some(c),
            (Some(q), c) if c == q => comilla = None,
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

fn caracter_xml_valido(c: char) -> bool {
    matches!(c, '\t' | '\n')
        || (c >= ' '
            && c != '\u{7f}'
            && c != '\u{fffe}'
            && c != '\u{ffff}'
            && !('\u{80}'..='\u{9f}').contains(&c))
}

/// El interior de un párrafo para `texto`: escapado, con `text:s` para los espacios que ODF no conserva por sí solo, `text:tab` y `text:line-break`.
fn codificar(texto: &str, p: &str) -> R<String> {
    let mut s = String::with_capacity(texto.len() + 16);
    let mut inicio_linea = true;
    let mut espacios = 0usize;
    let cerrar_espacios = |s: &mut String, espacios: &mut usize, inicio_linea: bool| {
        if *espacios == 0 {
            return;
        }
        // un espacio suelto en medio del texto va tal cual; al principio de la línea o repetido, el primero (si no es de inicio) y el resto en `text:s`
        let (literales, extra) = if inicio_linea {
            (0, *espacios)
        } else {
            (1, *espacios - 1)
        };
        for _ in 0..literales {
            s.push(' ');
        }
        if extra > 0 {
            s.push_str(&format!("<{p}s {p}c=\"{extra}\"/>"));
        }
        *espacios = 0;
    };
    for c in texto.chars() {
        if !caracter_xml_valido(c) {
            return Err("El texto tiene un carácter que un documento ODT no admite.".into());
        }
        if c == ' ' {
            espacios += 1;
            continue;
        }
        cerrar_espacios(&mut s, &mut espacios, inicio_linea);
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '\t' => {
                s.push_str(&format!("<{p}tab/>"));
                inicio_linea = true;
                continue;
            }
            '\n' => {
                s.push_str(&format!("<{p}line-break/>"));
                inicio_linea = true;
                continue;
            }
            c => s.push(c),
        }
        inicio_linea = false;
    }
    cerrar_espacios(&mut s, &mut espacios, inicio_linea);
    Ok(s)
}

impl Odt {
    pub fn abrir(paquete: Paquete) -> R<Odt> {
        if !es_texto(&paquete) {
            return Err("No es un documento de texto OpenDocument (ODT).".into());
        }
        let contenido = xml_seguro(
            &paquete
                .parte("content.xml")
                .ok_or("Falta content.xml: no es un ODT válido.")?
                .datos,
        )?
        .to_string();
        let parrafos = {
            let doc = roxmltree::Document::parse(&contenido)
                .map_err(|e| format!("El contenido del ODT no es válido: {e}"))?;
            let texto = doc
                .root_element()
                .children()
                .find(|n| es(n, "body", NS_OFFICE))
                .and_then(|b| b.children().find(|n| es(n, "text", NS_OFFICE)))
                .ok_or("El ODT no tiene un cuerpo de texto.")?;
            let mut nodos = Vec::new();
            recorrer(texto, &mut nodos);
            if nodos.len() > MAX_PARRAFOS {
                return Err("El documento tiene demasiados párrafos para abrirlo.".into());
            }
            nodos
                .into_iter()
                .map(|n| {
                    let (mut t, mut simple) = (String::new(), true);
                    texto_de(n, &mut t, &mut simple);
                    let r = n.range();
                    Parrafo {
                        texto: t,
                        nivel: es(&n, "h", NS_TEXT).then(|| {
                            n.attribute((NS_TEXT, "outline-level"))
                                .and_then(|l| l.parse().ok())
                                .unwrap_or(1)
                        }),
                        editable: simple,
                        inicio: r.start,
                        fin: r.end,
                    }
                })
                .collect()
        };
        Ok(Odt {
            paquete,
            contenido,
            parrafos,
            cambios: BTreeMap::new(),
        })
    }

    pub fn parrafos(&self) -> &[Parrafo] {
        &self.parrafos
    }

    /// El texto que se vería con las ediciones aplicadas.
    pub fn texto_de(&self, i: usize) -> Option<&str> {
        self.cambios
            .get(&i)
            .map(String::as_str)
            .or_else(|| self.parrafos.get(i).map(|p| p.texto.as_str()))
    }

    /// Reemplaza el texto del párrafo `i`. Solo los párrafos editables; nada se escribe hasta `a_bytes`.
    pub fn poner_texto(&mut self, i: usize, texto: &str) -> R<()> {
        let p = self.parrafos.get(i).ok_or("Ese párrafo no existe.")?;
        if !p.editable {
            return Err("Ese párrafo tiene formato, vínculos u objetos dentro: se muestra pero no se puede editar sin perderlos.".into());
        }
        if texto.chars().count() > MAX_TEXTO {
            return Err("El párrafo es demasiado largo.".into());
        }
        codificar(texto, "x:")?; // se valida ahora; el prefijo real se resuelve al guardar
        self.cambios.insert(i, texto.to_string());
        Ok(())
    }

    /// ¿Trae macros (Basic o scripts)? Se conservan pero nunca se ejecutan.
    pub fn macros(&self) -> bool {
        self.paquete
            .partes
            .iter()
            .any(|p| p.nombre.starts_with("Basic/") || p.nombre.starts_with("Scripts/"))
    }

    /// Vínculos que salen del documento (`xlink:href` que no apunta dentro de él). Nunca se siguen.
    pub fn externos(&self) -> usize {
        let Ok(doc) = roxmltree::Document::parse(&self.contenido) else {
            return 0;
        };
        doc.descendants()
            .filter_map(|n| n.attribute((NS_XLINK, "href")))
            .filter(|h| {
                !h.starts_with('#') && !h.starts_with("Pictures/") && !h.starts_with("Object ")
            })
            .count()
    }

    /// El archivo con las ediciones: solo cambian los párrafos editados de `content.xml`; todo lo demás queda igual.
    pub fn a_bytes(&self) -> R<Vec<u8>> {
        let mut nuevo = self.contenido.clone();
        if !self.cambios.is_empty() {
            let doc = roxmltree::Document::parse(&self.contenido).map_err(|e| e.to_string())?;
            let prefijo = doc
                .root_element()
                .lookup_prefix(NS_TEXT)
                .ok_or("El ODT usa un espacio de nombres de texto no estándar.")?
                .to_string();
            let p = format!("{prefijo}:");
            // de atrás hacia adelante, para que las posiciones de los párrafos anteriores no se muevan
            for (&i, texto) in self.cambios.iter().rev() {
                let par = &self.parrafos[i];
                let fuente = &self.contenido[par.inicio..par.fin];
                let fin = fin_apertura(fuente).ok_or("El ODT tiene un párrafo mal formado.")?;
                let nombre: String = fuente[1..]
                    .chars()
                    .take_while(|c| !c.is_whitespace() && *c != '/' && *c != '>')
                    .collect();
                let apertura = if fuente[..fin].ends_with('/') {
                    format!("{}>", fuente[..fin - 1].trim_end())
                } else {
                    fuente[..=fin].to_string()
                };
                nuevo.replace_range(
                    par.inicio..par.fin,
                    &format!("{apertura}{}</{nombre}>", codificar(texto, &p)?),
                );
            }
            // Red de seguridad: lo escrito tiene que ser XML válido y con los mismos párrafos, o no se guarda nada.
            let comprobar = roxmltree::Document::parse(&nuevo)
                .map_err(|e| format!("No se pudo escribir un ODT válido: {e}"))?;
            let cuerpo = comprobar
                .root_element()
                .children()
                .find(|n| es(n, "body", NS_OFFICE))
                .and_then(|b| b.children().find(|n| es(n, "text", NS_OFFICE)))
                .ok_or("El ODT quedó sin cuerpo de texto.")?;
            let mut nodos = Vec::new();
            recorrer(cuerpo, &mut nodos);
            if nodos.len() != self.parrafos.len() {
                return Err("La edición cambió la cantidad de párrafos: no se guardó nada.".into());
            }
        }
        let mut paquete = self.paquete.clone();
        paquete.poner("content.xml", nuevo.into_bytes())?;
        paquete.a_bytes()
    }
}

