use super::*;

// ------------------------------------------------------------------ Archivo local y migración

pub(super) fn carpeta_local() -> &'static str {
    "Archivo local"
}

/// Convierte un mensaje crudo en la cabecera que guarda la caché. El UID negativo lo aparta de los UIDs
/// del servidor; el archivo local nunca se sincroniza.
pub(super) fn cabecera_importada(crudo: &[u8], uid: i64) -> almacen::Cabecera {
    let campos = mime::Cabeceras::parse(mime::separar(crudo).0);
    almacen::Cabecera {
        uid,
        asunto: mime::cabecera(campos.get("subject").unwrap_or("")),
        de: mime::cabecera(campos.get("from").unwrap_or("")),
        para: mime::cabecera(campos.get("to").unwrap_or("")),
        cc: mime::cabecera(campos.get("cc").unwrap_or("")),
        fecha: mime::fecha(campos.get("date").unwrap_or("")),
        tamano: crudo.len() as i64,
        flags: "\\Seen".to_string(),
        extracto: String::new(),
    }
}

/// Divide un mbox en mensajes. Las líneas `From ` separan correos; dentro del cuerpo se desescapa `>From `.
pub(super) fn dividir_mbox(datos: &[u8]) -> Vec<Vec<u8>> {
    let texto = String::from_utf8_lossy(datos);
    let mut mensajes: Vec<Vec<u8>> = Vec::new();
    let mut actual: Option<Vec<u8>> = None;
    for linea in texto.split_inclusive('\n') {
        if linea.starts_with("From ") {
            if let Some(m) = actual.take() {
                mensajes.push(m);
            }
            actual = Some(Vec::new());
        }
        if let Some(m) = actual.as_mut() {
            let limpia = linea
                .strip_prefix(">From ")
                .map(|s| format!("From {}", s))
                .unwrap_or_else(|| linea.to_string());
            m.extend_from_slice(limpia.as_bytes());
        }
    }
    if let Some(m) = actual.take() {
        mensajes.push(m);
    }
    if mensajes.is_empty() && !datos.is_empty() {
        mensajes.push(datos.to_vec());
    }
    mensajes
}

/// En un mbox, una línea del cuerpo que empieza por `From ` debe escaparse para no parecer un separador.
pub(super) fn escape_mbox(crudo: &[u8]) -> Vec<u8> {
    let texto = String::from_utf8_lossy(crudo);
    let mut salida = Vec::with_capacity(crudo.len() + 16);
    for linea in texto.split_inclusive('\n') {
        if linea.starts_with("From ") {
            salida.extend_from_slice(b">");
        }
        salida.extend_from_slice(linea.as_bytes());
    }
    salida
}

pub(super) fn nombre_archivo(s: &str) -> String {
    let limpio: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || " ._-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect::<String>()
        .trim()
        .to_string();
    if limpio.is_empty() {
        "mensaje".to_string()
    } else {
        limpio
    }
}

/// Importa EML o mbox al archivo local. Los archivos los lee el navegador y llegan en base64: `solhd`
/// no necesita rutas del equipo del usuario y el contenido no se interpreta como código.
pub(super) fn importar(p: &Peticion) -> Resultado {
    let v = cuerpo(p)?;
    let c = config::buscar(texto(&v, "cuenta"))
        .ok_or(Error::Http(404, "No existe esa cuenta de correo.".into()))?;
    let archivos = v["archivos"]
        .as_array()
        .ok_or(Error::Http(400, "Faltan los archivos a importar.".into()))?;
    if archivos.is_empty() || archivos.len() > 50 {
        return Err(Error::Http(
            400,
            "Importa entre 1 y 50 archivos a la vez.".into(),
        ));
    }
    let carpeta = carpeta_local();
    almacen::guardar_carpeta_local(&c.id, carpeta).map_err(interno)?;
    let mut importados = 0usize;
    for a in archivos {
        let nombre = texto(a, "nombre");
        let datos = STANDARD
            .decode(texto(a, "datos"))
            .map_err(|_| Error::Http(400, format!("El archivo «{}» no se pudo leer.", nombre)))?;
        if datos.len() > MAX_MENSAJE {
            return Err(Error::Http(
                413,
                format!("El archivo «{}» supera el tamaño admitido.", nombre),
            ));
        }
        let mensajes =
            if nombre.to_ascii_lowercase().ends_with(".mbox") || datos.starts_with(b"From ") {
                dividir_mbox(&datos)
            } else {
                vec![datos]
            };
        for crudo in mensajes {
            if crudo.is_empty() {
                continue;
            }
            let uid = almacen::siguiente_uid_local(&c.id, carpeta);
            let cabecera = cabecera_importada(&crudo, uid);
            almacen::guardar_cabeceras(&c.id, carpeta, &[cabecera]).map_err(interno)?;
            guardar_descargado(&c.id, carpeta, uid, &crudo, "\\Seen")?;
            importados += 1;
        }
    }
    Ok(json!({ "ok": true, "importados": importados, "carpeta": carpeta }))
}

/// Copia un mensaje ya leído al archivo local sin tocar el original en el servidor.
pub(super) fn archivar_local(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let c = config::buscar(texto(&v, "cuenta"))
        .ok_or(Error::Http(404, "No existe esa cuenta de correo.".into()))?;
    let origen = texto(&v, "carpeta");
    let uid = v["uid"]
        .as_i64()
        .ok_or(Error::Http(400, "Falta el mensaje.".into()))?;
    let fila = almacen::mensaje(&c.id, origen, uid)
        .ok_or(Error::Http(404, "El mensaje no está en la caché.".into()))?;
    let crudo = if fila.bajado {
        almacen::crudo(&c.id, origen, uid).ok_or(Error::Http(
            500,
            "No se pudo leer el mensaje guardado.".into(),
        ))?
    } else {
        descargar(&c, origen, uid, piezas)?
    };
    let carpeta = carpeta_local();
    almacen::guardar_carpeta_local(&c.id, carpeta).map_err(interno)?;
    let nuevo = almacen::siguiente_uid_local(&c.id, carpeta);
    let cabecera = cabecera_importada(&crudo, nuevo);
    almacen::guardar_cabeceras(&c.id, carpeta, &[cabecera]).map_err(interno)?;
    guardar_descargado(&c.id, carpeta, nuevo, &crudo, "\\Seen")?;
    Ok(json!({ "ok": true, "uid": nuevo, "carpeta": carpeta }))
}

/// Exporta mensajes a `.eml` (uno) o `.mbox` (varios) en la carpeta de datos de SOLH.
pub(super) fn exportar(p: &Peticion) -> Resultado {
    let v = cuerpo(p)?;
    let c = config::buscar(texto(&v, "cuenta"))
        .ok_or(Error::Http(404, "No existe esa cuenta de correo.".into()))?;
    let carpeta = texto(&v, "carpeta");
    let uids: Vec<i64> = v["uids"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
        .unwrap_or_else(|| v["uid"].as_i64().into_iter().collect());
    if uids.is_empty() || uids.len() > 200 {
        return Err(Error::Http(
            400,
            "Selecciona entre 1 y 200 mensajes.".into(),
        ));
    }
    let formato = texto(&v, "formato");
    let mbox = formato == "mbox";
    if !mbox && formato != "eml" {
        return Err(Error::Http(
            400,
            "Formato desconocido: usa eml o mbox.".into(),
        ));
    }
    let mut salida = Vec::new();
    for uid in uids {
        let crudo = almacen::crudo(&c.id, carpeta, uid)
            .ok_or(Error::Http(404, "Falta el cuerpo de algún mensaje.".into()))?;
        if mbox {
            salida.extend_from_slice(b"From solh@localhost ");
            salida.extend_from_slice(format!("{}\r\n", now_rfc()).as_bytes());
            salida.extend_from_slice(&escape_mbox(&crudo));
            if !salida.ends_with(b"\n") {
                salida.push(b'\n');
            }
        } else {
            salida = crudo;
        }
    }
    let nombre = if mbox {
        format!("correo-{}.mbox", ahora())
    } else {
        format!("{}.eml", nombre_archivo(texto(&v, "asunto")))
    };
    let dir = config::dir_datos().join("exportados");
    crate::sistema::comprobar_espacio(&dir, salida.len() as u64)?;
    fs::create_dir_all(&dir).map_err(|e| interno(e.to_string()))?;
    let ruta = dir.join(&nombre);
    fs::write(&ruta, &salida).map_err(|e| interno(e.to_string()))?;
    Ok(
        json!({ "ok": true, "ruta": ruta.to_string_lossy().to_string(), "formato": formato, "mensajes": salida.len() }),
    )
}

/// Copia de seguridad de la configuración de correo: cuentas, libreta y reglas. Los secretos viajan en
/// claro en el archivo (0600) y se vuelven a cifrar con la clave de este equipo al importarlos.
pub(super) fn exportar_config() -> Resultado {
    let mut secretos = 0usize;
    let mut cuentas_json = Vec::new();
    for c in config::cuentas() {
        let clave = if c.secreto.is_empty() {
            String::new()
        } else {
            secretos += 1;
            config::descifrar(&c.secreto).map_err(interno)?
        };
        let tokens = if c.oauth_datos.is_empty() {
            String::new()
        } else {
            secretos += 1;
            serde_json::to_string(&config::descifrar_datos(&c.oauth_datos).map_err(interno)?)
                .map_err(|e| interno(e.to_string()))?
        };
        let mut v = c.a_json();
        v["secreto"] = json!(clave);
        v["oauth_datos"] = json!(tokens);
        cuentas_json.push(v);
    }
    let contactos_json = contactos::listar("", 5_000);
    let filtros_json = filtros::listar(None);
    let copia = json!({
        "formato": "solh-correo-config",
        "version": 1,
        "exportado": ahora(),
        "secretos": true,
        "cuentas": cuentas_json,
        "contactos": contactos_json,
        "filtros": filtros_json,
    });
    let contenido = serde_json::to_string_pretty(&copia).map_err(|e| interno(e.to_string()))?;
    let dir = config::dir_datos().join("exportados");
    crate::sistema::comprobar_espacio(&dir, contenido.len() as u64)?;
    fs::create_dir_all(&dir).map_err(|e| interno(e.to_string()))?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))
        .map_err(|e| interno(e.to_string()))?;
    let ruta = dir.join(format!("correo-config-{}.json", ahora()));
    crate::seguridad::escribir_privado(&ruta, contenido.as_bytes()).map_err(interno)?;
    Ok(json!({
        "ok": true,
        "ruta": ruta.to_string_lossy().to_string(),
        "cuentas": copia["cuentas"].as_array().map(Vec::len).unwrap_or(0),
        "contactos": copia["contactos"].as_array().map(Vec::len).unwrap_or(0),
        "filtros": copia["filtros"].as_array().map(Vec::len).unwrap_or(0),
        "secretos": secretos,
    }))
}

/// Restaura una copia de configuración. `fusionar` (por defecto) actualiza lo que coincide y añade lo
/// nuevo; `reemplazar` borra primero la configuración actual, previa confirmación en la interfaz.
pub(super) fn importar_config(p: &Peticion, piezas: &Piezas) -> Resultado {
    if p.cuerpo.len() > 2 * 1024 * 1024 {
        return Err(Error::Http(
            413,
            "La copia de configuración es demasiado grande.".into(),
        ));
    }
    let v = cuerpo(p)?;
    let copia = &v["config"];
    if copia["formato"].as_str() != Some("solh-correo-config")
        || copia["version"].as_i64() != Some(1)
    {
        return Err(Error::Http(
            400,
            "No es una copia de configuración de SOLH compatible.".into(),
        ));
    }
    let modo = texto(&v, "modo");
    let reemplazar = match modo {
        "fusionar" => false,
        "reemplazar" => true,
        _ => {
            return Err(Error::Http(
                400,
                "Modo de importación desconocido: usa fusionar o reemplazar.".into(),
            ))
        }
    };
    let cuentas = copia["cuentas"]
        .as_array()
        .ok_or(Error::Http(400, "Faltan las cuentas de la copia.".into()))?;
    let contactos = copia["contactos"]
        .as_array()
        .ok_or(Error::Http(400, "Faltan los contactos de la copia.".into()))?;
    let filtros = copia["filtros"]
        .as_array()
        .ok_or(Error::Http(400, "Faltan las reglas de la copia.".into()))?;
    if cuentas.len() > 100 || contactos.len() > 5_000 || filtros.len() > 200 {
        return Err(Error::Http(
            400,
            "La copia supera el número de elementos admitido.".into(),
        ));
    }
    let con_secretos = copia["secretos"].as_bool().unwrap_or(false);

    // Validar primero: si la copia está dañada, la configuración actual queda intacta.
    let _importacion = bloquear(&piezas.estado.importacion);
    let mut listas = Vec::with_capacity(cuentas.len());
    for c in cuentas {
        let (mut cuenta, _) = leer_cuenta(c)?;
        cuenta.creada = c["creada"].as_i64().unwrap_or_else(ahora);
        if con_secretos {
            let clave = texto(c, "secreto");
            cuenta.secreto = if clave.is_empty() {
                String::new()
            } else {
                config::cifrar(clave).map_err(interno)?
            };
            let tokens = texto(c, "oauth_datos");
            cuenta.oauth_datos = if tokens.is_empty() {
                String::new()
            } else {
                let datos: Value = serde_json::from_str(tokens).map_err(|_| {
                    Error::Http(400, "Los tokens de una cuenta no son válidos.".into())
                })?;
                config::cifrar_datos(&datos).map_err(interno)?
            };
            cuenta.token_caduca = c["token_caduca"].as_i64().unwrap_or(0);
        }
        listas.push(cuenta);
    }
    for t in contactos {
        if !config::email_valido(texto(t, "email")) {
            return Err(Error::Http(
                400,
                "La copia tiene un contacto con un correo no válido.".into(),
            ));
        }
    }

    if reemplazar {
        for c in config::cuentas() {
            // Se borra la configuración, no la caché de mensajes: si la copia trae la misma cuenta,
            // sus correos ya descargados siguen disponibles.
            config::borrar(&c.id).map_err(interno)?;
        }
        for t in contactos::listar("", 5_000) {
            contactos::borrar(texto(&t, "id")).map_err(interno)?;
        }
        for f in filtros::listar(None) {
            filtros::borrar(texto(&f, "id")).map_err(interno)?;
        }
        bloquear(&piezas.estado.claves).clear();
    } else if !con_secretos {
        // Una copia sin secretos no debe borrar las contraseñas y tokens ya guardados en este equipo.
        for c in &mut listas {
            if let Some(anterior) = config::buscar(&c.id) {
                c.secreto = anterior.secreto;
                c.oauth_datos = anterior.oauth_datos;
                c.token_caduca = anterior.token_caduca;
            }
        }
    }

    let mut secretos = 0usize;
    for c in listas {
        if !c.secreto.is_empty() {
            secretos += 1;
        }
        if !c.oauth_datos.is_empty() {
            secretos += 1;
        }
        config::guardar(&c).map_err(interno)?;
    }
    for t in contactos {
        contactos::guardar(t).map_err(interno)?;
    }
    for f in filtros {
        filtros::guardar(f).map_err(interno)?;
    }
    Ok(json!({
        "ok": true,
        "modo": modo,
        "cuentas": cuentas.len(),
        "contactos": contactos.len(),
        "filtros": filtros.len(),
        "secretos": secretos,
    }))
}

pub(super) fn now_rfc() -> String {
    mime::fecha_rfc(ahora())
}
