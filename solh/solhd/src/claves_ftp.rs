//! Contraseñas guardadas de las conexiones FTP y SFTP de Archivos.
//!
//! Usa los secretos de `solh_base::seguridad`, los mismos que las cuentas de Correo: ChaCha20-Poly1305 con una clave aleatoria de 32
//! bytes en `~/.config/solh/ftp/clave` (0600, carpeta 0700), y las contraseñas cifradas en `~/.config/solh/ftp/claves.json`, una
//! por perfil. El identificador del perfil va en los datos asociados (AAD): una contraseña cifrada no sirve para otro perfil.
//! Durante las transferencias, solhd agrega la contraseña a la petición del ayudante. La exportación la devuelve en base64.
use serde_json::{Map, Value};
use solh_base::seguridad::{self, Mensajes};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Serializa las lecturas y escrituras de `claves.json` entre peticiones simultáneas.
static CERROJO: Mutex<()> = Mutex::new(());

fn carpeta() -> Result<PathBuf, String> {
    crate::entorno::casa()
        .map(|c| c.join(".config/solh/ftp"))
        .ok_or_else(|| "No se encontró tu carpeta personal.".into())
}

fn aad(id: &str) -> Vec<u8> {
    format!("solh/ftp|v1|chacha20poly1305|{id}").into_bytes()
}

/// Identificador de perfil admitido: el que genera la interfaz (`crypto.randomUUID()`).
pub fn id_valido(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

const MENSAJES: Mensajes<'static> = Mensajes {
    danado: "La clave de las conexiones FTP está dañada: borrá ~/.config/solh/ftp/clave y volvé a escribir las contraseñas.",
    cifrar: "No se pudo cifrar la contraseña.",
    descifrar: "No se pudo descifrar la contraseña.",
    texto: "La contraseña guardada no es texto.",
};

fn escribir_privado(ruta: &Path, datos: &[u8]) -> Result<(), String> {
    seguridad::escribir_privado(ruta, datos)
        .map_err(|e| format!("No se pudo guardar la contraseña: {e}"))
}

fn preparar_carpeta(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("No se pudo crear {}: {e}", dir.display()))?;
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    Ok(())
}

/// La clave de las contraseñas: se crea si todavía no existe, y nunca se reemplaza una que esté (ilegible es un error, no una clave nueva).
fn clave_maestra(dir: &Path) -> Result<[u8; 32], String> {
    preparar_carpeta(dir)?;
    seguridad::clave_maestra(&dir.join("clave"), MENSAJES.danado)
}

fn leer_tabla(dir: &Path) -> Map<String, Value> {
    fs::read_to_string(dir.join("claves.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.get("claves").and_then(Value::as_object).cloned())
        .unwrap_or_default()
}

fn escribir_tabla(dir: &Path, tabla: Map<String, Value>) -> Result<(), String> {
    preparar_carpeta(dir)?;
    let datos = serde_json::to_vec_pretty(&serde_json::json!({ "version": 1, "claves": tabla }))
        .map_err(|e| e.to_string())?;
    escribir_privado(&dir.join("claves.json"), &datos)
}

/// Guarda (cifrada) la contraseña del perfil `id`. Vacía la borra.
pub fn guardar(id: &str, clave: &str) -> Result<(), String> {
    if !id_valido(id) {
        return Err("Identificador de conexión no válido.".into());
    }
    if clave.is_empty() {
        return olvidar(id);
    }
    guardar_lote(&[(id, clave)])
}

/// Guarda todas las contraseñas importadas en una sola escritura.
pub fn guardar_lote(claves: &[(&str, &str)]) -> Result<(), String> {
    if claves.is_empty() {
        return Ok(());
    }
    if claves
        .iter()
        .any(|(id, clave)| !id_valido(id) || clave.is_empty())
    {
        return Err("Perfil o contraseña no válidos.".into());
    }
    let dir = carpeta()?;
    let _cerrojo = CERROJO.lock().unwrap_or_else(|e| e.into_inner());
    let k = clave_maestra(&dir)?;
    let mut tabla = leer_tabla(&dir);
    for &(id, clave) in claves {
        tabla.insert(id.to_string(), Value::String(cifrar(&k, id, clave)?));
    }
    escribir_tabla(&dir, tabla)
}

fn cifrar(k: &[u8; 32], id: &str, clave: &str) -> Result<String, String> {
    seguridad::cifrar(k, &aad(id), clave, &MENSAJES)
}

/// Contraseña guardada del perfil `id`, si hay una y se puede descifrar.
pub fn leer(id: &str) -> Option<String> {
    if !id_valido(id) {
        return None;
    }
    let dir = carpeta().ok()?;
    let _cerrojo = CERROJO.lock().unwrap_or_else(|e| e.into_inner());
    let cifrado = leer_tabla(&dir).get(id)?.as_str()?.to_string();
    // Leer no crea la clave: sin clave no hay nada que descifrar.
    let k = <[u8; 32]>::try_from(fs::read(dir.join("clave")).ok()?.as_slice()).ok()?;
    seguridad::descifrar(&k, &aad(id), &cifrado, &MENSAJES)
        .ok()
        .filter(|c| !c.is_empty())
}

/// Borra la contraseña guardada del perfil `id` (no es error si no había).
pub fn olvidar(id: &str) -> Result<(), String> {
    if !id_valido(id) {
        return Err("Identificador de conexión no válido.".into());
    }
    let dir = carpeta()?;
    let _cerrojo = CERROJO.lock().unwrap_or_else(|e| e.into_inner());
    let mut tabla = leer_tabla(&dir);
    if tabla.remove(id).is_some() {
        escribir_tabla(&dir, tabla)?;
    }
    Ok(())
}

