//! Texto delimitado (CSV/TSV) para Hojas. Se lee y se escribe con `std`, sin dependencias nuevas: lo que hace el shell con Bases de datos,
//! pero con los límites de un archivo de terceros. El separador y la codificación se eligen en la vista previa, antes de importar.
//!
//! - Comillas dobles para escapar `"`; el separador solo fuera de comillas; CRLF, CR y LF como fin de fila.
//! - BOM de UTF-8, UTF-16LE y UTF-16BE; sin BOM se exige UTF-8 válido.
//! - Nada de fórmulas ni código: cada campo es texto, y quien importa decide si `interpretar` lo convierte en número.

use crate::hoja::Valor;
use crate::R;

/// Tamaño máximo del archivo de texto que se decodifica.
pub const MAX_BYTES: usize = 64 * 1024 * 1024;
/// Topes de la hoja destino.
pub const MAX_FILAS: u32 = 1_048_576;
pub const MAX_COLUMNAS: u32 = 16_384;
/// Celdas que puede contener un archivo leído (el lote de la interfaz es más chico).
pub const MAX_CELDAS: usize = 200_000;
/// Un campo no puede superar el máximo de texto de una celda.
pub const MAX_CAMPO: usize = 32_767;
/// Filas que se muestran en la vista previa.
pub const MAX_VISTA: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codificacion {
    Utf8,
    Utf16Le,
    Utf16Be,
}

impl Codificacion {
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
        }
    }
}

/// Quita la BOM y devuelve el texto con su codificación. Sin BOM, UTF-8 estricto: un archivo raro se rechaza en vez de mostrarse mal.
pub fn decodificar(bytes: &[u8]) -> R<(Codificacion, String)> {
    if bytes.len() > MAX_BYTES {
        return Err("El archivo de texto es demasiado grande.".into());
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok((
            Codificacion::Utf8,
            String::from_utf8(bytes[3..].to_vec())
                .map_err(|_| "El archivo no es UTF-8 válido.".to_string())?,
        ));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        let (cod, le) = if bytes.starts_with(&[0xFF, 0xFE]) {
            (Codificacion::Utf16Le, true)
        } else {
            (Codificacion::Utf16Be, false)
        };
        let partes = &bytes[2..];
        if !partes.len().is_multiple_of(2) {
            return Err("El archivo UTF-16 está incompleto.".into());
        }
        let unidades: Vec<u16> = partes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                if le {
                    u16::from_le_bytes([p[0], p[1]])
                } else {
                    u16::from_be_bytes([p[0], p[1]])
                }
            })
            .collect();
        let texto: String = char::decode_utf16(unidades)
            .map(|c| c.map_err(|_| "El archivo UTF-16 no es válido.".to_string()))
            .collect::<R<_>>()?;
        return Ok((cod, texto.trim_start_matches('\u{feff}').to_string()));
    }
    Ok((
        Codificacion::Utf8,
        String::from_utf8(bytes.to_vec()).map_err(|_| {
            "El archivo no es UTF-8 válido (guardalo con BOM o como UTF-8).".to_string()
        })?,
    ))
}

/// El separador más probable de la primera línea, entre coma, punto y coma, tabulador y barra vertical.
pub fn detectar_separador(texto: &str) -> char {
    let primera = texto
        .trim_start_matches('\u{feff}')
        .lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(2_000)
        .collect::<String>();
    [',', ';', '\t', '|']
        .into_iter()
        .map(|s| (s, primera.matches(s).count()))
        .max_by_key(|(_, n)| *n)
        .map_or(',', |(s, _)| s)
}

/// Nombres que puede elegir la interfaz; `auto` se resuelve mirando el archivo.
pub fn separador(nombre: &str) -> R<char> {
    match nombre {
        "auto" | "" => Ok(','),
        "coma" | "," => Ok(','),
        "punto-coma" | ";" => Ok(';'),
        "tabulador" | "tab" | "\t" => Ok('\t'),
        "barra" | "|" => Ok('|'),
        _ => Err("Ese separador no es válido.".into()),
    }
}

pub fn nombre_separador(c: char) -> &'static str {
    match c {
        ';' => "punto-coma",
        '\t' => "tabulador",
        '|' => "barra",
        _ => "coma",
    }
}

/// Parsea un CSV con límites. Las filas vacías al final no cuentan; una fila de campos vacíos (`,,`) sí.
pub fn analizar(texto: &str, sep: char) -> R<Vec<Vec<String>>> {
    if matches!(sep, '"' | '\n' | '\r') {
        return Err("Ese separador no es válido.".into());
    }
    let mut chars = texto.trim_start_matches('\u{feff}').chars().peekable();
    let mut filas: Vec<Vec<String>> = Vec::new();
    let mut fila: Vec<String> = Vec::new();
    let mut campo = String::new();
    let (mut comillas, mut abierta) = (false, false);
    let mut celdas = 0usize;

    let terminar_campo = |fila: &mut Vec<String>, campo: &mut String, n: &mut usize| -> R<()> {
        *n += 1;
        if fila.len() >= MAX_COLUMNAS as usize || *n > MAX_CELDAS {
            return Err("El archivo tiene demasiadas columnas o celdas.".into());
        }
        fila.push(std::mem::take(campo));
        Ok(())
    };
    let terminar_fila = |filas: &mut Vec<Vec<String>>, fila: &mut Vec<String>| -> R<()> {
        if fila.len() > 1 || !fila[0].is_empty() {
            if filas.len() >= MAX_FILAS as usize {
                return Err("El archivo tiene demasiadas filas.".into());
            }
            filas.push(std::mem::take(fila));
        } else {
            fila.clear();
        }
        Ok(())
    };

    while let Some(c) = chars.next() {
        if comillas {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    campo.push('"');
                } else {
                    comillas = false;
                }
            } else {
                campo.push(c);
            }
        } else if c == '"' && campo.is_empty() && !abierta {
            (comillas, abierta) = (true, true);
        } else if c == sep {
            terminar_campo(&mut fila, &mut campo, &mut celdas)?;
            abierta = false;
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            terminar_campo(&mut fila, &mut campo, &mut celdas)?;
            terminar_fila(&mut filas, &mut fila)?;
            abierta = false;
        } else {
            campo.push(c);
        }
        if campo.len() > MAX_CAMPO {
            return Err("Un campo es demasiado largo para una celda.".into());
        }
        if c.is_control() && !matches!(c, '\n' | '\r' | '\t') {
            return Err("El archivo tiene caracteres de control no permitidos.".into());
        }
    }
    if !campo.is_empty() || !fila.is_empty() {
        terminar_campo(&mut fila, &mut campo, &mut celdas)?;
        terminar_fila(&mut filas, &mut fila)?;
    }
    if comillas {
        return Err("Hay una comilla sin cerrar.".into());
    }
    Ok(filas)
}

/// Serializa filas a CSV con escapes RFC 4180. Los números ya vienen como texto del motor, con punto decimal.
pub fn serializar(filas: &[Vec<String>], sep: char) -> R<String> {
    if matches!(sep, '"' | '\n' | '\r') {
        return Err("Ese separador no es válido.".into());
    }
    let mut salida = String::new();
    for fila in filas {
        for (i, campo) in fila.iter().enumerate() {
            if i > 0 {
                salida.push(sep);
            }
            if campo.contains(sep)
                || campo.contains('"')
                || campo.contains('\n')
                || campo.contains('\r')
            {
                salida.push('"');
                salida.push_str(&campo.replace('"', "\"\""));
                salida.push('"');
            } else {
                salida.push_str(campo);
            }
        }
        salida.push('\n');
    }
    Ok(salida)
}

/// Representación en el archivo: la estándar, sin coma decimal (la coma es solo de pantalla).
pub fn texto_de(v: &Valor) -> String {
    match v {
        Valor::Vacio => String::new(),
        Valor::Num(n) => n.to_string(),
        Valor::Texto(t) => t.clone(),
        Valor::Bool(b) => if *b { "VERDADERO" } else { "FALSO" }.into(),
        Valor::Error(e) => e.clone(),
    }
}

/// Celdas no vacías del CSV, con la fila y columna destino ya desplazadas.
pub fn celdas(filas: &[Vec<String>], f0: u32, c0: u32) -> R<Vec<(u32, u32, String)>> {
    let mut salida = Vec::new();
    for (i, fila) in filas.iter().enumerate() {
        for (j, t) in fila.iter().enumerate() {
            if t.is_empty() {
                continue;
            }
            let (f, c) = (f0 as usize + i, c0 as usize + j);
            if f >= MAX_FILAS as usize || c >= MAX_COLUMNAS as usize {
                return Err("El CSV no cabe en una hoja.".into());
            }
            salida.push((f as u32, c as u32, t.clone()));
        }
    }
    Ok(salida)
}

