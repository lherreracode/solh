use super::*;

// ---------------------------------------------------------------- sesiones de edición de hojas
// Un ayudante persistente por libro abierto (mismos límites de memoria que cualquier ayudante): guarda el libro y lo calculado, así que escribir
// una celda no vuelve a leer ni a recalcular todo. El protocolo con el cliente sigue sin estado (siempre llega la lista completa de ediciones),
// de modo que si el ayudante muere, caduca o se descarta, el siguiente pedido lo rehace solo.
pub(super) struct ProcSesion {
    hijo: std::process::Child,
    entrada: std::process::ChildStdin,
    salida: std::sync::mpsc::Receiver<String>,
    usada: Instant,
}
impl Drop for ProcSesion {
    fn drop(&mut self) {
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}
pub(super) struct Ranura {
    pub(super) ruta: PathBuf,
    pub(super) version: String,
    pub(super) proc: Mutex<ProcSesion>,
}
pub(super) static SESIONES: Mutex<Vec<Arc<Ranura>>> = Mutex::new(Vec::new());
/// Libros con sesión abierta a la vez, y minutos sin usar tras los cuales se cierra.
pub(super) const MAX_SESIONES: usize = 3;
pub(super) const VIDA_SESION: Duration = Duration::from_secs(600);

pub(super) fn lanzar_sesion(ruta: &Path, version: &str) -> Result<ProcSesion, Error> {
    let sin = |m: &str| {
        Error::Http(
            503,
            format!("No se pudo iniciar el procesador de documentos: {m}"),
        )
    };
    let mut hijo = crate::comprimidos::ayudante_comando_para("oficina")
        .map_err(|e| Error::Http(503, e.to_string()))?
        .args(["hoja-sesion", &ruta.display().to_string(), version])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| sin(&e.to_string()))?;
    let (entrada, salida) = match (hijo.stdin.take(), hijo.stdout.take()) {
        (Some(i), Some(o)) => (i, o),
        _ => return Err(sin("sin canales")),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut lector = std::io::BufReader::new(salida);
        loop {
            let mut linea = String::new();
            match lector.read_line(&mut linea) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if tx.send(linea).is_err() {
                        break;
                    }
                }
            }
        }
    });
    Ok(ProcSesion {
        hijo,
        entrada,
        salida: rx,
        usada: Instant::now(),
    })
}

/// La sesión del libro en esa versión (y si ya existía), purgando las vencidas, las de otra versión del mismo archivo y las de procesos muertos.
pub(super) fn sesion_de(ruta: &Path, version: &str) -> Result<(Arc<Ranura>, bool), Error> {
    let mut v = SESIONES.lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|r| match r.proc.try_lock() {
        Ok(mut p) => {
            p.usada.elapsed() < VIDA_SESION
                && !(r.ruta == ruta && r.version != version)
                && p.hijo.try_wait().is_ok_and(|x| x.is_none())
        }
        Err(_) => true, // la está usando un pedido
    });
    if let Some(r) = v.iter().find(|r| r.ruta == ruta && r.version == version) {
        return Ok((Arc::clone(r), true));
    }
    if v.len() >= MAX_SESIONES {
        // se cierra la menos usada que no esté ocupada
        let vieja = v
            .iter()
            .enumerate()
            .filter_map(|(i, r)| r.proc.try_lock().ok().map(|p| (i, p.usada)))
            .min_by_key(|(_, u)| *u)
            .map(|(i, _)| i);
        if let Some(i) = vieja {
            v.remove(i);
        }
    }
    let r = Arc::new(Ranura {
        ruta: ruta.to_path_buf(),
        version: version.to_string(),
        proc: Mutex::new(lanzar_sesion(ruta, version)?),
    });
    v.push(Arc::clone(&r));
    Ok((r, false))
}

/// Un pedido a la sesión. `Err` externo = falló el proceso (murió o tardó), `Ok(Err(_))` = el documento o la edición no son válidos.
pub(super) fn intercambiar(s: &mut ProcSesion, linea: &str) -> Result<Resultado, Error> {
    if s.entrada
        .write_all(linea.as_bytes())
        .and_then(|_| s.entrada.flush())
        .is_err()
    {
        return Err(Error::Http(
            502,
            "El procesador de documentos se detuvo.".into(),
        ));
    }
    match s.salida.recv_timeout(PLAZO) {
        Ok(l) => {
            s.usada = Instant::now();
            let v: Value = serde_json::from_str(&l).map_err(|_| {
                Error::Http(
                    502,
                    "Respuesta no válida del procesador de documentos.".into(),
                )
            })?;
            if v["ok"] == true {
                return Ok(Ok(v["v"].clone()));
            }
            let codigo = if v["c"].as_i64() == Some(SALIDA_CONFLICTO as i64) {
                409
            } else {
                400
            };
            Ok(Err(Error::Http(
                codigo,
                v["m"]
                    .as_str()
                    .unwrap_or("No se pudo procesar el documento.")
                    .to_string(),
            )))
        }
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Err(Error::Http(
            504,
            "El documento tardó demasiado en procesarse.".into(),
        )),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(Error::Http(
            413,
            "El documento es demasiado grande o no se pudo procesar.".into(),
        )),
    }
}

pub(super) fn pedir_sesion(ruta: &Path, version: &str, peticion: &Value) -> Resultado {
    let linea = format!("{peticion}\n");
    for intento in 0..2 {
        let (ranura, reutilizada) = sesion_de(ruta, version)?;
        let r = {
            let mut p = ranura.proc.lock().unwrap_or_else(|e| e.into_inner());
            intercambiar(&mut p, &linea)
        };
        match r {
            Ok(resp) => return resp,
            Err(fallo) => {
                // el proceso murió o tardó: se descarta (al soltarlo se mata) y, si era una sesión vieja, se reintenta con una nueva
                SESIONES
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .retain(|x| !Arc::ptr_eq(x, &ranura));
                if intento == 1 || !reutilizada || matches!(fallo, Error::Http(504, _)) {
                    return Err(fallo);
                }
            }
        }
    }
    Err(Error::Http(
        502,
        "El procesador de documentos no respondió.".into(),
    ))
}

/// ¿Hay libros abiertos en ayudantes persistentes? Mientras sea así el servicio no se apaga (se perdería la edición sin guardar en el ayudante).
pub(crate) fn ocupado() -> bool {
    // Una sesión en uso (o que se está usando ahora mismo) cuenta; una que lleva más de VIDA_SESION sin usarse ya no: caduca sola.
    SESIONES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|r| {
            r.proc
                .try_lock()
                .map_or(true, |p| p.usada.elapsed() < VIDA_SESION)
        })
}
