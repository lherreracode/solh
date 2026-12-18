use super::*;

pub(crate) static ARCHIVO: Mutex<()> = Mutex::new(());
pub(crate) static CONTADOR: AtomicU64 = AtomicU64::new(0);

pub(crate) fn ruta_archivo() -> Result<PathBuf, Error> {
    let casa = crate::entorno::casa_texto()
        .ok_or_else(|| Error::Http(500, "No hay carpeta personal.".to_string()))?;
    Ok(Path::new(&casa).join(".config/solh/bases.json"))
}

pub(crate) const VIGENCIA_CONEXIONES: Duration = Duration::from_millis(500);

const AAD_BD: &[u8] = b"solh/bd|v1|chacha20poly1305";

fn invalido() -> Error {
    Error::Http(
        500,
        "El archivo bases.json contiene datos no válidos.".into(),
    )
}

fn mensajes_bd() -> crate::seguridad::Mensajes<'static> {
    crate::seguridad::Mensajes {
        danado: "La contraseña guardada en bases.json está dañada.",
        cifrar: "No se pudo cifrar la contraseña de la base de datos.",
        descifrar: "No se pudo descifrar la contraseña guardada en bases.json.",
        texto: "La contraseña guardada en bases.json no es texto válido.",
    }
}

fn clave_maestra_bd() -> Result<[u8; 32], Error> {
    let ruta = ruta_archivo()?;
    let ruta_clave = ruta
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("clave-bd");
    crate::seguridad::clave_maestra(
        &ruta_clave,
        "La clave de bases de datos está dañada: borra «clave-bd» y vuelve a guardar la contraseña.",
    )
    .map_err(|e| Error::Http(500, e))
}

/// Guarda la clave como un objeto etiquetado: nunca como texto, y sin confundirla con una contraseña cualquiera.
pub(crate) fn cifrar_clave(claro: &str) -> Result<Value, Error> {
    let k = clave_maestra_bd()?;
    let valor = crate::seguridad::cifrar(&k, AAD_BD, claro, &mensajes_bd())
        .map_err(|e| Error::Http(500, e))?;
    Ok(json!({ "cifrado": "v1", "valor": valor }))
}

fn descifrar_clave(entrada: &Value) -> Result<String, Error> {
    let valor = entrada
        .get("valor")
        .and_then(Value::as_str)
        .ok_or_else(invalido)?;
    if entrada.get("cifrado").and_then(Value::as_str) != Some("v1") {
        return Err(invalido());
    }
    let k = clave_maestra_bd()?;
    crate::seguridad::descifrar(&k, AAD_BD, valor, &mensajes_bd()).map_err(|_| invalido())
}

pub(crate) fn cargar(est: &Estado) -> Result<Vec<Conexion>, Error> {
    let ruta = ruta_archivo()?;
    let cache = bloquear(&est.cache);
    if let Some((cuando, ruta_cache, conexiones)) = cache.as_ref() {
        if *ruta_cache == ruta && cuando.elapsed() < VIGENCIA_CONEXIONES {
            return Ok(conexiones.clone());
        }
    }
    let contenido = match fs::read_to_string(&ruta) {
        Ok(contenido) => contenido,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(Error::Http(500, "No se pudo leer bases.json.".into())),
    };
    let datos: Value = serde_json::from_str(&contenido).map_err(|_| invalido())?;
    if datos.get("version").is_some_and(|v| v.as_u64() != Some(1)) {
        return Err(Error::Http(
            500,
            "La versión de bases.json no es compatible.".into(),
        ));
    }
    let entradas = datos
        .get("conexiones")
        .and_then(Value::as_array)
        .ok_or_else(invalido)?;
    let mut migrar = false;
    let conexiones: Vec<Conexion> = entradas
        .iter()
        .map(|entrada| {
            let mut conexion = Conexion::desde_json(entrada).map_err(|_| invalido())?;
            if conexion.id.is_empty() {
                return Err(invalido());
            }
            conexion.clave = match entrada.get("clave") {
                Some(Value::Object(cifrada)) => {
                    Some(descifrar_clave(&Value::Object(cifrada.clone()))?)
                }
                // Formato anterior: la contraseña viajaba en claro. Se lee y se reescribe cifrada al terminar.
                Some(Value::String(clave)) => {
                    migrar = true;
                    Some(clave.clone())
                }
                Some(Value::Null) | None => None,
                Some(_) => return Err(invalido()),
            };
            conexion.guardar_clave = conexion.clave.is_some();
            Ok(conexion)
        })
        .collect::<Result<_, _>>()?;
    drop(cache);
    if migrar {
        escribir_bases(&ruta, &conexiones)?;
    }
    *bloquear(&est.cache) = Some((Instant::now(), ruta, conexiones.clone()));
    Ok(conexiones)
}

fn escribir_bases(ruta: &Path, lista: &[Conexion]) -> Result<(), Error> {
    let dir = ruta
        .parent()
        .ok_or_else(|| Error::Http(500, "Ruta no válida.".into()))?;
    fs::create_dir_all(dir).map_err(|e| Error::Http(500, e.to_string()))?;
    let _ = fs::set_permissions(dir, fs::Permissions::from_mode(0o700));
    let tmp = dir.join(format!(".bases.{}.tmp", std::process::id()));
    let items = lista
        .iter()
        .map(|c| c.a_guardado())
        .collect::<Result<Vec<_>, _>>()?;
    let contenido = serde_json::to_string_pretty(&json!({ "version": 1, "conexiones": items }))
        .map_err(|e| Error::Http(500, e.to_string()))?;
    let r = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| {
            use std::io::Write;
            f.write_all(contenido.as_bytes())?;
            f.sync_all()
        })
        .and_then(|_| fs::rename(&tmp, ruta));
    r.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        (500, format!("No se pudo guardar las conexiones: {}", e))
    })?;
    Ok(())
}

pub(crate) fn guardar_todo(lista: &[Conexion], est: &Estado) -> Result<(), Error> {
    escribir_bases(&ruta_archivo()?, lista)?;
    *bloquear(&est.cache) = None;
    Ok(())
}

pub(crate) fn clave_en_memoria(id: &str, est: &Estado) -> Option<String> {
    bloquear(&est.claves).get(id).cloned()
}

pub fn conexiones(est: &Estado) -> Resultado {
    let lista = cargar(est)?;
    Ok(json!({ "conexiones": lista.iter().map(|c| {
        let mut v = c.a_publico_sin_clave();
        v["clave"] = json!(if c.clave.is_some() { "guardada" } else if clave_en_memoria(&c.id, est).is_some() { "memoria" } else { "no" });
        v
    }).collect::<Vec<_>>() }))
}

pub(super) fn id_nuevo() -> String {
    format!(
        "c{:x}{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        CONTADOR.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn guardar_conexion(cuerpo: &[u8], est: &Estado) -> Resultado {
    let v: Value = serde_json::from_slice(cuerpo)
        .map_err(|_| Error::Http(400, "Los datos de la conexión no son válidos.".to_string()))?;
    let mut nueva = Conexion::desde_json(&v)?;
    let _g = bloquear(&ARCHIVO);
    let mut lista = cargar(est)?;
    let existente = lista
        .iter()
        .position(|c| c.id == nueva.id && !nueva.id.is_empty());
    if nueva.id.is_empty() {
        nueva.id = id_nuevo();
    }
    // Sin una clave nueva se conserva la que ya había (guardada), salvo que se pida dejar de guardarla.
    if nueva.clave.is_none() {
        if let Some(i) = existente {
            nueva.clave = lista[i].clave.clone();
        }
    }
    if let Some(c) = &nueva.clave {
        if !nueva.guardar_clave {
            bloquear(&est.claves).insert(nueva.id.clone(), c.clone());
            nueva.clave = None;
        }
    }
    match existente {
        Some(i) => lista[i] = nueva.clone(),
        None => lista.push(nueva.clone()),
    }
    guardar_todo(&lista, est)?;
    Ok(json!({ "id": nueva.id }))
}

pub fn borrar(id: &str, est: &Estado) -> Resultado {
    let _g = bloquear(&ARCHIVO);
    let mut lista = cargar(est)?;
    let antes = lista.len();
    lista.retain(|c| c.id != id);
    if lista.len() == antes {
        return Err(Error::Http(404, "No existe esa conexión.".into()));
    }
    guardar_todo(&lista, est)?;
    bloquear(&est.claves).remove(id);
    Ok(json!({ "ok": true }))
}

pub fn poner_clave(id: &str, clave: &str, est: &Estado) -> Resultado {
    if !cargar(est)?.iter().any(|c| c.id == id) {
        return Err(Error::Http(404, "No existe esa conexión.".into()));
    }
    bloquear(&est.claves).insert(id.to_string(), clave.to_string());
    Ok(json!({ "ok": true }))
}

pub(crate) fn con_clave(mut c: Conexion, est: &Estado) -> Conexion {
    if let Some(m) = clave_en_memoria(&c.id, est) {
        c.clave = Some(m);
    }
    c
}

// ---------------------------------------------------------------- Exportar e importar conexiones
