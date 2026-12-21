use super::*;

// ------------------------------------------------------------------ Cuentas

pub fn estado(piezas: &Piezas) -> Resultado {
    let cuentas = config::cuentas();
    let lista: Vec<Value> = cuentas
        .iter()
        .map(|c| {
            let mut publica = c.publica();
            // La interfaz necesita saber si el token hay que pedir de nuevo sin descifrarlo ni contactar
            // al proveedor: basta con la fecha de caducidad guardada.
            let caducada = c.auth == "oauth2"
                && (c.oauth_datos.is_empty() || c.token_caduca <= ahora() + 60_000);
            publica["token_caducado"] = json!(caducada);
            // Contadores por cuenta para los distintivos del selector; el total se calcula aparte.
            publica["sin_leer"] = json!(almacen::sin_leer(&c.id));
            publica["atencion"] = json!(almacen::atencion(&c.id));
            publica
        })
        .collect();
    let sincronizando = piezas.estado.sincronizando();
    Ok(json!({
        "configurada": !lista.is_empty(),
        "cuentas": lista,
        "sin_leer": almacen::sin_leer_total(),
        "sincronizando": sincronizando,
        "atencion": almacen::atencion_total(),
    }))
}

pub(super) fn leer_cuenta(v: &Value) -> Result<(config::Cuenta, String), Error> {
    let servidor = |k: &str, puerto: u16| config::Servidor {
        host: texto(&v[k], "host").trim().to_string(),
        puerto: v[k]["puerto"]
            .as_u64()
            .and_then(|p| u16::try_from(p).ok())
            .unwrap_or(puerto),
        tls: {
            let t = texto(&v[k], "tls");
            if t.is_empty() {
                "implicito".to_string()
            } else {
                t.to_string()
            }
        },
    };
    let email = texto(v, "email").trim().to_string();
    let usuario = {
        let u = texto(v, "usuario").trim();
        if u.is_empty() {
            email.clone()
        } else {
            u.to_string()
        }
    };
    if !config::email_valido(&email) {
        return Err(Error::Http(
            400,
            "Escribe una dirección de correo válida.".into(),
        ));
    }
    if usuario.is_empty() || usuario.len() > 200 || usuario.chars().any(|c| c.is_control()) {
        return Err(Error::Http(400, "El usuario no es válido.".into()));
    }
    let auth = if v["auth"].as_str() == Some("oauth2") {
        "oauth2"
    } else {
        "password"
    };
    // Editar una cuenta (por ejemplo para cambiar la contraseña) no debe borrar sus firmas. Si el
    // formulario trae solo el texto de la firma, se convierte en la primera de la lista.
    let anterior = config::buscar(texto(v, "id"));
    let mut firmas: Vec<config::Firma> = v["firmas"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|f| config::Firma {
                    id: f["id"].as_str().unwrap_or("").to_string(),
                    nombre: f["nombre"].as_str().unwrap_or("Firma").to_string(),
                    texto: f["texto"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .take(4000)
                        .collect(),
                    html: f["html"].as_str().unwrap_or("").to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    if firmas.is_empty() {
        firmas = anterior
            .as_ref()
            .map(|c| c.firmas.clone())
            .unwrap_or_default();
    }
    let firma_texto: String = texto(v, "firma").chars().take(2000).collect();
    if firmas.is_empty() && !firma_texto.is_empty() {
        firmas.push(config::Firma {
            id: "principal".into(),
            nombre: "Por defecto".into(),
            texto: firma_texto.clone(),
            html: String::new(),
        });
    }
    let firma_activa = {
        let pedida = texto(v, "firma_activa");
        if firmas.iter().any(|f| f.id == pedida) {
            pedida.to_string()
        } else {
            anterior
                .as_ref()
                .map(|c| c.firma_activa.clone())
                .filter(|id| firmas.iter().any(|f| f.id == *id))
                .unwrap_or_else(|| firmas.first().map(|f| f.id.clone()).unwrap_or_default())
        }
    };
    let firma = firmas
        .iter()
        .find(|f| f.id == firma_activa)
        .map(|f| f.texto.clone())
        .unwrap_or(firma_texto);
    let c = config::Cuenta {
        id: if texto(v, "id").is_empty() {
            config::id_nuevo()
        } else {
            texto(v, "id").to_string()
        },
        nombre: texto(v, "nombre").trim().chars().take(80).collect(),
        email,
        imap: servidor("imap", 993),
        smtp: servidor("smtp", 465),
        usuario,
        secreto: String::new(),
        firma,
        firmas,
        firma_activa,
        creada: 0,
        auth: auth.to_string(),
        oauth: oauth_de(v),
        oauth_datos: String::new(),
        token_caduca: 0,
    };
    config::servidor_valido(&c.imap).map_err(|e| Error::Http(400, format!("IMAP: {}", e)))?;
    config::servidor_valido(&c.smtp).map_err(|e| Error::Http(400, format!("SMTP: {}", e)))?;
    if auth == "oauth2" {
        let proveedor = proveedor_de(&c);
        let url = |s: &str| s.starts_with("https://") && !s.contains(char::is_whitespace);
        // El identificador de aplicación puede faltar (cuenta importada): se pide al reautorizar.
        let invalida = (!proveedor.autorizar.is_empty() && !url(&proveedor.autorizar))
            || (!proveedor.token.is_empty() && !url(&proveedor.token));
        if invalida {
            return Err(Error::Http(
                400,
                "Las direcciones OAuth del proveedor deben ser HTTPS.".into(),
            ));
        }
    }
    if c.imap.puerto == c.smtp.puerto && c.imap.host == c.smtp.host {
        return Err(Error::Http(
            400,
            "IMAP y SMTP no pueden usar el mismo servidor y puerto.".into(),
        ));
    }
    let clave = texto(v, "clave").to_string();
    let guardar = v
        .get("guardar_clave")
        .and_then(|x| x.as_bool())
        .unwrap_or(true);
    Ok((c, if guardar { clave } else { String::new() }))
}

pub(super) fn guardar_cuenta(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let (mut c, clave) = leer_cuenta(&v)?;
    let previa = config::buscar(&c.id);
    if let Some(anterior) = &previa {
        c.creada = anterior.creada;
        c.secreto = anterior.secreto.clone();
        // Editar servidores o firma no debe desautorizar la cuenta: los tokens se conservan.
        c.oauth_datos = anterior.oauth_datos.clone();
        c.token_caduca = anterior.token_caduca;
    }
    if c.creada == 0 {
        c.creada = ahora();
    }
    let guardar = v
        .get("guardar_clave")
        .and_then(|x| x.as_bool())
        .unwrap_or(true);
    if guardar && !clave.is_empty() {
        c.secreto = config::cifrar(&clave).map_err(interno)?;
        piezas.estado.olvidar_clave(&c.id);
    } else if !clave.is_empty() {
        piezas.estado.recordar_clave(&c.id, &clave);
        c.secreto.clear();
    }
    if !clave.is_empty() {
        piezas.estado.recordar_clave(&c.id, &clave);
    }
    let id = c.id.clone();
    config::guardar(&c).map_err(interno)?;
    Ok(json!({ "ok": true, "id": id, "cuenta": c.publica() }))
}

pub(super) fn borrar_cuenta(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let id = {
        let i = texto(&v, "id");
        if i.is_empty() {
            cuenta_id(p)?
        } else {
            i.to_string()
        }
    };
    config::borrar(&id).map_err(interno)?;
    almacen::olvidar_cuenta(&id).map_err(interno)?;
    piezas.estado.olvidar_clave(&id);
    Ok(json!({ "ok": true }))
}

/// Credencial para «probar conexión». En OAuth se toman los tokens de la cuenta ya guardada: el formulario
/// no los devuelve por seguridad. En contraseña se usa la escrita, la guardada o la recordada en memoria.
pub(super) fn credencial_prueba(
    c: &config::Cuenta,
    v: &Value,
    piezas: &Piezas,
) -> Result<String, Error> {
    if c.auth == "oauth2" {
        let mut completo = c.clone();
        if let Some(guardada) = config::buscar(&c.id) {
            completo.oauth_datos = guardada.oauth_datos;
            completo.token_caduca = guardada.token_caduca;
        }
        return clave_cuenta(&completo, piezas);
    }
    let escrita = texto(v, "clave");
    if !escrita.is_empty() {
        return Ok(escrita.to_string());
    }
    if let Some(guardada) = config::buscar(&c.id).filter(|x| !x.secreto.is_empty()) {
        return config::descifrar(&guardada.secreto).map_err(interno);
    }
    piezas.estado.clave_recordada(&c.id).ok_or(Error::Http(
        400,
        "Escribe la contraseña para probar la cuenta.".into(),
    ))
}

pub(super) fn probar(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let (c, _) = leer_cuenta(&v)?;
    let clave = credencial_prueba(&c, &v, piezas)?;
    let mut imap = piezas
        .red
        .imap(&c.imap.host, c.imap.puerto, &c.imap.tls)
        .map_err(|e| Error::Http(502, e))?;
    autenticar_imap(&c, imap.as_mut(), &clave)?;
    let carpetas = imap.carpetas().map_err(|e| Error::Http(502, e))?;
    let _ = imap.seleccionar("INBOX");
    imap.desconectar();
    let destino = smtp::Destino {
        host: c.smtp.host.clone(),
        puerto: c.smtp.puerto,
        tls: c.smtp.tls.clone(),
        usuario: usuario(&c).to_string(),
        clave: clave.clone(),
        de_email: c.email.clone(),
        oauth: c.auth == "oauth2",
    };
    piezas.red.smtp_verificar(&destino).map_err(|e| {
        Error::Http(
            502,
            format!("IMAP respondió bien, pero SMTP: {}", e.mensaje()),
        )
    })?;
    let nombres: Vec<&str> = carpetas
        .iter()
        .map(|(n, _, _)| n.as_str())
        .take(200)
        .collect();
    Ok(
        json!({ "ok": true, "imap": true, "smtp": true, "carpetas": nombres, "simulado": piezas.simulado() }),
    )
}

// ------------------------------------------------------------------ OAuth

/// `host` viene de la petición, que `main.rs` ya limitó a loopback. La URI de retorno debe ser exactamente
/// la misma en la autorización y en el canje del código.
pub(super) fn retorno_oauth(p: &Peticion) -> &str {
    match p.cabecera("host") {
        Some(h) if h.starts_with("127.0.0.1:") || h.starts_with("localhost:") => h,
        _ => "127.0.0.1:7878",
    }
}

pub(super) fn oauth_iniciar(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let id = texto(&v, "cuenta");
    let mut c =
        config::buscar(id).ok_or(Error::Http(404, "No existe esa cuenta de correo.".into()))?;
    if c.auth != "oauth2" {
        return Err(Error::Http(
            400,
            "Esta cuenta no usa OAuth. Cámbiala a «OAuth 2» en su configuración.".into(),
        ));
    }
    // Se permite actualizar el proveedor al iniciar para no obligar a guardar la cuenta antes.
    if !v["oauth"].is_null() {
        c.oauth = oauth_de(&v);
    }
    if c.oauth.cliente.is_empty() {
        return Err(Error::Http(400, "Falta el identificador de aplicación del proveedor. Regístralo en «Configurar cuenta» (OAuth 2) y vuelve a reautorizar.".into()));
    }
    let mut datos = if c.oauth_datos.is_empty() {
        json!({})
    } else {
        config::descifrar_datos(&c.oauth_datos).map_err(interno)?
    };
    let secreto = texto(&v, "secreto");
    if !secreto.is_empty() {
        datos["secreto"] = json!(secreto);
        c.oauth_datos = config::cifrar_datos(&datos).map_err(interno)?;
    }
    config::guardar(&c).map_err(interno)?;
    let secreto = datos["secreto"].as_str().unwrap_or("").to_string();
    let mut r = oauth::iniciar(
        &c.id,
        proveedor_de(&c),
        secreto,
        retorno_oauth(p),
        &piezas.estado.oauth,
    )
    .map_err(|e| Error::Http(400, e))?;
    // Con el proveedor de ejemplo, la dirección de autorización es el propio callback local (cierra el flujo con un código de demostración).
    let (url, estado) = (
        oauth::con_sugerencia(texto(&r, "url"), &c.email),
        texto(&r, "estado").to_string(),
    );
    r["url"] = json!(piezas.red.url_autorizacion(url, retorno_oauth(p), &estado));
    r["simulado"] = json!(piezas.simulado());
    Ok(r)
}

/// El navegador vuelve aquí sin token de sesión: el `state` aleatorio es la única prueba de que la
/// respuesta pertenece a un flujo iniciado en este equipo. `main.rs` exime esta ruta del token.
pub(super) fn oauth_callback(p: &Peticion, piezas: &Piezas) -> Resultado {
    let estado = p.param("state").unwrap_or("");
    let r = oauth::callback(
        estado,
        p.param("code"),
        p.param("error"),
        piezas.red.as_ref(),
        &piezas.estado.oauth,
    )
    .map_err(|e| Error::Http(400, e))?;
    let id = texto(&r, "cuenta");
    let mut c = config::buscar(id).ok_or(Error::Http(
        404,
        "La cuenta ya no existe en este equipo.".into(),
    ))?;
    let anteriores = if c.oauth_datos.is_empty() {
        json!({})
    } else {
        config::descifrar_datos(&c.oauth_datos).map_err(interno)?
    };
    let secret = anteriores["secreto"].as_str().unwrap_or("").to_string();
    let refresco = {
        let nuevo = texto(&r["tokens"], "refresh");
        if nuevo.is_empty() {
            texto(&anteriores, "refresh").to_string()
        } else {
            nuevo.to_string()
        }
    };
    let datos = json!({
        "secreto": secret,
        "access": texto(&r["tokens"], "access"),
        "refresh": refresco,
        "caduca": r["tokens"]["caduca"].as_i64().unwrap_or_else(ahora),
    });
    c.oauth_datos = config::cifrar_datos(&datos).map_err(interno)?;
    c.token_caduca = datos["caduca"].as_i64().unwrap_or(0);
    config::guardar(&c).map_err(interno)?;
    Ok(json!({
        "ok": true,
        "mensaje": "Cuenta autorizada. Ya puedes cerrar esta pestaña y volver a SOLH.",
        "cuenta": c.publica(),
    }))
}
