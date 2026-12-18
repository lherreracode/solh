use super::*;

/// Retrato de los archivos de la imagen: identifica una verificación ya hecha. Incluye el id del manifiesto y, por cada archivo,
/// tamaño, fecha de modificación e inodo (cuando el sistema lo expone), para detectar reemplazos sin volver a leer varios GB.
fn retrato(archivos: &[(&str, PathBuf)], id: &str) -> R<String> {
    let mut t = format!("{id}\n");
    for (nombre, ruta) in archivos {
        let m = ruta.metadata().map_err(e)?;
        if !m.is_file() {
            return Err(format!("Falta el archivo de la imagen: {nombre}"));
        }
        let mtime = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        #[cfg(unix)]
        let inodo = {
            use std::os::unix::fs::MetadataExt;
            m.ino()
        };
        #[cfg(not(unix))]
        let inodo = 0u64;
        t.push_str(&format!("{nombre} {} {mtime} {inodo}\n", m.len()));
    }
    Ok(t)
}

/// ¿El sello guardado corresponde a los archivos actuales? `forzar` (--verificar) manda a recalcular siempre.
fn al_dia(sello: Option<&Path>, actual: &str, forzar: bool) -> bool {
    !forzar
        && sello
            .and_then(|p| std::fs::read_to_string(p).ok())
            .is_some_and(|t| t == actual)
}

/// Guarda el sello de forma atómica; si no se puede escribir la caché, la verificación sigue siendo válida.
fn guardar_sello(cache: &Path, id: &str, actual: &str) {
    if std::fs::create_dir_all(cache).is_err() {
        return;
    }
    let parcial = cache.join(format!("{id}.tmp"));
    if std::fs::write(&parcial, actual).is_ok() {
        let _ = std::fs::rename(&parcial, cache.join(id));
    }
}

pub fn verificar(
    bundle: &Path,
    manifest: &Value,
    sumas: bool,
    cache: Option<&Path>,
    forzar: bool,
) -> R<()> {
    if manifest["schema"] != 1 || !matches!(manifest["arch"].as_str(), Some("amd64" | "arm64")) {
        return Err("Manifest no compatible.".into());
    }
    let archivos = manifest["files"]
        .as_object()
        .ok_or("Manifest incompleto.")?;
    let nombres: HashSet<&str> = archivos.keys().map(String::as_str).collect();
    if nombres != HashSet::from(["vmlinuz", "initrd.img", "base.qcow2"]) {
        return Err("Manifest incompleto.".into());
    }
    // Validar el id antes de usarlo como nombre de archivo de la caché.
    let id = manifest["id"].as_str().unwrap_or("");
    if !id_instancia(id) {
        return Err("Identificador de imagen inválido.".into());
    }
    let raiz = bundle.canonicalize().map_err(e)?;
    let rutas: Vec<(&str, PathBuf)> = ["vmlinuz", "initrd.img", "base.qcow2"]
        .into_iter()
        .map(|nombre| {
            let ruta = bundle.join(nombre);
            match ruta.canonicalize().map_err(e)?.parent() {
                Some(padre) if padre == raiz.as_path() => Ok((nombre, ruta)),
                _ => Err("Archivo fuera del directorio de la imagen.".to_string()),
            }
        })
        .collect::<R<_>>()?;
    if sumas {
        let actual = retrato(&rutas, id)?;
        let sello = cache.map(|c| c.join(id));
        if !al_dia(sello.as_deref(), &actual, forzar) {
            for (nombre, ruta) in &rutas {
                let mut f = std::fs::File::open(ruta).map_err(e)?;
                let mut h = Sha256::new();
                std::io::copy(&mut f, &mut h).map_err(e)?;
                let suma: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
                if archivos[*nombre].as_str() != Some(suma.as_str()) {
                    return Err(format!("Checksum incorrecto: {nombre}"));
                }
            }
            // No sellar si algún archivo cambió mientras se leía: el próximo arranque debe volver a comprobarlos.
            if let Some(dir) = cache {
                if retrato(&rutas, id).is_ok_and(|t| t == actual) {
                    guardar_sello(dir, id, &actual);
                }
            }
        }
    }
    Ok(())
}
