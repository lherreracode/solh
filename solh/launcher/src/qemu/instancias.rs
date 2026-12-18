use super::*;

// ---------------------------------------------------------------- flujo principal
/// Carpeta del proyecto: `SOLH_DIR`, o la primera carpeta por encima del ejecutable que tenga solh.json.
pub(crate) fn raiz_proyecto(s: &dyn Sistema) -> PathBuf {
    if let Some(d) = s.variable("SOLH_DIR") {
        return PathBuf::from(d);
    }
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok());
    exe.as_deref()
        .and_then(|p| {
            p.ancestors()
                .skip(1)
                .find(|d| d.join("solh.json").is_file())
        })
        .map(Path::to_path_buf)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
}

#[derive(Debug)]
pub(crate) struct Candado(pub(crate) PathBuf);
impl Drop for Candado {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
pub(crate) fn id_instancia(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub(crate) fn es_instancia(ruta: &Path) -> bool {
    // El disco personal alcanza: las instancias nuevas ya no guardan una copia de la base, y las anteriores
    // (con base.qcow2 y system.qcow2) siguen reconociéndose para poder limpiarlas.
    ruta.symlink_metadata().is_ok_and(|m| m.is_dir())
        && ruta
            .join("system.qcow2")
            .symlink_metadata()
            .is_ok_and(|m| m.is_file())
}

/// ¿Sigue vivo quien tomó este candado? Solo los candados con archivo `pid` (los escribe `reservar_instancia`) se pueden declarar huérfanos,
/// y solo si ese proceso ya no existe. Un candado sin `pid` (de una versión anterior, o de otra instancia) o en un sistema donde no se puede
/// comprobar se respeta siempre: nunca se roba un candado ajeno por duda.
fn candado_vivo(candado: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        match std::fs::read_to_string(candado.join("pid"))
            .ok()
            .and_then(|t| t.trim().parse::<u32>().ok())
        {
            Some(pid) => Path::new(&format!("/proc/{pid}")).exists(),
            None => true,
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = candado;
        true
    }
}

pub(crate) fn reservar_instancia(ruta: &Path) -> R<Candado> {
    let candado = ruta.join("running.lock");
    for intento in 0..2 {
        match std::fs::create_dir(&candado) {
            Ok(()) => {
                let _ = std::fs::write(candado.join("pid"), std::process::id().to_string());
                return Ok(Candado(candado));
            }
            // Un candado que quedó de una ejecución cortada (cierre forzado, corte de luz) no debe bloquear la instancia para siempre.
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists
                    && intento == 0
                    && !candado_vivo(&candado) =>
            {
                eprintln!(
                    "SOLH: se quitó un candado huérfano de una ejecución anterior en {}.",
                    ruta.display()
                );
                std::fs::remove_dir_all(&candado).map_err(e)?;
            }
            Err(error) => {
                return Err(format!(
                    "No se pudo reservar {}. Si está abierta, apaga la VM primero: {error}",
                    ruta.display()
                ))
            }
        }
    }
    Err(format!("No se pudo reservar {}.", ruta.display()))
}

pub(crate) fn borrar_instancia(raiz: &Path, id: &str, mut candado: Candado) -> R<()> {
    let marca = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(e)?
        .as_nanos();
    let apartada = raiz.join(format!(".borrando-{id}-{}-{marca}", std::process::id()));
    std::fs::rename(raiz.join(id), &apartada).map_err(e)?;
    candado.0 = apartada.join("running.lock");
    std::fs::remove_dir_all(&apartada)
        .map_err(|error| format!("Limpieza incompleta en {}: {error}", apartada.display()))
}

pub(crate) fn instancias_normales(raiz: &Path) -> R<Vec<String>> {
    let entradas = match std::fs::read_dir(raiz) {
        Ok(entradas) => entradas,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(error) => return Err(e(error)),
    };
    let mut instancias = Vec::new();
    for entrada in entradas {
        let entrada = entrada.map_err(e)?;
        let id = entrada.file_name().to_string_lossy().into_owned();
        if id_instancia(&id) && es_instancia(&entrada.path()) {
            instancias.push(id);
        }
    }
    instancias.sort();
    Ok(instancias)
}

pub(crate) fn limpiar_para_arranque(s: &mut dyn Sistema, raiz: &Path) -> R<()> {
    let mut reservas = Vec::new();
    // Reservar todas antes de borrar cualquiera.
    for id in instancias_normales(raiz)? {
        let candado = reservar_instancia(&raiz.join(&id))?;
        reservas.push((id, candado));
    }
    for (id, candado) in reservas {
        borrar_instancia(raiz, &id, candado)?;
        s.imprimir(&format!("Instancia anterior borrada: {id}"));
    }
    Ok(())
}

pub(crate) fn gestionar_instancias(
    s: &mut dyn Sistema,
    raiz: &Path,
    actual: &str,
    borrar: Option<&str>,
) -> R<i32> {
    if let Some(id) = borrar {
        if !id_instancia(id) {
            return Err("Identificador de instancia inválido.".into());
        }
        if id == actual {
            return Err(
                "La instancia de la imagen actual está protegida en la limpieza manual.".into(),
            );
        }
        let ruta = raiz.join(id);
        if !es_instancia(&ruta) {
            return Err(format!(
                "No hay una instancia persistente de SOLH en {}.",
                ruta.display()
            ));
        }
        borrar_instancia(raiz, id, reservar_instancia(&ruta)?)?;
        s.imprimir(&format!("Instancia anterior borrada: {id}"));
        return Ok(0);
    }

    let instancias = instancias_normales(raiz)?;
    if instancias.is_empty() {
        s.imprimir("Todavía no hay instancias normales.");
        return Ok(0);
    }
    s.imprimir(&format!("Instancias normales en {}", raiz.display()));
    for id in instancias {
        let estado = if id == actual {
            "imagen actual"
        } else {
            "imagen anterior"
        };
        let ocupada = raiz
            .join(&id)
            .join("running.lock")
            .symlink_metadata()
            .is_ok();
        let candado = if ocupada { " · bloqueada" } else { "" };
        s.imprimir(&format!("{id} · {estado}{candado}"));
    }
    Ok(0)
}

pub(crate) struct Temporal(pub(crate) Option<PathBuf>);
impl Drop for Temporal {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_dir_all(p);
        }
    }
}
