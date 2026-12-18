//! Conversaciones guardadas: un JSON por chat en `~/.local/share/solh-ia/chats/<id>.json` (modo 0600). Los escribe el shell al
//! terminar cada respuesta; el registro del servicio nunca incluye su contenido.
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::protocolo::MensajeChat;

const MAX_BYTES: usize = 8 << 20;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chat {
    pub id: String,
    pub titulo: String,
    #[serde(default)]
    pub modelo: Option<String>,
    pub mensajes: Vec<MensajeChat>,
    /// Segundos desde 1970. Lo pone el servicio al guardar.
    #[serde(default)]
    pub actualizado: u64,
}

pub fn id_valido(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn ruta(carpeta: &Path, id: &str) -> Result<PathBuf, String> {
    if !id_valido(id) {
        return Err("Id de chat no válido.".into());
    }
    Ok(carpeta.join(format!("{id}.json")))
}

fn ahora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Los chats, del más reciente al más viejo, sin los mensajes.
pub fn listar(carpeta: &Path) -> Value {
    let mut lista: Vec<Chat> = fs::read_dir(carpeta)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let b = fs::read(e.path()).ok()?;
            serde_json::from_slice::<Chat>(&b).ok()
        })
        .collect();
    lista.sort_by(|a, b| {
        b.actualizado
            .cmp(&a.actualizado)
            .then_with(|| a.id.cmp(&b.id))
    });
    json!(lista
        .iter()
        .map(|c| json!({"id": c.id, "titulo": c.titulo, "modelo": c.modelo, "actualizado": c.actualizado, "mensajes": c.mensajes.len()}))
        .collect::<Vec<_>>())
}

pub fn leer(carpeta: &Path, id: &str) -> Result<Chat, String> {
    let b = fs::read(ruta(carpeta, id)?).map_err(|_| "No existe ese chat.".to_owned())?;
    serde_json::from_slice(&b).map_err(|e| format!("El chat está dañado: {e}"))
}

pub fn guardar(carpeta: &Path, mut chat: Chat) -> Result<Chat, String> {
    let destino = ruta(carpeta, &chat.id)?;
    if chat
        .mensajes
        .iter()
        .any(|m| !matches!(m.rol.as_str(), "system" | "user" | "assistant"))
    {
        return Err("Rol de mensaje no válido.".into());
    }
    chat.titulo = chat
        .titulo
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    chat.actualizado = ahora();
    let datos = serde_json::to_vec(&chat).map_err(|e| e.to_string())?;
    if datos.len() > MAX_BYTES {
        return Err("El chat es demasiado largo para guardarlo.".into());
    }
    fs::create_dir_all(carpeta)
        .map_err(|e| format!("No se pudo crear la carpeta de chats: {e}"))?;
    let temporal = carpeta.join(format!(".{}.tmp", chat.id));
    let escribir = || -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&temporal)?;
        f.write_all(&datos)?;
        f.sync_all()?;
        fs::rename(&temporal, &destino)
    };
    escribir().map_err(|e| format!("No se pudo guardar el chat: {e}"))?;
    Ok(chat)
}

pub fn borrar(carpeta: &Path, id: &str) -> Result<(), String> {
    let r = ruta(carpeta, id)?;
    match fs::remove_file(r) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("No se pudo borrar el chat: {e}")),
    }
}
