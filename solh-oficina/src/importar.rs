//! Archivos de otras suites que el motor no edita, importados a los formatos que sí edita: XLS (Excel 97-2003) y ODS (OpenDocument Hoja de
//! cálculo) como XLSX, y DOC (Word 97-2003) como DOCX. Se importan los **datos**, no el formato:
//!
//! - Hojas: todas, con los valores de sus celdas (números, texto, booleanos y errores); las fechas se ven como fechas. De una fórmula queda su
//!   último valor calculado. No se importan formatos, anchos, gráficos ni macros. Un libro con fechas desde 1904 (Excel para Mac antiguo) se
//!   importa con las fechas corridas: `calamine` no informa ese sistema.
//! - Documentos: el texto del cuerpo, párrafo a párrafo (cada celda de una tabla es un párrafo). No se importan formato, imágenes, encabezados ni notas.
//!
//! El archivo de origen nunca se reescribe: quien lo abre lo trata como de solo lectura y lo guarda como copia en el formato de destino.
use crate::nuevo::{armar_docx, armar_xlsx, hoja_xml, numero, parrafo, texto};
use crate::paquete::Paquete;
use crate::R;
use calamine::{Data, Reader};
use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::Path;

/// Caracteres que puede tener el texto de un DOC importado (el cuerpo de un documento enorme ya no es un documento para editar).
const MAX_CARACTERES: usize = 20_000_000;
/// Reglas de formato de fecha por hoja; más allá, las fechas se ven como números.
const MAX_REGLAS_FECHA: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origen {
    Xls,
    Ods,
    Doc,
}

impl Origen {
    /// Se reconoce por la extensión, como el resto de los archivos que abre la oficina.
    pub fn de_ruta(ruta: &Path) -> Option<Origen> {
        match ruta.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "xls" => Some(Origen::Xls),
            "ods" => Some(Origen::Ods),
            "doc" => Some(Origen::Doc),
            _ => None,
        }
    }
    pub fn nombre(self) -> &'static str {
        match self {
            Origen::Xls => "XLS",
            Origen::Ods => "ODS",
            Origen::Doc => "DOC",
        }
    }
    pub fn extension_destino(self) -> &'static str {
        if self.es_hoja() {
            "xlsx"
        } else {
            "docx"
        }
    }
    pub fn es_hoja(self) -> bool {
        matches!(self, Origen::Xls | Origen::Ods)
    }
}

/// El archivo importado como paquete XLSX o DOCX (en memoria).
pub fn importar(origen: Origen, bytes: Vec<u8>) -> R<Paquete> {
    let salida = match origen {
        Origen::Xls => xlsx_de(leer_hojas(
            calamine::Xls::new(Cursor::new(bytes))
                .map_err(|e| error_de_hoja(origen, &e.to_string()))?,
            origen,
        )?)?,
        Origen::Ods => xlsx_de(leer_hojas(
            calamine::Ods::new(Cursor::new(bytes))
                .map_err(|e| error_de_hoja(origen, &e.to_string()))?,
            origen,
        )?)?,
        Origen::Doc => {
            let parrafos = parrafos_de(&texto_doc(&bytes)?);
            let cuerpo: String = if parrafos.is_empty() {
                parrafo(None, "")
            } else {
                parrafos.iter().map(|t| parrafo(None, t)).collect()
            };
            armar_docx(&cuerpo)?
        }
    };
    Paquete::leer(Cursor::new(salida))
}

fn error_de_hoja(origen: Origen, detalle: &str) -> String {
    let d = detalle.to_ascii_lowercase();
    if d.contains("password") || d.contains("encrypt") {
        return "El archivo está protegido con contraseña.".into();
    }
    format!(
        "El archivo no es una hoja de cálculo {} válida o está dañado.",
        origen.nombre()
    )
}

// ---------------------------------------------------------------- hojas

fn leer_hojas<RS: std::io::Read + std::io::Seek, L: Reader<RS>>(
    mut l: L,
    origen: Origen,
) -> R<Vec<(String, calamine::Range<Data>)>>
where
    L::Error: std::fmt::Display,
{
    let nombres = l.sheet_names();
    if nombres.is_empty() {
        return Err(error_de_hoja(origen, ""));
    }
    nombres
        .into_iter()
        .map(|n| {
            l.worksheet_range(&n)
                .map(|r| (n, r))
                .map_err(|e| error_de_hoja(origen, &e.to_string()))
        })
        .collect()
}

fn xlsx_de(hojas: Vec<(String, calamine::Range<Data>)>) -> R<Vec<u8>> {
    let nombres = nombres_de_hoja(&hojas.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>());
    let (mut partes, mut fechas_por_hoja, mut total) = (Vec::new(), Vec::new(), 0usize);
    for ((_, rango), nombre) in hojas.into_iter().zip(nombres) {
        let (f0, c0) = rango.start().unwrap_or((0, 0));
        let mut filas: BTreeMap<u32, String> = BTreeMap::new();
        let mut fechas: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (f, c, dato) in rango.used_cells() {
            let (f, c) = (f0 + f as u32, c0 + c as u32);
            if f >= crate::csv::MAX_FILAS || c >= crate::csv::MAX_COLUMNAS {
                continue;
            }
            let r = crate::hoja::a1(f, c);
            let (xml, es_fecha) = match dato {
                Data::Int(n) => (numero(&r, *n as f64, 0), false),
                Data::Float(n) if n.is_finite() => (numero(&r, *n, 0), false),
                Data::Float(_) | Data::Empty => continue,
                Data::String(t) => (texto(&r, &limpio(t), 0), false),
                Data::Bool(b) => (
                    format!(r#"<c r="{r}" t="b"><v>{}</v></c>"#, u8::from(*b)),
                    false,
                ),
                Data::Error(e) => (format!(r#"<c r="{r}" t="e"><v>{e}</v></c>"#), false),
                Data::DateTime(d) => (numero(&r, d.as_f64(), 0), !d.is_duration()),
                Data::DateTimeIso(t) => match serie_iso(t) {
                    Some(n) => (numero(&r, n, 0), true),
                    None => (texto(&r, &limpio(t), 0), false),
                },
                Data::DurationIso(t) => (texto(&r, &limpio(t), 0), false),
            };
            total += 1;
            if total > crate::hoja::MAX_CELDAS {
                return Err("El libro es demasiado grande para abrirlo.".into());
            }
            filas.entry(f).or_default().push_str(&xml);
            if es_fecha {
                fechas.entry(c).or_default().push(f);
            }
        }
        let filas: String = filas
            .into_iter()
            .map(|(f, celdas)| format!(r#"<row r="{}">{celdas}</row>"#, f + 1))
            .collect();
        partes.push((nombre, hoja_xml(false, &[], &filas)));
        fechas_por_hoja.push(fechas);
    }
    let mut p = armar_xlsx(partes);
    for (i, fechas) in fechas_por_hoja.iter().enumerate() {
        let rangos = tramos_de_fechas(fechas);
        if rangos.len() > MAX_REGLAS_FECHA {
            continue;
        }
        for rango in rangos {
            crate::formato_numero::aplicar(&mut p, i, &rango, "fecha")?;
        }
    }
    p.a_bytes()
}

/// Las celdas de fecha de cada columna, en tramos de filas seguidas («A2:A9»).
fn tramos_de_fechas(fechas: &BTreeMap<u32, Vec<u32>>) -> Vec<String> {
    let mut rangos = Vec::new();
    for (c, filas) in fechas {
        let mut filas = filas.clone();
        filas.sort_unstable();
        let mut i = 0;
        while i < filas.len() {
            let mut j = i;
            while j + 1 < filas.len() && filas[j + 1] == filas[j] + 1 {
                j += 1;
            }
            rangos.push(format!(
                "{}:{}",
                crate::hoja::a1(filas[i], *c),
                crate::hoja::a1(filas[j], *c)
            ));
            i = j + 1;
        }
    }
    rangos
}

/// Texto apto para XML y para una celda: sin caracteres de control (salvo tabulador y saltos) y con el máximo de una celda.
fn limpio(t: &str) -> String {
    t.chars().filter(|&c| !matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')).take(32_767).collect()
}

/// Nombres de hoja que XLSX admite: sin `[ ] : * ? / \`, hasta 31 caracteres, no vacíos y sin repetirse (sin distinguir mayúsculas).
fn nombres_de_hoja(nombres: &[String]) -> Vec<String> {
    let mut usados: Vec<String> = Vec::new();
    let mut salida = Vec::new();
    for (i, n) in nombres.iter().enumerate() {
        let base: String = n
            .chars()
            .map(|c| {
                if "[]:*?/\\".contains(c) || c.is_control() {
                    '_'
                } else {
                    c
                }
            })
            .take(31)
            .collect();
        let base = if base.trim().is_empty() {
            format!("Hoja{}", i + 1)
        } else {
            base
        };
        let mut nombre = base.clone();
        let mut k = 2;
        while usados.contains(&nombre.to_lowercase()) {
            let sufijo = format!(" ({k})");
            nombre = format!(
                "{}{sufijo}",
                base.chars().take(31 - sufijo.len()).collect::<String>()
            );
            k += 1;
        }
        usados.push(nombre.to_lowercase());
        salida.push(nombre);
    }
    salida
}

/// Días desde el 1/1/1970 de una fecha del calendario gregoriano (algoritmo de Howard Hinnant).
fn dias_civiles(a: i64, m: i64, d: i64) -> i64 {
    let a = if m <= 2 { a - 1 } else { a };
    let era = a.div_euclid(400);
    let ade = a - era * 400;
    let dda = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let dde = ade * 365 + ade / 4 - ade / 100 + dda;
    era * 146_097 + dde - 719_468
}

/// «2024-03-15» o «2024-03-15T18:00:00» como número de serie de Excel (días desde el 30/12/1899).
fn serie_iso(t: &str) -> Option<f64> {
    let (fecha, hora) = t.split_once('T').map_or((t, None), |(f, h)| (f, Some(h)));
    let mut p = fecha.splitn(3, '-').map(|x| x.parse::<i64>().ok());
    let (a, m, d) = (p.next()??, p.next()??, p.next()??);
    if !(1..=12).contains(&m) || d < 1 {
        return None;
    }
    let bisiesto = a % 4 == 0 && (a % 100 != 0 || a % 400 == 0);
    let max = [
        31,
        if bisiesto { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ][(m - 1) as usize];
    if d > max {
        return None;
    }
    let mut serie = (dias_civiles(a, m, d) - dias_civiles(1899, 12, 30)) as f64;
    if let Some(h) = hora {
        let h = h.trim_end_matches('Z');
        let mut q = h.splitn(3, ':');
        let (hh, mm) = (
            q.next()?.parse::<u32>().ok()?,
            q.next()?.parse::<u32>().ok()?,
        );
        let ss = q.next().map_or(Some(0.0), |s| s.parse::<f64>().ok())?;
        if hh > 23 || mm > 59 || !(0.0..60.0).contains(&ss) {
            return None;
        }
        serie += (f64::from(hh) * 3600.0 + f64::from(mm) * 60.0 + ss) / 86_400.0;
    }
    Some(serie)
}

// ---------------------------------------------------------------- documentos (Word 97-2003, [MS-DOC])

fn u16_en(b: &[u8], i: usize) -> R<u16> {
    b.get(i..i + 2)
        .map(|x| u16::from_le_bytes([x[0], x[1]]))
        .ok_or_else(danado)
}
fn u32_en(b: &[u8], i: usize) -> R<u32> {
    b.get(i..i + 4)
        .map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
        .ok_or_else(danado)
}
fn danado() -> String {
    "El archivo no es un documento DOC válido o está dañado.".into()
}

fn leer_flujo<F: Read + std::io::Seek>(c: &mut cfb::CompoundFile<F>, nombre: &str) -> R<Vec<u8>> {
    let mut f = c.open_stream(nombre).map_err(|_| danado())?;
    let mut datos = Vec::new();
    f.read_to_end(&mut datos).map_err(|_| danado())?;
    Ok(datos)
}

/// El texto del cuerpo del documento, con sus marcas de párrafo, celda y campo (se limpian en `parrafos_de`).
fn texto_doc(bytes: &[u8]) -> R<String> {
    let mut c = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|_| danado())?;
    let wd = leer_flujo(&mut c, "/WordDocument")?;
    match u16_en(&wd, 0)? {
        0xA5EC => {}
        0xA5DC => {
            return Err(
                "El documento es de Word 6 o 95, anterior a Word 97: no se puede abrir.".into(),
            )
        }
        _ => return Err(danado()),
    }
    let banderas = u16_en(&wd, 0x0A)?;
    if banderas & 0x0100 != 0 || banderas & 0x8000 != 0 {
        return Err("El documento está protegido con contraseña.".into());
    }
    let tabla = leer_flujo(
        &mut c,
        if banderas & 0x0200 != 0 {
            "/1Table"
        } else {
            "/0Table"
        },
    )?;
    // FibBase (32 bytes), FibRgW (csw × 2), FibRgLw (cslw × 4; ccpText es el cuarto) y FibRgFcLcb (pares fc/lcb; Clx es el 34.º)
    let rg_lw = 32 + 2 + usize::from(u16_en(&wd, 32)?) * 2;
    let cslw = usize::from(u16_en(&wd, rg_lw)?);
    let ccp_texto = u32_en(&wd, rg_lw + 2 + 12)? as usize;
    let fc_lcb = rg_lw + 2 + cslw * 4;
    if u16_en(&wd, fc_lcb)? < 34 {
        return Err(danado());
    }
    let (fc_clx, lcb_clx) = (
        u32_en(&wd, fc_lcb + 2 + 264)? as usize,
        u32_en(&wd, fc_lcb + 2 + 268)? as usize,
    );
    let clx = tabla
        .get(fc_clx..fc_clx.checked_add(lcb_clx).ok_or_else(danado)?)
        .ok_or_else(danado)?;
    // Clx: Prc (0x01, se saltean) y luego Pcdt (0x02) con la tabla de tramos
    let mut i = 0;
    let plc = loop {
        match clx.get(i) {
            Some(1) => i += 3 + usize::from(u16_en(clx, i + 1)?),
            Some(2) => {
                let lcb = u32_en(clx, i + 1)? as usize;
                break clx.get(i + 5..i + 5 + lcb).ok_or_else(danado)?;
            }
            _ => return Err(danado()),
        }
    };
    if plc.len() < 16 || (plc.len() - 4) % 12 != 0 {
        return Err(danado());
    }
    let n = (plc.len() - 4) / 12;
    let mut texto = String::new();
    let mut leidos = 0usize;
    for k in 0..n {
        let (desde, hasta) = (
            u32_en(plc, k * 4)? as usize,
            u32_en(plc, (k + 1) * 4)? as usize,
        );
        if hasta <= desde || desde >= ccp_texto {
            continue;
        }
        let cuantos = hasta.min(ccp_texto) - desde;
        leidos += cuantos;
        if leidos > MAX_CARACTERES {
            return Err("El documento es demasiado grande para abrirlo.".into());
        }
        let fc = u32_en(plc, (n + 1) * 4 + k * 8 + 2)?;
        let (comprimido, pos) = (fc & 0x4000_0000 != 0, (fc & 0x3FFF_FFFF) as usize);
        if comprimido {
            let b = wd.get(pos / 2..pos / 2 + cuantos).ok_or_else(danado)?;
            texto.extend(b.iter().map(|&x| cp1252(x)));
        } else {
            let b = wd.get(pos..pos + cuantos * 2).ok_or_else(danado)?;
            texto.extend(
                char::decode_utf16(b.as_chunks::<2>().0.iter().map(|x| u16::from_le_bytes(*x)))
                    .map(|c| c.unwrap_or('\u{fffd}')),
            );
        }
    }
    Ok(texto)
}

/// Un byte de un tramo de 8 bits: Windows-1252 (los 0x80–0x9F no son los de Latin-1).
fn cp1252(b: u8) -> char {
    const ALTOS: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    if (0x80..0xA0).contains(&b) {
        ALTOS[usize::from(b - 0x80)]
    } else {
        char::from(b)
    }
}

/// Los párrafos del texto de un DOC: cada marca de párrafo, celda, salto de línea, página o columna cierra uno; de un campo queda su
/// resultado (lo que está entre 0x14 y 0x15) y no su instrucción; los demás caracteres de control se descartan.
fn parrafos_de(texto: &str) -> Vec<String> {
    let (mut parrafos, mut actual) = (Vec::new(), String::new());
    // por cada campo abierto: ¿todavía estamos en su instrucción?
    let mut campos: Vec<bool> = Vec::new();
    for c in texto.chars() {
        match c {
            '\u{13}' => {
                campos.push(true);
                continue;
            }
            '\u{14}' => {
                if let Some(x) = campos.last_mut() {
                    *x = false;
                }
                continue;
            }
            '\u{15}' => {
                campos.pop();
                continue;
            }
            _ => {}
        }
        if campos.iter().any(|&instruccion| instruccion) {
            continue;
        }
        match c {
            '\r' | '\u{7}' | '\u{b}' | '\u{c}' | '\u{e}' => {
                parrafos.push(std::mem::take(&mut actual))
            }
            '\t' => actual.push('\t'),
            '\u{1e}' => actual.push('-'),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => actual.push(c),
        }
    }
    if !actual.is_empty() {
        parrafos.push(actual);
    }
    parrafos
}

#[doc(hidden)]
pub mod muestras;

#[cfg(test)]
mod pruebas;
