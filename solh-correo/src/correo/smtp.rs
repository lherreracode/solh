//! Cliente SMTP mínimo con TLS: saludo, EHLO, autenticación con contraseña y envío de un mensaje ya armado.
//! Distingue un rechazo anterior a `DATA` de uno posterior: en el segundo caso el servidor pudo haber
//! aceptado el mensaje y la interfaz debe pedir revisión antes de reenviar.

use base64::{engine::general_purpose::STANDARD, Engine};
use native_tls::TlsStream;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const ESPERA: Duration = Duration::from_secs(30);
const MAX_RESPUESTA: usize = 64 * 1024;
const MAX_LINEAS_EHLO: usize = 100;

/// Se corta mientras llega: no se guarda entera una línea que nunca termina.
fn linea_acotada(f: &mut impl BufRead) -> std::io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    f.take(MAX_RESPUESTA as u64 + 1)
        .read_until(b'\n', &mut buf)?;
    Ok(buf)
}

#[derive(Debug)]
pub enum Fallo {
    /// No se llegó a enviar el mensaje completo: reintentar es seguro.
    /// `permanente` marca un rechazo del servidor (5xx): reintentar no sirve y la cola debe darlo por fallido.
    Antes { mensaje: String, permanente: bool },
    /// Se envió el punto final y no se pudo confirmar: el mensaje pudo salir.
    SinConfirmar(String),
}

impl Fallo {
    pub fn mensaje(&self) -> &str {
        match self {
            Fallo::Antes { mensaje, .. } | Fallo::SinConfirmar(mensaje) => mensaje,
        }
    }
    pub fn sin_confirmar(&self) -> bool {
        matches!(self, Fallo::SinConfirmar(_))
    }
    /// Un rechazo del servidor no se reintenta; un corte de red sí.
    pub fn permanente(&self) -> bool {
        matches!(
            self,
            Fallo::Antes {
                permanente: true,
                ..
            }
        )
    }
    fn antes(mensaje: impl Into<String>) -> Fallo {
        Fallo::Antes {
            mensaje: mensaje.into(),
            permanente: false,
        }
    }
}

/// Respuesta no satisfactoria a una orden. El código 0 indica que no hubo respuesta (corte de red).
struct Rechazo {
    codigo: u16,
    texto: String,
}

impl Rechazo {
    /// Un 5xx es definitivo; un 4xx o un corte de red se pueden reintentar.
    fn permanente(&self) -> bool {
        self.codigo >= 500
    }
    fn a_fallo(self) -> Fallo {
        let permanente = self.permanente();
        Fallo::Antes {
            mensaje: self.texto,
            permanente,
        }
    }
}

enum Canal {
    Tls(BufReader<TlsStream<TcpStream>>),
    Plano(BufReader<TcpStream>),
}

impl Canal {
    fn leer_linea(&mut self) -> Result<String, String> {
        let leida = match self {
            Canal::Tls(f) => linea_acotada(f),
            Canal::Plano(f) => linea_acotada(f),
        };
        let mut buf = leida.map_err(|e| format!("La conexión SMTP falló: {}", e))?;
        if buf.len() > MAX_RESPUESTA {
            return Err("El servidor SMTP respondió algo demasiado largo.".into());
        }
        while buf.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
            buf.pop();
        }
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    fn escribir(&mut self, datos: &[u8]) -> Result<(), String> {
        match self {
            Canal::Tls(f) => f.get_mut().write_all(datos),
            Canal::Plano(f) => f.get_mut().write_all(datos),
        }
        .map_err(|e| format!("No se pudo enviar al servidor SMTP: {}", e))
    }
}

pub struct Destino {
    pub host: String,
    pub puerto: u16,
    pub tls: String,
    pub usuario: String,
    pub clave: String,
    pub de_email: String,
    /// `clave` es un token OAuth de acceso: se presenta con XOAUTH2 en lugar de PLAIN.
    pub oauth: bool,
}

/// Comprueba que se pueda saludar, cifrar y autenticar, sin enviar nada.
pub fn verificar(d: &Destino) -> Result<(), Fallo> {
    let mut c = preparar(d)?;
    let _ = c.orden("QUIT", &[221]);
    Ok(())
}

/// Envía `mensaje` (cabeceras y cuerpo ya en CRLF) a todos los destinatarios.
pub fn enviar(d: &Destino, mensaje: &[u8], destinatarios: &[String]) -> Result<(), Fallo> {
    if mensaje.len() > 25 * 1024 * 1024 {
        return Err(Fallo::antes("El mensaje supera los 25 MB."));
    }
    if destinatarios.is_empty() {
        return Err(Fallo::antes("No hay destinatarios."));
    }
    let mut c = preparar(d)?;
    c.orden(&format!("MAIL FROM:<{}>", d.de_email), &[250])
        .map_err(Rechazo::a_fallo)?;
    for r in destinatarios {
        // Un destinatario rechazado cancela el envío; se informa cuál.
        if let Err(e) = c.orden(&format!("RCPT TO:<{}>", r), &[250, 251]) {
            return Err(Fallo::Antes {
                mensaje: format!("El servidor rechazó a «{}»: {}", r, e.texto),
                permanente: e.permanente(),
            });
        }
    }
    c.orden("DATA", &[354]).map_err(Rechazo::a_fallo)?;
    // El cuerpo ya incluye el punto final. A partir de aquí el servidor pudo haber aceptado el mensaje.
    c.escribir_datos(mensaje).map_err(Fallo::antes)?;
    c.confirmar_datos()?;
    let _ = c.orden("QUIT", &[221]);
    Ok(())
}

/// Saludo, cifrado y autenticación. Se separa del envío para que la prueba de cuenta verifique lo mismo
/// que el envío real sin llegar a mandar nada.
fn preparar(d: &Destino) -> Result<Canal, Fallo> {
    let mut c = conectar(d).map_err(Fallo::antes)?;
    c.saludo().map_err(Fallo::antes)?;
    let mut capacidades = c.ehlo().map_err(Fallo::antes)?;
    match d.tls.as_str() {
        "starttls" => {
            if !capacidades
                .iter()
                .any(|l| l.to_ascii_uppercase().contains("STARTTLS"))
            {
                return Err(Fallo::antes(
                    "El servidor no ofrece STARTTLS; se cancela para no enviar sin cifrar.",
                ));
            }
            c.orden("STARTTLS", &[220]).map_err(Rechazo::a_fallo)?;
            c = c.a_tls(&d.host).map_err(Fallo::antes)?;
            capacidades = c.ehlo().map_err(Fallo::antes)?;
        }
        "implicito" => {}
        _ => {
            let local = d.host == "localhost" || d.host == "127.0.0.1" || d.host == "::1";
            if !local {
                return Err(Fallo::antes("Sin cifrar solo se permite contra localhost."));
            }
        }
    }
    c.autenticar(&d.usuario, &d.clave, &capacidades, d.oauth)
        .map_err(Rechazo::a_fallo)?;
    Ok(c)
}

impl Canal {
    fn saludo(&mut self) -> Result<(), String> {
        let linea = self.leer_linea()?;
        if !linea.starts_with("220") {
            return Err(format!("El servidor SMTP no saludó: {}", recortar(&linea)));
        }
        Ok(())
    }

    fn ehlo(&mut self) -> Result<Vec<String>, String> {
        self.escribir(b"EHLO solh.local\r\n")?;
        let mut lineas = Vec::new();
        loop {
            let linea = self.leer_linea()?;
            // `get`: una respuesta con bytes fuera de ASCII no puede partir un carácter y hacer fallar el programa.
            let (Some(codigo), Some(resto)) = (linea.get(..3), linea.get(4..)) else {
                return Err(format!("Respuesta SMTP no válida: {}", recortar(&linea)));
            };
            if lineas.len() >= MAX_LINEAS_EHLO {
                return Err("El servidor SMTP respondió algo demasiado largo.".into());
            }
            if codigo != "250" {
                return Err(format!(
                    "El servidor SMTP rechazó EHLO: {}",
                    recortar(&linea)
                ));
            }
            lineas.push(resto.to_string());
            if !linea.starts_with("250-") {
                break;
            }
        }
        Ok(lineas)
    }

    fn autenticar(
        &mut self,
        usuario: &str,
        clave: &str,
        capacidades: &[String],
        oauth: bool,
    ) -> Result<(), Rechazo> {
        if oauth {
            // XOAUTH2 lleva el usuario y el token en una sola respuesta inicial. Si el servidor pide
            // otra respuesta es que rechazó el token: se cancela con una línea vacía y se informa.
            let credencial =
                STANDARD.encode(format!("user={}\x01auth=Bearer {}\x01\x01", usuario, clave));
            return match self.orden(&format!("AUTH XOAUTH2 {}", credencial), &[235]) {
                Ok(()) => Ok(()),
                Err(mut r) => {
                    if r.codigo == 334 {
                        let _ = self.escribir(b"\r\n");
                        r.codigo = 535;
                        r.texto =
                            "El proveedor rechazó el token de acceso. Puede que haya caducado."
                                .into();
                    }
                    Err(r)
                }
            };
        }
        let metodos: String = capacidades.join(" ").to_ascii_uppercase();
        if metodos.contains("AUTH") && metodos.contains("PLAIN") {
            let credencial = STANDARD.encode(format!("\0{}\0{}", usuario, clave));
            return self.orden(&format!("AUTH PLAIN {}", credencial), &[235]);
        }
        if metodos.contains("AUTH") && metodos.contains("LOGIN") {
            self.orden("AUTH LOGIN", &[334])?;
            self.orden(&STANDARD.encode(usuario), &[334])?;
            return self.orden(&STANDARD.encode(clave), &[235]);
        }
        // Algunos servidores no anuncian AUTH hasta después de STARTTLS; se intenta PLAIN igualmente.
        let credencial = STANDARD.encode(format!("\0{}\0{}", usuario, clave));
        self.orden(&format!("AUTH PLAIN {}", credencial), &[235])
            .map_err(|mut r| {
                r.texto = format!("El servidor no aceptó la autenticación: {}", r.texto);
                // Una contraseña mal escrita no mejora reintentando; un corte de red sí.
                if r.codigo != 0 && r.codigo < 500 {
                    r.codigo = 535;
                }
                r
            })
    }

    fn orden(&mut self, orden: &str, exitos: &[u16]) -> Result<(), Rechazo> {
        if let Err(texto) = self.escribir(format!("{}\r\n", orden).as_bytes()) {
            return Err(Rechazo { codigo: 0, texto });
        }
        let linea = match self.leer_linea() {
            Ok(l) => l,
            Err(texto) => return Err(Rechazo { codigo: 0, texto }),
        };
        let codigo = linea
            .get(..3)
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        if exitos.contains(&codigo) {
            Ok(())
        } else {
            Err(Rechazo {
                codigo,
                texto: recortar(&linea),
            })
        }
    }

    /// Escribe el cuerpo con «dot-stuffing» y el punto final. No lee la respuesta: eso lo hace `confirmar_datos`.
    fn escribir_datos(&mut self, mensaje: &[u8]) -> Result<(), String> {
        self.escribir(&entresacar(mensaje))
    }

    /// Lee la respuesta que cierra `DATA`. Un 5xx es un rechazo explícito (el mensaje no salió);
    /// si no hay respuesta, el servidor pudo haber aceptado el mensaje y queda sin confirmar.
    fn confirmar_datos(&mut self) -> Result<(), Fallo> {
        let linea = match self.leer_linea() {
            Ok(l) => l,
            Err(e) => return Err(Fallo::SinConfirmar(e)),
        };
        let codigo = linea
            .get(..3)
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        if codigo == 250 {
            return Ok(());
        }
        if (400..500).contains(&codigo) {
            return Err(Fallo::Antes {
                mensaje: format!(
                    "El servidor no aceptó el mensaje por ahora: {}",
                    recortar(&linea)
                ),
                permanente: false,
            });
        }
        if codigo >= 500 {
            return Err(Fallo::Antes {
                mensaje: format!("El servidor rechazó el mensaje: {}", recortar(&linea)),
                permanente: true,
            });
        }
        Err(Fallo::SinConfirmar(if linea.trim().is_empty() {
            "El servidor cerró la conexión antes de confirmar el envío.".to_string()
        } else {
            recortar(&linea)
        }))
    }

    fn a_tls(self, host: &str) -> Result<Canal, String> {
        let tcp = match self {
            Canal::Plano(f) => f.into_inner(),
            Canal::Tls(_) => return Err("La conexión ya estaba cifrada.".into()),
        };
        let conector =
            native_tls::TlsConnector::new().map_err(|e| format!("TLS no disponible: {}", e))?;
        let flujo = conector
            .connect(host, tcp)
            .map_err(|e| format!("No se pudo cifrar la conexión SMTP: {}", e))?;
        Ok(Canal::Tls(BufReader::new(flujo)))
    }
}

/// Aplica «dot-stuffing» y agrega el punto final del cuerpo SMTP.
fn entresacar(mensaje: &[u8]) -> Vec<u8> {
    let mut salida = Vec::with_capacity(mensaje.len() + 16);
    let mut inicio = true;
    for b in mensaje {
        if inicio && *b == b'.' {
            salida.push(b'.');
        }
        salida.push(*b);
        inicio = *b == b'\n';
    }
    if !mensaje.ends_with(b"\r\n") {
        salida.extend_from_slice(b"\r\n");
    }
    salida.extend_from_slice(b".\r\n");
    salida
}

fn conectar(d: &Destino) -> Result<Canal, String> {
    let tcp = conectar_tcp(&d.host, d.puerto)?;
    let _ = tcp.set_read_timeout(Some(ESPERA));
    let _ = tcp.set_write_timeout(Some(ESPERA));
    if d.tls == "implicito" {
        let conector =
            native_tls::TlsConnector::new().map_err(|e| format!("TLS no disponible: {}", e))?;
        let flujo = conector
            .connect(&d.host, tcp)
            .map_err(|e| format!("No se pudo cifrar la conexión SMTP: {}", e))?;
        Ok(Canal::Tls(BufReader::new(flujo)))
    } else {
        Ok(Canal::Plano(BufReader::new(tcp)))
    }
}

fn conectar_tcp(host: &str, puerto: u16) -> Result<TcpStream, String> {
    let direcciones = (host, puerto)
        .to_socket_addrs()
        .map_err(|e| format!("No se pudo resolver {}: {}", host, e))?;
    let mut ultimo = "sin direcciones".to_string();
    for d in direcciones {
        match TcpStream::connect_timeout(&d, Duration::from_secs(15)) {
            Ok(f) => return Ok(f),
            Err(e) => ultimo = e.to_string(),
        }
    }
    Err(format!(
        "No se pudo conectar con {}:{}: {}",
        host, puerto, ultimo
    ))
}

fn recortar(texto: &str) -> String {
    texto
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(300)
        .collect()
}

