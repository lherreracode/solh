//! Lectura y escritura de correo: cabeceras, MIME, codificaciones de transferencia y juegos de caracteres.
//! Todo con la biblioteca estándar: los correos se leen una vez, se guardan ya decodificados y no hace falta
//! un analizador completo. Se limita la profundidad y el número de partes para que un mensaje hostil no agote
//! la memoria del servicio.

use base64::{engine::general_purpose::STANDARD, Engine};
use std::fmt::Write as _;

mod salida;
pub use salida::*;

const MAX_PROFUNDIDAD: usize = 10;
const MAX_PARTES: usize = 200;
const MAX_TEXTO: usize = 16 * 1024 * 1024;

/// Cabeceras de una parte o de un mensaje. Las claves quedan en minúsculas y los valores desplegados.
#[derive(Clone, Debug, Default)]
pub struct Cabeceras(pub Vec<(String, String)>);

impl Cabeceras {
    pub fn parse(bloque: &[u8]) -> Self {
        let texto = String::from_utf8_lossy(bloque);
        let mut lista: Vec<(String, String)> = Vec::new();
        for linea in texto.lines() {
            let linea = linea.strip_suffix('\r').unwrap_or(linea);
            if linea.is_empty() {
                break;
            }
            if (linea.starts_with(' ') || linea.starts_with('\t')) && !lista.is_empty() {
                let ultimo = lista.last_mut().expect("hay una cabecera previa");
                ultimo.1.push(' ');
                ultimo.1.push_str(linea.trim());
                continue;
            }
            if let Some((clave, valor)) = linea.split_once(':') {
                lista.push((clave.trim().to_ascii_lowercase(), valor.trim().to_string()));
            }
        }
        Cabeceras(lista)
    }

    pub fn get(&self, clave: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == clave)
            .map(|(_, v)| v.as_str())
    }
}

/// Tipo de contenido con sus parámetros (`charset`, `boundary`, `name`…).
#[derive(Clone, Debug)]
pub struct Tipo {
    pub principal: String,
    pub sub: String,
    pub parametros: Vec<(String, String)>,
}

impl Tipo {
    pub fn parametro(&self, clave: &str) -> Option<&str> {
        self.parametros
            .iter()
            .find(|(k, _)| k == clave)
            .map(|(_, v)| v.as_str())
    }
    pub fn es(&self, principal: &str, sub: &str) -> bool {
        self.principal == principal && self.sub == sub
    }
    pub fn completo(&self) -> String {
        format!("{}/{}", self.principal, self.sub)
    }
}

/// Separa cabeceras y cuerpo; acepta CRLF y LF.
pub fn separar(crudo: &[u8]) -> (&[u8], &[u8]) {
    if let Some(p) = buscar(crudo, b"\r\n\r\n") {
        (&crudo[..p], &crudo[p + 4..])
    } else if let Some(p) = buscar(crudo, b"\n\n") {
        (&crudo[..p], &crudo[p + 2..])
    } else {
        (crudo, &[])
    }
}

fn buscar(datos: &[u8], aguja: &[u8]) -> Option<usize> {
    if aguja.is_empty() || datos.len() < aguja.len() {
        return None;
    }
    datos.windows(aguja.len()).position(|v| v == aguja)
}

/// Interpreta `Content-Type`. Sin cabecera, el valor por omisión de MIME es `text/plain`.
pub fn tipo(cabeceras: &Cabeceras) -> Tipo {
    let valor = cabeceras.get("content-type").unwrap_or("text/plain");
    let (base, resto) = match valor.split_once(';') {
        Some((b, r)) => (b.trim(), r),
        None => (valor.trim(), ""),
    };
    let (principal, sub) = base.split_once('/').unwrap_or((base, ""));
    let mut parametros = Vec::new();
    for trozo in resto.split(';') {
        if let Some((k, v)) = trozo.split_once('=') {
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|x| x.strip_suffix('"'))
                .unwrap_or(v);
            parametros.push((k.trim().to_ascii_lowercase(), v.to_string()));
        }
    }
    Tipo {
        principal: principal.trim().to_ascii_lowercase(),
        sub: sub.trim().to_ascii_lowercase(),
        parametros,
    }
}

/// Decodifica el cuerpo según `Content-Transfer-Encoding`.
fn decodificar_transferencia<'a>(
    cuerpo: &'a [u8],
    codificacion: &str,
) -> std::borrow::Cow<'a, [u8]> {
    match codificacion.trim().to_ascii_lowercase().as_str() {
        "base64" => {
            // Los correos parten el base64 en líneas: se ignoran los espacios en blanco.
            let limpio: Vec<u8> = cuerpo
                .iter()
                .copied()
                .filter(|b| !b.is_ascii_whitespace())
                .collect();
            STANDARD
                .decode(limpio)
                .map(std::borrow::Cow::Owned)
                .unwrap_or(std::borrow::Cow::Borrowed(cuerpo))
        }
        "quoted-printable" => decodificar_qp(cuerpo).into(),
        _ => cuerpo.into(),
    }
}

fn decodificar_qp(datos: &[u8]) -> Vec<u8> {
    let mut salida = Vec::with_capacity(datos.len());
    let mut i = 0;
    while i < datos.len() {
        match datos[i] {
            b'=' => {
                if i + 1 < datos.len() && datos[i + 1] == b'\n' {
                    i += 2; // continuación de línea
                } else if i + 2 < datos.len() && datos[i + 1] == b'\r' && datos[i + 2] == b'\n' {
                    i += 3;
                } else if i + 2 < datos.len() {
                    let h = |c: u8| (c as char).to_digit(16);
                    match (h(datos[i + 1]), h(datos[i + 2])) {
                        (Some(a), Some(b)) => {
                            salida.push((a * 16 + b) as u8);
                            i += 3;
                        }
                        _ => {
                            salida.push(b'=');
                            i += 1;
                        }
                    }
                } else {
                    salida.push(b'=');
                    i += 1;
                }
            }
            b => {
                salida.push(b);
                i += 1;
            }
        }
    }
    salida
}

/// Convierte bytes de un juego de caracteres a texto. Nunca falla: lo desconocido se interpreta como UTF-8
/// y, si no lo es, como Latin-1, para que el usuario siempre vea algo legible.
pub fn texto(bytes: &[u8], charset: &str) -> String {
    let c = charset.trim().trim_matches('"').to_ascii_lowercase();
    match c.as_str() {
        "" | "utf-8" | "utf8" | "us-ascii" | "ascii" => String::from_utf8_lossy(bytes).into_owned(),
        "iso-8859-1" | "iso8859-1" | "latin1" | "latin-1" | "l1" => latin1(bytes),
        "iso-8859-15" | "iso8859-15" | "latin9" | "latin-9" => latin15(bytes),
        "windows-1252" | "cp1252" | "cp-1252" => cp1252(bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(t) => t.to_string(),
            Err(_) => latin1(bytes),
        },
    }
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|b| *b as char).collect()
}

fn latin15(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| match b {
            0xA4 => '€',
            0xA6 => 'Š',
            0xA8 => 'š',
            0xB4 => 'Ž',
            0xB8 => 'ž',
            0xBC => 'Œ',
            0xBD => 'œ',
            0xBE => 'Ÿ',
            b => *b as char,
        })
        .collect()
}

fn cp1252(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| match b {
            0x80 => '€',
            0x82 => '‚',
            0x83 => 'ƒ',
            0x84 => '„',
            0x85 => '…',
            0x86 => '†',
            0x87 => '‡',
            0x88 => 'ˆ',
            0x89 => '‰',
            0x8A => 'Š',
            0x8B => '‹',
            0x8C => 'Œ',
            0x8E => 'Ž',
            0x91 => '‘',
            0x92 => '’',
            0x93 => '“',
            0x94 => '”',
            0x95 => '•',
            0x96 => '–',
            0x97 => '—',
            0x98 => '˜',
            0x99 => '™',
            0x9A => 'š',
            0x9B => '›',
            0x9C => 'œ',
            0x9E => 'ž',
            0x9F => 'Ÿ',
            b => *b as char,
        })
        .collect()
}

/// Decodifica las palabras codificadas de RFC 2047 (`=?UTF-8?B?…?=`).
pub fn cabecera(valor: &str) -> String {
    let mut salida = String::new();
    let mut resto = valor;
    let mut tras_palabra = false;
    while let Some(inicio) = resto.find("=?") {
        let antes = &resto[..inicio];
        // El espacio en blanco entre dos palabras codificadas no forma parte del texto.
        if !(tras_palabra && antes.trim().is_empty()) {
            salida.push_str(antes);
        }
        tras_palabra = false;
        let tras = &resto[inicio + 2..];
        let Some(fin) = tras.find("?=") else {
            salida.push_str("=?");
            resto = tras;
            continue;
        };
        let palabra = &tras[..fin];
        let campos: Vec<&str> = palabra.splitn(3, '?').collect();
        let mut valida = false;
        if campos.len() == 3 {
            let (juego, modo, datos) = (campos[0], campos[1].to_ascii_uppercase(), campos[2]);
            let bytes = match modo.as_str() {
                "B" => STANDARD.decode(datos).ok(),
                "Q" => Some(decodificar_qp(datos.replace('_', " ").as_bytes())),
                _ => None,
            };
            if let Some(bytes) = bytes {
                if !bytes.is_empty() || datos.is_empty() {
                    salida.push_str(&texto(&bytes, juego));
                    valida = true;
                }
            }
        }
        if !valida {
            // Una palabra mal formada se deja tal cual para no perder texto.
            salida.push_str("=?");
            salida.push_str(palabra);
            salida.push_str("?=");
        }
        tras_palabra = valida;
        resto = &tras[fin + 2..];
    }
    salida.push_str(resto);
    salida.trim().to_string()
}

/// Devuelve los cuerpos de las partes separadas por el límite, sin los delimitadores.
fn cortar_multipart<'a>(cuerpo: &'a [u8], limite: &str) -> Vec<&'a [u8]> {
    let aguja = format!("--{}", limite);
    let aguja = aguja.as_bytes();
    struct Marca {
        contenido: usize,   // primer byte después de la línea del delimitador
        delimitador: usize, // primer byte del delimitador
        fin: bool,
    }
    let mut marcas: Vec<Marca> = Vec::new();
    let mut i = 0;
    while let Some(p) = buscar(&cuerpo[i..], aguja) {
        let pos = i + p;
        let en_linea = pos == 0 || cuerpo[pos - 1] == b'\n';
        if en_linea {
            let mut j = pos + aguja.len();
            let fin = cuerpo.get(j..j + 2) == Some(b"--".as_slice());
            while j < cuerpo.len() && cuerpo[j] != b'\n' {
                j += 1;
            }
            if j < cuerpo.len() {
                j += 1;
            }
            marcas.push(Marca {
                contenido: j,
                delimitador: pos,
                fin,
            });
            i = j;
        } else {
            i = pos + aguja.len();
        }
    }
    let mut trozos = Vec::new();
    for (n, marca) in marcas.iter().enumerate() {
        if marca.fin {
            break;
        }
        let Some(siguiente) = marcas.get(n + 1) else {
            break;
        };
        let mut fin = siguiente.delimitador;
        // El CRLF anterior al delimitador pertenece al delimitador, no a la parte.
        if fin >= 2 && &cuerpo[fin - 2..fin] == b"\r\n" {
            fin -= 2;
        } else if fin >= 1 && cuerpo[fin - 1] == b'\n' {
            fin -= 1;
        }
        if fin > marca.contenido {
            trozos.push(&cuerpo[marca.contenido..fin]);
        }
    }
    trozos
}

/// Un adjunto decodificado.
pub struct Adjunto {
    pub nombre: String,
    pub tipo: String,
    pub datos: Vec<u8>,
}

#[derive(Default)]
pub struct Contenido {
    pub texto: Option<String>,
    pub html: Option<String>,
    pub adjuntos: Vec<Adjunto>,
}

#[derive(Default)]
struct Lector {
    contenido: Contenido,
    partes: usize,
    candidatos: usize,
    guardar_adjuntos: bool,
}

pub fn contenido(crudo: &[u8]) -> Contenido {
    let mut lector = Lector {
        guardar_adjuntos: true,
        ..Default::default()
    };
    lector.leer(crudo, 0);
    lector.contenido
}

/// Para mostrar el mensaje, los nombres y tamaños de sus adjuntos ya están en SQLite.
pub fn contenido_lectura(crudo: &[u8]) -> Contenido {
    let mut lector = Lector::default();
    lector.leer(crudo, 0);
    // En este extremo el lector completo decide qué adjuntos cuentan para el límite
    // según su tamaño decodificado, que puede afectar a la selección del texto posterior.
    if lector.candidatos >= 100 {
        return contenido(crudo);
    }
    lector.contenido
}

impl Lector {
    fn leer(&mut self, crudo: &[u8], nivel: usize) {
        let (cab, cuerpo) = separar(crudo);
        let cabeceras = Cabeceras::parse(cab);
        let tipo = tipo(&cabeceras);
        let codificacion = cabeceras.get("content-transfer-encoding").unwrap_or("7bit");
        if tipo.principal == "multipart" {
            if nivel < MAX_PROFUNDIDAD && self.partes < MAX_PARTES {
                if let Some(limite) = tipo.parametro("boundary") {
                    let datos = decodificar_transferencia(cuerpo, codificacion);
                    for parte in cortar_multipart(&datos, limite) {
                        if self.partes >= MAX_PARTES {
                            break;
                        }
                        self.partes += 1;
                        self.leer(parte, nivel + 1);
                    }
                }
            }
            return;
        }
        if self.contenido.adjuntos.len() >= 100 {
            return;
        }
        let nombre = tipo
            .parametro("name")
            .map(str::to_owned)
            .or_else(|| {
                cabeceras
                    .get("content-disposition")
                    .and_then(|d| parametro_desposicion(d, "filename"))
            })
            .map(|n| cabecera(&n))
            .filter(|n| !n.is_empty());
        if let Some(nombre) = nombre {
            self.candidatos += 1;
            if self.guardar_adjuntos {
                let datos = decodificar_transferencia(cuerpo, codificacion);
                if datos.len() <= MAX_TEXTO {
                    let tipo = tipo.completo();
                    let tipo = if tipo == "/" {
                        "application/octet-stream".into()
                    } else {
                        tipo
                    };
                    self.contenido.adjuntos.push(Adjunto {
                        nombre,
                        tipo,
                        datos: datos.into_owned(),
                    });
                }
            }
            return;
        }
        let destino = if tipo.es("text", "plain") {
            &mut self.contenido.texto
        } else if tipo.es("text", "html") {
            &mut self.contenido.html
        } else {
            return;
        };
        if destino.is_none() {
            let datos = decodificar_transferencia(cuerpo, codificacion);
            let mut t = texto(&datos, tipo.parametro("charset").unwrap_or("utf-8"));
            t.truncate(t.floor_char_boundary(MAX_TEXTO));
            *destino = Some(t);
        }
    }
}

/// Extrae un parámetro de `Content-Disposition: attachment; filename="…"`.
fn parametro_desposicion(valor: &str, clave: &str) -> Option<String> {
    valor.split(';').skip(1).find_map(|trozo| {
        let (k, v) = trozo.split_once('=')?;
        if k.trim().eq_ignore_ascii_case(clave) {
            let v = v.trim();
            Some(
                v.strip_prefix('"')
                    .and_then(|x| x.strip_suffix('"'))
                    .unwrap_or(v)
                    .to_string(),
            )
        } else {
            None
        }
    })
}

/// Texto plano aproximado de un HTML, para el extracto de la lista y para citar al responder.
/// Las etiquetas de bloque se traducen a saltos de línea y el espacio en blanco se colapsa.
pub fn sin_html(html: &str) -> String {
    const BLOQUES: &[&str] = &[
        "p",
        "div",
        "br",
        "tr",
        "li",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "blockquote",
        "pre",
        "hr",
        "table",
        "ul",
        "ol",
        "dl",
        "dt",
        "dd",
    ];
    let mut salida = String::with_capacity(html.len() / 2);
    let mut resto = html;
    while let Some(pos) = resto.find('<') {
        salida.push_str(&resto[..pos]);
        let Some(fin) = resto[pos..].find('>') else {
            break;
        };
        let etiqueta = &resto[pos + 1..pos + fin];
        let nombre = etiqueta
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if BLOQUES.contains(&nombre.as_str()) {
            salida.push('\n');
        }
        resto = &resto[pos + fin + 1..];
        if !etiqueta.starts_with('/') && !etiqueta.ends_with('/') {
            resto = super::html::saltar_contenido(&nombre, resto);
        }
    }
    salida.push_str(resto);
    let mut resultado = String::with_capacity(salida.len());
    for l in salida.lines() {
        let l = l.split_whitespace().collect::<Vec<_>>().join(" ");
        if l.is_empty() {
            continue;
        }
        if !resultado.is_empty() {
            resultado.push('\n');
        }
        resultado.push_str(&l);
    }
    resultado
}

/// Dirección de correo de un valor tipo `Nombre <a@b>` o `a@b`. Vacío si no hay ninguna.
pub fn direccion(valor: &str) -> String {
    if let (Some(i), Some(j)) = (valor.rfind('<'), valor.rfind('>')) {
        if j > i {
            return valor[i + 1..j].trim().to_string();
        }
    }
    valor
        .split_whitespace()
        .find(|t| t.contains('@'))
        .unwrap_or("")
        .trim_matches(|c: char| c == ',' || c == ';' || c == '"')
        .to_string()
}

/// Convierte una fecha RFC 2822 a milisegundos desde la época. Devuelve 0 si no se entiende.
pub fn fecha(valor: &str) -> i64 {
    let limpio = valor.split('(').next().unwrap_or(valor).trim(); // quita comentarios de zona
    let mut partes = limpio.split_whitespace();
    let mut primera = partes.next().unwrap_or("");
    if primera.ends_with(',') && !primera.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        primera = partes.next().unwrap_or("");
    }
    let dia: i64 = match primera.trim_end_matches(',').parse() {
        Ok(d) => d,
        Err(_) => return 0,
    };
    let mes = match partes.next().unwrap_or("").to_ascii_lowercase().as_str() {
        "jan" => 1,
        "feb" => 2,
        "mar" => 3,
        "apr" => 4,
        "may" => 5,
        "jun" => 6,
        "jul" => 7,
        "aug" => 8,
        "sep" => 9,
        "oct" => 10,
        "nov" => 11,
        "dec" => 12,
        _ => return 0,
    };
    let anio: i64 = match partes.next().and_then(|a| a.parse().ok()) {
        Some(a) if a >= 1900 => a,
        Some(a) if a >= 70 => 1900 + a,
        Some(a) => 2000 + a,
        None => return 0,
    };
    let hora = partes.next().unwrap_or("00:00:00");
    let mut hms = hora.split(':').map(|x| x.parse::<i64>().unwrap_or(0));
    let (h, m, s) = (
        hms.next().unwrap_or(0),
        hms.next().unwrap_or(0),
        hms.next().unwrap_or(0),
    );
    let zona = partes.next().unwrap_or("+0000");
    let desfase = if zona.len() == 5 && (zona.starts_with('+') || zona.starts_with('-')) {
        let signo: i64 = if zona.starts_with('-') { -1 } else { 1 };
        let hh: i64 = zona[1..3].parse().unwrap_or(0);
        let mm: i64 = zona[3..5].parse().unwrap_or(0);
        signo * (hh * 3600 + mm * 60)
    } else {
        0
    };
    let segundos = dias_desde_epoca(anio, mes, dia) * 86_400 + h * 3600 + m * 60 + s - desfase;
    segundos * 1000
}

/// Días desde 1970-01-01 (algoritmo civil de Howard Hinnant).
fn dias_desde_epoca(anio: i64, mes: i64, dia: i64) -> i64 {
    let y = if mes <= 2 { anio - 1 } else { anio };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (mes + 9) % 12;
    let doy = (153 * mp + 2) / 5 + dia - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Fecha RFC 2822 en UTC para los mensajes que se envían.
pub fn fecha_rfc(ms: i64) -> String {
    let segundos = ms / 1000;
    let dias = segundos.div_euclid(86_400);
    let resto = segundos.rem_euclid(86_400);
    let (anio, mes, dia) = fecha_civil(dias);
    let meses = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let dias_semana = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} +0000",
        dias_semana[dias.rem_euclid(7) as usize],
        dia,
        meses[(mes - 1) as usize],
        anio,
        resto / 3600,
        (resto % 3600) / 60,
        resto % 60
    )
}

fn fecha_civil(dias: i64) -> (i64, i64, i64) {
    let z = dias + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod pruebas;
