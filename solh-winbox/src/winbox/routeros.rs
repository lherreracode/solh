//! Cliente de la API RouterOS (TCP 8728 / 8729-TLS).
//! Soporta el login moderno (6.43+: =name/=password) y el challenge-response
//! MD5 legacy (<6.43). Lectura y escritura.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use serde_json::{Map, Value};

#[derive(Debug)]
pub struct RosError(pub String);

impl std::fmt::Display for RosError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

type Result<T> = std::result::Result<T, RosError>;
type Sentence = Vec<String>;

/// Topes de lo que manda el router: la longitud de cada palabra la anuncia él (hasta 4 GB), y la cantidad de respuestas no tiene fin.
const MAX_PALABRA: usize = 4 * 1024 * 1024;
const MAX_RESPUESTA: usize = 64 * 1024 * 1024;
/// Lo que cuesta guardar cada palabra o frase, aun vacía.
const COSTO: usize = 32;

fn descontar(resta: &mut usize, n: usize) -> Result<()> {
    *resta = resta
        .checked_sub(n + COSTO)
        .ok_or_else(|| RosError("La respuesta del router es demasiado grande".into()))?;
    Ok(())
}

pub(crate) trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

/// Así empieza el error de un certificado distinto del recordado: la interfaz ofrece entonces confiar en el nuevo.
pub(super) const CERTIFICADO_CAMBIADO: &str = "El certificado del router cambió.";

pub struct RouterOs {
    stream: Box<dyn Stream>,
    /// Huella del certificado que presentó, si la conexión es con TLS.
    pub(super) huella: Option<String>,
}

/// Quién abre la conexión con un router: la red de verdad ([`Red`]) o el router de ejemplo del modo simulado
/// (`super::simulado::RouterSimulado`). Lo elige `main.rs` una sola vez; Winbox no pregunta por el modo.
pub trait Conector: Send + Sync {
    /// Con `esperada`, solo se acepta el certificado de esa huella.
    #[allow(clippy::too_many_arguments)]
    fn conectar(
        &self,
        host: &str,
        user: &str,
        pass: &str,
        port: u16,
        tls: bool,
        esperada: Option<&str>,
        timeout: Duration,
    ) -> Result<RouterOs>;
    /// Solo para informar a la interfaz.
    fn simulado(&self) -> bool {
        false
    }
}

/// La red de verdad: TCP (o TLS) al router.
pub struct Red;

impl Conector for Red {
    fn conectar(
        &self,
        host: &str,
        user: &str,
        pass: &str,
        port: u16,
        tls: bool,
        esperada: Option<&str>,
        timeout: Duration,
    ) -> Result<RouterOs> {
        RouterOs::connect(host, user, pass, port, tls, esperada, timeout)
    }
}

/// Resultado de un comando: filas `!re` y el valor `=ret=` si lo hubo.
pub struct Reply {
    pub rows: Vec<Map<String, Value>>,
    pub ret: Option<String>,
}

pub fn encode_length(len: usize) -> Vec<u8> {
    let b = |shift: u32| ((len >> shift) & 0xFF) as u8;
    match len {
        0..=0x7F => vec![b(0)],
        0x80..=0x3FFF => vec![b(8) | 0x80, b(0)],
        0x4000..=0x1F_FFFF => vec![b(16) | 0xC0, b(8), b(0)],
        0x20_0000..=0xFFF_FFFF => vec![b(24) | 0xE0, b(16), b(8), b(0)],
        _ => vec![0xF0, b(24), b(16), b(8), b(0)],
    }
}

fn tag(sentence: &Sentence) -> &str {
    sentence.first().map(String::as_str).unwrap_or("")
}

fn trap_message(sentence: &Sentence) -> String {
    sentence
        .iter()
        .find_map(|w| w.strip_prefix("=message="))
        .unwrap_or("desconocido")
        .to_owned()
}

fn find_param(replies: &[Sentence], key: &str) -> Option<String> {
    let prefix = format!("={key}=");
    replies
        .iter()
        .flatten()
        .find_map(|w| w.strip_prefix(prefix.as_str()))
        .map(str::to_owned)
}

/// Convierte las respuestas `!re` en filas; un `!trap` es un error.
fn parse(replies: &[Sentence]) -> Result<Vec<Map<String, Value>>> {
    let mut rows = Vec::new();
    for sentence in replies {
        match tag(sentence) {
            "!trap" => return Err(RosError(trap_message(sentence))),
            "!re" => {}
            _ => continue,
        }
        let mut row = Map::new();
        for word in sentence {
            if let Some((key, value)) = word.strip_prefix('=').and_then(|w| w.split_once('=')) {
                row.insert(key.to_owned(), Value::String(value.to_owned()));
            }
        }
        rows.push(row);
    }
    Ok(rows)
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

impl RouterOs {
    #[allow(clippy::too_many_arguments)]
    pub fn connect(
        host: &str,
        user: &str,
        pass: &str,
        port: u16,
        tls: bool,
        esperada: Option<&str>,
        timeout: Duration,
    ) -> Result<Self> {
        let unreachable =
            |reason: String| RosError(format!("No se pudo conectar a {host}:{port} ({reason})"));
        let addr = (host, port)
            .to_socket_addrs()
            .map_err(|e| unreachable(e.to_string()))?
            .next()
            .ok_or_else(|| unreachable("dirección no resuelta".into()))?;
        let tcp =
            TcpStream::connect_timeout(&addr, timeout).map_err(|e| unreachable(e.to_string()))?;
        tcp.set_read_timeout(Some(timeout)).ok();
        tcp.set_write_timeout(Some(timeout)).ok();
        let mut huella = None;
        let stream: Box<dyn Stream> = if tls {
            // Los routers usan certificados autofirmados: no se validan contra una autoridad, se comparan con el recordado (ver `huellas`).
            let connector = native_tls::TlsConnector::builder()
                .danger_accept_invalid_certs(true)
                .danger_accept_invalid_hostnames(true)
                .build()
                .map_err(|e| unreachable(e.to_string()))?;
            let seguro = connector.connect(host, tcp).map_err(|e| {
                unreachable(format!(
                    "{e}; ¿está activo api-ssl con un certificado en el router?"
                ))
            })?;
            let der = seguro
                .peer_certificate()
                .ok()
                .flatten()
                .and_then(|c| c.to_der().ok())
                .ok_or_else(|| unreachable("el router no presentó un certificado".into()))?;
            let vista = super::huellas::de(&der);
            // Se comprueba antes de iniciar sesión: la contraseña no llega a quien no tenga ese certificado.
            if let Some(antes) = esperada.filter(|e| *e != vista) {
                return Err(RosError(format!("{CERTIFICADO_CAMBIADO} Antes: {antes}. Ahora: {vista}. Si no lo cambiaste ni reiniciaste el router de fábrica, alguien puede estar interceptando la conexión.")));
            }
            huella = Some(vista);
            Box::new(seguro)
        } else {
            Box::new(tcp)
        };
        let mut ros = Self::sobre(stream, user, pass)?;
        ros.huella = huella;
        Ok(ros)
    }

    /// Sobre una conexión ya abierta (la del router de verdad o la del simulado): inicia la sesión.
    pub(crate) fn sobre(stream: Box<dyn Stream>, user: &str, pass: &str) -> Result<Self> {
        let mut ros = Self {
            stream,
            huella: None,
        };
        ros.login(user, pass)?;
        Ok(ros)
    }

    fn read_bytes(&mut self, n: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; n];
        self.stream.read_exact(&mut buf).map_err(|e| {
            RosError(match e.kind() {
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => {
                    "Timeout leyendo del router".into()
                }
                _ => "Conexion cerrada por el router".into(),
            })
        })?;
        Ok(buf)
    }

    fn read_length(&mut self) -> Result<usize> {
        let c = self.read_bytes(1)?[0] as usize;
        let (extra, head) = match c {
            0..=0x7F => return Ok(c),
            0x80..=0xBF => (1, c & 0x3F),
            0xC0..=0xDF => (2, c & 0x1F),
            0xE0..=0xEF => (3, c & 0x0F),
            _ => (4, 0),
        };
        Ok(self
            .read_bytes(extra)?
            .iter()
            .fold(head, |acc, b| (acc << 8) | *b as usize))
    }

    fn write_sentence(&mut self, words: &[String]) -> Result<()> {
        let mut out = Vec::new();
        for word in words {
            out.extend(encode_length(word.len()));
            out.extend(word.as_bytes());
        }
        out.push(0);
        self.stream
            .write_all(&out)
            .and_then(|()| self.stream.flush())
            .map_err(|e| RosError(format!("No se pudo enviar al router ({e})")))
    }

    fn read_sentence(&mut self, resta: &mut usize) -> Result<Sentence> {
        descontar(resta, 0)?;
        let mut words = Vec::new();
        loop {
            let len = self.read_length()?;
            if len == 0 {
                return Ok(words);
            }
            if len > MAX_PALABRA {
                return Err(RosError(
                    "El router anunció un dato demasiado grande".into(),
                ));
            }
            descontar(resta, len)?;
            words.push(String::from_utf8_lossy(&self.read_bytes(len)?).into_owned());
        }
    }

    /// Envía un comando y junta las respuestas hasta `!done` o `!fatal`.
    fn talk(&mut self, words: &[String]) -> Result<Vec<Sentence>> {
        self.write_sentence(words)?;
        let mut replies = Vec::new();
        let mut resta = MAX_RESPUESTA;
        loop {
            let sentence = self.read_sentence(&mut resta)?;
            let end = matches!(tag(&sentence), "!done" | "!fatal");
            replies.push(sentence);
            if end {
                return Ok(replies);
            }
        }
    }

    fn login(&mut self, user: &str, pass: &str) -> Result<()> {
        let rejected = |replies: &[Sentence]| {
            replies
                .iter()
                .find(|s| matches!(tag(s), "!trap" | "!fatal"))
                .map(|s| RosError(format!("Login rechazado: {}", trap_message(s))))
        };
        let replies = self.talk(&[
            "/login".into(),
            format!("=name={user}"),
            format!("=password={pass}"),
        ])?;
        if let Some(e) = rejected(&replies) {
            return Err(e);
        }
        // Un router legacy responde con un challenge en =ret=.
        if let Some(challenge) = find_param(&replies, "ret") {
            let challenge = hex_decode(&challenge)
                .ok_or_else(|| RosError("Challenge de login inválido".into()))?;
            let mut data = vec![0u8];
            data.extend(pass.as_bytes());
            data.extend(challenge);
            let digest = md5::compute(data);
            let replies = self.talk(&[
                "/login".into(),
                format!("=name={user}"),
                format!("=response=00{digest:x}"),
            ])?;
            if let Some(e) = rejected(&replies) {
                return Err(e);
            }
        }
        Ok(())
    }

    /// Lectura: ejecuta `<path>/print`.
    pub fn print_path(&mut self, path: &str) -> Result<Vec<Map<String, Value>>> {
        let command = format!("{}/print", path.trim_end_matches('/'));
        parse(&self.talk(&[command])?)
    }

    /// Comando genérico (add, set, remove, enable, disable, ping…).
    pub fn command(&mut self, command: &str, params: Vec<String>) -> Result<Reply> {
        let mut words = vec![command.to_owned()];
        words.extend(params);
        let replies = self.talk(&words)?;
        if let Some(failed) = replies
            .iter()
            .find(|s| matches!(tag(s), "!trap" | "!fatal"))
        {
            return Err(RosError(trap_message(failed)));
        }
        Ok(Reply {
            rows: parse(&replies)?,
            ret: find_param(&replies, "ret"),
        })
    }
}

