//! Paquetes OOXML. Se leen con límites (partes, tamaño descomprimido, nombres seguros) y se guardan conservando el orden y los bytes
//! de todas las partes que no se modificaron. Nunca se ejecuta ni se carga nada del documento: macros y vínculos externos solo se detectan.
use crate::R;
use std::io::{Read, Seek, Write};

pub const MAX_PARTES: usize = 20_000;
pub const MAX_DESCOMPRIMIDO: u64 = 256 * 1024 * 1024;
pub const MAX_PARTE_XML: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Parte {
    pub nombre: String,
    pub datos: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Docx,
    Xlsx,
}

#[derive(Clone, Debug)]
pub struct Paquete {
    pub partes: Vec<Parte>,
}

/// Un nombre de parte válido: relativo, sin «..», sin barras invertidas ni caracteres de control.
pub fn nombre_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 512
        && !n.starts_with('/')
        && !n.contains('\\')
        && !n.contains(|c: char| c.is_control())
        && !n.split('/').any(|p| p == ".." || p == ".")
}

impl Paquete {
    pub fn leer(origen: impl Read + Seek) -> R<Paquete> {
        let mut z = zip::ZipArchive::new(origen)
            .map_err(|e| format!("No es un paquete de Office válido: {e}"))?;
        if z.len() > MAX_PARTES {
            return Err("El documento tiene demasiadas partes.".into());
        }
        let mut total = 0u64;
        for i in 0..z.len() {
            total = total.saturating_add(z.by_index_raw(i).map_err(|e| e.to_string())?.size());
        }
        if total > MAX_DESCOMPRIMIDO {
            return Err("El documento supera el límite de tamaño descomprimido.".into());
        }
        let mut partes = Vec::with_capacity(z.len());
        let mut vistos = std::collections::HashSet::new();
        for i in 0..z.len() {
            let mut e = z.by_index(i).map_err(|e| e.to_string())?;
            if e.is_dir() {
                continue;
            }
            let nombre = e.name().map_err(|e| e.to_string())?.into_owned();
            if !nombre_valido(&nombre) {
                return Err(format!("Nombre de parte no válido: {nombre:?}"));
            }
            if !vistos.insert(nombre.clone()) {
                return Err(format!("Parte repetida: {nombre:?}"));
            }
            let mut datos = Vec::with_capacity(e.size().min(1 << 20) as usize);
            let declarado = e.size();
            e.by_ref()
                .take(declarado + 1)
                .read_to_end(&mut datos)
                .map_err(|x| x.to_string())?;
            if datos.len() as u64 != declarado {
                return Err(format!(
                    "La parte {nombre:?} no coincide con su tamaño declarado."
                ));
            }
            partes.push(Parte { nombre, datos });
        }
        let p = Paquete { partes };
        // OOXML declara sus tipos en `[Content_Types].xml`; OpenDocument (ODT, ODS) en el archivo `mimetype`.
        if p.parte("[Content_Types].xml").is_none() && p.parte("mimetype").is_none() {
            return Err("Falta [Content_Types].xml: no es un documento de Office.".into());
        }
        Ok(p)
    }

    pub fn parte(&self, nombre: &str) -> Option<&Parte> {
        self.partes.iter().find(|p| p.nombre == nombre)
    }

    /// Reemplaza el contenido de una parte existente (conserva su lugar en el paquete).
    pub fn poner(&mut self, nombre: &str, datos: Vec<u8>) -> R<()> {
        let p = self
            .partes
            .iter_mut()
            .find(|p| p.nombre == nombre)
            .ok_or_else(|| format!("No existe la parte {nombre}."))?;
        p.datos = datos;
        Ok(())
    }

    /// Agrega una parte nueva al final (nombre válido, sin duplicar, dentro del límite de partes).
    pub fn agregar(&mut self, nombre: &str, datos: Vec<u8>) -> R<()> {
        if !nombre_valido(nombre) {
            return Err(format!("Nombre de parte no válido: {nombre:?}"));
        }
        if self.partes.iter().any(|p| p.nombre == nombre) {
            return Err(format!("Ya existe la parte {nombre}."));
        }
        if self.partes.len() >= MAX_PARTES {
            return Err("El documento tiene demasiadas partes.".into());
        }
        self.partes.push(Parte {
            nombre: nombre.to_string(),
            datos,
        });
        Ok(())
    }

    /// Quita una parte (p. ej. un índice que dejó de ser válido). Devuelve si existía.
    pub fn quitar(&mut self, nombre: &str) -> bool {
        let antes = self.partes.len();
        self.partes.retain(|p| p.nombre != nombre);
        self.partes.len() != antes
    }

    pub fn tipo(&self) -> Option<Tipo> {
        if self.parte("word/document.xml").is_some() {
            Some(Tipo::Docx)
        } else if self.parte("xl/workbook.xml").is_some() {
            Some(Tipo::Xlsx)
        } else {
            None
        }
    }

    /// ¿Trae código ejecutable (macros VBA, controles ActiveX)? Se conserva pero nunca se ejecuta.
    pub fn tiene_macros(&self) -> bool {
        self.partes.iter().any(|p| {
            p.nombre.ends_with("vbaProject.bin")
                || p.nombre.starts_with("word/activeX/")
                || p.nombre.starts_with("xl/activeX/")
        })
    }

    /// Vínculos externos declarados en las relaciones (`TargetMode="External"`). Nunca se siguen.
    pub fn recursos_externos(&self) -> Vec<String> {
        let mut v = Vec::new();
        for p in self.partes.iter().filter(|p| p.nombre.ends_with(".rels")) {
            let Ok(t) = std::str::from_utf8(&p.datos) else {
                continue;
            };
            let Ok(d) = roxmltree::Document::parse(t) else {
                continue;
            };
            for r in d.descendants().filter(|n| {
                n.has_tag_name("Relationship") && n.attribute("TargetMode") == Some("External")
            }) {
                if let Some(d) = r.attribute("Target") {
                    v.push(d.to_string());
                }
            }
        }
        v
    }

    /// Escribe el paquete: mismas partes, mismo orden. Las que no se tocaron conservan sus bytes exactos.
    pub fn escribir(&self, destino: impl Write + Seek) -> R<()> {
        let mut z = zip::ZipWriter::new(destino);
        for p in &self.partes {
            // Lo ya comprimido (imágenes, otros paquetes) se guarda sin recomprimir.
            // OpenDocument exige que `mimetype` vaya sin comprimir (así se reconoce el tipo leyendo los primeros bytes del archivo).
            let comprimido = p.nombre == "mimetype"
                || [".png", ".jpg", ".jpeg", ".gif", ".zip", ".docx", ".xlsx"]
                    .iter()
                    .any(|x| p.nombre.to_lowercase().ends_with(x));
            let metodo = if comprimido {
                zip::CompressionMethod::Stored
            } else {
                zip::CompressionMethod::Deflated
            };
            z.start_file(
                &p.nombre,
                zip::write::SimpleFileOptions::default()
                    .compression_method(metodo)
                    .large_file(p.datos.len() > 3_000_000_000),
            )
            .map_err(|e| e.to_string())?;
            z.write_all(&p.datos).map_err(|e| e.to_string())?;
        }
        z.finish().map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn a_bytes(&self) -> R<Vec<u8>> {
        let mut c = std::io::Cursor::new(Vec::new());
        self.escribir(&mut c)?;
        Ok(c.into_inner())
    }
}

/// XML de una parte, rechazando declaraciones de tipo de documento y entidades (evita expansión de entidades y lectura de archivos).
pub fn xml_seguro(datos: &[u8]) -> R<&str> {
    if datos.len() as u64 > MAX_PARTE_XML {
        return Err("Una parte XML supera el límite de tamaño.".into());
    }
    let t = std::str::from_utf8(datos).map_err(|_| "El XML no está en UTF-8.".to_string())?;
    if t.contains("<!DOCTYPE") || t.contains("<!ENTITY") {
        return Err("Declaración XML no admitida.".into());
    }
    Ok(t.strip_prefix('\u{feff}').unwrap_or(t))
}
