//! El token de unión, el código de 5 cifras que lo entrega y los mensajes que se cruzan los equipos. Sin red ni archivos: todo se prueba aquí.
//!
//! El token (`SOLH-<IP>-<secreto>`) lleva la IP del equipo que lo generó (A) y un secreto de 128 bits que **no viaja por la red**: cada mensaje
//! lleva un HMAC-SHA256 con ese secreto. A abre con un desafío al azar; B manda su nombre, su huella, el lado en que está A y un número al azar,
//! firmando también el desafío; A responde con su nombre y su huella firmando el número de B. Así ni un saludo ni una respuesta grabados sirven
//! en otra conexión. El nombre y la huella son públicos; el HMAC solo prueba que el otro tiene el token.
//!
//! Cada equipo manda además la clave de su carpeta compartida (la cuenta `solh-compartido`, ver `sesion/src/enlace.rs`), cifrada con
//! ChaCha20-Poly1305 y una clave derivada del secreto del token: quien mire la red no la ve. El cifrado va atado al desafío o al número de esa
//! conexión, y la firma la cubre. El saludo también firma la IP de B y la de A: A exige que la de B sea la de origen de la conexión TCP, así un
//! equipo que retransmita los mensajes (ARP) no puede hacerse pasar por B ni quedar guardado con su propia IP. También manda su llave de host SSH (pública, firmada): con ella el otro verifica que monta la carpeta de este
//! equipo y no la de alguien que se hizo pasar por su IP.
use ring::{aead, hmac};
use serde_json::{json, Value};
use std::net::Ipv4Addr;

pub const PUERTO: u16 = 4243;
#[cfg(test)]
const PREFIJO: &str = "SOLH-";
const VERSION: u64 = 4;
const DOMINIO: &str = "solh-enlace-4";
/// Sin números al azar no hay secreto, desafío ni número de uso único: mejor cortar que seguir con ceros.
const AZAR: &str = "el sistema no entregó números al azar";

#[derive(Debug, PartialEq, Clone)]
pub struct Token {
    pub ip: Ipv4Addr,
    pub secreto: [u8; 16],
}

impl Token {
    pub fn nuevo(ip: Ipv4Addr) -> Token {
        let mut secreto = [0u8; 16];
        getrandom::fill(&mut secreto).expect(AZAR);
        Token { ip, secreto }
    }

    /// El token escrito (`SOLH-<IP>-<secreto>`). Ya no se muestra ni se pega: la persona usa el código de 5 cifras. Queda para las pruebas del formato.
    #[cfg(test)]
    pub fn texto(&self) -> String {
        format!("{PREFIJO}{}-{}", self.ip, hex(&self.secreto))
    }

    /// Acepta el token tal como se copia: con espacios alrededor y el secreto en mayúsculas o minúsculas. Solo para las pruebas del formato.
    #[cfg(test)]
    pub fn leer(texto: &str) -> Option<Token> {
        let (ip, secreto) = texto.trim().strip_prefix(PREFIJO)?.split_once('-')?;
        if !ip.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        let ip = ip.parse::<Ipv4Addr>().ok().filter(Ipv4Addr::is_private)?;
        let bytes = desde_hex(secreto)?;
        Some(Token {
            ip,
            secreto: bytes.try_into().ok()?,
        })
    }

    fn clave(&self) -> hmac::Key {
        hmac::Key::new(hmac::HMAC_SHA256, &self.secreto)
    }

    /// La clave de cifrado sale del secreto con su propio dominio: no es la misma que firma.
    fn clave_cifrado(&self) -> aead::LessSafeKey {
        let k = hmac::sign(&self.clave(), format!("{DOMINIO}\ncifrado").as_bytes());
        aead::LessSafeKey::new(
            aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &k.as_ref()[..32]).expect("32 bytes"),
        )
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Lado {
    Izquierda,
    Derecha,
    Arriba,
    Abajo,
}

impl Lado {
    pub fn leer(t: &str) -> Option<Lado> {
        Some(match t {
            "izquierda" => Lado::Izquierda,
            "derecha" => Lado::Derecha,
            "arriba" => Lado::Arriba,
            "abajo" => Lado::Abajo,
            _ => return None,
        })
    }
    pub fn texto(self) -> &'static str {
        match self {
            Lado::Izquierda => "izquierda",
            Lado::Derecha => "derecha",
            Lado::Arriba => "arriba",
            Lado::Abajo => "abajo",
        }
    }
    /// Si A está a la derecha de B, B está a la izquierda de A.
    pub fn opuesto(self) -> Lado {
        match self {
            Lado::Izquierda => Lado::Derecha,
            Lado::Derecha => Lado::Izquierda,
            Lado::Arriba => Lado::Abajo,
            Lado::Abajo => Lado::Arriba,
        }
    }
}

/// Lo que cada equipo dice de sí mismo.
#[derive(Debug, PartialEq, Clone)]
pub struct Ficha {
    pub nombre: String,
    /// Huella SHA-256 del certificado de Lan Mouse, como la escribe Lan Mouse: `aa:bb:…` (32 pares en minúscula).
    pub huella: String,
    /// La clave de la carpeta compartida de quien manda la ficha. Viaja cifrada; nunca sale por la API.
    pub clave: String,
    /// Su llave de host SSH (`ssh-ed25519 AAAA…`), o vacía si ese equipo no tiene. Pública.
    pub llave_host: String,
}

/// Una llave de host ed25519 como la escribe OpenSSH en `ssh_host_ed25519_key.pub`, sin el comentario: el tipo y 68 caracteres de base64.
pub fn llave_host_valida(l: &str) -> bool {
    l.strip_prefix("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI")
        .is_some_and(|resto| {
            resto.len() == 68 - 25
                && resto
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
        })
}

/// Toma la llave de un `.pub` de OpenSSH: tipo y llave, sin el comentario. Vacía si no es una ed25519 válida.
pub fn llave_host_de(pub_: &str) -> String {
    let mut partes = pub_.split_whitespace();
    let llave = match (partes.next(), partes.next()) {
        (Some(tipo), Some(b64)) => format!("{tipo} {b64}"),
        _ => return String::new(),
    };
    if llave_host_valida(&llave) {
        llave
    } else {
        String::new()
    }
}

fn llave_leida(l: &str) -> Option<String> {
    (l.is_empty() || llave_host_valida(l)).then(|| l.to_string())
}

const LETRAS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
pub const LARGO_CLAVE: usize = 40;

/// Lo mismo que acepta `solh-admin enlace carpeta` (`clave_valida` de `sesion/src/enlace.rs`).
pub fn clave_valida(c: &str) -> bool {
    (32..=64).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Una clave nueva al azar: 40 letras y números (unos 238 bits). Se descartan los bytes que darían más peso a unas letras que a otras.
pub fn clave_nueva() -> String {
    let mut clave = String::with_capacity(LARGO_CLAVE);
    while clave.len() < LARGO_CLAVE {
        let mut b = [0u8; 64];
        getrandom::fill(&mut b).expect(AZAR);
        clave.extend(
            b.iter()
                .filter(|x| (**x as usize) < 248)
                .map(|x| LETRAS[*x as usize % LETRAS.len()] as char)
                .take(LARGO_CLAVE - clave.len()),
        );
    }
    clave
}

/// Cifra `texto` para esta conexión (`contexto`: quién lo manda y el número que la identifica). Devuelve el número de uso único y lo cifrado,
/// en hexadecimal.
fn cifrar(token: &Token, contexto: &str, texto: &str) -> String {
    let mut n = [0u8; aead::NONCE_LEN];
    getrandom::fill(&mut n).expect(AZAR);
    let mut datos = texto.as_bytes().to_vec();
    let aad = format!("{DOMINIO}\n{contexto}");
    token
        .clave_cifrado()
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(n),
            aead::Aad::from(aad.as_bytes()),
            &mut datos,
        )
        .expect("cifrar");
    hex(&[&n[..], &datos[..]].concat())
}

fn descifrar(token: &Token, contexto: &str, cifrado: &str) -> Option<String> {
    let bytes = desde_hex(cifrado)?;
    if bytes.len() <= aead::NONCE_LEN + aead::CHACHA20_POLY1305.tag_len() || bytes.len() > 256 {
        return None;
    }
    let (n, resto) = bytes.split_at(aead::NONCE_LEN);
    let mut datos = resto.to_vec();
    let aad = format!("{DOMINIO}\n{contexto}");
    let nonce = aead::Nonce::try_assume_unique_for_key(n).ok()?;
    let claro = token
        .clave_cifrado()
        .open_in_place(nonce, aead::Aad::from(aad.as_bytes()), &mut datos)
        .ok()?;
    String::from_utf8(claro.to_vec())
        .ok()
        .filter(|c| clave_valida(c))
}

pub fn nombre_valido(n: &str) -> bool {
    let n = n.trim();
    !n.is_empty() && n.chars().count() <= 64 && !n.chars().any(char::is_control)
}

pub fn huella_valida(h: &str) -> bool {
    h.len() == 95
        && h.split(':').count() == 32
        && h.split(':').all(|p| {
            p.len() == 2
                && p.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

/// La huella de un certificado (sus bytes DER), en el formato de Lan Mouse.
pub fn huella_de(der: &[u8]) -> String {
    ring::digest::digest(&ring::digest::SHA256, der)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn firma(token: &Token, partes: &[&str]) -> String {
    hex(hmac::sign(&token.clave(), partes.join("\n").as_bytes()).as_ref())
}

fn firma_valida(token: &Token, partes: &[&str], mac: &str) -> bool {
    desde_hex(mac)
        .is_some_and(|m| hmac::verify(&token.clave(), partes.join("\n").as_bytes(), &m).is_ok())
}

/// Lo primero que manda A al aceptar una conexión: el desafío que B tiene que firmar.
pub fn desafio(reto: &str) -> Value {
    json!({"v": VERSION, "reto": reto})
}

pub fn leer_desafio(v: &Value) -> Option<String> {
    let reto = v["reto"].as_str()?;
    (v["v"].as_u64() == Some(VERSION) && es_numero(reto)).then(|| reto.to_string())
}

fn es_numero(t: &str) -> bool {
    t.len() == 32 && desde_hex(t).is_some()
}

/// El saludo, de B a A. `lado` es dónde está A visto desde B; `reto`, el desafío que mandó A.
pub fn hola(
    token: &Token,
    b: &Ficha,
    lado: Lado,
    nonce: &str,
    reto: &str,
    ip_b: Ipv4Addr,
) -> Value {
    let carpeta = cifrar(token, &format!("B\n{reto}"), &b.clave);
    let (ip_b, ip_a) = (ip_b.to_string(), token.ip.to_string());
    let mac = firma(
        token,
        &[
            DOMINIO,
            "B",
            reto,
            nonce,
            &b.nombre,
            &b.huella,
            lado.texto(),
            &carpeta,
            &b.llave_host,
            &ip_b,
            &ip_a,
        ],
    );
    json!({"v": VERSION, "nombre": b.nombre, "huella": b.huella, "lado": lado.texto(), "nonce": nonce, "carpeta": carpeta, "llave_host": b.llave_host,
        "ip": ip_b, "mac": mac})
}

pub fn nonce() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect(AZAR);
    hex(&b)
}

/// A lee el saludo de B: su ficha, dónde está A visto desde B y el número que A tiene que firmar. `None` si no lo firmó quien tiene el token
/// para este desafío, o si la IP que B firmó no es `desde`, la de origen de la conexión.
pub fn leer_hola(
    token: &Token,
    v: &Value,
    reto: &str,
    desde: Ipv4Addr,
) -> Option<(Ficha, Lado, String)> {
    if v["v"].as_u64() != Some(VERSION) {
        return None;
    }
    let (nombre, huella, lado, nonce, carpeta, mac) = (
        v["nombre"].as_str()?,
        v["huella"].as_str()?,
        v["lado"].as_str()?,
        v["nonce"].as_str()?,
        v["carpeta"].as_str()?,
        v["mac"].as_str()?,
    );
    let llave_host = llave_leida(v["llave_host"].as_str()?)?;
    let ip_b = v["ip"].as_str()?;
    if !nombre_valido(nombre)
        || !huella_valida(huella)
        || !es_numero(nonce)
        || ip_b.parse::<Ipv4Addr>().ok()? != desde
    {
        return None;
    }
    let lado_ = Lado::leer(lado)?;
    if !firma_valida(
        token,
        &[
            DOMINIO,
            "B",
            reto,
            nonce,
            nombre,
            huella,
            lado,
            carpeta,
            &llave_host,
            ip_b,
            &token.ip.to_string(),
        ],
        mac,
    ) {
        return None;
    }
    let clave = descifrar(token, &format!("B\n{reto}"), carpeta)?;
    Some((
        Ficha {
            nombre: nombre.trim().into(),
            huella: huella.into(),
            clave,
            llave_host,
        },
        lado_,
        nonce.into(),
    ))
}

/// La respuesta de A, que firma también el número de B.
pub fn respuesta(token: &Token, a: &Ficha, nonce: &str) -> Value {
    let carpeta = cifrar(token, &format!("A\n{nonce}"), &a.clave);
    let mac = firma(
        token,
        &[
            DOMINIO,
            "A",
            nonce,
            &a.nombre,
            &a.huella,
            &carpeta,
            &a.llave_host,
        ],
    );
    json!({"v": VERSION, "nombre": a.nombre, "huella": a.huella, "carpeta": carpeta, "llave_host": a.llave_host, "mac": mac})
}

pub fn leer_respuesta(token: &Token, v: &Value, nonce: &str) -> Option<Ficha> {
    if v["v"].as_u64() != Some(VERSION) {
        return None;
    }
    let (nombre, huella, carpeta, mac) = (
        v["nombre"].as_str()?,
        v["huella"].as_str()?,
        v["carpeta"].as_str()?,
        v["mac"].as_str()?,
    );
    let llave_host = llave_leida(v["llave_host"].as_str()?)?;
    if !nombre_valido(nombre)
        || !huella_valida(huella)
        || !firma_valida(
            token,
            &[DOMINIO, "A", nonce, nombre, huella, carpeta, &llave_host],
            mac,
        )
    {
        return None;
    }
    let clave = descifrar(token, &format!("A\n{nonce}"), carpeta)?;
    Some(Ficha {
        nombre: nombre.trim().into(),
        huella: huella.into(),
        clave,
        llave_host,
    })
}

// ---------------------------------------------------------------- el código de 5 cifras
//
// Lo que ve y teclea la persona. Son solo 100 000 combinaciones: **no protege nada por sí solo**. Lo único que lo hace valer es que A lo comprueba
// en línea y se cierra tras `MAX_FALLOS` errores (ver `Codigo` en `mod.rs`). Si el código es correcto, A le entrega a B el secreto de 128 bits del
// token y el resto del protocolo sigue como antes. Esa entrega viaja **sin cifrar** (el código es demasiado corto para cifrar con él): quien
// escuche la red local en ese momento puede quedarse con el secreto. Es el límite conocido de este diseño; para que no exista hace falta un
// intercambio de claves con contraseña corta (PAKE).

pub const CIFRAS_CODIGO: usize = 5;
/// Errores de código que A tolera antes de cerrar la espera: después hay que generar otro.
pub const MAX_FALLOS: usize = 3;

/// Un código al azar de 5 cifras (con ceros a la izquierda), todos igual de probables.
pub fn codigo_nuevo() -> String {
    // 4 294 967 296 no es múltiplo de 100 000: se descartan los valores del final para no dar más peso a unos códigos que a otros.
    const TOPE: u32 = u32::MAX - (u32::MAX % 100_000);
    loop {
        let mut b = [0u8; 4];
        getrandom::fill(&mut b).expect(AZAR);
        let n = u32::from_le_bytes(b);
        if n < TOPE {
            return format!("{:0ancho$}", n % 100_000, ancho = CIFRAS_CODIGO);
        }
    }
}

pub fn codigo_valido(t: &str) -> bool {
    t.len() == CIFRAS_CODIGO && t.bytes().all(|b| b.is_ascii_digit())
}

/// Compara sin que el tiempo dependa de cuántas cifras coinciden: se firman los dos con una clave fija y `hmac::verify` compara las firmas en
/// tiempo constante (el módulo `constant_time` de `ring` está marcado como obsoleto).
pub fn codigos_iguales(a: &str, b: &str) -> bool {
    let clave = hmac::Key::new(hmac::HMAC_SHA256, DOMINIO.as_bytes());
    let firma_a = hmac::sign(&clave, a.as_bytes());
    hmac::verify(&clave, b.as_bytes(), firma_a.as_ref()).is_ok()
}

/// Lo primero que manda A al aceptar una conexión: quién es. Lo usa la búsqueda de equipos (B se conecta, lee esto y corta) y la unión.
pub fn anuncio(nombre: &str) -> Value {
    json!({"v": VERSION, "solh": "enlace", "nombre": nombre})
}

pub fn leer_anuncio(v: &Value) -> Option<String> {
    let nombre = v["nombre"].as_str()?;
    (v["v"].as_u64() == Some(VERSION)
        && v["solh"].as_str() == Some("enlace")
        && nombre_valido(nombre))
    .then(|| nombre.trim().to_string())
}

/// B le muestra a A el código que le dieron.
pub fn pedido_codigo(codigo: &str) -> Value {
    json!({"v": VERSION, "codigo": codigo})
}

pub fn leer_pedido_codigo(v: &Value) -> Option<String> {
    let codigo = v["codigo"].as_str()?;
    (v["v"].as_u64() == Some(VERSION) && codigo_valido(codigo)).then(|| codigo.to_string())
}

/// A, con el código bien: el secreto del token (en hexadecimal), con el que sigue el saludo firmado.
pub fn entrega(token: &Token) -> Value {
    json!({"v": VERSION, "secreto": hex(&token.secreto)})
}

/// B lee la entrega de A y arma el token con la IP a la que se conectó.
pub fn leer_entrega(v: &Value, ip_a: Ipv4Addr) -> Option<Token> {
    if v["v"].as_u64() != Some(VERSION) {
        return None;
    }
    let secreto = desde_hex(v["secreto"].as_str()?)?.try_into().ok()?;
    Some(Token { ip: ip_a, secreto })
}

/// B confirma que recibió el secreto. Hace falta para que A no mande el desafío pegado a la entrega: un mensaje que llega junto al anterior se
/// perdería al leer una línea por vez.
pub fn listo() -> Value {
    json!({"v": VERSION, "listo": true})
}

pub fn es_listo(v: &Value) -> bool {
    v["v"].as_u64() == Some(VERSION) && v["listo"].as_bool() == Some(true)
}

/// A, con el código mal: cuántos intentos quedan (0: ya no acepta más).
pub fn rechazo(restan: usize) -> Value {
    json!({"v": VERSION, "error": "codigo", "restan": restan})
}

/// `Some(restan)` si lo que mandó A es un rechazo.
pub fn leer_rechazo(v: &Value) -> Option<usize> {
    (v["v"].as_u64() == Some(VERSION) && v["error"].as_str() == Some("codigo"))
        .then(|| v["restan"].as_u64().unwrap_or(0) as usize)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn desde_hex(t: &str) -> Option<Vec<u8>> {
    if t.is_empty() || !t.len().is_multiple_of(2) || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..t.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok())
        .collect()
}

