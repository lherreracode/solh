//! Exportar e importar conexiones. El archivo va cifrado con una contraseña (Argon2id → ChaCha20-Poly1305) y la
//! contraseña de exportación nunca se guarda. Las claves de las bases solo se incluyen si se pide.
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD, Engine};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::ChaCha20Poly1305;
use serde_json::{json, Value};

pub const MIN_CLAVE: usize = 8;
pub const MAX_ARCHIVO: usize = 8 * 1024 * 1024;
const FORMATO: &str = "solh/conexiones";
const AAD: &[u8] = b"solh/conexiones|v1|argon2id|chacha20poly1305";
const MEMORIA_KIB: u32 = 65_536;
const ITERACIONES: u32 = 3;
const PARALELISMO: u32 = 1;

fn derivar(clave: &str, sal: &[u8], memoria: u32, iter: u32, par: u32) -> Result<[u8; 32], String> {
    let params = Params::new(memoria, iter, par, Some(32)).map_err(|e| e.to_string())?;
    let mut k = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(clave.as_bytes(), sal, &mut k)
        .map_err(|e| e.to_string())?;
    Ok(k)
}

/// Arma el archivo. `plano` es el JSON de las conexiones.
pub fn construir(plano: &[u8], clave: &str) -> Result<String, String> {
    if clave.chars().count() < MIN_CLAVE {
        return Err(format!(
            "La contraseña de exportación debe tener al menos {MIN_CLAVE} caracteres."
        ));
    }
    let (mut sal, mut nonce) = ([0u8; 16], [0u8; 12]);
    getrandom::fill(&mut sal).map_err(|e| e.to_string())?;
    getrandom::fill(&mut nonce).map_err(|e| e.to_string())?;
    let k = derivar(clave, &sal, MEMORIA_KIB, ITERACIONES, PARALELISMO)?;
    let sellado = ChaCha20Poly1305::new_from_slice(&k)
        .map_err(|e| e.to_string())?
        .encrypt(
            (&nonce).into(),
            Payload {
                msg: plano,
                aad: AAD,
            },
        )
        .map_err(|_| "No se pudo cifrar la exportación.".to_string())?;
    serde_json::to_string_pretty(&json!({ "formato": FORMATO, "version": 1, "kdf": "argon2id", "memoria_kib": MEMORIA_KIB, "iteraciones": ITERACIONES, "paralelismo": PARALELISMO,
        "algoritmo": "chacha20poly1305", "sal": STANDARD.encode(sal), "nonce": STANDARD.encode(nonce), "datos": STANDARD.encode(sellado) })).map_err(|e| e.to_string())
}

/// Abre un archivo exportado. Una contraseña incorrecta y un archivo alterado dan el mismo error.
pub fn abrir(texto: &[u8], clave: &str) -> Result<Vec<u8>, String> {
    if texto.len() > MAX_ARCHIVO {
        return Err("El archivo es demasiado grande.".into());
    }
    let v: Value = serde_json::from_slice(texto)
        .map_err(|_| "No es un archivo de conexiones de SOLH.".to_string())?;
    if v["formato"] != FORMATO {
        return Err("No es un archivo de conexiones de SOLH.".into());
    }
    if v["version"] != 1 {
        return Err(format!(
            "Versión de archivo no admitida ({}).",
            v["version"]
        ));
    }
    if v["kdf"] != "argon2id" || v["algoritmo"] != "chacha20poly1305" {
        return Err("El archivo usa un cifrado que esta versión no conoce.".into());
    }
    let n = |k: &str| v[k].as_u64().and_then(|x| u32::try_from(x).ok());
    let (Some(m), Some(i), Some(p)) = (n("memoria_kib"), n("iteraciones"), n("paralelismo")) else {
        return Err("El archivo cifrado está incompleto.".into());
    };
    // Un archivo ajeno no puede pedir gigabytes de memoria.
    if !(8..=262_144).contains(&m) || !(1..=10).contains(&i) || !(1..=8).contains(&p) {
        return Err("Los parámetros de cifrado del archivo no son admitidos.".into());
    }
    let dec = |k: &str| {
        v[k].as_str()
            .and_then(|t| STANDARD.decode(t).ok())
            .ok_or_else(|| "El archivo cifrado está dañado.".to_string())
    };
    let (sal, nonce, datos) = (dec("sal")?, dec("nonce")?, dec("datos")?);
    let nonce: [u8; 12] = nonce
        .try_into()
        .map_err(|_| "El archivo cifrado está dañado.".to_string())?;
    if clave.is_empty() {
        return Err("Escribe la contraseña del archivo.".into());
    }
    let k = derivar(clave, &sal, m, i, p)?;
    ChaCha20Poly1305::new_from_slice(&k)
        .map_err(|e| e.to_string())?
        .decrypt(
            (&nonce).into(),
            Payload {
                msg: &datos,
                aad: AAD,
            },
        )
        .map_err(|_| "Contraseña incorrecta o archivo alterado.".to_string())
}

