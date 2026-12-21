use super::*;

// ------------------------------------------------------------------ Envío

pub(super) fn enviar(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let c = config::buscar(texto(&v, "cuenta"))
        .ok_or(Error::Http(404, "No existe esa cuenta.".into()))?;
    let armado = armar(&c, &v)?;
    let id = id_nuevo('e');
    almacen::registrar_salida(&id, &c.id, &v, "enviando", "").map_err(interno)?;
    let clave = match clave_cuenta(&c, piezas) {
        Ok(clave) => clave,
        Err(e) => {
            almacen::actualizar_salida(&id, "fallido", e.mensaje(), 0, 0).map_err(interno)?;
            return Err(e);
        }
    };
    entregar(&c, &clave, &id, &v, &armado, 0, piezas)
}

/// Mensaje ya armado y lista de destinatarios. Se reconstruye igual desde la petición nueva que desde
/// la copia guardada en la cola, para que un reintento no pierda adjuntos ni cabeceras de respuesta.
pub(super) struct Armado {
    pub(super) mensaje: Vec<u8>,
    pub(super) todos: Vec<String>,
}

pub(super) fn armar(c: &config::Cuenta, v: &Value) -> Result<Armado, Error> {
    let para = direcciones(texto(v, "para"))?;
    let cc = direcciones(texto(v, "cc"))?;
    let cco = direcciones(texto(v, "cco"))?;
    if para.is_empty() && cc.is_empty() && cco.is_empty() {
        return Err(Error::Http(400, "Escribe al menos un destinatario.".into()));
    }
    let asunto = texto(v, "asunto")
        .replace(['\r', '\n'], " ")
        .chars()
        .take(300)
        .collect::<String>();
    let cuerpo_texto = texto(v, "texto");
    if cuerpo_texto.len() > 5 * 1024 * 1024 {
        return Err(Error::Http(413, "El mensaje es demasiado largo.".into()));
    }
    let mut adjuntos: Vec<(String, String, Vec<u8>)> = Vec::new();
    let mut total = 0usize;
    if let Some(lista) = v["adjuntos"].as_array() {
        if lista.len() > 20 {
            return Err(Error::Http(400, "Se admiten hasta 20 adjuntos.".into()));
        }
        for a in lista {
            let nombre: String = texto(a, "nombre")
                .chars()
                .filter(|c| !c.is_control())
                .take(120)
                .collect();
            let tipo = texto(a, "tipo");
            let datos = STANDARD
                .decode(texto(a, "datos"))
                .map_err(|_| Error::Http(400, format!("El adjunto «{}» está dañado.", nombre)))?;
            total += datos.len();
            if total > MAX_ADJUNTOS_ENVIO {
                return Err(Error::Http(413, "Los adjuntos superan los 20 MB.".into()));
            }
            adjuntos.push((
                if nombre.is_empty() {
                    "adjunto".into()
                } else {
                    nombre
                },
                if tipo.is_empty() || !tipo.contains('/') {
                    "application/octet-stream".into()
                } else {
                    tipo.to_string()
                },
                datos,
            ));
        }
    }
    let mut todos = para.clone();
    todos.extend(cc.iter().cloned());
    todos.extend(cco.iter().cloned());
    let salida = mime::Salida {
        de_nombre: c.nombre.clone(),
        de_email: c.email.clone(),
        para,
        cc,
        asunto,
        texto: cuerpo_texto.to_string(),
        html: v
            .get("html")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        adjuntos,
        en_respuesta_a: cabecera_segura(texto(v, "en_respuesta_a")),
        referencias: cabecera_segura(texto(v, "referencias")),
    };
    Ok(Armado {
        mensaje: mime::construir(&salida),
        todos,
    })
}

pub(super) fn id_nuevo(prefix: char) -> String {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    format!(
        "{}{}",
        prefix,
        b.iter().map(|x| format!("{:02x}", x)).collect::<String>()
    )
}

/// Intenta entregar un mensaje ya registrado y deja constancia del resultado en la cola.
/// `intentos` viene de la cola en los reintentos y de 0 en el envío inmediato.
pub(super) fn entregar(
    c: &config::Cuenta,
    clave: &str,
    id: &str,
    v: &Value,
    armado: &Armado,
    intentos: i64,
    piezas: &Piezas,
) -> Resultado {
    let destino = smtp::Destino {
        host: c.smtp.host.clone(),
        puerto: c.smtp.puerto,
        tls: c.smtp.tls.clone(),
        usuario: usuario(c).to_string(),
        clave: clave.to_string(),
        de_email: c.email.clone(),
        oauth: c.auth == "oauth2",
    };
    match enviar_con_reintentos(
        &destino,
        &armado.mensaje,
        &armado.todos,
        piezas.red.as_ref(),
    ) {
        Ok(()) => {
            let mut aviso = String::new();
            // Copia en Enviados: si falla, el mensaje ya salió y no se reenvía. El estado `enviado`
            // se guarda pase lo que pase aquí, para que la cola no vuelva a mandarlo.
            if let Some(carpeta) = especial(&c.id, "\\Sent") {
                let copiado = conectar_imap(c, piezas).and_then(|mut imap| {
                    let r = imap
                        .anexar(&carpeta, &armado.mensaje, true)
                        .map_err(|e| Error::Http(502, e));
                    imap.desconectar();
                    r
                });
                if copiado.is_err() {
                    aviso = "El mensaje se envió, pero no se pudo copiar en Enviados.".to_string();
                }
            }
            almacen::actualizar_salida(id, "enviado", "", intentos + 1, 0).map_err(interno)?;
            terminar_borrador(v);
            Ok(
                json!({ "ok": true, "estado": "enviado", "id": id, "aviso": aviso, "simulado": piezas.simulado() }),
            )
        }
        Err(e) if e.sin_confirmar() => {
            // Nunca se reintenta automáticamente: el mensaje pudo salir y hay que revisar Enviados.
            almacen::actualizar_salida(id, "sin_confirmar", e.mensaje(), intentos + 1, 0)
                .map_err(interno)?;
            Ok(json!({
                "ok": false, "estado": "sin_confirmar", "id": id,
                "error": format!("{} Revisa Enviados antes de volver a mandarlo.", e.mensaje()),
            }))
        }
        Err(e) => {
            if e.permanente() {
                almacen::actualizar_salida(id, "fallido", e.mensaje(), intentos + 1, 0)
                    .map_err(interno)?;
                Err(Error::Http(502, e.mensaje().to_string()))
            } else {
                // Queda en la cola con espera creciente; la reconexión lo reanuda.
                almacen::actualizar_salida(
                    id,
                    "pendiente",
                    e.mensaje(),
                    intentos + 1,
                    espera_envio(intentos + 1),
                )
                .map_err(interno)?;
                Ok(json!({
                    "ok": false, "estado": "pendiente", "id": id,
                    "error": format!("{} Se guardó en la cola de salida y se reintentará al reconectar.", e.mensaje()),
                }))
            }
        }
    }
}

/// Reintenta solo los fallos anteriores a la aceptación. Un `SinConfirmar` corta la serie: el mensaje
/// pudo haberse entregado y reenviarlo sería duplicarlo.
pub(super) fn enviar_con_reintentos(
    d: &smtp::Destino,
    mensaje: &[u8],
    todos: &[String],
    red: &dyn Servidores,
) -> Result<(), smtp::Fallo> {
    let mut espera = Duration::from_millis(400);
    for intento in 0..3 {
        match red.smtp_enviar(d, mensaje, todos) {
            Ok(()) => return Ok(()),
            Err(e) if e.sin_confirmar() || e.permanente() || intento == 2 => return Err(e),
            Err(_) => std::thread::sleep(espera),
        }
        espera = (espera * 2).min(Duration::from_secs(6));
    }
    unreachable!("la serie de reintentos siempre termina en Ok o Err")
}

/// Drena la cola de salida de una cuenta. Devuelve cuántos mensajes se confirmaron.
pub(super) fn procesar_salida(c: &config::Cuenta, clave: &str, piezas: &Piezas) -> u64 {
    let mut enviados = 0;
    for envio in almacen::salida_pendiente(&c.id) {
        let armado = match armar(c, &envio.datos) {
            Ok(a) => a,
            Err(e) => {
                let _ = almacen::actualizar_salida(
                    &envio.id,
                    "fallido",
                    e.mensaje(),
                    envio.intentos,
                    0,
                );
                continue;
            }
        };
        // El hilo de la cola, el fin de una sincronización y «Reintentar» pueden leer la misma fila: la manda quien la reserva.
        if !matches!(almacen::reservar_salida(&envio.id, "pendiente"), Ok(true)) {
            continue;
        }
        match entregar(
            c,
            clave,
            &envio.id,
            &envio.datos,
            &armado,
            envio.intentos,
            piezas,
        ) {
            Ok(r) if r["estado"] == "enviado" => enviados += 1,
            _ => {}
        }
    }
    enviados
}

/// Hilo de la cola: cada minuto revisa si hay envíos vencidos, con las mismas piezas (reales o de ejemplo) que el resto del servicio.
pub(super) static COLA_INICIADA: AtomicBool = AtomicBool::new(false);

/// ¿Hay trabajo en curso que impida apagar el servicio? Una sincronización sin terminar o envíos esperando en la cola de salida.
pub fn ocupado(estado: &Estado) -> bool {
    estado.sincronizando()
        || config::cuentas()
            .iter()
            .any(|c| almacen::salida_en_espera(&c.id))
}

pub fn iniciar_cola(piezas: Piezas) {
    if COLA_INICIADA.swap(true, Ordering::SeqCst) {
        return;
    }
    // Los envíos a medias del arranque anterior pueden haber salido: exigen revisión, no reenvío.
    if let Err(e) = almacen::revision_interrumpidos() {
        eprintln!("solhd: no se pudo revisar la cola de correo al arrancar ({e})");
    }
    crate::entorno::hilo(move || loop {
        std::thread::sleep(Duration::from_secs(60));
        for c in config::cuentas() {
            if almacen::salida_pendiente(&c.id).is_empty() {
                continue;
            }
            let Ok(clave) = clave_cuenta(&c, &piezas) else {
                continue;
            };
            procesar_salida(&c, &clave, &piezas);
        }
    });
}

pub(super) fn reintentar_salida(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let id = texto(&v, "id");
    if id.is_empty() {
        return Err(Error::Http(400, "Falta el envío.".into()));
    }
    let forzar = v.get("forzar").and_then(|x| x.as_bool()).unwrap_or(false);
    let envio = almacen::envio_reintentable(id)
        .map(|e| (e, false))
        .or_else(|| {
            forzar
                .then(|| almacen::envio_revision(id))
                .flatten()
                .map(|e| (e, true))
        })
        .ok_or(Error::Http(
            409,
            "Ese envío no se puede reenviar automáticamente. Si quedó sin confirmar, revisa Enviados y confírmalo a mano.".to_string(),
        ))?;
    let (envio, en_revision) = envio;
    // La cuenta guardada con el envío manda: rearmar con otra cambiaría la identidad del remitente.
    let id_cuenta = texto(&envio.datos, "cuenta");
    let id_cuenta = if id_cuenta.is_empty() {
        texto(&v, "cuenta")
    } else {
        id_cuenta
    };
    let c = if id_cuenta.is_empty() {
        config::cuentas().into_iter().next()
    } else {
        config::buscar(id_cuenta)
    }
    .ok_or(Error::Http(404, "No existe esa cuenta.".into()))?;
    let armado = armar(&c, &envio.datos)?;
    let clave = clave_cuenta(&c, piezas)?;
    // Se reserva al final, cuando ya nada puede fallar antes del envío.
    let desde: &[&str] = if en_revision {
        &["sin_confirmar"]
    } else {
        &["pendiente", "fallido"]
    };
    let mut reservado = false;
    for estado in desde {
        reservado = reservado || almacen::reservar_salida(id, estado).map_err(interno)?;
    }
    if !reservado {
        return Err(Error::Http(409, "Ese envío ya se está mandando.".into()));
    }
    entregar(
        &c,
        &clave,
        id,
        &envio.datos,
        &armado,
        envio.intentos,
        piezas,
    )
}

pub(super) fn descartar_salida(p: &Peticion) -> Resultado {
    let v = cuerpo(p)?;
    let id = texto(&v, "id");
    if id.is_empty() {
        return Err(Error::Http(400, "Falta el envío.".into()));
    }
    almacen::borrar_salida(id).map_err(interno)?;
    Ok(json!({ "ok": true }))
}

pub(super) fn terminar_borrador(v: &Value) {
    let id = texto(v, "borrador");
    if !id.is_empty() {
        let _ = almacen::borrar_borrador(id);
    }
}

pub(super) fn direcciones(valor: &str) -> Result<Vec<String>, Error> {
    let mut salida = Vec::new();
    for trozo in valor.split([',', ';']) {
        let t = trozo.trim();
        if t.is_empty() {
            continue;
        }
        let email = mime::direccion(t);
        if !config::email_valido(&email) {
            return Err(Error::Http(
                400,
                format!(
                    "La dirección «{}» no es válida.",
                    t.chars().take(80).collect::<String>()
                ),
            ));
        }
        salida.push(t.chars().take(200).collect());
    }
    if salida.len() > 100 {
        return Err(Error::Http(400, "Demasiados destinatarios.".into()));
    }
    Ok(salida)
}

pub(super) fn cabecera_segura(valor: &str) -> Option<String> {
    let v = valor.replace(['\r', '\n'], "").trim().to_string();
    if v.is_empty() {
        None
    } else {
        Some(v.chars().take(500).collect())
    }
}

pub(super) fn guardar_borrador(p: &Peticion) -> Resultado {
    let v = cuerpo(p)?;
    let cuenta = {
        let c = texto(&v, "cuenta");
        if c.is_empty() {
            cuenta_id(p)?
        } else {
            c.to_string()
        }
    };
    let id = v
        .get("id")
        .and_then(|x| x.as_str())
        .filter(|x| !x.is_empty());
    let id = almacen::guardar_borrador(id, &cuenta, &v).map_err(interno)?;
    Ok(json!({ "ok": true, "id": id }))
}
