//! Rutas de solhd: validan la petición, lanzan el ayudante y vigilan que avance.
use super::*;

/// Expone las operaciones remotas de Archivos. La contraseña viaja por stdin al ayudante.
pub(crate) fn rutas(p: &crate::http::Peticion, sis: &Sistema) -> Option<crate::http::Respuesta> {
    if p.metodo != "POST" {
        return None;
    }
    let accion = p.ruta.strip_prefix("/api/archivos/ftp/")?;
    if accion == "progreso" {
        return Some(crate::respuesta_valor(progreso(
            p.param("id").unwrap_or(""),
        )));
    }
    if accion == "cancelar" {
        return Some(crate::respuesta_valor(cancelar(
            p.param("id").unwrap_or(""),
        )));
    }
    // Contraseña guardada de un perfil: `clave` la guarda (cuerpo en texto; vacío la borra), `olvidar` la borra.
    if accion == "clave" || accion == "olvidar" {
        use crate::error::Error;
        let id = p.param("id").unwrap_or("");
        let r = (|| {
            if !crate::claves_ftp::id_valido(id) {
                return Err(Error::Invalido(
                    "Identificador de conexión no válido.".into(),
                ));
            }
            let clave = if accion == "clave" {
                std::str::from_utf8(&p.cuerpo)
                    .map_err(|_| Error::Invalido("La contraseña no es texto válido.".into()))?
            } else {
                ""
            };
            if clave.len() > 512 {
                return Err(Error::Invalido("La contraseña es demasiado larga.".into()));
            }
            // Se guarda en la carpeta personal también en `--simular` (es una escritura local permitida).
            crate::claves_ftp::guardar(id, clave).map_err(|e| Error::Http(500, e))?;
            Ok(json!({ "ok": true, "simulado": sis.simulado() }))
        })();
        return Some(crate::respuesta_valor(r));
    }
    if matches!(accion, "importar-claves" | "exportar-claves") {
        return Some(crate::respuesta_valor(portar_claves(accion, &p.cuerpo)));
    }
    if !matches!(
        accion,
        "listar"
            | "crear"
            | "renombrar"
            | "borrar"
            | "subir"
            | "subir_carpeta"
            | "bajar"
            | "bajar_carpeta"
            | "leer_texto"
            | "guardar_texto"
    ) {
        return None;
    }
    Some(crate::respuesta_valor(operar_api(accion, &p.cuerpo, sis)))
}

fn portar_claves(accion: &str, cuerpo: &[u8]) -> crate::error::Resultado {
    use crate::{claves_ftp, error::Error};
    use base64::{engine::general_purpose::STANDARD, Engine};

    if cuerpo.len() > 1024 * 1024 {
        return Err(Error::Http(413, "La petición es demasiado larga.".into()));
    }
    let invalido = || Error::Invalido("Lista de contraseñas FTP no válida.".into());
    if accion == "exportar-claves" {
        let ids: Vec<String> = serde_json::from_slice(cuerpo).map_err(|_| invalido())?;
        if ids.iter().any(|id| !claves_ftp::id_valido(id)) {
            return Err(invalido());
        }
        let mut claves = serde_json::Map::new();
        for id in ids {
            let clave = claves_ftp::leer(&id).ok_or_else(|| {
                Error::Invalido("No se pudo recuperar una contraseña guardada.".into())
            })?;
            claves.insert(id, Value::String(STANDARD.encode(clave)));
        }
        return Ok(Value::Object(claves));
    }
    let lista: std::collections::BTreeMap<String, String> =
        serde_json::from_slice(cuerpo).map_err(|_| invalido())?;
    let mut claves = Vec::with_capacity(lista.len());
    for (id, base64) in &lista {
        let clave = STANDARD
            .decode(base64)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok());
        let clave = clave
            .filter(|c| !c.is_empty() && c.len() <= 512 && !c.contains(['\r', '\n', '\0']))
            .ok_or_else(invalido)?;
        if !claves_ftp::id_valido(id) {
            return Err(invalido());
        }
        claves.push((id.as_str(), clave));
    }
    let prestamos: Vec<_> = claves
        .iter()
        .map(|(id, clave)| (*id, clave.as_str()))
        .collect();
    claves_ftp::guardar_lote(&prestamos).map_err(|e| Error::Http(500, e))?;
    Ok(json!({ "ok": true }))
}

fn es_transferencia(accion: &str) -> bool {
    accion.starts_with("subir") || accion.starts_with("bajar")
}

pub(super) fn operar_api(accion: &str, cuerpo: &[u8], sis: &Sistema) -> crate::error::Resultado {
    use crate::error::Error;
    use crate::ordenes::{Canal, Orden};

    if accion == "guardar_texto" && cuerpo.len() >= texto::MAX_PETICION_TEXTO {
        return Err(Error::Http(
            413,
            "El texto remoto supera el tamaño permitido.".into(),
        ));
    }
    let mut datos = if accion == "guardar_texto" {
        serde_json::from_slice(cuerpo)
            .map_err(|_| Error::Http(400, "Petición no válida.".into()))?
    } else {
        crate::simulacion::cuerpo(cuerpo)?
    };
    // Sin `clave` en la petición se usa la guardada del perfil (`id`), si hay.
    if datos.get("clave").is_none_or(Value::is_null) {
        if let Some(clave) = datos
            .get("id")
            .and_then(Value::as_str)
            .and_then(crate::claves_ftp::leer)
        {
            if let Some(o) = datos.as_object_mut() {
                o.insert("clave".into(), Value::String(clave));
            }
        }
    }
    let invalido = |e: Fallo| Error::from(e);
    let (protocolo, servidor, puerto, ..) = validar_conexion(&datos).map_err(invalido)?;
    let ruta = campo(&datos, "ruta", ".").map_err(invalido)?;
    let id_avance = match datos.get("progreso") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) if id_valido(id) && es_transferencia(accion) => Some(id.clone()),
        _ => return Err(Error::Invalido("Identificador de subida no válido.".into())),
    };
    if accion != "listar" {
        nombre(&datos, "nombre").map_err(invalido)?;
        if accion == "renombrar" {
            nombre(&datos, "nuevo").map_err(invalido)?;
        }
        if accion == "borrar" && datos.get("carpeta").and_then(Value::as_bool).is_none() {
            return Err(Error::Invalido(
                "Indica si el elemento es una carpeta.".into(),
            ));
        }
        if protocolo == "sftp" && campo(&datos, "huella", "").map_err(invalido)?.is_empty() {
            return Err(Error::Invalido(
                "Verifica la identidad del servidor SFTP antes de modificar archivos.".into(),
            ));
        }
        if accion == "guardar_texto" {
            texto::bytes_para_guardar(&datos).map_err(invalido)?;
        }
        if accion == "subir" {
            archivo_para_subir(&datos).map_err(invalido)?;
            reemplaza(&datos).map_err(invalido)?;
        }
        if accion == "subir_carpeta" {
            carpeta_para_subir(&datos).map_err(invalido)?;
            Combinar::de(&datos).map_err(invalido)?;
        }
        if accion.starts_with("bajar") {
            carpeta_local(&datos).map_err(invalido)?;
            Colision::de(&datos).map_err(invalido)?;
        }
    }
    // Lo que contesta el ayudante en `--simular`: una carpeta de ejemplo, o que la operación salió bien.
    let simulada = if accion == "listar" {
        let ruta = if ruta == "." || ruta.is_empty() {
            "/"
        } else {
            &ruta
        };
        json!({"ruta": ruta, "filas": [
            {"nombre": "Documentos", "carpeta": true, "tamano": null},
            {"nombre": "ejemplo.txt", "carpeta": false, "tamano": 128}
        ], "truncada": false, "simulado": true,
            "huella": (protocolo == "sftp").then_some("SHA256:servidor-simulado")
        })
    } else if accion == "leer_texto" {
        json!({"ok": true, "contenido": "Archivo remoto de ejemplo.\n", "version": "simulada", "fin_linea": "LF", "bom": false, "simulado": true})
    } else if accion == "guardar_texto" {
        json!({"ok": true, "version": "simulada", "simulado": true})
    } else {
        json!({"ok": true, "simulado": true})
    };

    let fallo = || {
        Error::Http(
            502,
            "No se pudo completar la operación en el servidor de archivos.".into(),
        )
    };
    let ejecutable = std::env::current_exe().map_err(|_| fallo())?;
    // Las subidas y descargas no tienen tope fijo (un archivo grande en una conexión lenta tarda lo que tarda): se cortan solo si dejan de
    // avanzar durante `PLAZO_SIN_AVANCE`. Borrar una carpeta recorre todo su contenido y tiene 30 min. El resto de las operaciones son cortas y tienen 40 s.
    let larga = es_transferencia(accion);
    let peticion = serde_json::to_vec(&datos).map_err(|_| fallo())?;
    let mut orden = Orden::nueva(ejecutable.display().to_string())
        .args(["--ayudante", "transferencias", accion])
        .entrada(peticion)
        .plazo(Duration::from_secs(match accion {
            _ if larga => 24 * 3600,
            "borrar" => 1800,
            _ => 40,
        }))
        .si_simula(simulada.to_string());
    if larga {
        orden = orden.sin_avance(PLAZO_SIN_AVANCE);
    }
    // La respuesta llega por la salida estándar; el avance («progreso ENVIADOS TOTAL»), por la de errores.
    let mut salida = String::new();
    // Evita que dos guardados del editor verifiquen la misma versión a la vez.
    static GUARDADOS: [Mutex<()>; 32] = [const { Mutex::new(()) }; 32];
    let _guardado = (accion == "guardar_texto").then(|| {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hash = DefaultHasher::new();
        (
            servidor.to_ascii_lowercase(),
            puerto,
            &ruta,
            datos["nombre"].as_str(),
        )
            .hash(&mut hash);
        crate::bloquear(&GUARDADOS[hash.finish() as usize % GUARDADOS.len()])
    });
    let r = sis.seguir(&orden, &mut |canal, l| match canal {
        Canal::Salida => {
            salida.push_str(l);
            salida.push('\n');
        }
        Canal::Errores => anotar_avance(l, id_avance.as_deref()),
    });
    if let Some(id) = &id_avance {
        AVANCES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|a| &a.id != id);
        let _ = fs::remove_file(marca_de_cancelacion(id));
    }
    match r {
        Ok(()) => {}
        Err(crate::ordenes::Fallo::Vencio) => {
            return Err(Error::Http(
                504,
                if larga {
                    "La transferencia dejó de avanzar: el servidor de archivos no responde."
                } else {
                    "El servidor de archivos no respondió a tiempo."
                }
                .into(),
            ))
        }
        Err(_) => return Err(fallo()),
    }
    let r: Value = serde_json::from_str(&salida).map_err(|_| fallo())?;
    if let Some(error) = r.get("error").and_then(Value::as_str) {
        return Err(Error::Http(502, error.into()));
    }
    Ok(r)
}

