//! Primitivas para secretos guardados en disco (característica `secretos`).
//!
//! Las usan los complementos (cuentas de Correo, conexiones de Bases de datos, huellas de Winbox) y `solhd` (contraseñas FTP de Archivos).
//!
//! Cada dominio tiene su propio archivo de clave y su propio AAD: un texto cifrado de otro dominio
//! no se puede reutilizar aquí y borrar la configuración de uno no inutiliza la del otro. La clave
//! es aleatoria, de 32 bytes, y se guarda con permisos 0600 dentro de una carpeta 0700.

use base64::{engine::general_purpose::STANDARD, Engine};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::ChaCha20Poly1305;
use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Mensajes concretos de cada dominio, para conservar los que ya tenían.
pub struct Mensajes<'a> {
    pub danado: &'a str,
    pub cifrar: &'a str,
    pub descifrar: &'a str,
    pub texto: &'a str,
}

/// Escribe un archivo privado de forma atómica.
pub fn escribir_privado(ruta: &Path, datos: &[u8]) -> Result<(), String> {
    if let Some(padre) = ruta.parent() {
        fs::create_dir_all(padre).map_err(|e| e.to_string())?;
    }
    let temporal = ruta.with_extension("tmp");
    let abrir = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temporal)
        .map_err(|e| format!("No se pudo escribir la configuración: {}", e));
    let r = abrir.and_then(|mut f| {
        f.write_all(datos).map_err(|e| e.to_string())?;
        f.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&temporal, ruta).map_err(|e| e.to_string())
    });
    // Si algo falló, no queda un temporal a medio escribir junto al archivo.
    if r.is_err() {
        let _ = fs::remove_file(&temporal);
    }
    r
}

/// Donde van los temporales: la carpeta de ejecución del usuario, que nadie más puede leer, o `/tmp` si no la hay.
pub fn base_temporal() -> PathBuf {
    crate::entorno::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

/// Crea `ruta` como carpeta privada (0700), o comprueba que la que ya está sea una carpeta de este usuario: en `/tmp` otro puede haberla preparado antes.
pub fn carpeta_propia(ruta: &Path) -> Result<(), String> {
    let fallo = |e: std::io::Error| {
        format!(
            "No se pudo preparar la carpeta temporal {}: {}",
            ruta.display(),
            e
        )
    };
    match fs::DirBuilder::new().mode(0o700).create(ruta) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let m = fs::symlink_metadata(ruta).map_err(fallo)?;
            // SAFETY: getuid no tiene precondiciones ni puede fallar.
            if !m.is_dir() || m.uid() != unsafe { libc::getuid() } {
                return Err(format!(
                    "La carpeta temporal {} no es de este usuario: no se usa.",
                    ruta.display()
                ));
            }
            fs::set_permissions(ruta, fs::Permissions::from_mode(0o700)).map_err(fallo)
        }
        Err(e) => Err(fallo(e)),
    }
}

/// Una carpeta temporal nueva y privada, con un nombre que no se puede adivinar. Quien la pide la borra.
pub fn carpeta_temporal(prefijo: &str) -> Result<PathBuf, String> {
    let mut marca = [0u8; 8];
    getrandom::fill(&mut marca).map_err(|e| e.to_string())?;
    let ruta = base_temporal().join(format!("{}-{:016x}", prefijo, u64::from_ne_bytes(marca)));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&ruta)
        .map_err(|e| format!("No se pudo crear la carpeta temporal: {}", e))?;
    Ok(ruta)
}

fn leer_clave(ruta: &Path, mensaje_danado: &str) -> Result<Option<[u8; 32]>, String> {
    match fs::read(ruta) {
        Ok(datos) => <[u8; 32]>::try_from(datos.as_slice())
            .map(Some)
            .map_err(|_| mensaje_danado.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!(
            "No se pudo leer la clave de los secretos guardados: {}",
            e
        )),
    }
}

/// Carga la clave maestra de `ruta` y la crea si todavía no existe. Nunca reemplaza una que esté: si no se puede leer, es un error, porque una clave
/// nueva dejaría ilegibles todos los secretos guardados.
pub fn clave_maestra(ruta: &Path, mensaje_danado: &str) -> Result<[u8; 32], String> {
    if let Some(k) = leer_clave(ruta, mensaje_danado)? {
        return Ok(k);
    }
    if let Some(padre) = ruta.parent() {
        fs::create_dir_all(padre).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(padre, fs::Permissions::from_mode(0o700));
    }
    let mut k = [0u8; 32];
    getrandom::fill(&mut k).map_err(|e| e.to_string())?;
    let mut marca = [0u8; 8];
    getrandom::fill(&mut marca).map_err(|e| e.to_string())?;
    // Se escribe aparte y se enlaza: el enlace falla si la clave ya está (otro la creó a la vez), y nunca se ve una a medio escribir.
    let temporal = ruta.with_extension(format!("nueva-{:016x}", u64::from_ne_bytes(marca)));
    let creada = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporal)
        .and_then(|mut f| f.write_all(&k).and_then(|()| f.sync_all()))
        .and_then(|()| fs::hard_link(&temporal, ruta));
    let _ = fs::remove_file(&temporal);
    match creada {
        Ok(()) => Ok(k),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            leer_clave(ruta, mensaje_danado)?
                .ok_or_else(|| "No se pudo leer la clave de los secretos guardados.".to_string())
        }
        Err(e) => Err(format!("No se pudo crear la clave de los secretos: {}", e)),
    }
}

/// Cifra texto con ChaCha20-Poly1305. El texto vacío se guarda vacío (no se guardó ningún secreto).
pub fn cifrar(
    k: &[u8; 32],
    aad: &[u8],
    claro: &str,
    mensajes: &Mensajes<'_>,
) -> Result<String, String> {
    if claro.is_empty() {
        return Ok(String::new());
    }
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let sellado = ChaCha20Poly1305::new_from_slice(k)
        .map_err(|e| e.to_string())?
        .encrypt(
            (&nonce).into(),
            Payload {
                msg: claro.as_bytes(),
                aad,
            },
        )
        .map_err(|_| mensajes.cifrar.to_string())?;
    let mut todo = nonce.to_vec();
    todo.extend_from_slice(&sellado);
    Ok(STANDARD.encode(todo))
}

/// Descifra un texto producido por [`cifrar`]. Una clave ajena y un texto alterado dan el mismo error.
pub fn descifrar(
    k: &[u8; 32],
    aad: &[u8],
    cifrado: &str,
    mensajes: &Mensajes<'_>,
) -> Result<String, String> {
    if cifrado.is_empty() {
        return Ok(String::new());
    }
    let datos = STANDARD
        .decode(cifrado)
        .map_err(|_| mensajes.danado.to_string())?;
    if datos.len() < 13 {
        return Err(mensajes.danado.to_string());
    }
    let (nonce, cuerpo) = datos.split_at(12);
    let nonce: [u8; 12] = nonce.try_into().map_err(|_| mensajes.danado.to_string())?;
    ChaCha20Poly1305::new_from_slice(k)
        .map_err(|e| e.to_string())?
        .decrypt((&nonce).into(), Payload { msg: cuerpo, aad })
        .map_err(|_| mensajes.descifrar.to_string())
        .and_then(|b| String::from_utf8(b).map_err(|_| mensajes.texto.to_string()))
}


#[cfg(test)]
mod pruebas;
