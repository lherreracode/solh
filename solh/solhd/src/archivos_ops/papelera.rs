use super::*;
use std::os::unix::fs::DirBuilderExt;

pub fn bloqueo_papelera() -> std::sync::MutexGuard<'static, ()> {
    crate::bloquear(&PAPELERA)
}

pub fn preparar_papelera(casa: &Path) -> Resultado<PathBuf> {
    let base = archivos::base_papelera(casa);
    let relativa = base
        .strip_prefix(casa)
        .map_err(|_| invalido("Papelera fuera de la carpeta personal."))?;
    let mut ruta = casa.to_owned();
    for componente in relativa.components() {
        ruta.push(componente);
        if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&ruta) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(io(e));
            }
        }
        if !fs::symlink_metadata(&ruta).map_err(io)?.is_dir() {
            return Err(invalido(
                "La ruta de la papelera contiene un enlace o un archivo.",
            ));
        }
    }
    for nombre in ["files", "info"] {
        let ruta = base.join(nombre);
        if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&ruta) {
            if e.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(io(e));
            }
        }
        if !fs::symlink_metadata(&ruta).map_err(io)?.is_dir() {
            return Err(invalido(
                "El almacenamiento de la papelera no es una carpeta.",
            ));
        }
    }
    Ok(base)
}

pub fn renombrar_sin_pisar(origen: &Path, destino: &Path) -> std::io::Result<()> {
    let origen = CString::new(origen.as_os_str().as_bytes())?;
    let destino = CString::new(destino.as_os_str().as_bytes())?;
    // SAFETY: `origen` y `destino` son cadenas C válidas durante la llamada; renameat2 no accede a más memoria.
    if unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            origen.as_ptr(),
            libc::AT_FDCWD,
            destino.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    } == 0
    {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

pub(crate) fn io(error: std::io::Error) -> Error {
    editor::error_io(&error, "completar la operación")
}
pub(crate) fn invalido(mensaje: &str) -> Error {
    Error::Http(400, mensaje.to_string())
}

pub(crate) fn carpeta_destino(ruta: &str) -> Resultado<PathBuf> {
    let ruta = archivos::normalizar(ruta)?;
    if !escribible(&ruta) || !ruta.is_dir() {
        return Err(Error::Http(
            403,
            "Elige una carpeta personal o una unidad montada por tu usuario.".into(),
        ));
    }
    if let Some(casa) = editor::casa() {
        if ruta.starts_with(archivos::base_papelera(&casa)) {
            return Err(invalido("No se puede pegar dentro de la papelera."));
        }
    }
    Ok(ruta)
}

pub(crate) fn destino_modificable(ruta: &str) -> Resultado<PathBuf> {
    let ruta = origen_lectura(ruta)?;
    let padre = ruta.parent().ok_or_else(|| invalido("Ruta no válida."))?;
    if !escribible(padre) {
        return Err(Error::Http(
            403,
            "Solo se puede modificar la carpeta personal y las unidades montadas por tu usuario."
                .into(),
        ));
    }
    if let Some(casa) = editor::casa() {
        let papelera = archivos::base_papelera(&casa);
        if ruta.starts_with(&papelera) || papelera.starts_with(&ruta) || ruta == casa {
            return Err(invalido("Esa ubicación no se puede modificar."));
        }
    }
    Ok(ruta)
}

pub fn crear(ruta: &str, tipo: &str) -> Resultado {
    editor::crear_en(destino_modificable(ruta)?, tipo)
}

pub fn renombrar(ruta: &str, nombre: &str) -> Resultado {
    editor::renombrar_en(destino_modificable(ruta)?, nombre)
}

pub(crate) fn nombre(ruta: &Path) -> Resultado<&OsStr> {
    ruta.file_name()
        .ok_or_else(|| invalido("La ruta debe identificar un archivo o carpeta."))
}

pub(crate) fn origen_lectura(ruta: &str) -> Resultado<PathBuf> {
    let p = Path::new(ruta);
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(invalido("Ruta de origen no válida."));
    }
    Ok(archivos::normalizar(
        &p.parent()
            .ok_or_else(|| invalido("No se puede copiar la raíz."))?
            .to_string_lossy(),
    )?
    .join(nombre(p)?))
}

pub(crate) fn gestionar_papelera(datos: &Value, t: &Trabajo) -> Resultado<Value> {
    let _bloqueo = bloqueo_papelera();
    let casa = editor::casa().ok_or_else(|| invalido("Falta la carpeta personal."))?;
    let base = preparar_papelera(&casa)?;
    let files = fs::canonicalize(base.join("files")).map_err(io)?;
    if !files.starts_with(&casa) {
        return Err(invalido("Papelera fuera de la carpeta personal."));
    }
    let info = fs::canonicalize(base.join("info")).map_err(io)?;
    if !info.starts_with(&casa) {
        return Err(invalido("Papelera fuera de la carpeta personal."));
    }
    let accion = texto(datos, "accion");
    let seleccion = if accion == "vaciar" {
        fs::read_dir(&files)
            .map_err(io)?
            .map(|e| e.map(|e| e.path()).map_err(io))
            .collect::<Resultado<Vec<_>>>()?
    } else {
        rutas(datos)?
            .into_iter()
            .map(origen_lectura)
            .collect::<Resultado<Vec<_>>>()?
    };
    let mut hechos = 0;
    let mut errores = Vec::new();
    for ruta in seleccion {
        t.entrada()?;
        if ruta.parent() != Some(&files) {
            return Err(invalido("Elige un elemento desde la raíz de la papelera."));
        }
        let datos_info = info.join(format!("{}.trashinfo", nombre(&ruta)?.to_string_lossy()));
        let resultado = if accion == "restaurar" {
            (|| {
                if !fs::symlink_metadata(&datos_info).map_err(io)?.is_file() {
                    return Err(invalido("Metadatos inválidos."));
                }
                let mut contenido = String::new();
                File::open(&datos_info)
                    .map_err(io)?
                    .take(16 * 1024)
                    .read_to_string(&mut contenido)
                    .map_err(io)?;
                let original = contenido
                    .lines()
                    .find_map(|linea| linea.strip_prefix("Path="))
                    .ok_or_else(|| invalido("Falta la ruta original."))?;
                let destino =
                    destino_modificable(&http::decodificar(&original.replace('+', "%2B")))?;
                // El original todavía no existe: el disco y el espacio libre se miran en su carpeta.
                let padre = destino
                    .parent()
                    .ok_or_else(|| invalido("Destino no válido."))?;
                let bytes = tamano_de(std::slice::from_ref(&ruta), padre, t, true)?;
                if bytes > 0 {
                    crate::sistema::comprobar_espacio(padre, bytes)?;
                }
                mover_a(&ruta, &destino, t, |origen| {
                    publicar(origen, &destino, datos["conservar"].as_bool() == Some(true))
                })
            })()
        } else {
            borrar(&ruta)
        };
        match resultado {
            Ok(()) => {
                hechos += 1;
                if let Err(e) = fs::remove_file(datos_info) {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        errores.push(e.to_string());
                    }
                }
            }
            Err(e) => errores.push(format!("{}: {}", ruta.display(), e.mensaje())),
        }
    }
    Ok(json!({"hechos": hechos, "errores": errores}))
}

pub(crate) fn borrar(ruta: &Path) -> Resultado<()> {
    let m = fs::symlink_metadata(ruta).map_err(io)?;
    if m.is_dir() {
        fs::remove_dir_all(ruta).map_err(io)
    } else {
        fs::remove_file(ruta).map_err(io)
    }
}
