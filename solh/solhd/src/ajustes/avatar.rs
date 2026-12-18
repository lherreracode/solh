//! Avatar de la pantalla de contraseña y del bloqueo. El del usuario es `~/.config/solh/avatar.png` (cuadrado, PNG de 8 bits que arma el shell);
//! sin él, `solh-sesion` usa el de la mascota de `/usr/share/solh/acceso`.
use super::*;
use base64::Engine;

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_LADO: u32 = 1024;
const FIRMA: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const DIR_SISTEMA: &str = "/usr/share/solh/acceso";

fn archivo() -> Option<std::path::PathBuf> {
    crate::entorno::casa_texto()
        .map(|c| std::path::PathBuf::from(c).join(".config/solh/avatar.png"))
}

/// Solo se acepta lo que el dibujo de `solh-sesion` sabe leer: PNG de 8 bits (gris, RGB o RGBA), cuadrado y de tamaño razonable.
fn validar(png: &[u8]) -> Result<(), Error> {
    let mal = |t: &str| Error::Http(400, t.to_string());
    if png.len() > MAX_BYTES {
        return Err(mal("La imagen pesa demasiado (máximo 2 MB)."));
    }
    if png.len() < 33 || png[..8] != FIRMA || &png[12..16] != b"IHDR" {
        return Err(mal("La imagen no es un PNG válido."));
    }
    let lado = |i: usize| u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]);
    let (ancho, alto) = (lado(16), lado(20));
    if png[24] != 8 || !matches!(png[25], 0 | 2 | 4 | 6) {
        return Err(mal("El PNG debe ser de 8 bits por canal."));
    }
    if ancho == 0 || ancho != alto || ancho > MAX_LADO {
        return Err(mal("La imagen debe ser cuadrada y de hasta 1024 px."));
    }
    Ok(())
}

pub fn estado() -> Value {
    json!({"personalizado": archivo().is_some_and(|a| a.is_file())})
}

/// La imagen que se ve ahora en la pantalla de contraseña.
pub fn imagen() -> Resultado {
    let propia = archivo().filter(|a| a.is_file());
    let sistema =
        ["avatar-limpio.png", "avatar.png"].map(|n| std::path::Path::new(DIR_SISTEMA).join(n));
    let ruta = propia
        .into_iter()
        .chain(sistema)
        .find(|r| r.is_file())
        .ok_or(Error::Http(404, "No hay avatar.".into()))?;
    Ok(json!({"png": base64::engine::general_purpose::STANDARD
        .encode(fs::read(ruta).map_err(|e| Error::Http(500, e.to_string()))?)}))
}

/// `{"png": "<base64>"}`: lo guarda para el próximo bloqueo o inicio de sesión.
pub fn cambiar(cuerpo: &[u8], sis: &Sistema) -> Resultado {
    let v: Value = serde_json::from_slice(cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    let png = base64::engine::general_purpose::STANDARD
        .decode(v["png"].as_str().unwrap_or(""))
        .map_err(|_| Error::Http(400, "Imagen no válida.".to_string()))?;
    validar(&png)?;
    if sis.simulado() {
        return Ok(json!({"ok": true, "simulado": true}));
    }
    let ruta = archivo().ok_or(Error::Http(503, "No se conoce la carpeta personal.".into()))?;
    if let Some(dir) = ruta.parent() {
        fs::create_dir_all(dir)
            .map_err(|e| Error::Http(500, format!("No se pudo guardar el avatar: {e}")))?;
    }
    // Se escribe aparte y se renombra: el bloqueo nunca lee un archivo a medias.
    let tmp = ruta.with_extension("png.tmp");
    fs::write(&tmp, &png)
        .and_then(|()| fs::rename(&tmp, &ruta))
        .map_err(|e| Error::Http(500, format!("No se pudo guardar el avatar: {e}")))?;
    Ok(json!({"ok": true}))
}

/// Vuelve al avatar de la mascota.
pub fn quitar(sis: &Sistema) -> Resultado {
    if !sis.simulado() {
        if let Some(a) = archivo() {
            match fs::remove_file(&a) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(Error::Http(
                        500,
                        format!("No se pudo quitar el avatar: {e}"),
                    ))
                }
            }
        }
    }
    Ok(json!({"ok": true, "simulado": sis.simulado()}))
}

