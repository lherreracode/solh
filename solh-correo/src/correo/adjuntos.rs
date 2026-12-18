use super::*;

// ------------------------------------------------------------------ Adjuntos

pub(super) fn guardar_adjunto(p: &Peticion, piezas: &Piezas, abrir: bool) -> Resultado {
    let v = cuerpo(p)?;
    let c = config::buscar(texto(&v, "cuenta"))
        .ok_or(Error::Http(404, "No existe esa cuenta.".into()))?;
    let carpeta = texto(&v, "carpeta");
    let uid = v["uid"]
        .as_i64()
        .ok_or(Error::Http(400, "Falta el mensaje.".into()))?;
    let indice = v["indice"]
        .as_i64()
        .ok_or(Error::Http(400, "Falta el adjunto.".into()))?;
    let (nombre, tipo, datos) = match almacen::adjunto_archivo(&c.id, carpeta, uid, indice) {
        Some(x) => x,
        None => {
            let crudo = descargar(&c, carpeta, uid, piezas)?;
            guardar_descargado(&c.id, carpeta, uid, &crudo, "")?;
            almacen::adjunto_archivo(&c.id, carpeta, uid, indice).ok_or(Error::Http(
                404,
                "Ese adjunto no está en el mensaje.".into(),
            ))?
        }
    };
    let _ = tipo;
    let destino = if abrir {
        let dir = crate::seguridad::base_temporal().join("solh-adjuntos");
        crate::seguridad::carpeta_propia(&dir).map_err(interno)?;
        let ruta = unico(&dir, &nombre);
        escribir(&ruta, &datos)?;
        // xdg-open va por las órdenes del servicio: en simulado se guarda el archivo (escritura local permitida) y no se lanza nada.
        if let Err(e) = crate::archivos_ops::abrir_externo(&ruta.to_string_lossy(), &piezas.ordenes)
        {
            return Err(Error::Http(
                400,
                format!(
                    "Se guardó en {}, pero no se pudo abrir: {}",
                    ruta.display(),
                    e.mensaje()
                ),
            ));
        }
        ruta
    } else {
        let pedido = texto(&v, "destino");
        let dir = if pedido.is_empty() {
            carpeta_descargas()
        } else {
            PathBuf::from(pedido)
        };
        if !dir.is_dir() || !crate::rutas::escribible(&dir) {
            return Err(Error::Http(
                403,
                "Elige una carpeta personal o una unidad montada por tu usuario.".into(),
            ));
        }
        let ruta = unico(&dir, &nombre);
        escribir(&ruta, &datos)?;
        ruta
    };
    Ok(json!({ "ok": true, "ruta": destino.to_string_lossy() }))
}

pub(super) fn escribir(ruta: &Path, datos: &[u8]) -> Result<(), Error> {
    if let Some(dir) = ruta.parent() {
        crate::sistema::comprobar_espacio(dir, datos.len() as u64)?;
    }
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(ruta)
        .map_err(|e| Error::Http(500, format!("No se pudo guardar el adjunto: {}", e)))?;
    f.write_all(datos)
        .map_err(|e| Error::Http(500, e.to_string()))?;
    Ok(())
}

pub(super) fn unico(dir: &Path, nombre: &str) -> PathBuf {
    let nombre = {
        let limpio: String = nombre
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || " ._-()".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .take(120)
            .collect();
        let limpio = limpio.trim().trim_start_matches('.').to_string();
        if limpio.is_empty() {
            "adjunto".to_string()
        } else {
            limpio
        }
    };
    let ruta = dir.join(&nombre);
    if !ruta.exists() {
        return ruta;
    }
    let (base, ext) = match nombre.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() && e.len() <= 10 => (b.to_string(), format!(".{}", e)),
        _ => (nombre.clone(), String::new()),
    };
    for i in 2..1000 {
        let ruta = dir.join(format!("{} ({}){}", base, i, ext));
        if !ruta.exists() {
            return ruta;
        }
    }
    dir.join(format!("{}-{}", std::process::id(), nombre))
}

pub(super) fn carpeta_descargas() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_DOWNLOAD_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
    {
        return dir;
    }
    if let Some(casa) = crate::entorno::casa() {
        for nombre in ["Descargas", "Downloads"] {
            let d = casa.join(nombre);
            if d.is_dir() {
                return d;
            }
        }
        return casa;
    }
    std::env::temp_dir()
}
