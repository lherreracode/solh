//! Cliente HTTP del motor de Docker (socket Unix o TCP): conexión, lectura de la respuesta, errores legibles y codificación de rutas.
use super::*;

pub(super) enum Canal {
    U(UnixStream),
    T(TcpStream),
}
impl Read for Canal {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Canal::U(s) => s.read(b),
            Canal::T(s) => s.read(b),
        }
    }
}
impl Write for Canal {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        match self {
            Canal::U(s) => s.write(b),
            Canal::T(s) => s.write(b),
        }
    }
    fn flush(&mut self) -> std::io::Result<()> {
        match self {
            Canal::U(s) => s.flush(),
            Canal::T(s) => s.flush(),
        }
    }
}

pub(super) fn motor() -> String {
    crate::entorno::docker_host()
}

pub(super) fn conectar(plazo: Duration) -> Result<Canal, Error> {
    let h = motor();
    if let Some(ruta) = h.strip_prefix("unix://") {
        let s = UnixStream::connect(ruta).map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied => Error::Http(
                403,
                "Sin permiso para usar el socket de Docker indicado en DOCKER_HOST.".to_string(),
            ),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => Error::Http(
                503,
                "El motor de Docker sin root no está en marcha.".to_string(),
            ),
            _ => Error::Http(503, format!("No se pudo conectar con Docker: {}", e)),
        })?;
        let _ = s.set_read_timeout(Some(plazo));
        let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
        Ok(Canal::U(s))
    } else if let Some(dir) = h.strip_prefix("tcp://") {
        use std::net::ToSocketAddrs;
        let a = dir
            .to_socket_addrs()
            .ok()
            .and_then(|mut i| i.next())
            .ok_or(Error::Http(
                503,
                "La dirección de DOCKER_HOST no es válida.".to_string(),
            ))?;
        let s = TcpStream::connect_timeout(&a, Duration::from_secs(5)).map_err(|e| {
            Error::Http(
                503,
                format!("No se pudo conectar con Docker en {}: {}", dir, e),
            )
        })?;
        let _ = s.set_read_timeout(Some(plazo));
        let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
        Ok(Canal::T(s))
    } else {
        Err(Error::Http(
            503,
            "DOCKER_HOST debe ser unix:// o tcp:// (ssh:// no está admitido todavía).".into(),
        ))
    }
}

/// Envía la petición y entrega el cuerpo de la respuesta por trozos a `cb` (que devuelve false para cortar). Devuelve el estado HTTP.
pub(super) fn flujo(
    metodo: &str,
    ruta: &str,
    cuerpo: Option<&Value>,
    plazo: Duration,
    mut cb: impl FnMut(&[u8]) -> bool,
) -> Result<u16, Error> {
    let mut c = conectar(plazo)?;
    let datos = cuerpo.map(|v| v.to_string()).unwrap_or_default();
    let mut req = format!("{} {} HTTP/1.1\r\nHost: docker\r\nUser-Agent: solhd\r\nConnection: close\r\nAccept: application/json\r\n", metodo, ruta);
    if cuerpo.is_some() || metodo == "POST" {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            datos.len()
        ));
    }
    req.push_str("\r\n");
    req.push_str(&datos);
    c.write_all(req.as_bytes())
        .map_err(|e| Error::Http(503, format!("Docker no respondió: {}", e)))?;
    let mut r = BufReader::new(c);
    let mut linea = String::new();
    r.read_line(&mut linea)
        .map_err(|e| Error::Http(504, format!("Docker no respondió: {}", e)))?;
    let estado: u16 = linea
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or(Error::Http(
            502,
            "Respuesta no válida del motor Docker.".to_string(),
        ))?;
    let (mut chunked, mut largo) = (false, None::<usize>);
    loop {
        linea.clear();
        if r.read_line(&mut linea)
            .map_err(|e| Error::Http(504, e.to_string()))?
            == 0
        {
            break;
        }
        let l = linea.trim_end().to_ascii_lowercase();
        if l.is_empty() {
            break;
        }
        if let Some(v) = l.strip_prefix("transfer-encoding:") {
            chunked = v.contains("chunked");
        }
        if let Some(v) = l.strip_prefix("content-length:") {
            largo = v.trim().parse().ok();
        }
    }
    let mut buf = vec![0u8; 16 * 1024];
    if chunked {
        loop {
            linea.clear();
            if r.read_line(&mut linea)
                .map_err(|e| Error::Http(504, e.to_string()))?
                == 0
            {
                break;
            }
            let n = usize::from_str_radix(linea.trim().split(';').next().unwrap_or("0"), 16)
                .map_err(|_| Error::Http(502, "Trozo no válido del motor.".to_string()))?;
            if n == 0 {
                break;
            }
            let mut resto = n;
            while resto > 0 {
                let t = resto.min(buf.len());
                r.read_exact(&mut buf[..t])
                    .map_err(|e| Error::Http(504, e.to_string()))?;
                if !cb(&buf[..t]) {
                    return Ok(estado);
                }
                resto -= t;
            }
            let mut crlf = [0u8; 2];
            let _ = r.read_exact(&mut crlf);
        }
    } else {
        let mut falta = largo;
        loop {
            if falta == Some(0) {
                break;
            }
            let t = falta.map_or(buf.len(), |f| f.min(buf.len()));
            let n = match r.read(&mut buf[..t]) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::TimedOut =>
                {
                    return Err(Error::Http(
                        504,
                        "El motor Docker tardó demasiado en responder.".into(),
                    ))
                }
                Err(e) => return Err(Error::Http(504, e.to_string())),
            };
            if !cb(&buf[..n]) {
                return Ok(estado);
            }
            if let Some(f) = falta.as_mut() {
                *f -= n;
            }
        }
    }
    Ok(estado)
}

pub(super) fn mensaje_error(estado: u16, cuerpo: &[u8]) -> Error {
    let m = serde_json::from_slice::<Value>(cuerpo)
        .ok()
        .and_then(|v| v["message"].as_str().map(|s| s.to_string()))
        .unwrap_or_else(|| {
            String::from_utf8_lossy(cuerpo)
                .trim()
                .chars()
                .take(300)
                .collect()
        });
    Error::Http(
        if estado == 404 {
            404
        } else if estado == 409 {
            409
        } else {
            400
        },
        if m.is_empty() {
            format!("Docker respondió {}", estado)
        } else {
            m
        },
    )
}

/// Pide algo al motor y devuelve el cuerpo; los errores del motor salen con su mensaje.
pub(super) fn pedir(
    metodo: &str,
    ruta: &str,
    cuerpo: Option<&Value>,
    plazo: Duration,
) -> Result<Vec<u8>, Error> {
    let mut acc = Vec::new();
    let estado = flujo(metodo, ruta, cuerpo, plazo, |t| {
        acc.extend_from_slice(t);
        acc.len() <= MAX_CUERPO
    })?;
    if acc.len() > MAX_CUERPO {
        return Err(Error::Http(
            413,
            "La respuesta del motor es demasiado grande.".into(),
        ));
    }
    if estado >= 400 {
        return Err(mensaje_error(estado, &acc));
    }
    Ok(acc)
}
pub(crate) fn pedir_json(metodo: &str, ruta: &str, cuerpo: Option<&Value>) -> Resultado {
    let b = pedir(metodo, ruta, cuerpo, Duration::from_secs(30))?;
    if b.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(&b).map_err(|_| {
        Error::Http(
            502,
            "El motor Docker devolvió algo que no es JSON.".to_string(),
        )
    })
}

pub(super) fn codificar(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{:02X}", b)
            }
        })
        .collect()
}
