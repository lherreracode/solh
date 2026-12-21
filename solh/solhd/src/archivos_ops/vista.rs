use super::*;

pub(crate) fn explorar(datos: &Value, t: &Trabajo) -> Resultado<Value> {
    let raiz = archivos::normalizar(texto(datos, "ruta"))?;
    let buscar = texto(datos, "accion") == "buscar";
    let consulta = texto(datos, "consulta").to_lowercase();
    if buscar && consulta.trim().is_empty() {
        return Err(invalido("Escribe un nombre para buscar."));
    }
    let dispositivo = fs::metadata(&raiz).map_err(io)?.dev();
    let mut pendientes = vec![raiz.clone()];
    let mut filas = Vec::new();
    let mut tamanos = BTreeMap::<PathBuf, u64>::new();
    let mut parcial = false;
    while let Some(ruta) = pendientes.pop() {
        // La búsqueda junta resultados y tiene tope. Los tamaños no tienen ninguno (ni de elementos ni de filas): solo suman un total por cada entrada de
        // la carpeta, y con tope una carpeta grande (un árbol de proyectos) se lo gastaba en las primeras y las demás ni aparecían.
        if if buscar { t.entrada() } else { t.contar() }.is_err() {
            parcial = true;
            break;
        }
        let Ok(m) = fs::symlink_metadata(&ruta) else {
            parcial = true;
            continue;
        };
        if m.dev() != dispositivo || m.is_symlink() {
            continue;
        }
        if buscar {
            if ruta != raiz
                && nombre(&ruta)?
                    .to_string_lossy()
                    .to_lowercase()
                    .contains(&consulta)
            {
                filas.push(json!({"ruta": ruta, "carpeta": m.is_dir(), "bytes": m.len()}));
                if filas.len() >= 500 {
                    parcial = true;
                    break;
                }
            }
        } else if let Ok(relativa) = ruta.strip_prefix(&raiz) {
            if let Some(p) = relativa.components().next() {
                *tamanos.entry(raiz.join(p)).or_default() += if m.is_file() { m.len() } else { 0 };
            }
        }
        if m.is_dir() {
            match fs::read_dir(&ruta) {
                Ok(lista) => {
                    for e in lista {
                        match e {
                            Ok(e) if e.file_name().to_str().is_some() => {
                                if buscar && pendientes.len() >= LIMITE as usize {
                                    parcial = true;
                                    break;
                                }
                                pendientes.push(e.path());
                            }
                            _ => parcial = true,
                        }
                    }
                }
                Err(_) => parcial = true,
            }
        }
    }
    if !buscar {
        let mut tamanos: Vec<_> = tamanos.into_iter().collect();
        tamanos.sort_by_key(|(_, tamano)| std::cmp::Reverse(*tamano));
        filas = tamanos
            .into_iter()
            .map(|(ruta, bytes)| json!({"carpeta": ruta.is_dir(), "ruta": ruta, "bytes": bytes}))
            .collect();
    }
    Ok(json!({"filas": filas, "parcial": parcial}))
}

/// Pide al ayudante el tamaño que ocupará lo extraído, sin escribir nada. Si no se puede calcular,
/// se continúa y es la extracción la que informa del error de formato, como hasta ahora.
fn tamano_extraido(archivo: &Path) -> Option<u64> {
    if cfg!(test) {
        return None;
    } // con cargo test el ejecutable es el harness, no solhd
    let salida = crate::comprimidos::ayudante_comando()
        .ok()?
        .arg("tamano")
        .arg(archivo)
        .output()
        .ok()?;
    if !salida.status.success() {
        return None;
    }
    String::from_utf8(salida.stdout).ok()?.trim().parse().ok()
}

pub(crate) fn comprimidos(datos: &Value, t: &Trabajo) -> Resultado<Value> {
    let accion = texto(datos, "accion");
    let extraer = accion == "extraer" || accion == "extraer-aqui";
    let aqui = accion == "extraer-aqui";
    let carpeta = carpeta_destino(texto(datos, "destino"))?;
    let rutas = rutas(datos)?
        .into_iter()
        .map(origen_lectura)
        .collect::<Resultado<Vec<_>>>()?;
    // «Descomprimir aquí» no pide nombre: vuelca el contenido en la carpeta visible.
    let nombre_final = if aqui { "x" } else { texto(datos, "nombre") };
    if !aqui
        && (nombre_final.is_empty()
            || nombre_final == "."
            || nombre_final == ".."
            || nombre_final.contains('/')
            || nombre_final.contains('\0'))
    {
        return Err(invalido("Nombre de salida no válido."));
    }
    if extraer && rutas.len() != 1 {
        return Err(invalido("Selecciona un solo archivo comprimido."));
    }
    if aqui && rutas[0].parent() != Some(carpeta.as_path()) {
        return Err(invalido(
            "El archivo debe estar en la carpeta donde se descomprime.",
        ));
    }
    if !aqui && rutas.iter().any(|p| carpeta.starts_with(p) && p.is_dir()) {
        return Err(invalido(
            "Elige un destino fuera de las carpetas que vas a comprimir.",
        ));
    }
    if extraer {
        if let Some(bytes) = tamano_extraido(&rutas[0]) {
            crate::sistema::comprobar_espacio(&carpeta, bytes)?;
        }
    }
    let tmp = Temporal::nuevo(&carpeta)?;
    let salida = tmp.0.join("resultado");
    let log = tmp.0.join("error");
    let progreso = tmp.0.join("progreso");
    let mut proceso = crate::comprimidos::ayudante_comando()
        .map_err(io)?
        .arg(if extraer { "extraer" } else { "comprimir" })
        .arg(nombre_final)
        .arg(&salida)
        .arg(&progreso)
        .args(&rutas)
        .stdout(Stdio::null())
        .stderr(File::create(&log).map_err(io)?)
        .spawn()
        .map_err(io)?;
    // Sin plazo: un archivo grande puede tardar; se corta solo si el usuario cancela la tarea.
    let paso = || {
        t.paso()?;
        if let Ok(valores) = fs::read_to_string(&progreso) {
            if let Some((hecho, total)) = valores.split_once(' ') {
                t.progreso
                    .store(hecho.parse().unwrap_or(0), Ordering::Relaxed);
                t.total.store(total.parse().unwrap_or(0), Ordering::Relaxed);
            }
        }
        Ok(())
    };
    match procesos::vigilar(
        &mut proceso,
        Duration::MAX,
        Duration::from_millis(150),
        paso,
    )
    .map_err(io)?
    {
        procesos::Fin::Cortado(e) => return Err(e),
        procesos::Fin::Vencio => unreachable!("sin plazo"),
        procesos::Fin::Termino(estado) => {
            if !estado.success() {
                return Err(invalido(
                    &fs::read_to_string(log)
                        .unwrap_or_default()
                        .trim()
                        .chars()
                        .take(850)
                        .collect::<String>(),
                ));
            }
        }
    }
    t.paso()?;
    if aqui {
        // Fusiona el árbol extraído con la carpeta actual: lo que ya existe se conserva con otro nombre.
        volcar(&salida, &carpeta, t, 0)?;
    } else {
        publicar(
            &salida,
            &carpeta.join(nombre_final),
            datos["conservar"].as_bool() == Some(true),
        )?;
    }
    Ok(json!({"hechos": 1}))
}

pub fn propiedades(ruta: &str) -> Resultado<Value> {
    let ruta = origen_lectura(ruta)?;
    let m = fs::symlink_metadata(&ruta).map_err(io)?;
    let enlace = if m.is_symlink() {
        Some(fs::read_link(ruta).map_err(io)?.display().to_string())
    } else {
        None
    };
    Ok(
        json!({"permisos": format!("{:04o}", m.mode() & 0o7777), "uid": m.uid(), "gid": m.gid(), "enlace": enlace}),
    )
}

pub fn datos(ruta: &str, modo: &str) -> Resultado<Value> {
    let ruta = archivos::normalizar(ruta)?;
    if !fs::metadata(&ruta).map_err(io)?.is_file() {
        return Err(invalido("Elige un archivo regular."));
    }
    let ext = ruta
        .extension()
        .and_then(OsStr::to_str)
        .unwrap_or("")
        .to_lowercase();
    if modo == "texto" && matches!(ext.as_str(), "docx" | "odt" | "pptx") {
        let tmp = Temporal::nuevo(&std::env::temp_dir())?;
        let salida = tmp.0.join("texto.json");
        let error = tmp.0.join("error");
        let mut hijo = crate::comprimidos::ayudante_comando()
            .map_err(io)?
            .arg("oficina")
            .arg(&ruta)
            .stdin(Stdio::null())
            .stdout(File::create(&salida).map_err(io)?)
            .stderr(File::create(&error).map_err(io)?)
            .spawn()
            .map_err(io)?;
        match procesos::esperar(&mut hijo, Duration::from_secs(6)) {
            Ok(Some(estado)) => {
                if !estado.success() {
                    return Err(invalido(
                        &fs::read_to_string(error)
                            .unwrap_or_default()
                            .trim()
                            .chars()
                            .take(850)
                            .collect::<String>(),
                    ));
                }
            }
            Ok(None) => {
                procesos::matar(&mut hijo);
                return Err(invalido("El documento tardó demasiado en abrir."));
            }
            Err(e) => {
                procesos::matar(&mut hijo);
                return Err(io(e));
            }
        }
        return serde_json::from_slice(&fs::read(salida).map_err(io)?)
            .map_err(|_| invalido("No se pudo interpretar el documento."));
    }
    let limite: usize = if modo == "hex" { 16 * 1024 } else { 128 * 1024 };
    let mut datos = Vec::with_capacity(limite + 1);
    let archivo = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&ruta)
        .map_err(io)?;
    if !archivo.metadata().map_err(io)?.is_file() {
        return Err(invalido("Elige un archivo regular."));
    }
    archivo
        .take((limite + 1) as u64)
        .read_to_end(&mut datos)
        .map_err(io)?;
    let parcial = datos.len() > limite;
    datos.truncate(limite);
    let texto = match modo {
        "texto" => String::from_utf8_lossy(&datos).replace('\0', "·"),
        "hex" => datos
            .chunks(16)
            .enumerate()
            .map(|(i, fila)| {
                let hex = fila
                    .iter()
                    .map(|b| format!("{b:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                let ascii: String = fila
                    .iter()
                    .map(|&b| {
                        if b.is_ascii_graphic() || b == b' ' {
                            b as char
                        } else {
                            '·'
                        }
                    })
                    .collect();
                format!("{:08X}  {hex:47}  {ascii}", i * 16)
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return Err(invalido("Vista desconocida.")),
    };
    Ok(json!({"texto": texto, "parcial": parcial}))
}

pub fn abrir_externo(ruta: &str, sis: &crate::ordenes::Sistema) -> Resultado<Value> {
    let ruta = archivos::normalizar(ruta)?;
    let m = fs::metadata(&ruta).map_err(io)?;
    let ext = ruta
        .extension()
        .and_then(OsStr::to_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if !m.is_file()
        || m.mode() & 0o111 != 0
        || !matches!(
            ext.as_str(),
            "png"
                | "jpg"
                | "jpeg"
                | "webp"
                | "gif"
                | "pdf"
                | "txt"
                | "odt"
                | "ods"
                | "odp"
                | "docx"
                | "xlsx"
                | "pptx"
                | "mp3"
                | "wav"
                | "ogg"
                | "mp4"
                | "m4v"
                | "m4a"
                | "aac"
                | "webm"
                | "mkv"
        )
    {
        return Err(invalido(
            "Este tipo de archivo no se abre con un programa externo.",
        ));
    }
    // Si xdg-open termina enseguida, su estado dice si había un programa asociado; si sigue vivo, el programa ya se está abriendo.
    let (aviso, fin) = std::sync::mpsc::channel();
    let orden = crate::ordenes::Orden::nueva("xdg-open").arg(ruta.to_string_lossy());
    sis.soltar_y_avisar(
        &orden,
        Box::new(move |bien| {
            let _ = aviso.send(bien);
        }),
    )
    .map_err(|e| Error::Http(503, e.texto("xdg-open")))?;
    match fin.recv_timeout(Duration::from_millis(300)) {
        Ok(false) => Err(invalido("No hay un programa asociado a este archivo.")),
        Ok(true) | Err(_) => Ok(json!({"ok": true, "simulado": sis.simulado()})),
    }
}

/// Vuelca lo extraído en la carpeta sin reemplazar nada: las carpetas de verdad se fusionan y cualquier otro choque (dos archivos,
/// archivo con carpeta, un enlace) deja lo que estaba y publica lo nuevo como «nombre (2)».
pub(crate) fn volcar(salida: &Path, carpeta: &Path, t: &Trabajo, nivel: usize) -> Resultado<()> {
    if nivel > 128 {
        return Err(invalido("La carpeta tiene demasiados niveles."));
    }
    for e in fs::read_dir(salida).map_err(io)? {
        t.paso()?;
        let e = e.map_err(io)?;
        let destino = carpeta.join(e.file_name());
        let ambas_carpetas = e.file_type().map_err(io)?.is_dir()
            && fs::symlink_metadata(&destino).is_ok_and(|m| m.is_dir());
        if ambas_carpetas {
            volcar(&e.path(), &destino, t, nivel + 1)?;
        } else {
            publicar(&e.path(), &destino, true)?;
        }
    }
    fs::remove_dir(salida).map_err(io)
}
