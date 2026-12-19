//! Cliente IMAP mínimo sobre TLS: listar carpetas, buscar UIDs, traer cabeceras y cuerpos, cambiar marcas,
//! mover y anexar mensajes. No implementa IDLE ni OAuth: la sincronización se hace a pedido y la
//! autenticación es con contraseña de aplicación, tal como la etapa 0 del plan de correo.

use base64::Engine;
use native_tls::TlsStream;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const ESPERA: Duration = Duration::from_secs(30);
const MAX_LINEA: usize = 1024 * 1024;
const MAX_LITERAL: usize = 40 * 1024 * 1024;
/// Todo lo que puede ocupar la respuesta a una orden: sin esto, muchas líneas o literales admitidos uno por uno agotan la memoria.
const MAX_RESPUESTA: usize = 64 * 1024 * 1024;

/// Una línea de hasta `tope` bytes: se corta mientras llega, no después de haberla guardado entera.
fn linea_acotada(f: &mut impl BufRead, tope: usize) -> std::io::Result<Option<Vec<u8>>> {
    let mut buf = Vec::new();
    f.take(tope as u64 + 1).read_until(b'\n', &mut buf)?;
    Ok((buf.len() <= tope).then_some(buf))
}

fn descontar(resta: &mut usize, n: usize) -> Result<(), String> {
    *resta = resta
        .checked_sub(n)
        .ok_or("La respuesta del servidor de correo es demasiado grande.")?;
    Ok(())
}

enum Canal {
    Tls(BufReader<TlsStream<TcpStream>>),
    Plano(BufReader<TcpStream>),
}

impl Canal {
    fn leer_linea(&mut self) -> Result<String, String> {
        let leida = match self {
            Canal::Tls(f) => linea_acotada(f, MAX_LINEA),
            Canal::Plano(f) => linea_acotada(f, MAX_LINEA),
        };
        let mut buf = leida
            .map_err(|e| format!("La conexión de correo falló: {}", e))?
            .ok_or("El servidor de correo respondió con una línea demasiado larga.")?;
        while buf.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
            buf.pop();
        }
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    fn leer_exacto(&mut self, n: usize) -> Result<Vec<u8>, String> {
        if n > MAX_LITERAL {
            return Err("El mensaje supera el tamaño admitido (40 MB).".into());
        }
        let mut datos = vec![0u8; n];
        match self {
            Canal::Tls(f) => f.read_exact(&mut datos),
            Canal::Plano(f) => f.read_exact(&mut datos),
        }
        .map_err(|e| format!("La conexión de correo se cortó: {}", e))?;
        Ok(datos)
    }

    fn escribir(&mut self, datos: &[u8]) -> Result<(), String> {
        let escrito = match self {
            Canal::Tls(f) => f.get_mut().write_all(datos),
            Canal::Plano(f) => f.get_mut().write_all(datos),
        };
        escrito.map_err(|e| format!("No se pudo enviar al servidor de correo: {}", e))
    }
}

pub struct Conexion {
    canal: Canal,
    etiqueta: u32,
    saludo: String,
}

enum Pieza {
    Texto(String),
    Literal(Vec<u8>),
}

impl Conexion {
    pub fn abrir(host: &str, puerto: u16, tls: &str) -> Result<Conexion, String> {
        let tcp = conectar_tcp(host, puerto)?;
        let _ = tcp.set_read_timeout(Some(ESPERA));
        let _ = tcp.set_write_timeout(Some(ESPERA));
        let canal = match tls {
            "implicito" => {
                let conector = native_tls::TlsConnector::new()
                    .map_err(|e| format!("TLS no disponible: {}", e))?;
                let flujo = conector
                    .connect(host, tcp)
                    .map_err(|e| format!("No se pudo cifrar la conexión IMAP: {}", e))?;
                Canal::Tls(BufReader::new(flujo))
            }
            "starttls" => {
                let mut plano = BufReader::new(tcp);
                let saludo = linea_acotada(&mut plano, MAX_LINEA)
                    .map_err(|e| e.to_string())?
                    .ok_or("El servidor IMAP respondió con una línea demasiado larga.")?;
                let saludo = String::from_utf8_lossy(&saludo).into_owned();
                if !saludo.starts_with("* OK") {
                    return Err(format!("El servidor IMAP no saludó: {}", recortar(&saludo)));
                }
                plano
                    .get_mut()
                    .write_all(b"a0 STARTTLS\r\n")
                    .map_err(|e| e.to_string())?;
                let respuesta = linea_acotada(&mut plano, MAX_LINEA)
                    .map_err(|e| e.to_string())?
                    .ok_or("El servidor IMAP respondió con una línea demasiado larga.")?;
                let respuesta = String::from_utf8_lossy(&respuesta).into_owned();
                if !respuesta.starts_with("a0 OK") {
                    return Err(format!(
                        "El servidor IMAP rechazó STARTTLS: {}",
                        recortar(&respuesta)
                    ));
                }
                let tcp = plano.into_inner();
                let conector = native_tls::TlsConnector::new()
                    .map_err(|e| format!("TLS no disponible: {}", e))?;
                let flujo = conector
                    .connect(host, tcp)
                    .map_err(|e| format!("No se pudo cifrar la conexión IMAP: {}", e))?;
                let mut c = Conexion {
                    canal: Canal::Tls(BufReader::new(flujo)),
                    etiqueta: 0,
                    saludo: String::new(),
                };
                c.saludo = "* OK (STARTTLS)".to_string();
                return Ok(c);
            }
            _ => Canal::Plano(BufReader::new(tcp)),
        };
        let mut c = Conexion {
            canal,
            etiqueta: 0,
            saludo: String::new(),
        };
        c.saludo = c.canal.leer_linea()?;
        if !c.saludo.starts_with("* OK") {
            return Err(format!(
                "El servidor IMAP no saludó: {}",
                recortar(&c.saludo)
            ));
        }
        Ok(c)
    }

    pub fn autenticar(&mut self, usuario: &str, clave: &str) -> Result<(), String> {
        let r = self.comando(&format!("LOGIN {} {}", cita(usuario), cita(clave)))?;
        if !r.ok() {
            return Err(
                if r.estado.contains("AUTHENTICATIONFAILED") || r.estado.contains("LOGIN failed") {
                    "El servidor rechazó el usuario o la contraseña. Si la cuenta usa verificación en dos pasos, hace falta una contraseña de aplicación.".to_string()
                } else {
                    format!(
                        "No se pudo iniciar sesión en IMAP: {}",
                        recortar(&r.texto_completo())
                    )
                },
            );
        }
        Ok(())
    }

    /// Autenticación OAuth 2.0 (RFC 4959). La credencial viaja en la propia orden, en base64, con los
    /// separadores que exige XOAUTH2; nunca se escribe en los diagnósticos.
    pub fn autenticar_oauth(&mut self, usuario: &str, token: &str) -> Result<(), String> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let credencial =
            STANDARD.encode(format!("user={}\x01auth=Bearer {}\x01\x01", usuario, token));
        let r = self.comando(&format!("AUTHENTICATE XOAUTH2 {}", credencial))?;
        if !r.ok() {
            return Err(
                if r.estado.contains("AUTHENTICATIONFAILED") || r.estado.contains("INVALID") {
                    "El proveedor rechazó el token de acceso. Vuelve a autorizar la cuenta."
                        .to_string()
                } else {
                    format!(
                        "No se pudo iniciar sesión en IMAP con OAuth: {}",
                        recortar(&r.texto_completo())
                    )
                },
            );
        }
        Ok(())
    }

    pub fn carpetas(&mut self) -> Result<Vec<(String, String, String)>, String> {
        let r = self.comando("LIST \"\" \"*\"")?;
        if !r.ok() {
            return Err(format!(
                "No se pudieron listar las carpetas: {}",
                recortar(&r.texto_completo())
            ));
        }
        let mut salida = Vec::new();
        let mut pendiente: Option<(String, String)> = None;
        for pieza in &r.piezas {
            match pieza {
                Pieza::Texto(t) => {
                    for linea in t.lines() {
                        let Some(resto) = linea.trim_start().strip_prefix("* LIST ") else {
                            continue;
                        };
                        let Some((flags, resto)) = grupo(resto) else {
                            continue;
                        };
                        let Some((delimitador, resto)) = cadena(resto) else {
                            continue;
                        };
                        if resto.trim_start().starts_with('{') {
                            pendiente = Some((flags, delimitador));
                        } else if let Some((nombre, _)) = cadena(resto) {
                            salida.push((utf7_decodificar(&nombre), delimitador, flags));
                        }
                    }
                }
                Pieza::Literal(b) => {
                    if let Some((flags, delimitador)) = pendiente.take() {
                        salida.push((
                            utf7_decodificar(&String::from_utf8_lossy(b)),
                            delimitador,
                            flags,
                        ));
                    }
                }
            }
        }
        Ok(salida)
    }

    pub fn seleccionar(&mut self, carpeta: &str) -> Result<(i64, i64), String> {
        let r = self.comando(&format!("SELECT {}", cita(&utf7_codificar(carpeta))))?;
        if !r.ok() {
            return Err(format!(
                "No se pudo abrir la carpeta «{}»: {}",
                carpeta,
                recortar(&r.texto_completo())
            ));
        }
        let mut uidvalidez = 0;
        let mut total = 0;
        for pieza in &r.piezas {
            if let Pieza::Texto(t) = pieza {
                for linea in t.lines() {
                    let l = linea.trim();
                    if let Some(resto) = l.strip_prefix("* ") {
                        if let Some(n) = resto.strip_suffix(" EXISTS") {
                            total = n.trim().parse().unwrap_or(0);
                        }
                    }
                    if let Some(p) = l.find("[UIDVALIDITY ") {
                        uidvalidez = l[p + 13..]
                            .split(']')
                            .next()
                            .and_then(|n| n.trim().parse().ok())
                            .unwrap_or(0);
                    }
                }
            }
        }
        Ok((uidvalidez, total))
    }

    pub fn buscar_todos(&mut self) -> Result<Vec<i64>, String> {
        let r = self.comando("UID SEARCH ALL")?;
        Self::uids_de(&r).map_err(|e| format!("No se pudo buscar en la carpeta: {}", e))
    }

    /// Comprueba si un UID sigue en la carpeta seleccionada. Sirve para no repetir un movimiento que
    /// un intento anterior ya terminó en el servidor.
    pub fn existe(&mut self, uid: i64) -> bool {
        let r = match self.comando(&format!("UID SEARCH UID {}", uid)) {
            Ok(r) => r,
            Err(_) => return false,
        };
        let Ok(uids) = Self::uids_de(&r) else {
            return false;
        };
        uids.contains(&uid)
    }

    fn uids_de(r: &Respuesta) -> Result<Vec<i64>, String> {
        if !r.ok() {
            return Err(recortar(&r.texto_completo()));
        }
        let mut salida = Vec::new();
        for pieza in &r.piezas {
            if let Pieza::Texto(t) = pieza {
                for linea in t.lines() {
                    if let Some(resto) = linea.trim().strip_prefix("* SEARCH ") {
                        salida.extend(
                            resto
                                .split_whitespace()
                                .filter_map(|n| n.parse::<i64>().ok()),
                        );
                    }
                }
            }
        }
        Ok(salida)
    }

    /// Trae `UID FLAGS RFC822.SIZE` y la cabecera completa de cada UID pedido.
    pub fn cabeceras(&mut self, uids: &[i64]) -> Result<Vec<CabeceraImap>, String> {
        let mut salida = Vec::new();
        for lote in uids.chunks(40) {
            let lista = lote
                .iter()
                .map(|u| u.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let r = self.comando(&format!(
                "UID FETCH {} (UID FLAGS RFC822.SIZE BODY.PEEK[HEADER])",
                lista
            ))?;
            if !r.ok() {
                return Err(format!(
                    "No se pudieron leer las cabeceras: {}",
                    recortar(&r.texto_completo())
                ));
            }
            salida.extend(parsear_fetch(&r.piezas));
        }
        Ok(salida)
    }

    pub fn mensaje(&mut self, uid: i64) -> Result<Vec<u8>, String> {
        let r = self.comando(&format!("UID FETCH {} (BODY.PEEK[])", uid))?;
        if !r.ok() {
            return Err(format!(
                "No se pudo descargar el mensaje: {}",
                recortar(&r.texto_completo())
            ));
        }
        r.piezas
            .iter()
            .filter_map(|p| match p {
                Pieza::Literal(b) => Some(b.clone()),
                _ => None,
            })
            .max_by_key(|b| b.len())
            .ok_or_else(|| "El servidor no devolvió el contenido del mensaje.".to_string())
    }

    pub fn marcar(&mut self, uid: i64, flag: &str, poner: bool) -> Result<(), String> {
        let operacion = if poner {
            "+FLAGS.SILENT"
        } else {
            "-FLAGS.SILENT"
        };
        let r = self.comando(&format!("UID STORE {} {} ({})", uid, operacion, flag))?;
        if !r.ok() {
            return Err(format!(
                "No se pudo cambiar la marca del mensaje: {}",
                recortar(&r.texto_completo())
            ));
        }
        Ok(())
    }

    pub fn crear(&mut self, nombre: &str) -> Result<(), String> {
        let r = self.comando(&format!("CREATE {}", cita(&utf7_codificar(nombre))))?;
        if !r.ok() {
            return Err(format!(
                "No se pudo crear la carpeta: {}",
                recortar(&r.texto_completo())
            ));
        }
        Ok(())
    }

    /// Expurga solo el mensaje indicado cuando el servidor admite UIDPLUS; si no, expurga la carpeta
    /// abierta, que en ese momento es la del mensaje.
    pub fn expurgar(&mut self, uid: i64) -> Result<(), String> {
        let r = self.comando(&format!("UID EXPUNGE {}", uid))?;
        if r.ok() {
            return Ok(());
        }
        let r = self.comando("EXPUNGE")?;
        if !r.ok() {
            return Err(format!(
                "No se pudo quitar el mensaje: {}",
                recortar(&r.texto_completo())
            ));
        }
        Ok(())
    }

    pub fn copiar(&mut self, uid: i64, destino: &str) -> Result<(), String> {
        let r = self.comando(&format!(
            "UID COPY {} {}",
            uid,
            cita(&utf7_codificar(destino))
        ))?;
        if !r.ok() {
            return Err(format!(
                "No se pudo mover el mensaje: {}",
                recortar(&r.texto_completo())
            ));
        }
        Ok(())
    }

    pub fn anexar(&mut self, carpeta: &str, datos: &[u8], visto: bool) -> Result<(), String> {
        self.etiqueta += 1;
        let et = format!("a{:04}", self.etiqueta);
        let marcas = if visto { "(\\Seen)" } else { "()" };
        self.canal.escribir(
            format!(
                "{} APPEND {} {} {{{}}}\r\n",
                et,
                cita(&utf7_codificar(carpeta)),
                marcas,
                datos.len()
            )
            .as_bytes(),
        )?;
        let linea = self.canal.leer_linea()?;
        if !linea.starts_with('+') {
            return Err(format!(
                "El servidor rechazó la copia en «{}»: {}",
                carpeta,
                recortar(&linea)
            ));
        }
        self.canal.escribir(datos)?;
        self.canal.escribir(b"\r\n")?;
        let r = self.leer_hasta(&et)?;
        if !r.ok() {
            return Err(format!(
                "El servidor rechazó la copia en «{}»: {}",
                carpeta,
                recortar(&r.texto_completo())
            ));
        }
        Ok(())
    }

    pub fn desconectar(mut self) {
        let _ = self.comando("LOGOUT");
    }

    fn comando(&mut self, orden: &str) -> Result<Respuesta, String> {
        self.etiqueta += 1;
        let et = format!("a{:04}", self.etiqueta);
        self.canal
            .escribir(format!("{} {}\r\n", et, orden).as_bytes())?;
        self.leer_hasta(&et)
    }

    fn leer_hasta(&mut self, etiqueta: &str) -> Result<Respuesta, String> {
        let mut piezas: Vec<Pieza> = Vec::new();
        let mut resta = MAX_RESPUESTA;
        for _ in 0..10_000 {
            let linea = self.canal.leer_linea()?;
            descontar(&mut resta, linea.len())?;
            if let Some(n) = literal_al_final(&linea) {
                descontar(&mut resta, n)?;
            }
            if let Some(resto) = linea
                .strip_prefix(etiqueta)
                .and_then(|r| r.strip_prefix(' '))
            {
                let estado = resto.split('{').next().unwrap_or(resto).trim().to_string();
                piezas.push(Pieza::Texto(format!("{} {}", etiqueta, estado)));
                if let Some(n) = literal_al_final(&linea) {
                    piezas.push(Pieza::Literal(self.canal.leer_exacto(n)?));
                    let _ = self.canal.leer_linea(); // resto de la línea, normalmente «)»
                }
                return Ok(Respuesta { piezas, estado });
            }
            if let Some(n) = literal_al_final(&linea) {
                piezas.push(Pieza::Texto(linea));
                piezas.push(Pieza::Literal(self.canal.leer_exacto(n)?));
            } else {
                piezas.push(Pieza::Texto(linea));
            }
        }
        Err("El servidor IMAP no terminó la respuesta.".into())
    }
}

pub struct Respuesta {
    piezas: Vec<Pieza>,
    estado: String,
}

impl Respuesta {
    fn ok(&self) -> bool {
        self.estado.split_whitespace().next() == Some("OK")
    }
    fn texto_completo(&self) -> String {
        let mut s = String::new();
        for p in &self.piezas {
            if let Pieza::Texto(t) = p {
                s.push_str(t);
                s.push('\n');
            }
        }
        s
    }
}

pub struct CabeceraImap {
    pub uid: i64,
    pub flags: String,
    pub tamano: i64,
    pub cabecera: Vec<u8>,
}

fn parsear_fetch(piezas: &[Pieza]) -> Vec<CabeceraImap> {
    struct Parcial {
        uid: i64,
        flags: String,
        tamano: i64,
        cabecera: Vec<u8>,
    }
    let mut listos = Vec::new();
    let mut actual: Option<Parcial> = None;
    for pieza in piezas {
        match pieza {
            Pieza::Texto(t) => {
                let toks = tokens(t);
                let mut i = 0;
                while i < toks.len() {
                    match toks[i].as_str() {
                        "FETCH" => {
                            if let Some(a) = actual.take() {
                                listos.push(a);
                            }
                            actual = Some(Parcial {
                                uid: 0,
                                flags: String::new(),
                                tamano: 0,
                                cabecera: Vec::new(),
                            });
                            i += 1;
                        }
                        "UID" => {
                            if let Some(a) = &mut actual {
                                if let Some(v) = toks.get(i + 1).and_then(|v| v.parse().ok()) {
                                    a.uid = v;
                                }
                            }
                            i += 2;
                        }
                        "FLAGS" => {
                            let mut avanzar = 1;
                            if let Some(a) = &mut actual {
                                if toks.get(i + 1).map(String::as_str) == Some("(") {
                                    let mut j = i + 2;
                                    while j < toks.len() && toks[j] != ")" {
                                        j += 1;
                                    }
                                    a.flags = toks[i + 2..j.min(toks.len())].join(" ");
                                    avanzar = (j + 1).saturating_sub(i);
                                }
                            }
                            i += avanzar.max(1);
                        }
                        "RFC822.SIZE" => {
                            if let Some(a) = &mut actual {
                                if let Some(v) = toks.get(i + 1).and_then(|v| v.parse().ok()) {
                                    a.tamano = v;
                                }
                            }
                            i += 2;
                        }
                        _ => i += 1,
                    }
                }
            }
            Pieza::Literal(b) => {
                if let Some(a) = &mut actual {
                    if a.cabecera.is_empty() {
                        a.cabecera = b.clone();
                    }
                }
            }
        }
    }
    if let Some(a) = actual {
        listos.push(a);
    }
    listos
        .into_iter()
        .filter(|p| p.uid > 0 && !p.cabecera.is_empty())
        .map(|p| CabeceraImap {
            uid: p.uid,
            flags: p.flags,
            tamano: p.tamano,
            cabecera: p.cabecera,
        })
        .collect()
}

/// Parte una línea IMAP en palabras; los paréntesis cuentan como palabras propias.
fn tokens(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    let mut actual = String::new();
    let mut comilla = false;
    for c in texto.chars() {
        if comilla {
            actual.push(c);
            if c == '"' {
                comilla = false;
            }
            continue;
        }
        match c {
            '"' => {
                actual.push(c);
                comilla = true;
            }
            '(' | ')' => {
                if !actual.is_empty() {
                    salida.push(std::mem::take(&mut actual));
                }
                salida.push(c.to_string());
            }
            c if c.is_whitespace() => {
                if !actual.is_empty() {
                    salida.push(std::mem::take(&mut actual));
                }
            }
            c => actual.push(c),
        }
    }
    if !actual.is_empty() {
        salida.push(actual);
    }
    salida
}

fn literal_al_final(linea: &str) -> Option<usize> {
    let fin = linea.rfind('}')?;
    if fin + 1 != linea.len() {
        return None;
    }
    let inicio = linea[..fin].rfind('{')?;
    let n: usize = linea[inicio + 1..fin].trim_end_matches('+').parse().ok()?;
    Some(n)
}

/// Lee un grupo entre paréntesis al principio de `texto` y devuelve su contenido y el resto.
fn grupo(texto: &str) -> Option<(String, &str)> {
    let t = texto.trim_start();
    let resto = t.strip_prefix('(')?;
    let fin = resto.find(')')?;
    Some((resto[..fin].to_string(), &resto[fin + 1..]))
}

/// Lee una cadena entre comillas (o `NIL`) y devuelve su valor y el resto de la línea.
fn cadena(texto: &str) -> Option<(String, &str)> {
    let t = texto.trim_start();
    if let Some(resto) = t.strip_prefix("NIL") {
        return Some((String::new(), resto));
    }
    let resto = t.strip_prefix('"')?;
    let mut salida = String::new();
    let mut escapado = false;
    for (i, c) in resto.char_indices() {
        if escapado {
            salida.push(c);
            escapado = false;
            continue;
        }
        match c {
            '\\' => escapado = true,
            '"' => return Some((salida, &resto[i + 1..])),
            c => salida.push(c),
        }
    }
    None
}

fn cita(valor: &str) -> String {
    format!("\"{}\"", valor.replace('\\', "\\\\").replace('"', "\\\""))
}

fn recortar(texto: &str) -> String {
    let limpio = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    limpio.chars().take(300).collect()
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

// ---------------------------------------------------------------- UTF-7 modificado (RFC 3501 §5.1.3)

pub fn utf7_decodificar(valor: &str) -> String {
    if !valor.contains('&') {
        return valor.to_string();
    }
    let mut salida = String::new();
    let mut resto = valor;
    while let Some(p) = resto.find('&') {
        salida.push_str(&resto[..p]);
        resto = &resto[p + 1..];
        if let Some(tras) = resto.strip_prefix('-') {
            salida.push('&');
            resto = tras;
            continue;
        }
        let Some(fin) = resto.find('-') else {
            salida.push('&');
            continue;
        };
        let b64 = resto[..fin].replace(',', "/");
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(pad(&b64)) {
            let unidades: Vec<u16> = bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_be_bytes(*c))
                .collect();
            salida.push_str(&String::from_utf16_lossy(&unidades));
        }
        resto = &resto[fin + 1..];
    }
    salida.push_str(resto);
    salida
}

fn pad(b64: &str) -> String {
    let mut s = b64.to_string();
    while !s.len().is_multiple_of(4) {
        s.push('=');
    }
    s
}

pub fn utf7_codificar(valor: &str) -> String {
    let mut salida = String::new();
    let mut pendiente: Vec<u16> = Vec::new();
    let volcar = |pendiente: &mut Vec<u16>, salida: &mut String| {
        if pendiente.is_empty() {
            return;
        }
        let mut bytes = Vec::with_capacity(pendiente.len() * 2);
        for u in pendiente.drain(..) {
            bytes.extend_from_slice(&u.to_be_bytes());
        }
        let b64 = base64::engine::general_purpose::STANDARD
            .encode(bytes)
            .replace('/', ",");
        salida.push('&');
        salida.push_str(b64.trim_end_matches('='));
        salida.push('-');
    };
    for c in valor.chars() {
        if c.is_ascii() && (0x20..=0x7e).contains(&(c as u32)) && c != '&' {
            volcar(&mut pendiente, &mut salida);
            salida.push(c);
        } else if c == '&' {
            volcar(&mut pendiente, &mut salida);
            salida.push_str("&-");
        } else {
            let mut buf = [0u16; 2];
            pendiente.extend_from_slice(c.encode_utf16(&mut buf));
        }
    }
    volcar(&mut pendiente, &mut salida);
    salida
}

#[cfg(test)]
mod pruebas;
