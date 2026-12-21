use super::*;

/// Bytes que se escribirán en el disco de destino. En un movimiento solo cuentan las fuentes que están
/// en otro dispositivo: dentro del mismo disco `mover_a()` hace un `rename` y no copia ningún dato.
///
/// Recorre en profundidad con una pila de carpetas **abiertas** (no de rutas pendientes): la memoria depende de la profundidad, no de cuántos
/// archivos haya, así que no tiene tope de elementos (una carpeta `target/` o `node_modules/` pasa de 100 000 enseguida). Cancelar la operación
/// lo corta, y cada `AVISO_CADA` elementos la ficha de progreso muestra cuántos lleva.
pub(crate) fn tamano_de(
    fuentes: &[PathBuf],
    destino: &Path,
    t: &Trabajo,
    solo_ajenos: bool,
) -> Resultado<u64> {
    const AVISO_CADA: u64 = 4096;
    let dispositivo = fs::metadata(destino).map_err(io)?.dev();
    let (mut total, mut vistos) = (0u64, 0u64);
    for fuente in fuentes {
        let m = fs::symlink_metadata(fuente).map_err(io)?;
        if solo_ajenos && m.dev() == dispositivo {
            continue;
        }
        if m.is_file() {
            total = total.saturating_add(m.len());
            continue;
        }
        if !m.is_dir() {
            continue;
        }
        let mut pila = vec![fs::read_dir(fuente).map_err(io)?];
        while let Some(carpeta) = pila.last_mut() {
            let Some(e) = carpeta.next() else {
                pila.pop();
                continue;
            };
            t.paso()?;
            let e = e.map_err(io)?;
            let m = e.metadata().map_err(io)?; // como symlink_metadata: no sigue enlaces
            vistos += 1;
            if vistos % AVISO_CADA == 0 {
                *crate::bloquear(&t.actual) = format!("Calculando el tamaño: {vistos} elementos…");
            }
            if m.is_dir() {
                // El mismo tope de profundidad que `copiar`: cada nivel es una carpeta abierta.
                if pila.len() > 128 {
                    return Err(invalido("La carpeta tiene demasiados niveles."));
                }
                pila.push(fs::read_dir(e.path()).map_err(io)?);
            } else if m.is_file() {
                total = total.saturating_add(m.len());
            }
        }
    }
    Ok(total)
}

pub(crate) fn copiar(origen: &Path, destino: &Path, t: &Trabajo, nivel: usize) -> Resultado<()> {
    t.contar()?; // sin tope de elementos: se recorre de a una carpeta y se puede cancelar
    if nivel > 128 {
        return Err(invalido("La carpeta tiene demasiados niveles."));
    }
    let m = fs::symlink_metadata(origen).map_err(io)?;
    if m.is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(origen).map_err(io)?, destino).map_err(io)?;
    } else if m.is_dir() {
        fs::create_dir(destino).map_err(io)?;
        for e in fs::read_dir(origen).map_err(io)? {
            let e = e.map_err(io)?;
            copiar(&e.path(), &destino.join(e.file_name()), t, nivel + 1)?;
        }
    } else if m.is_file() {
        if let Some(n) = origen.file_name() {
            *crate::bloquear(&t.actual) = n.to_string_lossy().chars().take(200).collect();
        }
        let mut entrada = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(origen)
            .map_err(io)?;
        if !entrada.metadata().map_err(io)?.is_file() {
            return Err(invalido("El origen cambió durante la copia."));
        }
        let mut salida = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destino)
            .map_err(io)?;
        let mut buffer = vec![0; 256 * 1024];
        loop {
            t.paso()?;
            let n = entrada.read(&mut buffer).map_err(io)?;
            if n == 0 {
                break;
            }
            salida.write_all(&buffer[..n]).map_err(io)?;
            t.progreso.fetch_add(n as u64, Ordering::Relaxed);
        }
        fs::set_permissions(destino, fs::Permissions::from_mode(m.mode() & 0o777)).map_err(io)?;
    } else {
        return Err(invalido("No se pueden copiar archivos especiales."));
    }
    Ok(())
}

pub(crate) fn mover_a(
    origen: &Path,
    destino: &Path,
    t: &Trabajo,
    publicar: impl FnOnce(&Path) -> Resultado<()>,
) -> Resultado<()> {
    let padre_destino = destino
        .parent()
        .ok_or_else(|| invalido("Destino no válido."))?;
    if fs::symlink_metadata(origen).map_err(io)?.dev()
        == fs::metadata(padre_destino).map_err(io)?.dev()
    {
        return publicar(origen);
    }
    // Retener el original en el mismo disco hasta haber publicado la copia en el otro.
    let retenido = Temporal::nuevo(
        origen
            .parent()
            .ok_or_else(|| invalido("Origen no válido."))?,
    )?;
    let original = retenido.0.join(nombre(origen)?);
    let nota = movimientos::registro().and_then(|r| movimientos::anotar(&r, &original, origen));
    let olvidar = || {
        if let Some(n) = &nota {
            let _ = fs::remove_file(n);
        }
    };
    if let Err(e) = renombrar_sin_pisar(origen, &original) {
        olvidar();
        return Err(io(e));
    }
    let resultado = (|| {
        let tmp = Temporal::nuevo(padre_destino)?;
        let copia = tmp.0.join("copia");
        copiar(&original, &copia, t, 0)?;
        t.paso()?;
        publicar(&copia)
    })();
    if let Err(Error::Http(codigo, mensaje)) = resultado {
        if let Err(error) = renombrar_sin_pisar(&original, origen) {
            std::mem::forget(retenido); // Conservar el original si otra operación ocupó el nombre.
            return Err(Error::Http(
                codigo,
                format!(
                    "{mensaje} El original se conservó en {}: {error}",
                    original.display()
                ),
            ));
        }
        olvidar();
        return Err(Error::Http(codigo, mensaje));
    }
    // Ya publicada la copia: se olvida antes de borrar el original, para no devolver uno a medio borrar.
    olvidar();
    Ok(())
}

pub(crate) fn alternativo(destino: &Path, i: u32) -> PathBuf {
    let nombre = destino.file_stem().unwrap_or_default().to_string_lossy();
    let ext = destino
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    destino.with_file_name(format!("{nombre} ({i}){ext}"))
}

pub(crate) fn publicar(origen: &Path, destino: &Path, conservar: bool) -> Resultado<()> {
    let mut siguiente = destino.to_owned();
    for i in 2..1002 {
        match renombrar_sin_pisar(origen, &siguiente) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && conservar => {
                siguiente = alternativo(destino, i)
            }
            Err(e) => return Err(io(e)),
        }
    }
    Err(Error::Http(409, "No se encontró un nombre libre.".into()))
}

pub(crate) fn combinar(origen: &Path, destino: &Path, t: &Trabajo, nivel: usize) -> Resultado<()> {
    t.paso()?;
    if nivel > 128 {
        return Err(invalido("La carpeta tiene demasiados niveles."));
    }
    match renombrar_sin_pisar(origen, destino) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(io(e)),
    }
    let a = fs::symlink_metadata(origen).map_err(io)?;
    let b = fs::symlink_metadata(destino).map_err(io)?;
    if a.is_file() && b.is_file() {
        fs::rename(origen, destino).map_err(io)?;
        return Ok(());
    }
    if !a.is_dir() || !b.is_dir() {
        return Err(Error::Http(
            409,
            "Los elementos existentes son de distinto tipo o son enlaces.".into(),
        ));
    }
    for e in fs::read_dir(origen).map_err(io)? {
        let e = e.map_err(io)?;
        combinar(&e.path(), &destino.join(e.file_name()), t, nivel + 1)?;
    }
    fs::remove_dir(origen).map_err(io)
}

pub fn conflictos(p: &http::Peticion) -> Resultado<Value> {
    let datos: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| invalido("Petición de archivos no válida."))?;
    let carpeta = carpeta_destino(texto(&datos, "destino"))?;
    let mover = datos["mover"].as_bool() == Some(true);
    let mut coincidencias = Vec::new();
    for ruta in rutas(&datos)? {
        let origen = origen_lectura(ruta)?;
        let destino = carpeta.join(nombre(&origen)?);
        if (!mover || origen != destino) && fs::symlink_metadata(&destino).is_ok() {
            coincidencias.push(nombre(&origen)?.to_string_lossy().into_owned());
        }
    }
    Ok(json!({"coincidencias": coincidencias}))
}

pub(crate) fn transferir(datos: &Value, t: &Trabajo) -> Resultado<Value> {
    let mover = texto(datos, "accion") == "mover";
    let conservar = datos["conservar"].as_bool().unwrap_or(false);
    let carpeta = carpeta_destino(texto(datos, "destino"))?;
    let mut fuentes = rutas(datos)?
        .into_iter()
        .map(if mover {
            destino_modificable
        } else {
            origen_lectura
        })
        .collect::<Resultado<Vec<_>>>()?;
    let reemplazar = datos["reemplazar"].as_bool() == Some(true);
    // «Omitir»: el shell dice que no a conservar y a reemplazar. Lo repetido no se copia, no ocupa espacio y no es un error.
    if datos["conservar"].as_bool() == Some(false) && datos["reemplazar"].as_bool() == Some(false) {
        fuentes.retain(|origen| {
            nombre(origen).ok().is_none_or(|n| {
                let destino = carpeta.join(n);
                *origen == destino || fs::symlink_metadata(destino).is_err()
            })
        });
    }
    let bytes = tamano_de(&fuentes, &carpeta, t, mover)?;
    let mut necesario = bytes;
    if reemplazar {
        // Al reemplazar, el archivo viejo sigue ocupando espacio hasta que se publica la copia nueva.
        let existentes = fuentes
            .iter()
            .filter_map(|origen| {
                let destino = carpeta.join(nombre(origen).ok()?);
                destino.exists().then_some(destino)
            })
            .collect::<Vec<_>>();
        necesario = necesario.saturating_add(tamano_de(&existentes, &carpeta, t, false)?);
    }
    if !mover {
        t.total.store(bytes, Ordering::Relaxed);
    }
    // Mover dentro del mismo disco es un rename: no hace falta espacio libre para los datos.
    if !mover || bytes > 0 {
        crate::sistema::comprobar_espacio(&carpeta, necesario)?;
    }
    let mut hechos = 0;
    let mut errores = Vec::new();
    let mut pendientes = Vec::new();
    let mut restantes = fuentes.into_iter();
    while let Some(origen) = restantes.next() {
        if let Err(Error::Http(_, mensaje)) = t.paso() {
            pendientes.push(origen);
            pendientes.extend(restantes);
            errores.push(mensaje);
            break;
        }
        let destino = carpeta.join(nombre(&origen)?);
        if origen == destino {
            if mover {
                continue;
            }
            if reemplazar {
                return Err(invalido("El origen y el destino son el mismo elemento."));
            }
        }
        if carpeta.starts_with(&origen) && fs::symlink_metadata(&origen).is_ok_and(|m| m.is_dir()) {
            return Err(invalido(
                "La carpeta no se puede transferir sobre sí misma.",
            ));
        }
        let publicar_en_destino = |ruta: &Path| {
            if reemplazar {
                combinar(ruta, &destino, t, 0)
            } else {
                publicar(ruta, &destino, conservar)
            }
        };
        let resultado = (|| {
            if mover {
                return mover_a(&origen, &destino, t, publicar_en_destino);
            }
            let tmp = Temporal::nuevo(&carpeta)?;
            let copia = tmp.0.join("copia");
            copiar(&origen, &copia, t, 0)?;
            t.paso()?;
            publicar_en_destino(&copia)
        })();
        match resultado {
            Ok(()) => hechos += 1,
            Err(e) => {
                errores.push(format!("{}: {}", origen.display(), e.mensaje()));
                pendientes.push(origen);
            }
        }
    }
    Ok(json!({"hechos": hechos, "errores": errores, "pendientes": pendientes}))
}
