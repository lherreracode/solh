//! Trabajos largos (descargas, compilación, compose): su registro, su avance línea a línea y las órdenes que los crean.
use super::*;

pub(crate) struct Trabajo {
    pub(super) lineas: VecDeque<String>,
    pub(super) primera: u64,
    pub(super) fin: bool,
    pub(super) ok: bool,
    pub(super) inicio: Instant,
}
pub(super) static TRABAJOS: Mutex<Option<HashMap<String, Arc<Mutex<Trabajo>>>>> = Mutex::new(None);
pub(super) static CONTADOR: AtomicU64 = AtomicU64::new(0);

pub(crate) fn nuevo_trabajo() -> (String, Arc<Mutex<Trabajo>>) {
    let id = format!("t{}", CONTADOR.fetch_add(1, Ordering::SeqCst) + 1);
    let t = Arc::new(Mutex::new(Trabajo {
        lineas: VecDeque::new(),
        primera: 0,
        fin: false,
        ok: false,
        inicio: Instant::now(),
    }));
    let mut g = bloquear(&TRABAJOS);
    let m = g.get_or_insert_with(HashMap::new);
    if m.len() >= 20 {
        // se olvidan los terminados más viejos
        let mut viejos: Vec<_> = m
            .iter()
            .filter(|(_, t)| bloquear(t).fin)
            .map(|(k, t)| (k.clone(), bloquear(t).inicio))
            .collect();
        viejos.sort_by_key(|x| x.1);
        for (k, _) in viejos.into_iter().take(10) {
            m.remove(&k);
        }
    }
    m.insert(id.clone(), Arc::clone(&t));
    (id, t)
}
pub(crate) fn linea(t: &Arc<Mutex<Trabajo>>, s: String) {
    let mut g = bloquear(t);
    if g.lineas.len() == MAX_LINEAS {
        g.lineas.pop_front();
        g.primera += 1;
    }
    g.lineas.push_back(s);
}
pub(crate) fn terminar(t: &Arc<Mutex<Trabajo>>, ok: bool) {
    let mut g = bloquear(t);
    g.fin = true;
    g.ok = ok;
}

pub(crate) fn trabajo(p: &Peticion) -> Resultado {
    let id = p.param("id").unwrap_or("");
    let t = bloquear(&TRABAJOS)
        .as_ref()
        .and_then(|m| m.get(id).cloned())
        .ok_or(Error::Http(404, "Ese trabajo ya no existe.".to_string()))?;
    let desde = p
        .param("desde")
        .and_then(|d| d.parse::<u64>().ok())
        .unwrap_or(0);
    let g = bloquear(&t);
    let total = g.primera + g.lineas.len() as u64;
    let indice = (desde.clamp(g.primera, total) - g.primera) as usize;
    Ok(
        json!({ "lineas": g.lineas.range(indice..).collect::<Vec<_>>(), "primera": g.primera, "total": total, "fin": g.fin, "ok": g.ok }),
    )
}

/// Entrega las líneas completas del bloque y conserva la que continúa en el siguiente.
pub(super) fn leer_lineas(trozo: &[u8], pendiente: &mut Vec<u8>, mut recibir: impl FnMut(&[u8])) {
    for parte in trozo.split_inclusive(|&b| b == b'\n') {
        if let Some(completa) = parte.strip_suffix(b"\n") {
            if pendiente.is_empty() {
                recibir(completa);
            } else {
                pendiente.extend_from_slice(completa);
                recibir(pendiente);
                pendiente.clear();
            }
        } else {
            pendiente.extend_from_slice(parte);
        }
    }
}

pub(super) fn descargar(p: &Peticion) -> Resultado {
    let nombre = p.param("nombre").unwrap_or("");
    if !imagen_valida(nombre) {
        return Err(Error::Http(
            400,
            "El nombre de la imagen no es válido.".into(),
        ));
    }
    let (imagen, etiqueta) = match nombre.rsplit_once(':') {
        Some((i, t)) if !t.contains('/') => (i.to_string(), t.to_string()),
        _ => (nombre.to_string(), "latest".to_string()),
    };
    let (id, t) = nuevo_trabajo();
    let ruta = format!(
        "/images/create?fromImage={}&tag={}",
        codificar(&imagen),
        codificar(&etiqueta)
    );
    std::thread::spawn(move || {
        let (mut pend, mut estados, mut fallo) = (
            Vec::<u8>::new(),
            HashMap::<String, String>::new(),
            None::<String>,
        );
        let mut progreso = |l: &[u8]| {
            if let Ok(v) = serde_json::from_slice::<Value>(l) {
                if let Some(e) = v["error"].as_str() {
                    fallo = Some(e.to_owned());
                }
                let estado = v["status"].as_str().unwrap_or("");
                let capa = v["id"].as_str().unwrap_or("");
                if !estado.is_empty() && estados.get(capa).map(String::as_str) != Some(estado) {
                    estados.insert(capa.to_owned(), estado.to_owned());
                    linea(
                        &t,
                        if capa.is_empty() {
                            estado.to_owned()
                        } else {
                            format!("{capa}: {estado}")
                        },
                    );
                }
            }
        };
        let r = flujo("POST", &ruta, None, Duration::from_secs(600), |trozo| {
            leer_lineas(trozo, &mut pend, &mut progreso);
            true
        });
        if r.is_ok() && !pend.is_empty() {
            progreso(&pend);
        }
        if let Ok(s) = r {
            if s >= 400 && fallo.is_none() {
                fallo = Some(mensaje_error(s, &pend).mensaje().to_string());
            }
        }
        match (r, fallo) {
            (Ok(s), None) if s < 400 => terminar(&t, true),
            (_, Some(e)) => {
                linea(&t, format!("Error: {}", e));
                terminar(&t, false)
            }
            (Ok(s), None) => {
                linea(&t, format!("El motor respondió {}.", s));
                terminar(&t, false)
            }
            (Err(e), None) => {
                linea(&t, format!("Error: {}", e.mensaje()));
                terminar(&t, false)
            }
        }
    });
    Ok(json!({ "trabajo": id }))
}

/// Ejecuta la CLI de Docker en segundo plano y deja su salida en un trabajo.
pub(super) fn cli(args: Vec<String>, dir: Option<String>) -> Resultado {
    let (id, t) = nuevo_trabajo();
    std::thread::spawn(move || {
        let mut c = Command::new("docker");
        // El mismo motor que la API (sin DOCKER_HOST, la CLI iría al del sistema).
        c.args(&args)
            .env("DOCKER_HOST", motor())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(d) = &dir {
            c.current_dir(d);
        }
        let mut hijo = match c.spawn() {
            Ok(h) => h,
            Err(e) => {
                linea(&t, format!("No se pudo ejecutar docker: {}", e));
                terminar(&t, false);
                return;
            }
        };
        let (o, e) = (hijo.stdout.take(), hijo.stderr.take());
        let hs: Vec<_> = [
            o.map(|x| Box::new(x) as Box<dyn Read + Send>),
            e.map(|x| Box::new(x) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        .map(|r| {
            let t = Arc::clone(&t);
            std::thread::spawn(move || {
                for l in BufReader::new(r).split(b'\n').map_while(Result::ok) {
                    linea(
                        &t,
                        String::from_utf8_lossy(&l)
                            .trim_end_matches('\r')
                            .to_string(),
                    );
                }
            })
        })
        .collect();
        for h in hs {
            let _ = h.join();
        }
        let ok = hijo.wait().map(|s| s.success()).unwrap_or(false);
        terminar(&t, ok);
    });
    Ok(json!({ "trabajo": id }))
}

pub(super) fn carpeta_proyecto(ruta: &str) -> Result<std::path::PathBuf, Error> {
    let p = std::fs::canonicalize(ruta)
        .map_err(|_| Error::Http(404, "La carpeta no existe.".to_string()))?;
    if !p.is_dir() || !carpeta_de_trabajo(&p) {
        return Err(Error::Http(
            403,
            "Solo se admiten carpetas dentro de tu carpeta personal.".into(),
        ));
    }
    Ok(p)
}
pub(super) const COMPOSE: [&str; 4] = [
    "compose.yaml",
    "compose.yml",
    "docker-compose.yaml",
    "docker-compose.yml",
];

pub(super) fn proyecto(p: &Peticion) -> Resultado {
    let dir = carpeta_proyecto(p.param("ruta").unwrap_or(""))?;
    let compose = COMPOSE
        .iter()
        .find(|f| dir.join(f).is_file())
        .map(|f| f.to_string());
    let dockerfiles: Vec<String> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    (n == "Dockerfile"
                        || n.starts_with("Dockerfile.")
                        || n.ends_with(".Dockerfile"))
                    .then_some(n)
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({ "ruta": dir.display().to_string(), "compose": compose, "dockerfiles": dockerfiles }))
}

pub(super) fn compose(p: &Peticion) -> Resultado {
    let dir = carpeta_proyecto(p.param("ruta").unwrap_or(""))?;
    let accion = p.param("accion").unwrap_or("");
    let extra: &[&str] = match accion {
        "up" => &["up", "-d", "--build"],
        "down" => &["down"],
        "ps" => &["ps", "-a"],
        "pull" => &["pull"],
        "build" => &["build"],
        "restart" => &["restart"],
        "stop" => &["stop"],
        "start" => &["start"],
        "logs" => &["logs", "--no-color", "--tail", "200"],
        _ => return Err(Error::Http(400, "Acción de Compose no válida.".into())),
    };
    let fichero = COMPOSE
        .iter()
        .find(|f| dir.join(f).is_file())
        .ok_or(Error::Http(
            404,
            "No hay un archivo de Compose en esa carpeta.".to_string(),
        ))?;
    let mut args = vec!["compose".to_string(), "-f".into(), fichero.to_string()];
    args.extend(extra.iter().map(|s| s.to_string()));
    cli(args, Some(dir.display().to_string()))
}

pub(super) fn construir(p: &Peticion) -> Resultado {
    let dir = carpeta_proyecto(p.param("ruta").unwrap_or(""))?;
    let etiqueta = p.param("etiqueta").unwrap_or("");
    if !imagen_valida(etiqueta) {
        return Err(Error::Http(
            400,
            "Indica una etiqueta válida para la imagen (por ejemplo miapp:latest).".into(),
        ));
    }
    let df = p
        .param("dockerfile")
        .filter(|d| !d.is_empty())
        .unwrap_or("Dockerfile");
    if df.contains('/') || df.contains("..") || !dir.join(df).is_file() {
        return Err(Error::Http(
            400,
            "El Dockerfile indicado no existe en la carpeta.".into(),
        ));
    }
    cli(
        vec![
            "build".into(),
            "-t".into(),
            etiqueta.into(),
            "-f".into(),
            df.into(),
            ".".into(),
        ],
        Some(dir.display().to_string()),
    )
}
