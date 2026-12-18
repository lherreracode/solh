//! HTTP/1.1 mínimo para un servicio local: una petición por conexión.
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_CABECERA: usize = 16 * 1024;
/// Tope del cuerpo de una petición (el editor guarda archivos de hasta 16 MB).
const MAX_CUERPO: usize = 17 * 1024 * 1024;
/// Un cuerpo mayor que esto solo se lee si la cabecera ya demostró que la petición está autorizada.
const CUERPO_SIN_COMPROBAR: usize = 64 * 1024;
/// Espera máxima de cada lectura y de la petición entera: enviar un byte cada pocos segundos no retiene la conexión.
const ESPERA: Duration = Duration::from_secs(5);
const PLAZO: Duration = Duration::from_secs(30);

fn leer(flujo: &mut TcpStream, bloque: &mut [u8], limite: Instant) -> std::io::Result<usize> {
    let resta = limite.saturating_duration_since(Instant::now());
    if resta.is_zero() {
        return Err(std::io::ErrorKind::TimedOut.into());
    }
    flujo.set_read_timeout(Some(resta.min(ESPERA)))?;
    flujo.read(bloque)
}

/// En Linux, una lectura que agota su espera devuelve `WouldBlock`.
fn agotada(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    )
}

pub struct Peticion {
    pub metodo: String,
    pub ruta: String,
    pub consulta: Vec<(String, String)>,
    pub cabeceras: Vec<(String, String)>,
    pub cuerpo: Vec<u8>,
}

impl Peticion {
    pub fn cabecera(&self, nombre: &str) -> Option<&str> {
        self.cabeceras
            .iter()
            .find(|(k, _)| k == nombre)
            .map(|(_, v)| v.as_str())
    }
    pub fn param(&self, nombre: &str) -> Option<&str> {
        self.consulta
            .iter()
            .find(|(k, _)| k == nombre)
            .map(|(_, v)| v.as_str())
    }
}

/// Cabecera interna (no se envía): marca una respuesta que se puede mostrar en un marco del mismo origen (`frame-ancestors 'self'`).
pub const FONDOS_EN_LINEA: &str = "X-Solh-Fondos-En-Linea";
pub const MARCO_PROPIO: &str = "X-Solh-Marco-Propio";

pub struct Respuesta {
    pub mantener: bool,
    pub estado: u16,
    pub tipo: &'static str,
    pub cuerpo: Vec<u8>,
    /// Cuerpo compartido con la caché de estáticos: `responder` lo escribe sin clonar sus bytes.
    pub compartido: Option<Arc<Vec<u8>>>,
    /// Cabeceras adicionales (Content-Range, Accept-Ranges…).
    pub extra: Vec<(&'static str, String)>,
}

impl Respuesta {
    pub fn json(estado: u16, cuerpo: String) -> Self {
        Respuesta {
            estado,
            tipo: "application/json; charset=utf-8",
            cuerpo: cuerpo.into_bytes(),
            compartido: None,
            extra: Vec::new(),
            mantener: false,
        }
    }
    pub fn bytes(estado: u16, tipo: &'static str, cuerpo: Vec<u8>) -> Self {
        Respuesta {
            estado,
            tipo,
            cuerpo,
            compartido: None,
            extra: Vec::new(),
            mantener: false,
        }
    }
    /// Respuesta estática servida directamente desde la caché, sin copiar el cuerpo.
    pub fn compartido(estado: u16, tipo: &'static str, cuerpo: Arc<Vec<u8>>) -> Self {
        Respuesta {
            estado,
            tipo,
            cuerpo: Vec::new(),
            compartido: Some(cuerpo),
            extra: Vec::new(),
            mantener: false,
        }
    }
    pub fn error(estado: u16, mensaje: &str) -> Self {
        Respuesta::json(estado, serde_json::json!({"error": mensaje}).to_string())
    }
    /// Bytes que se envían: el compartido si lo hay, si no el propio.
    pub fn contenido(&self) -> &[u8] {
        self.compartido
            .as_deref()
            .map_or(&self.cuerpo, |c| c.as_slice())
    }
}

/// Quién puede enviar un cuerpo grande: se decide con la cabecera, antes de leerlo.
pub type Autorizar<'a> = &'a dyn Fn(&Peticion) -> Result<(), (u16, &'static str)>;

pub fn leer_peticion(
    flujo: &mut TcpStream,
    datos: &mut Vec<u8>,
    autorizar: Autorizar,
) -> Result<Option<Peticion>, (u16, &'static str)> {
    leer_con_plazo(flujo, datos, autorizar, PLAZO)
}

fn leer_con_plazo(
    flujo: &mut TcpStream,
    datos: &mut Vec<u8>,
    autorizar: Autorizar,
    plazo: Duration,
) -> Result<Option<Peticion>, (u16, &'static str)> {
    let limite = Instant::now() + plazo;
    let _ = flujo.set_write_timeout(Some(Duration::from_secs(10)));
    let mut bloque = [0u8; 2048];
    let mut desde = 0;
    let fin = loop {
        if let Some(p) = buscar(&datos[desde.min(datos.len())..], b"\r\n\r\n") {
            break desde + p;
        }
        if datos.len() > MAX_CABECERA {
            return Err((431, "Cabecera demasiado grande"));
        }
        // La marca puede partirse entre dos lecturas: la próxima búsqueda empieza 3 bytes antes del final.
        desde = datos.len().saturating_sub(3);
        match leer(flujo, &mut bloque, limite) {
            Ok(0) if datos.is_empty() => return Ok(None),
            Ok(0) => return Err((400, "Petición incompleta")),
            // Una conexión en espera de otra petición se cierra en silencio.
            Err(e) if agotada(&e) && datos.is_empty() => return Ok(None),
            Err(e) if agotada(&e) => return Err((408, "La petición tardó demasiado")),
            Err(_) => return Err((400, "Petición incompleta")),
            Ok(n) => datos.extend_from_slice(&bloque[..n]),
        }
    };
    let cabecera = String::from_utf8_lossy(&datos[..fin]).to_string();
    let mut lineas = cabecera.split("\r\n");
    let primera = lineas.next().unwrap_or("");
    let mut partes = primera.split(' ');
    let metodo = partes.next().unwrap_or("").to_string();
    let destino = partes.next().unwrap_or("");
    if metodo.is_empty() || !destino.starts_with('/') {
        return Err((400, "Petición no válida"));
    }
    let (ruta_cruda, consulta_cruda) = match destino.split_once('?') {
        Some((r, c)) => (r, c),
        None => (destino, ""),
    };
    let ruta = decodificar(ruta_cruda);
    let consulta = consulta_cruda
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decodificar(k), decodificar(v))
        })
        .collect();
    let cabeceras: Vec<(String, String)> = lineas
        .filter_map(|l| {
            l.split_once(':')
                .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        })
        .collect();
    let mut peticion = Peticion {
        metodo,
        ruta,
        consulta,
        cabeceras,
        cuerpo: Vec::new(),
    };
    // Se descarta el cuerpo, si lo hay, para cerrar la conexión sin errores.
    if let Some(largo) = peticion
        .cabecera("content-length")
        .and_then(|v| v.parse::<usize>().ok())
    {
        if largo > MAX_CUERPO {
            return Err((413, "Cuerpo demasiado grande"));
        }
        if largo > CUERPO_SIN_COMPROBAR {
            autorizar(&peticion)?;
        }
        let inicio_cuerpo = fin + 4;
        while datos.len() < inicio_cuerpo + largo {
            match leer(flujo, &mut bloque, limite) {
                Err(e) if agotada(&e) => return Err((408, "La petición tardó demasiado")),
                Ok(0) | Err(_) => return Err((400, "Cuerpo incompleto")),
                Ok(n) => datos.extend_from_slice(&bloque[..n]),
            }
        }
        peticion.cuerpo = datos[inicio_cuerpo..inicio_cuerpo + largo].to_vec();
        datos.drain(..inicio_cuerpo + largo);
        return Ok(Some(peticion));
    }
    datos.drain(..fin + 4);
    Ok(Some(peticion))
}

pub fn responder(flujo: &mut TcpStream, r: &Respuesta, solo_cabecera: bool) {
    let texto_estado = match r.estado {
        200 => "OK",
        202 => "Accepted",
        206 => "Partial Content",
        304 => "Not Modified",
        409 => "Conflict",
        415 => "Unsupported Media Type",
        416 => "Range Not Satisfiable",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Payload Too Large",
        421 => "Misdirected Request",
        423 => "Locked",
        503 => "Service Unavailable",
        431 => "Request Header Fields Too Large",
        _ => "Internal Server Error",
    };
    let extras: String = r
        .extra
        .iter()
        .filter(|(k, _)| *k != MARCO_PROPIO && *k != FONDOS_EN_LINEA)
        .map(|(k, v)| format!("{}: {}\r\n", k, v))
        .collect();
    let contenido = r.contenido();
    let marco = if r.tipo == "application/pdf" || r.extra.iter().any(|(k, _)| *k == MARCO_PROPIO) {
        "'self'"
    } else {
        "'none'"
    };
    let (fuentes, imagenes) = if r.extra.iter().any(|(k, _)| *k == FONDOS_EN_LINEA) {
        (
            " https://api.openverse.org https://api.artic.edu https://collectionapi.metmuseum.org https://openaccess-api.clevelandart.org",
            " https://images.unsplash.com https://picsum.photos https://fastly.picsum.photos https://eol.jsc.nasa.gov https://images-assets.nasa.gov https://cdn.star.nesdis.noaa.gov https://upload.wikimedia.org https://images.pexels.com https://www.artic.edu https://images.metmuseum.org https://openaccess-cdn.clevelandart.org",
        )
    } else {
        ("", "")
    };
    let cabecera = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{}{}X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'self'; connect-src 'self' https://api.open-meteo.com https://geocoding-api.open-meteo.com{fuentes}; img-src 'self' data: blob:{imagenes}; media-src 'self' blob:; style-src 'self' 'unsafe-inline'; frame-ancestors {marco}; base-uri 'none'; form-action 'none'\r\nConnection: {}\r\n\r\n",
        r.estado,
        texto_estado,
        r.tipo,
        contenido.len(),
        extras,
        r.extra.iter().find(|(k, _)| *k == "Cache-Control").map_or("Cache-Control: no-store\r\n".to_string(), |(_, v)| format!("Cache-Control: {}\r\n", v)),
        if r.mantener { "keep-alive" } else { "close" }
    );
    let _ = flujo.write_all(cabecera.as_bytes());
    if !solo_cabecera {
        let _ = flujo.write_all(contenido);
    }
    let _ = flujo.flush();
}

fn buscar(datos: &[u8], aguja: &[u8]) -> Option<usize> {
    datos.windows(aguja.len()).position(|w| w == aguja)
}

pub fn decodificar(texto: &str) -> String {
    let b = texto.as_bytes();
    let mut salida: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let h = |c: u8| (c as char).to_digit(16);
                if let (Some(a), Some(c)) = (h(b[i + 1]), h(b[i + 2])) {
                    salida.push((a * 16 + c) as u8);
                    i += 3;
                    continue;
                }
                salida.push(b'%');
                i += 1;
            }
            b'+' => {
                salida.push(b' ');
                i += 1;
            }
            c => {
                salida.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&salida).to_string()
}

pub fn tipo_de(ruta: &str) -> &'static str {
    // Las extensiones llegan tal cual del disco (`FOTO.JPG`, `433894.PDF`): sin pasarlas a minúsculas un PDF en mayúsculas se servía
    // como `octet-stream` y el visor lo bloqueaba (`frame-ancestors 'none'`).
    let extension = ruta.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "m4a" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "pdf" => "application/pdf",
        "txt" | "md" | "log" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

