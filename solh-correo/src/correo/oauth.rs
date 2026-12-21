//! OAuth 2.0 nativo con PKCE para cuentas de correo. No hay dependencias nuevas: SHA-256, la petición
//! HTTPS al endpoint de token y el cifrado de lo que se guarda se resuelven con lo que ya trae `solhd`.
//! El código de autorización se canjea aquí, en el equipo, y el `state` evita aceptar un callback ajeno.

use crate::bloquear;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use url::Url;

const ESPERA: Duration = Duration::from_secs(20);
const MAX_RESPUESTA: usize = 256 * 1024;

/// Configuración no secreta del proveedor. `cliente_secreto` viaja cifrado junto a los tokens.
#[derive(Clone, Debug, Default)]
pub struct Proveedor {
    pub nombre: String,
    pub autorizar: String,
    pub token: String,
    pub cliente: String,
    pub alcances: String,
}

/// Un flujo esperando a que el navegador vuelva con `code` y `state`.
struct Pendiente {
    cuenta: String,
    verificado: String,
    proveedor: Proveedor,
    secreto: String,
    retorno: String,
    inicio: Instant,
}

/// Las autorizaciones que esperan la vuelta del proveedor (por su `state`). Las guarda el estado del servicio; no es global.
#[derive(Default)]
pub struct Autorizaciones(Mutex<HashMap<String, Pendiente>>);

fn aleatorio(n: usize) -> Result<Vec<u8>, String> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b)
        .map_err(|_| "No se pudo obtener aleatoriedad segura para OAuth.".to_string())?;
    Ok(b)
}

/// Le dice al proveedor con qué cuenta se quiere entrar (`login_hint`). Sin esto, Microsoft y Google usan la sesión que haya abierta en el navegador
/// (por ejemplo la de trabajo de Teams) en vez de la dirección de la cuenta que se está autorizando.
pub fn con_sugerencia(url: &str, email: &str) -> String {
    match Url::parse(url) {
        Ok(mut u) if !email.trim().is_empty() => {
            u.query_pairs_mut().append_pair("login_hint", email.trim());
            u.to_string()
        }
        _ => url.to_string(),
    }
}

/// Prepara la URL de autorización. La URI de retorno es la del propio servicio en loopback: el proveedor
/// vuelve a `solhd`, nunca a un servidor externo ni a una página que pueda leer el código.
pub fn iniciar(
    cuenta: &str,
    proveedor: Proveedor,
    secreto: String,
    host: &str,
    pendientes: &Autorizaciones,
) -> Result<Value, String> {
    if proveedor.autorizar.is_empty() || proveedor.token.is_empty() || proveedor.cliente.is_empty()
    {
        return Err(
            "Faltan las direcciones del proveedor o el identificador de aplicación.".into(),
        );
    }
    let url_autorizar = Url::parse(&proveedor.autorizar)
        .map_err(|_| "La dirección de autorización no es válida.".to_string())?;
    if url_autorizar.scheme() != "https" {
        return Err("La autorización debe ir por HTTPS.".into());
    }
    let url_token = Url::parse(&proveedor.token)
        .map_err(|_| "La dirección del token no es válida.".to_string())?;
    if url_token.scheme() != "https" {
        return Err("El intercambio del token debe ir por HTTPS.".into());
    }
    let verificado = URL_SAFE_NO_PAD.encode(aleatorio(32)?);
    let reto = URL_SAFE_NO_PAD.encode(sha256(verificado.as_bytes()));
    let estado = URL_SAFE_NO_PAD.encode(aleatorio(18)?);
    let retorno = format!("http://{}/api/correo/oauth/callback", host);
    let mut url = url_autorizar;
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("response_type", "code");
        q.append_pair("client_id", &proveedor.cliente);
        q.append_pair("redirect_uri", &retorno);
        q.append_pair("scope", &proveedor.alcances);
        q.append_pair("state", &estado);
        q.append_pair("code_challenge", &reto);
        q.append_pair("code_challenge_method", "S256");
        q.append_pair("access_type", "offline");
        q.append_pair("prompt", "consent");
    }
    {
        let mut m = bloquear(&pendientes.0);
        if m.len() > 16 {
            m.retain(|_, p| p.inicio.elapsed() < Duration::from_secs(600));
        }
        m.insert(
            estado.clone(),
            Pendiente {
                cuenta: cuenta.to_string(),
                verificado,
                proveedor,
                secreto,
                retorno: retorno.clone(),
                inicio: Instant::now(),
            },
        );
    }
    Ok(json!({ "url": url.to_string(), "estado": estado, "retorno": retorno }))
}

/// Canjea el código devuelto por el proveedor. El `state` se consume una sola vez.
/// `red` habla con el punto de token del proveedor (el de verdad o el de ejemplo del modo simulado).
pub fn callback(
    estado: &str,
    codigo: Option<&str>,
    error: Option<&str>,
    red: &dyn super::servidores::Servidores,
    pendientes: &Autorizaciones,
) -> Result<Value, String> {
    let p = {
        let mut m = bloquear(&pendientes.0);
        if m.is_empty() {
            return Err("No hay una autorización esperando en este equipo.".into());
        }
        if m.get(estado)
            .is_some_and(|x| x.inicio.elapsed() > Duration::from_secs(600))
        {
            m.remove(estado);
            return Err("La autorización caducó. Vuelve a intentarlo.".into());
        }
        m.remove(estado)
            .ok_or("La respuesta del proveedor no corresponde a una autorización de este equipo.")?
    };
    if let Some(e) = error {
        return Err(format!(
            "El proveedor no autorizó la cuenta: {}",
            recortar(e)
        ));
    }
    let codigo = codigo
        .filter(|c| !c.is_empty() && c.len() < 4096)
        .ok_or("El proveedor no devolvió un código de autorización.")?;
    // El proveedor exige exactamente la misma `redirect_uri` que se envió en la autorización; puede ser
    // `127.0.0.1` o `localhost`, según la dirección que haya usado el navegador del kiosco.
    let mut campos = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("code".to_string(), codigo.to_string()),
        ("redirect_uri".to_string(), p.retorno.clone()),
        ("client_id".to_string(), p.proveedor.cliente.clone()),
        ("code_verifier".to_string(), p.verificado.clone()),
    ];
    if !p.secreto.is_empty() {
        campos.push(("client_secret".to_string(), p.secreto.clone()));
    }
    let token = red.oauth_token(&p.proveedor.token, &campos)?;
    Ok(json!({
        "cuenta": p.cuenta,
        "tokens": token,
        "proveedor": p.proveedor.nombre,
    }))
}

/// Pide un access token nuevo con el refresh token. Si falla, la interfaz debe pedir reautorización.
pub fn refrescar(
    proveedor: &Proveedor,
    secreto: &str,
    refresh: &str,
    red: &dyn super::servidores::Servidores,
) -> Result<Value, String> {
    if refresh.is_empty() {
        return Err("La cuenta no guardó un token de refresco y necesita reautorizarse.".into());
    }
    let mut campos = vec![
        ("grant_type".to_string(), "refresh_token".to_string()),
        ("refresh_token".to_string(), refresh.to_string()),
        ("client_id".to_string(), proveedor.cliente.clone()),
    ];
    if !secreto.is_empty() {
        campos.push(("client_secret".to_string(), secreto.to_string()));
    }
    red.oauth_token(&proveedor.token, &campos)
}

pub(crate) fn intercambiar(url: &str, campos: &[(String, String)]) -> Result<Value, String> {
    let u = Url::parse(url).map_err(|_| "La dirección del token no es válida.".to_string())?;
    let host = u
        .host_str()
        .ok_or("La dirección del token no tiene servidor.")?;
    let puerto = u.port_or_known_default().unwrap_or(443);
    let ruta = format!(
        "{}{}",
        u.path(),
        u.query().map(|q| format!("?{}", q)).unwrap_or_default()
    );
    let cuerpo = campos
        .iter()
        .map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let mut peticion = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/x-www-form-urlencoded\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        if ruta.is_empty() { "/".to_string() } else { ruta }, host, cuerpo.len()
    ).into_bytes();
    peticion.extend_from_slice(cuerpo.as_bytes());

    let tcp = TcpStream::connect((host, puerto))
        .map_err(|e| format!("No se pudo contactar con el proveedor: {}", e))?;
    let _ = tcp.set_read_timeout(Some(ESPERA));
    let _ = tcp.set_write_timeout(Some(ESPERA));
    let conexion = native_tls::TlsConnector::new()
        .map_err(|e| format!("TLS no disponible: {}", e))?
        .connect(host, tcp)
        .map_err(|e| format!("No se pudo cifrar la conexión con el proveedor: {}", e))?;
    let mut flujo = std::io::BufWriter::new(conexion);
    flujo
        .write_all(&peticion)
        .map_err(|e| format!("No se pudo enviar la petición: {}", e))?;
    flujo.flush().map_err(|e| e.to_string())?;
    let conexion = flujo
        .into_inner()
        .map_err(|e| format!("No se pudo enviar la petición: {}", e))?;
    let mut respuesta = Vec::new();
    conexion
        .take(MAX_RESPUESTA as u64)
        .read_to_end(&mut respuesta)
        .map_err(|e| format!("El proveedor no respondió: {}", e))?;
    let texto = String::from_utf8_lossy(&respuesta);
    let (cabeceras, cuerpo) = texto
        .split_once("\r\n\r\n")
        .ok_or("El proveedor respondió de forma inesperada.")?;
    let estado = cabeceras.lines().next().unwrap_or("");
    let codigo: u16 = estado
        .split_whitespace()
        .nth(1)
        .and_then(|x| x.parse().ok())
        .unwrap_or(0);
    let cuerpo = if cabeceras
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        decodificar_chunked(cuerpo.as_bytes())
    } else {
        cuerpo.as_bytes().to_vec()
    };
    let v: Value = serde_json::from_slice(&cuerpo).map_err(|_| {
        // Los proveedores devuelven `error` en JSON; no se incluye el cuerpo por si trae datos sensibles.
        if codigo >= 400 {
            format!("El proveedor rechazó la autorización ({}).", codigo)
        } else {
            "El proveedor devolvió una respuesta no válida.".into()
        }
    })?;
    if codigo >= 400 || v.get("error").is_some() {
        return Err(format!(
            "El proveedor rechazó la autorización: {}",
            recortar(
                v["error_description"]
                    .as_str()
                    .or_else(|| v["error"].as_str())
                    .unwrap_or("")
            )
        ));
    }
    let access = v["access_token"].as_str().unwrap_or("").to_string();
    if access.is_empty() {
        return Err("El proveedor no devolvió un token de acceso.".into());
    }
    let caduca = v["expires_in"]
        .as_i64()
        .unwrap_or(3600)
        .clamp(60, 30 * 24 * 3600);
    // Algunos proveedores no repiten el refresh token: se conserva el anterior en `refrescar` y en el
    // callback del flujo completo se entrega el que venga, si lo hay.
    Ok(json!({
        "access": access,
        "refresh": v["refresh_token"].as_str().unwrap_or("").to_string(),
        "caduca": ahora() + caduca * 1000,
    }))
}

fn decodificar_chunked(datos: &[u8]) -> Vec<u8> {
    let mut salida = Vec::new();
    let mut i = 0;
    while i < datos.len() {
        let Some(fin) = datos[i..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let linea = String::from_utf8_lossy(&datos[i..i + fin]);
        let tamano = linea.split(';').next().unwrap_or("").trim().to_string();
        let Ok(n) = usize::from_str_radix(&tamano, 16) else {
            break;
        };
        i += fin + 2;
        if n == 0 || i + n > datos.len() {
            break;
        }
        salida.extend_from_slice(&datos[i..i + n]);
        i += n + 2;
    }
    salida
}

pub fn urlencode(s: &str) -> String {
    let mut r = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                r.push(b as char)
            }
            _ => r.push_str(&format!("%{:02X}", b)),
        }
    }
    r
}

fn recortar(s: &str) -> String {
    s.chars().take(200).filter(|c| !c.is_control()).collect()
}

fn ahora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// --- SHA-256 (FIPS 180-4), solo para el reto PKCE ---------------------------------------------------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256(mensaje: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut datos = mensaje.to_vec();
    let bits = (datos.len() as u64).wrapping_mul(8);
    datos.push(0x80);
    while datos.len() % 64 != 56 {
        datos.push(0);
    }
    datos.extend_from_slice(&bits.to_be_bytes());
    for bloque in datos.chunks(64) {
        let mut w = [0u32; 64];
        for (i, bytes) in bloque.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let may = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(may);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(v);
        }
    }
    let mut salida = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        salida[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    salida
}

#[cfg(test)]
mod pruebas_sugerencia {
    use super::con_sugerencia;

    #[test]
    fn la_autorizacion_lleva_la_cuenta_que_se_quiere_usar() {
        let u = con_sugerencia(
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize?client_id=x",
            "usuario@example.com",
        );
        assert!(u.ends_with("&login_hint=usuario%40example.com"), "{u}");
        // Sin dirección o con una URL que no se entiende, no se toca nada.
        assert_eq!(con_sugerencia("https://a.b/c", " "), "https://a.b/c");
        assert_eq!(con_sugerencia("no es url", "a@b.c"), "no es url");
    }
}
