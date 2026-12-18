//! Cliente HTTP/1.1 mínimo sobre `native-tls`, como los demás complementos de SOLH: GET con cabeceras, redirecciones y cuerpo
//! por `Content-Length`, `chunked` o hasta el cierre, leído como flujo (los pesos pesan GB).
//!
//! Solo HTTPS. HTTP plano se acepta únicamente hacia 127.0.0.1, para las pruebas con un servidor local.
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use crate::Error;

const CONECTAR: Duration = Duration::from_secs(15);
const LEER: Duration = Duration::from_secs(60);
const MAX_REDIRECCIONES: usize = 5;
const MAX_CABECERAS: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Url {
    pub tls: bool,
    pub host: String,
    pub puerto: u16,
    /// Ruta y consulta, empieza con `/`.
    pub ruta: String,
}

impl Url {
    pub fn analizar(s: &str) -> Result<Self, Error> {
        let mal = || Error::Red(format!("URL no válida: {s}"));
        let (tls, resto) = if let Some(r) = s.strip_prefix("https://") {
            (true, r)
        } else if let Some(r) = s.strip_prefix("http://") {
            (false, r)
        } else {
            return Err(mal());
        };
        let (autoridad, ruta) = match resto.find('/') {
            Some(i) => (&resto[..i], &resto[i..]),
            None => (resto, "/"),
        };
        if autoridad.is_empty()
            || autoridad.contains('@')
            || ruta.chars().any(|c| c.is_control() || c == ' ')
        {
            return Err(mal());
        }
        let (host, puerto) = match autoridad.rsplit_once(':') {
            Some((h, p)) => (h, p.parse().map_err(|_| mal())?),
            None => (autoridad, if tls { 443 } else { 80 }),
        };
        let host_valido = host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if host.is_empty() || !host_valido {
            return Err(mal());
        }
        if !tls && host != "127.0.0.1" {
            return Err(Error::Red(format!("solo se usa HTTPS: {s}")));
        }
        Ok(Self {
            tls,
            host: host.to_ascii_lowercase(),
            puerto,
            ruta: ruta.to_owned(),
        })
    }

    /// Resuelve `Location` (absoluta o relativa a la raíz) contra esta URL.
    fn unir(&self, destino: &str) -> Result<Self, Error> {
        if destino.starts_with('/') && !destino.starts_with("//") {
            let esquema = if self.tls { "https" } else { "http" };
            return Url::analizar(&format!(
                "{esquema}://{}:{}{destino}",
                self.host, self.puerto
            ));
        }
        Url::analizar(destino)
    }
}

enum Conexion {
    Plana(TcpStream),
    Tls(Box<native_tls::TlsStream<TcpStream>>),
}

impl Read for Conexion {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Conexion::Plana(s) => s.read(b),
            Conexion::Tls(s) => s.read(b),
        }
    }
}

impl Write for Conexion {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        match self {
            Conexion::Plana(s) => s.write(b),
            Conexion::Tls(s) => s.write(b),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Conexion::Plana(s) => s.flush(),
            Conexion::Tls(s) => s.flush(),
        }
    }
}

enum Largo {
    Fijo(u64),
    Trozos { resta: u64, terminado: bool },
    HastaCerrar,
}

pub struct Respuesta {
    pub estado: u16,
    cabeceras: Vec<(String, String)>,
    lector: BufReader<Conexion>,
    largo: Largo,
}

impl Respuesta {
    /// Primera cabecera con ese nombre (sin distinguir mayúsculas).
    pub fn cabecera(&self, nombre: &str) -> Option<&str> {
        self.cabeceras
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(nombre))
            .map(|(_, v)| v.as_str())
    }

    /// `Content-Length`, si vino.
    pub fn largo(&self) -> Option<u64> {
        match self.largo {
            Largo::Fijo(n) => Some(n),
            _ => None,
        }
    }

    /// El cuerpo entero, hasta `maximo` bytes.
    pub fn leer_todo(mut self, maximo: usize) -> Result<Vec<u8>, Error> {
        let mut cuerpo = Vec::new();
        let leidos = (&mut self)
            .take(maximo as u64 + 1)
            .read_to_end(&mut cuerpo)
            .map_err(|e| Error::Red(e.to_string()))?;
        if leidos > maximo {
            return Err(Error::Red(format!("la respuesta pasa los {maximo} bytes")));
        }
        Ok(cuerpo)
    }
}

impl Read for Respuesta {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        if b.is_empty() {
            return Ok(0);
        }
        match &mut self.largo {
            Largo::Fijo(0) => Ok(0),
            Largo::Fijo(n) => {
                let tope = (*n).min(b.len() as u64) as usize;
                let leidos = self.lector.read(&mut b[..tope])?;
                if leidos == 0 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "la conexión se cerró antes de terminar",
                    ));
                }
                *n -= leidos as u64;
                Ok(leidos)
            }
            Largo::HastaCerrar => self.lector.read(b),
            Largo::Trozos { resta, terminado } => {
                if *terminado {
                    return Ok(0);
                }
                if *resta == 0 {
                    let mut linea = String::new();
                    self.lector.read_line(&mut linea)?;
                    let tam = linea.trim().split(';').next().unwrap_or("");
                    let tam = u64::from_str_radix(tam, 16).map_err(|_| {
                        std::io::Error::new(std::io::ErrorKind::InvalidData, "trozo mal formado")
                    })?;
                    if tam == 0 {
                        // Se descartan los trailers hasta la línea vacía.
                        loop {
                            let mut l = String::new();
                            if self.lector.read_line(&mut l)? == 0 || l.trim().is_empty() {
                                break;
                            }
                        }
                        *terminado = true;
                        return Ok(0);
                    }
                    *resta = tam;
                }
                let tope = (*resta).min(b.len() as u64) as usize;
                let leidos = self.lector.read(&mut b[..tope])?;
                if leidos == 0 {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "la conexión se cerró a mitad de un trozo",
                    ));
                }
                *resta -= leidos as u64;
                if *resta == 0 {
                    let mut fin = [0u8; 2];
                    self.lector.read_exact(&mut fin)?;
                }
                Ok(leidos)
            }
        }
    }
}

fn conectar(url: &Url) -> Result<Conexion, Error> {
    let red = |e: std::io::Error| Error::Red(format!("{}: {e}", url.host));
    let direcciones = (url.host.as_str(), url.puerto)
        .to_socket_addrs()
        .map_err(red)?;
    let mut ultimo = None;
    for d in direcciones {
        match TcpStream::connect_timeout(&d, CONECTAR) {
            Ok(s) => {
                s.set_read_timeout(Some(LEER)).map_err(red)?;
                s.set_write_timeout(Some(LEER)).map_err(red)?;
                if !url.tls {
                    return Ok(Conexion::Plana(s));
                }
                let tls = native_tls::TlsConnector::new()
                    .map_err(|e| Error::Red(format!("TLS no disponible: {e}")))?;
                let s = tls
                    .connect(&url.host, s)
                    .map_err(|e| Error::Red(format!("{}: {e}", url.host)))?;
                return Ok(Conexion::Tls(Box::new(s)));
            }
            Err(e) => ultimo = Some(e),
        }
    }
    Err(red(ultimo.unwrap_or_else(|| {
        std::io::Error::other("sin direcciones")
    })))
}

fn una_vez(url: &Url, cabeceras: &[(&str, &str)]) -> Result<Respuesta, Error> {
    let mut c = conectar(url)?;
    let mut pedido = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: solh-ia/{}\r\nAccept-Encoding: identity\r\nConnection: close\r\n",
        url.ruta,
        url.host,
        env!("CARGO_PKG_VERSION")
    );
    for (k, v) in cabeceras {
        if k.contains(['\r', '\n', ':']) || v.contains(['\r', '\n']) {
            return Err(Error::Red("cabecera no válida".into()));
        }
        pedido.push_str(&format!("{k}: {v}\r\n"));
    }
    pedido.push_str("\r\n");
    let red = |e: std::io::Error| Error::Red(format!("{}: {e}", url.host));
    c.write_all(pedido.as_bytes()).map_err(red)?;
    c.flush().map_err(red)?;

    let mut lector = BufReader::new(c);
    let mut leidos = 0;
    let mut linea = String::new();
    leidos += lector.read_line(&mut linea).map_err(red)?;
    let estado: u16 = linea
        .split_whitespace()
        .nth(1)
        .and_then(|e| e.parse().ok())
        .filter(|_| linea.starts_with("HTTP/1."))
        .ok_or_else(|| Error::Red(format!("{}: respuesta no válida", url.host)))?;
    let mut cabeceras = Vec::new();
    loop {
        let mut l = String::new();
        let n = lector.read_line(&mut l).map_err(red)?;
        leidos += n;
        if leidos > MAX_CABECERAS {
            return Err(Error::Red(format!(
                "{}: cabeceras demasiado largas",
                url.host
            )));
        }
        if n == 0 || l.trim_end().is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            cabeceras.push((k.trim().to_owned(), v.trim().to_owned()));
        }
    }
    let valor = |n: &str| {
        cabeceras
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(n))
            .map(|(_, v)| v.as_str())
    };
    let largo = if valor("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        Largo::Trozos {
            resta: 0,
            terminado: false,
        }
    } else if let Some(n) = valor("content-length") {
        Largo::Fijo(
            n.parse()
                .map_err(|_| Error::Red(format!("{}: Content-Length no válido", url.host)))?,
        )
    } else if estado == 204 || estado == 304 || (100..200).contains(&estado) {
        Largo::Fijo(0)
    } else {
        Largo::HastaCerrar
    };
    Ok(Respuesta {
        estado,
        cabeceras,
        lector,
        largo,
    })
}

/// GET siguiendo hasta 5 redirecciones (siempre a HTTPS). Devuelve la respuesta final, sea cual sea su estado.
pub fn get(url: &str, cabeceras: &[(&str, &str)]) -> Result<Respuesta, Error> {
    let mut actual = Url::analizar(url)?;
    for _ in 0..=MAX_REDIRECCIONES {
        let r = una_vez(&actual, cabeceras)?;
        if matches!(r.estado, 301 | 302 | 303 | 307 | 308) {
            let destino = r
                .cabecera("location")
                .ok_or_else(|| Error::Red(format!("{}: redirección sin Location", actual.host)))?
                .to_owned();
            let siguiente = actual.unir(&destino)?;
            if actual.tls && !siguiente.tls {
                return Err(Error::Red(format!(
                    "{}: redirección de HTTPS a HTTP",
                    actual.host
                )));
            }
            actual = siguiente;
            continue;
        }
        return Ok(r);
    }
    Err(Error::Red(format!("demasiadas redirecciones desde {url}")))
}
