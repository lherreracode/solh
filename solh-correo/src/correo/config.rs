//! Cuentas de correo y secretos. La configuración vive en `~/.config/solh/correo/cuentas.json` (0600) y la
//! contraseña se guarda cifrada con ChaCha20-Poly1305 y una clave aleatoria del mismo directorio. No es un
//! llavero del sistema, pero evita dejar la contraseña en claro en el archivo y en las copias de respaldo.

use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const AAD: &[u8] = b"solh/correo|v1|chacha20poly1305";

#[derive(Clone, Debug)]
pub struct Servidor {
    pub host: String,
    pub puerto: u16,
    pub tls: String, // "implicito" | "starttls" | "ninguno"
}

/// Proveedor OAuth configurado por el usuario. Nada aquí es secreto; el identificador de aplicación
/// puede ser público, y el secreto (si el proveedor lo exige) se guarda cifrado con los tokens.
#[derive(Clone, Debug, Default)]
pub struct OAuth {
    pub nombre: String,
    pub autorizar: String,
    pub token: String,
    pub cliente: String,
    pub alcances: String,
}

/// Firma reutilizable de una cuenta. Se guarda en texto plano y, si el usuario la escribe, en HTML
/// saneado. `firma` sigue siendo el texto de la firma activa para no romper configuraciones antiguas.
#[derive(Clone, Debug)]
pub struct Firma {
    pub id: String,
    pub nombre: String,
    pub texto: String,
    pub html: String,
}

impl Firma {
    fn desde_json(v: &Value) -> Option<Firma> {
        Some(Firma {
            id: v["id"].as_str().unwrap_or("").to_string(),
            nombre: v["nombre"].as_str().unwrap_or("Firma").to_string(),
            texto: v["texto"].as_str().unwrap_or("").to_string(),
            html: v["html"].as_str().unwrap_or("").to_string(),
        })
    }

    pub fn a_json(&self) -> Value {
        json!({ "id": self.id, "nombre": self.nombre, "texto": self.texto, "html": self.html })
    }
}

#[derive(Clone, Debug)]
pub struct Cuenta {
    pub id: String,
    pub nombre: String,
    pub email: String,
    pub imap: Servidor,
    pub smtp: Servidor,
    pub usuario: String,
    pub secreto: String, // contraseña cifrada; vacía si no se guardó
    pub firma: String, // texto de la firma activa (compatibilidad con cuentas de etapas anteriores)
    pub firmas: Vec<Firma>,
    pub firma_activa: String,
    pub creada: i64,
    pub auth: String,        // "password" | "oauth2"
    pub oauth: OAuth,        // direcciones e identificador del proveedor
    pub oauth_datos: String, // JSON cifrado: secreto de aplicación, access y refresh token
    pub token_caduca: i64,   // milisegundos UNIX; 0 si nunca se autorizó
}

impl Cuenta {
    pub fn desde_json(v: &Value) -> Option<Cuenta> {
        let servidor = |k: &str, por_omision: u16| {
            let s = &v[k];
            Some(Servidor {
                host: s["host"].as_str()?.to_string(),
                puerto: s["puerto"]
                    .as_u64()
                    .and_then(|p| u16::try_from(p).ok())
                    .unwrap_or(por_omision),
                tls: s["tls"].as_str().unwrap_or("implicito").to_string(),
            })
        };
        let o = &v["oauth"];
        // Migración: una cuenta de etapas anteriores solo tenía `firma`. Se convierte en su primera
        // firma para que no se pierda al guardar, y se conserva el texto como campo activo.
        let mut firmas: Vec<Firma> = v["firmas"]
            .as_array()
            .map(|a| a.iter().filter_map(Firma::desde_json).collect())
            .unwrap_or_default();
        let firma_guardada = v["firma"].as_str().unwrap_or("");
        if firmas.is_empty() && !firma_guardada.is_empty() {
            firmas.push(Firma {
                id: "principal".into(),
                nombre: "Por defecto".into(),
                texto: firma_guardada.to_string(),
                html: String::new(),
            });
        }
        let firma_activa = {
            let pedida = v["firma_activa"].as_str().unwrap_or("");
            if firmas.iter().any(|f| f.id == pedida) {
                pedida.to_string()
            } else {
                firmas.first().map(|f| f.id.clone()).unwrap_or_default()
            }
        };
        let firma = firmas
            .iter()
            .find(|f| f.id == firma_activa)
            .map(|f| f.texto.clone())
            .unwrap_or_else(|| firma_guardada.to_string());
        Some(Cuenta {
            id: v["id"].as_str().unwrap_or("").to_string(),
            nombre: v["nombre"].as_str().unwrap_or("").to_string(),
            email: v["email"].as_str().unwrap_or("").to_string(),
            imap: servidor("imap", 993)?,
            smtp: servidor("smtp", 465)?,
            usuario: v["usuario"].as_str().unwrap_or("").to_string(),
            secreto: v["secreto"].as_str().unwrap_or("").to_string(),
            firma,
            firmas,
            firma_activa,
            creada: v["creada"].as_i64().unwrap_or(0),
            auth: if v["auth"].as_str() == Some("oauth2") {
                "oauth2".into()
            } else {
                "password".into()
            },
            oauth: OAuth {
                nombre: o["nombre"].as_str().unwrap_or("").to_string(),
                autorizar: o["autorizar"].as_str().unwrap_or("").to_string(),
                token: o["token"].as_str().unwrap_or("").to_string(),
                cliente: o["cliente"].as_str().unwrap_or("").to_string(),
                alcances: o["alcances"].as_str().unwrap_or("").to_string(),
            },
            oauth_datos: v["oauth_datos"].as_str().unwrap_or("").to_string(),
            token_caduca: v["token_caduca"].as_i64().unwrap_or(0),
        })
    }

    pub fn a_json(&self) -> Value {
        let firma = self
            .firmas
            .iter()
            .find(|f| f.id == self.firma_activa)
            .map(|f| f.texto.clone())
            .unwrap_or_else(|| self.firma.clone());
        json!({
            "id": self.id, "nombre": self.nombre, "email": self.email,
            "imap": { "host": self.imap.host, "puerto": self.imap.puerto, "tls": self.imap.tls },
            "smtp": { "host": self.smtp.host, "puerto": self.smtp.puerto, "tls": self.smtp.tls },
            "usuario": self.usuario, "secreto": self.secreto, "firma": firma,
            "firmas": self.firmas.iter().map(Firma::a_json).collect::<Vec<_>>(),
            "firma_activa": self.firma_activa, "creada": self.creada,
            "auth": self.auth,
            "oauth": { "nombre": self.oauth.nombre, "autorizar": self.oauth.autorizar,
                       "token": self.oauth.token, "cliente": self.oauth.cliente, "alcances": self.oauth.alcances },
            "oauth_datos": self.oauth_datos, "token_caduca": self.token_caduca,
        })
    }

    /// Datos para la interfaz: nunca incluye contraseñas ni tokens.
    pub fn publica(&self) -> Value {
        json!({
            "id": self.id, "nombre": self.nombre, "email": self.email,
            "imap": { "host": self.imap.host, "puerto": self.imap.puerto, "tls": self.imap.tls },
            "smtp": { "host": self.smtp.host, "puerto": self.smtp.puerto, "tls": self.smtp.tls },
            "usuario": self.usuario, "tiene_clave": !self.secreto.is_empty(), "firma": self.firma,
            "firmas": self.firmas.iter().map(Firma::a_json).collect::<Vec<_>>(),
            "firma_activa": self.firma_activa,
            "auth": self.auth,
            "oauth": { "nombre": self.oauth.nombre, "autorizar": self.oauth.autorizar,
                       "token": self.oauth.token, "cliente": self.oauth.cliente, "alcances": self.oauth.alcances },
            "tiene_token": !self.oauth_datos.is_empty(),
            "token_caduca": self.token_caduca,
        })
    }
}

pub fn dir_config() -> PathBuf {
    let base = crate::entorno::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| crate::entorno::casa().map(|c| c.join(".config")))
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("solh").join("correo")
}

pub fn dir_datos() -> PathBuf {
    let base = crate::entorno::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| crate::entorno::casa().map(|c| c.join(".local/share")))
        .unwrap_or_else(|| PathBuf::from(".local/share"));
    base.join("solh").join("correo")
}

fn archivo_cuentas() -> PathBuf {
    dir_config().join("cuentas.json")
}

fn archivo_clave() -> PathBuf {
    dir_config().join("clave")
}

pub fn preparar_directorios() -> Result<(), String> {
    for d in [dir_config(), dir_datos(), dir_datos().join("adjuntos")] {
        fs::create_dir_all(&d)
            .map_err(|e| format!("No se pudo preparar {}: {}", d.display(), e))?;
        let _ = fs::set_permissions(&d, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

pub fn cuentas() -> Vec<Cuenta> {
    let Ok(texto) = fs::read(archivo_cuentas()) else {
        return Vec::new();
    };
    if texto.len() > 1024 * 1024 {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_slice::<Value>(&texto) else {
        return Vec::new();
    };
    v["cuentas"]
        .as_array()
        .map(|a| a.iter().filter_map(Cuenta::desde_json).collect())
        .unwrap_or_default()
}

pub fn buscar(id: &str) -> Option<Cuenta> {
    cuentas().into_iter().find(|c| c.id == id)
}

pub fn guardar(cuenta: &Cuenta) -> Result<(), String> {
    let mut lista = cuentas();
    match lista.iter().position(|c| c.id == cuenta.id) {
        Some(i) => lista[i] = cuenta.clone(),
        None => lista.push(cuenta.clone()),
    }
    guardar_lista(&lista)
}

pub(super) fn guardar_lista(lista: &[Cuenta]) -> Result<(), String> {
    preparar_directorios()?;
    let v =
        json!({ "version": 1, "cuentas": lista.iter().map(Cuenta::a_json).collect::<Vec<_>>() });
    crate::seguridad::escribir_privado(
        &archivo_cuentas(),
        serde_json::to_string_pretty(&v)
            .map_err(|e| e.to_string())?
            .as_bytes(),
    )
}

pub fn borrar(id: &str) -> Result<(), String> {
    let mut lista = cuentas();
    lista.retain(|c| c.id != id);
    let v =
        json!({ "version": 1, "cuentas": lista.iter().map(Cuenta::a_json).collect::<Vec<_>>() });
    crate::seguridad::escribir_privado(
        &archivo_cuentas(),
        serde_json::to_string_pretty(&v)
            .map_err(|e| e.to_string())?
            .as_bytes(),
    )
}

fn clave_maestra() -> Result<[u8; 32], String> {
    preparar_directorios()?;
    crate::seguridad::clave_maestra(
        &archivo_clave(),
        "La clave de correo está dañada: borra «clave» y vuelve a escribir la contraseña.",
    )
}

/// Cifra una contraseña. El texto vacío se guarda vacío (no se guardó la clave).
pub fn cifrar(claro: &str) -> Result<String, String> {
    cifrar_con(&clave_maestra()?, claro)
}

fn cifrar_con(k: &[u8; 32], claro: &str) -> Result<String, String> {
    crate::seguridad::cifrar(k, AAD, claro, &mensajes())
}

pub fn descifrar(cifrado: &str) -> Result<String, String> {
    descifrar_con(&clave_maestra()?, cifrado)
}

fn descifrar_con(k: &[u8; 32], cifrado: &str) -> Result<String, String> {
    crate::seguridad::descifrar(k, AAD, cifrado, &mensajes())
}

fn mensajes() -> crate::seguridad::Mensajes<'static> {
    crate::seguridad::Mensajes {
        danado: "La contraseña guardada está dañada.",
        cifrar: "No se pudo cifrar la contraseña.",
        descifrar: "No se pudo descifrar la contraseña guardada.",
        texto: "La contraseña guardada no es texto válido.",
    }
}

/// Los tokens OAuth y el secreto de aplicación se guardan juntos, cifrados con la misma clave que las
/// contraseñas. Nunca se vuelcan a la configuración ni a los diagnósticos en claro.
pub fn cifrar_datos(v: &Value) -> Result<String, String> {
    cifrar(&v.to_string())
}

pub fn descifrar_datos(cifrado: &str) -> Result<Value, String> {
    let claro = descifrar(cifrado)?;
    serde_json::from_str(&claro).map_err(|_| "Los tokens guardados están dañados.".into())
}

/// Acepta un servidor solo si el nombre es razonable y el TLS es coherente: sin cifrar únicamente contra
/// la propia máquina, para pruebas locales.
pub fn servidor_valido(s: &Servidor) -> Result<(), String> {
    if s.host.is_empty()
        || s.host.len() > 253
        || s.host.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err("El servidor no es válido.".into());
    }
    if s.puerto == 0 {
        return Err("El puerto no es válido.".into());
    }
    match s.tls.as_str() {
        "implicito" | "starttls" => Ok(()),
        "ninguno" => {
            let local = s.host == "localhost" || s.host == "127.0.0.1" || s.host == "::1";
            if local {
                Ok(())
            } else {
                Err("Sin cifrar solo se permite contra localhost.".into())
            }
        }
        _ => Err("Modo de cifrado desconocido.".into()),
    }
}

pub fn email_valido(valor: &str) -> bool {
    let v = valor.trim();
    let Some((usuario, dominio)) = v.split_once('@') else {
        return false;
    };
    !usuario.is_empty()
        && !dominio.is_empty()
        && dominio.contains('.')
        && !v.chars().any(|c| c.is_control() || c.is_whitespace())
        && !v.contains(['<', '>', ',', ';', '"'])
}

pub fn id_nuevo() -> String {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    format!(
        "c{}",
        b.iter().map(|x| format!("{:02x}", x)).collect::<String>()
    )
}

