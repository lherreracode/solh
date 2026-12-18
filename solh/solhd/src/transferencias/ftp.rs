//! Servidores FTP y FTPS.
use super::*;
use suppaftp::native_tls::TlsConnector;
use suppaftp::{FtpError, ImplFtpStream, Mode, NativeTlsConnector, NativeTlsFtpStream, TlsStream};

/// Whether the lines of a `LIST` show `nombre` as a folder (`false`: a link or a file). `None` if no line that can be read names it.
pub fn carpeta_en_list(lineas: &[String], nombre: &str) -> Option<bool> {
    lineas
        .iter()
        .filter_map(|l| l.parse::<suppaftp::list::File>().ok())
        .find(|f| f.name() == nombre)
        .map(|f| f.is_directory() && !f.is_symlink())
}

pub struct Ftp<T: TlsStream>(ImplFtpStream<T>);

pub(super) fn codigo(e: &FtpError) -> Option<u32> {
    match e {
        FtpError::UnexpectedResponse(r) => Some(r.status as u32),
        _ => None,
    }
}

/// Una línea de MLSD: `type=file;size=12;modify=…; nombre`.
pub fn leer_mlsd(linea: &str) -> Option<Fila> {
    let (hechos, nombre) = linea.split_once("; ").or_else(|| linea.split_once(' '))?;
    let (mut tipo, mut tamano) = (String::new(), None);
    for h in hechos.split(';') {
        if let Some((k, v)) = h.split_once('=') {
            if k.eq_ignore_ascii_case("type") {
                tipo = v.to_ascii_lowercase();
            } else if k.eq_ignore_ascii_case("size") {
                tamano = v.parse().ok();
            }
        }
    }
    if tipo == "cdir" || tipo == "pdir" {
        return None;
    }
    Some(Fila {
        nombre: nombre.to_string(),
        carpeta: tipo == "dir",
        tamano: Some(tamano.unwrap_or(0)),
    })
}

impl<T: TlsStream> Ftp<T> {
    fn listar_ftp(&mut self, ruta: &str) -> R<(String, Vec<Fila>)> {
        self.0.cwd(ruta)?;
        let filas = match self.0.mlsd(None) {
            Ok(lineas) => lineas.iter().filter_map(|l| leer_mlsd(l)).collect(),
            Err(e) if matches!(codigo(&e), Some(500 | 501 | 502 | 504)) => {
                // Servidor sin MLSD: se lista por nombres y se prueba cada uno para saber si es carpeta.
                let lista = match self.0.nlst(None) {
                    Ok(l) => l,
                    Err(e) if codigo(&e) == Some(550) => vec![],
                    Err(e) => return Err(e.into()),
                };
                let actual = self.0.pwd()?;
                let mut filas = Vec::new();
                for entrada in lista.iter().take(2000) {
                    let n = basename(entrada.trim_end_matches('/')).to_string();
                    if n.is_empty() || n == "." || n == ".." || n.contains(['\r', '\n', '\0']) {
                        continue;
                    }
                    let carpeta = if self.0.cwd(&n).is_ok() {
                        self.0.cwd(&actual)?;
                        true
                    } else {
                        false
                    };
                    filas.push(Fila {
                        nombre: n,
                        carpeta,
                        tamano: None,
                    });
                }
                filas
            }
            Err(e) => return Err(e.into()),
        };
        Ok((self.0.pwd()?, filas))
    }

    /// Asks the parent folder how it sees `ruta`: with `MLSD`, or with `LIST` on servers without it, whose name listing follows links.
    fn es_carpeta_propia(&mut self, ruta: &str) -> R<bool> {
        let nombre = basename(ruta).to_string();
        let padre = dirname(ruta);
        if !padre.is_empty() {
            self.0.cwd(&padre)?;
        }
        match self.0.mlsd(None) {
            Ok(lineas) => Ok(lineas
                .iter()
                .filter_map(|l| leer_mlsd(l))
                .any(|f| f.nombre == nombre && f.carpeta)),
            Err(e) if matches!(codigo(&e), Some(500 | 501 | 502 | 504)) => {
                // `-a` shows hidden entries; a server that takes it as a path gets a plain `LIST`.
                let mut vista = self
                    .0
                    .list(Some("-a"))
                    .ok()
                    .and_then(|l| carpeta_en_list(&l, &nombre));
                if vista.is_none() {
                    vista = carpeta_en_list(&self.0.list(None)?, &nombre);
                }
                vista.ok_or_else(|| {
                    Fallo::Msg(format!(
                        "No se puede comprobar si «{ruta}» es un enlace: su contenido no se toca."
                    ))
                })
            }
            Err(e) => Err(e.into()),
        }
    }
}

impl<T: TlsStream> Remoto for Ftp<T> {
    fn listar(&mut self, ruta: &str) -> R<(String, Vec<Fila>)> {
        self.listar_ftp(ruta)
    }
    fn carpeta_real(&mut self, ruta: &str) -> R<bool> {
        self.es_carpeta_propia(ruta)
    }
    fn bajar(&mut self, ruta: &str, destino: &mut dyn Write) -> R<()> {
        self.0.transfer_type(suppaftp::types::FileType::Binary)?;
        self.0.retr(ruta, |entrada| {
            std::io::copy(entrada, destino).map_err(FtpError::ConnectionError)
        })?;
        Ok(())
    }
    fn subir(&mut self, ruta: &str, mut origen: &mut dyn Read) -> R<()> {
        let temporal = temporal_remoto(ruta);
        let r = (|| -> R<()> {
            self.0.transfer_type(suppaftp::types::FileType::Binary)?;
            self.0.put_file(&temporal, &mut origen)?;
            comprobar_cancelacion()?;
            let (_, filas) = self.listar_ftp(&dirname(ruta))?;
            if filas.iter().any(|f| f.nombre == basename(ruta)) {
                return msg("Ya existe un archivo con ese nombre en el servidor.");
            }
            self.0.rename(&temporal, &ruta.to_string())?;
            Ok(())
        })();
        let _ = self.0.rm(&temporal); // si ya se renombró, no existe y falla sin importar
        r
    }
    fn reemplazar(&mut self, ruta: &str, mut origen: &mut dyn Read) -> R<()> {
        let temporal = temporal_remoto(ruta);
        let r = (|| -> R<()> {
            self.0.transfer_type(suppaftp::types::FileType::Binary)?;
            self.0.put_file(&temporal, &mut origen)?;
            comprobar_cancelacion()?;
            self.0.rename(&temporal, &ruta.to_string())?;
            Ok(())
        })();
        if r.is_err() {
            let _ = self.0.rm(&temporal);
        }
        r
    }
    fn operar(&mut self, accion: &str, ruta: &str, otro: &str, carpeta: bool) -> R<()> {
        match accion {
            "crear" => self.0.mkdir(ruta)?,
            "renombrar" => {
                let (_, filas) = self.listar_ftp(&dirname(otro))?;
                if filas.iter().any(|f| f.nombre == basename(otro)) {
                    return msg("Ya existe ese nombre en el servidor.");
                }
                self.0.rename(&ruta.to_string(), &otro.to_string())?;
            }
            _ if carpeta => {
                // Some servers refuse to remove the working directory, where listing the folder left the session.
                let padre = dirname(ruta);
                if !padre.is_empty() {
                    self.0.cwd(&padre)?;
                }
                self.0.rmdir(ruta)?
            }
            _ => self.0.rm(ruta)?,
        }
        Ok(())
    }
}

/// Un nombre puede resolver a varias direcciones (p. ej. `localhost` → ::1 y 127.0.0.1): se usa la primera que responde.
pub(super) fn primera_que_conecta(direcciones: &[std::net::SocketAddr]) -> R<std::net::SocketAddr> {
    let mut ultimo = None;
    for d in direcciones {
        match std::net::TcpStream::connect_timeout(d, PLAZO_CONEXION) {
            Ok(_) => return Ok(*d),
            Err(e) => ultimo = Some(e),
        }
    }
    Err(Fallo::Msg(format!(
        "No se pudo conectar: {}",
        ultimo.map_or_else(|| "sin direcciones".to_string(), |e| e.to_string())
    )))
}

/// Which server certificates a TLS connection accepts.
#[derive(Debug, Clone)]
enum Confianza {
    /// Signed by a trusted authority and issued for the server name (the default).
    Sistema,
    /// Exactly the certificate the user accepted (its SHA-256 fingerprint), whatever its name or issuer: for servers whose certificate is for another
    /// name (shared hosting, connecting by IP) or self-signed. Checked on every connection, control and data.
    Huella(String),
    /// Only to show the user the fingerprint: the handshake is completed to read the certificate and the connection is dropped before the credentials go out.
    Sondear(Arc<Mutex<Option<String>>>),
}

#[derive(Debug)]
struct InicioTls(NativeTlsConnector, Arc<AtomicBool>, Confianza);

impl suppaftp::TlsConnector for InicioTls {
    type Stream = <NativeTlsConnector as suppaftp::TlsConnector>::Stream;

    fn connect(
        &self,
        dominio: &str,
        socket: std::net::TcpStream,
    ) -> suppaftp::FtpResult<Self::Stream> {
        self.1.store(true, Ordering::Relaxed);
        let mut s = self.0.connect(dominio, socket)?;
        match &self.2 {
            Confianza::Sistema => Ok(s),
            Confianza::Huella(fijada) => match huella_tls(&mut s) {
                Some(h) if &h == fijada => Ok(s),
                _ => Err(FtpError::SecureError(
                    "El certificado del servidor no es el que aceptaste.".into(),
                )),
            },
            Confianza::Sondear(vista) => {
                *crate::bloquear(vista) = huella_tls(&mut s);
                Err(FtpError::SecureError("Solo se leyó el certificado.".into()))
            }
        }
    }
}

/// SHA-256 fingerprint of the server certificate of a TLS connection, in the same form as the SFTP ones (`SHA256:` and base64 without padding).
fn huella_tls(s: &mut <NativeTlsConnector as suppaftp::TlsConnector>::Stream) -> Option<String> {
    let der = s.mut_ref().peer_certificate().ok()??.to_der().ok()?;
    Some(huella_der(&der))
}

pub(super) fn huella_der(der: &[u8]) -> String {
    use base64::Engine;
    let resumen = ring::digest::digest(&ring::digest::SHA256, der);
    format!(
        "SHA256:{}",
        base64::engine::general_purpose::STANDARD_NO_PAD.encode(resumen.as_ref())
    )
}

/// Did the TLS handshake fail because the certificate could not be verified (wrong name, unknown issuer, expired), as OpenSSL words it?
pub(super) fn es_error_de_certificado(mensaje: &str) -> bool {
    mensaje.contains("certificate verify failed")
}

/// Opens an FTPS session (AUTH TLS before the credentials) accepting the certificates `confianza` allows.
fn abrir_ftps(
    direcciones: &[std::net::SocketAddr],
    servidor: &str,
    usuario: &str,
    clave: &str,
    confianza: Confianza,
    tls_iniciado: &Arc<AtomicBool>,
) -> Result<Box<dyn Remoto>, FtpError> {
    let conector = match confianza {
        Confianza::Sistema => TlsConnector::new(),
        // The fingerprint replaces the authority and name checks (see `InicioTls::connect`).
        _ => TlsConnector::builder()
            .danger_accept_invalid_certs(true)
            .danger_accept_invalid_hostnames(true)
            .build(),
    }
    .map_err(|e| FtpError::SecureError(e.to_string()))?;
    let conector = InicioTls(
        NativeTlsConnector::from(conector),
        Arc::clone(tls_iniciado),
        confianza,
    );
    let mut c = NativeTlsFtpStream::connect_timeout(
        primera_que_conecta(direcciones).map_err(|e| {
            FtpError::SecureError(match e {
                Fallo::Msg(m) | Fallo::Huella(m) => m,
            })
        })?,
        PLAZO_CONEXION,
    )?
    .into_secure(conector, servidor)?;
    c.set_mode(Mode::Passive);
    c.set_passive_nat_workaround(true);
    c.login(usuario, clave)?;
    Ok(Box::new(Ftp(c)))
}

pub(super) fn conectar_ftp(
    protocolo: &str,
    servidor: &str,
    puerto: u16,
    usuario: &str,
    clave: &str,
    fijada: &str,
) -> R<Box<dyn Remoto>> {
    use std::net::ToSocketAddrs;
    let direcciones: Vec<std::net::SocketAddr> = (servidor, puerto).to_socket_addrs()?.collect();
    if direcciones.is_empty() {
        return msg("No se pudo resolver el servidor.");
    }
    let (usuario, clave) = if usuario.is_empty() {
        (
            "anonymous",
            if clave.is_empty() {
                "solh@localhost"
            } else {
                clave
            },
        )
    } else {
        (usuario, clave)
    };
    if matches!(protocolo, "ftps" | "ftp-auto") {
        // AUTH TLS precede a las credenciales. El modo automático vuelve a FTP solo si
        // el servidor rechazó AUTH TLS, antes de iniciar el intercambio cifrado.
        let tls_iniciado = Arc::new(AtomicBool::new(false));
        match abrir_ftps(
            &direcciones,
            servidor,
            usuario,
            clave,
            Confianza::Sistema,
            &tls_iniciado,
        ) {
            Ok(c) => return Ok(c),
            // The certificate is not valid for this name or not from a known authority: the one the user accepted is used, if it is this one;
            // otherwise the user is shown its fingerprint (as with SFTP) and nothing more is sent to the server.
            Err(FtpError::SecureError(m)) if es_error_de_certificado(&m) => {
                if !fijada.is_empty() {
                    match abrir_ftps(
                        &direcciones,
                        servidor,
                        usuario,
                        clave,
                        Confianza::Huella(fijada.to_owned()),
                        &tls_iniciado,
                    ) {
                        Ok(c) => return Ok(c),
                        Err(FtpError::SecureError(_)) => {}
                        Err(e) => return Err(e.into()),
                    }
                }
                let vista = Arc::new(Mutex::new(None));
                let _ = abrir_ftps(
                    &direcciones,
                    servidor,
                    "",
                    "",
                    Confianza::Sondear(Arc::clone(&vista)),
                    &tls_iniciado,
                );
                let vista = crate::bloquear(&vista).take();
                return match vista {
                    Some(h) => Err(Fallo::Huella(h)),
                    None => Err(Fallo::Msg(format!(
                        "El certificado del servidor no es válido: {m}"
                    ))),
                };
            }
            Err(e)
                if protocolo == "ftp-auto"
                    && !tls_iniciado.load(Ordering::Relaxed)
                    && matches!(codigo(&e), Some(500 | 502 | 504)) => {}
            Err(e) => return Err(e.into()),
        }
    }
    let mut c =
        suppaftp::FtpStream::connect_timeout(primera_que_conecta(&direcciones)?, PLAZO_CONEXION)?;
    c.set_mode(Mode::Passive);
    c.set_passive_nat_workaround(true);
    c.login(usuario, clave)?;
    Ok(Box::new(Ftp(c)))
}

