use super::*;

// ------------------------------------------------------------------ Mensajes

pub(super) fn mensajes(p: &Peticion) -> Resultado {
    let c = cuenta(p)?;
    let carpeta = p.param("carpeta").unwrap_or("INBOX");
    let limite = p
        .param("limite")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let desde = p.param("desde").and_then(|v| v.parse::<i64>().ok());
    let q = p.param("q").unwrap_or("");
    let lista = almacen::mensajes(&c.id, carpeta, limite, desde, q);
    Ok(json!({ "mensajes": lista, "carpeta": carpeta }))
}

pub(super) fn mensajes_unificados(p: &Peticion) -> Resultado {
    let limite = p
        .param("limite")
        .and_then(|v| v.parse().ok())
        .unwrap_or(200);
    let desde = p.param("desde").and_then(|v| v.parse::<i64>().ok());
    let q = p.param("q").unwrap_or("");
    Ok(json!({
        "mensajes": almacen::mensajes_unificados(limite, desde, q),
        "unificado": true,
    }))
}

pub(super) fn abrir_mensaje(p: &Peticion, piezas: &Piezas) -> Resultado {
    let c = cuenta(p)?;
    let carpeta = p.param("carpeta").unwrap_or("INBOX");
    let uid = p
        .param("uid")
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or(Error::Http(400, "Falta el mensaje.".into()))?;
    let marcar = p.param("marcar") == Some("1");
    let fila = almacen::mensaje(&c.id, carpeta, uid).ok_or(Error::Http(
        404,
        "Ese mensaje no está en la caché local.".into(),
    ))?;
    let mut aviso = String::new();
    if !fila.bajado {
        let crudo = descargar(&c, carpeta, uid, piezas)?;
        guardar_descargado(&c.id, carpeta, uid, &crudo, &fila.flags)?;
    }
    let crudo = almacen::crudo(&c.id, carpeta, uid).ok_or(Error::Http(
        500,
        "No se pudo leer el mensaje descargado.".into(),
    ))?;
    let contenido = mime::contenido_lectura(&crudo);
    let campos = mime::Cabeceras::parse(mime::separar(&crudo).0);
    // Si el mensaje no trae una parte HTML se deja vacío: la interfaz muestra el texto tal cual.
    let limpio = match contenido.html.as_deref() {
        Some(h) if !h.trim().is_empty() => html::sanear(h),
        _ => html::Limpio {
            html: String::new(),
            imagenes: 0,
        },
    };
    let texto = contenido
        .texto
        .or_else(|| contenido.html.as_deref().map(mime::sin_html))
        .unwrap_or_default();
    let mut flags = fila.flags.clone();
    if marcar && !flags.contains("\\Seen") {
        if let Err(e) = imap_marcar(&c, carpeta, uid, "\\Seen", true, piezas) {
            let uidval = almacen::uidvalidez(&c.id, carpeta);
            let datos = json!({ "flag": "\\Seen", "poner": true }).to_string();
            aviso = if almacen::encolar_pendiente(&c.id, carpeta, uid, uidval, "marcar", &datos)
                .is_ok()
            {
                format!(
                    "Marcado como leído en este equipo; se aplicará al reconectar. ({})",
                    e.mensaje()
                )
            } else {
                format!("Se marcó como leído solo en este equipo: {}", e.mensaje())
            };
        }
        flags = format!("{} \\Seen", flags).trim().to_string();
        let _ = almacen::fijar_flags(&c.id, carpeta, uid, &flags);
    }
    let message_id = mime::cabecera(campos.get("message-id").unwrap_or(""));
    let referencias = mime::cabecera(campos.get("references").unwrap_or(""));
    let en_respuesta = mime::cabecera(campos.get("in-reply-to").unwrap_or(""));
    Ok(json!({
        "uid": uid, "cuenta": c.id, "carpeta": carpeta,
        "asunto": mime::cabecera(campos.get("subject").unwrap_or("")),
        "de": mime::cabecera(campos.get("from").unwrap_or("")),
        "para": mime::cabecera(campos.get("to").unwrap_or("")),
        "cc": mime::cabecera(campos.get("cc").unwrap_or("")),
        "fecha": fila.fecha, "flags": flags,
        "texto": texto,
        "html": limpio.html,
        "imagenes": limpio.imagenes,
        "adjuntos": almacen::adjuntos(&c.id, carpeta, uid),
        "message_id": message_id,
        "in_reply_to": en_respuesta,
        "referencias": referencias,
        "aviso": aviso,
    }))
}

pub(super) fn descargar(
    c: &config::Cuenta,
    carpeta: &str,
    uid: i64,
    piezas: &Piezas,
) -> Result<Vec<u8>, Error> {
    let mut imap = conectar_imap(c, piezas)?;
    imap.seleccionar(carpeta).map_err(|e| Error::Http(502, e))?;
    let crudo = imap.mensaje(uid).map_err(|e| Error::Http(502, e))?;
    imap.desconectar();
    if crudo.len() > MAX_MENSAJE {
        return Err(Error::Http(
            413,
            "El mensaje supera el tamaño admitido.".into(),
        ));
    }
    Ok(crudo)
}

pub(super) fn guardar_descargado(
    cuenta: &str,
    carpeta: &str,
    uid: i64,
    crudo: &[u8],
    flags: &str,
) -> Result<(), Error> {
    let contenido = mime::contenido(crudo);
    let extracto: String = contenido
        .texto
        .as_deref()
        .map(mime::sin_html)
        .or_else(|| contenido.html.as_deref().map(mime::sin_html))
        .unwrap_or_default()
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .chars()
        .take(180)
        .collect();
    let adjuntos: Vec<(String, String, Vec<u8>)> = contenido
        .adjuntos
        .into_iter()
        .map(|a| (a.nombre, a.tipo, a.datos))
        .collect();
    almacen::guardar_cuerpo(cuenta, carpeta, uid, crudo, &adjuntos, &extracto, flags)
        .map_err(interno)?;
    Ok(())
}

pub(super) fn marcar(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let c = config::buscar(texto(&v, "cuenta"))
        .ok_or(Error::Http(404, "No existe esa cuenta.".into()))?;
    let carpeta = texto(&v, "carpeta");
    let uid = v["uid"]
        .as_i64()
        .ok_or(Error::Http(400, "Falta el mensaje.".into()))?;
    let fila = almacen::mensaje(&c.id, carpeta, uid)
        .ok_or(Error::Http(404, "No está en la caché.".into()))?;
    let mut flags = fila.flags.clone();
    let mut aviso = String::new();
    let mut pendiente = false;
    let cambiar =
        |flags: &mut String, flag: &str, poner: bool, aviso: &mut String, pendiente: &mut bool| {
            if let Err(e) = imap_marcar(&c, carpeta, uid, flag, poner, piezas) {
                // El cambio vale en local y se anota con su UIDVALIDITY para aplicarlo al reconectar.
                let uidval = almacen::uidvalidez(&c.id, carpeta);
                let datos = json!({ "flag": flag, "poner": poner }).to_string();
                if almacen::encolar_pendiente(&c.id, carpeta, uid, uidval, "marcar", &datos).is_ok()
                {
                    *pendiente = true;
                    *aviso = format!(
                        "Marca guardada en este equipo; se aplicará al reconectar. ({})",
                        e.mensaje()
                    );
                } else {
                    *aviso = format!("Se cambió la marca solo en este equipo: {}", e.mensaje());
                }
            }
            *flags = ajustar_flag(flags, flag, poner);
        };
    if let Some(leido) = v.get("leido").and_then(|x| x.as_bool()) {
        cambiar(&mut flags, "\\Seen", leido, &mut aviso, &mut pendiente);
    }
    if let Some(estrella) = v.get("estrella").and_then(|x| x.as_bool()) {
        cambiar(
            &mut flags,
            "\\Flagged",
            estrella,
            &mut aviso,
            &mut pendiente,
        );
    }
    almacen::fijar_flags(&c.id, carpeta, uid, &flags).map_err(interno)?;
    Ok(json!({ "ok": true, "flags": flags, "aviso": aviso, "pendiente": pendiente }))
}

pub(super) fn ajustar_flag(flags: &str, flag: &str, poner: bool) -> String {
    let mut partes: Vec<&str> = flags.split_whitespace().filter(|f| *f != flag).collect();
    if poner {
        partes.push(flag);
    }
    partes.join(" ")
}

pub(super) fn imap_marcar(
    c: &config::Cuenta,
    carpeta: &str,
    uid: i64,
    flag: &str,
    poner: bool,
    piezas: &Piezas,
) -> Result<(), Error> {
    let mut imap = conectar_imap(c, piezas)?;
    imap.seleccionar(carpeta).map_err(|e| Error::Http(502, e))?;
    imap.marcar(uid, flag, poner)
        .map_err(|e| Error::Http(502, e))?;
    imap.desconectar();
    Ok(())
}

pub(super) fn mover(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let c = config::buscar(texto(&v, "cuenta"))
        .ok_or(Error::Http(404, "No existe esa cuenta.".into()))?;
    let origen = texto(&v, "carpeta").to_string();
    let destino = texto(&v, "destino").trim().to_string();
    let uid = v["uid"]
        .as_i64()
        .ok_or(Error::Http(400, "Falta el mensaje.".into()))?;
    if destino.is_empty() {
        return Err(Error::Http(400, "Falta la carpeta de destino.".into()));
    }
    if origen == destino {
        return Ok(json!({ "ok": true }));
    }
    let uidval = almacen::uidvalidez(&c.id, &origen);
    let datos = json!({ "destino": destino }).to_string();
    match mover_remoto(&c, &origen, uid, &destino, piezas) {
        Ok(()) => {
            almacen::mover_local(&c.id, &origen, uid, &destino).map_err(interno)?;
            Ok(json!({ "ok": true }))
        }
        Err(e) => {
            // Localmente el mensaje ya cambió de carpeta. Si el servidor no responde, se anota con el
            // UIDVALIDITY de origen: al reconectar se reintenta o se descarta si el buzón cambió.
            almacen::mover_local(&c.id, &origen, uid, &destino).map_err(interno)?;
            if almacen::encolar_pendiente(&c.id, &origen, uid, uidval, "mover", &datos).is_ok() {
                Ok(json!({
                    "ok": true, "pendiente": true,
                    "aviso": format!("Movido en este equipo; se aplicará al servidor al reconectar. ({})", e.mensaje()),
                }))
            } else {
                Ok(
                    json!({ "ok": true, "aviso": format!("Movido solo en este equipo: {}", e.mensaje()) }),
                )
            }
        }
    }
}

pub(super) fn mover_remoto(
    c: &config::Cuenta,
    origen: &str,
    uid: i64,
    destino: &str,
    piezas: &Piezas,
) -> Result<(), Error> {
    let mut imap = conectar_imap(c, piezas)?;
    imap.seleccionar(origen).map_err(|e| Error::Http(502, e))?;
    imap.copiar(uid, destino).map_err(|e| Error::Http(502, e))?;
    imap.marcar(uid, "\\Deleted", true)
        .map_err(|e| Error::Http(502, e))?;
    imap.expurgar(uid).map_err(|e| Error::Http(502, e))?;
    imap.desconectar();
    Ok(())
}
