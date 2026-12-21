use super::*;
use solh_complemento::ordenes::Orden;

pub(super) fn importar_thunderbird(p: &Peticion, piezas: &Piezas) -> Resultado {
    let peticion = cuerpo(p)?;
    let ruta = fs::canonicalize(texto(&peticion, "ruta"))
        .map_err(|_| Error::de(404, "No se encontró el respaldo de Thunderbird."))?;
    if !crate::rutas::escribible(&ruta) {
        return Err(Error::de(
            403,
            "El respaldo debe estar en tu carpeta personal o en una unidad montada de tu usuario.",
        ));
    }
    let orden = Orden::nueva("/usr/bin/python3")
        .args(["-I", "-c", include_str!("thunderbird.py")])
        .arg(
            ruta.to_str()
                .ok_or_else(|| Error::de(400, "La ruta del respaldo no es válida."))?,
        );
    let salida = piezas
        .ordenes
        .ejecutar(&orden)
        .map_err(|_| Error::de(400, "No se pudo leer el respaldo de Thunderbird."))?;
    let copia: Value = serde_json::from_str(&salida)
        .map_err(|_| Error::de(400, "No se pudo interpretar el respaldo de Thunderbird."))?;
    if let Some(error) = copia["error"].as_str() {
        return Err(Error::de(400, error));
    }
    let cuentas = copia["cuentas"]
        .as_array()
        .ok_or_else(|| Error::de(400, "El respaldo no contiene una configuración válida."))?;
    let mut omitidas = copia["omitidas"].as_array().cloned().unwrap_or_default();
    let contactos = copia["contactos"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|t| config::email_valido(texto(t, "email")))
        .collect::<Vec<_>>();

    let _importacion = bloquear(&piezas.estado.importacion);
    let mut existentes = config::cuentas();
    // SOLH Correo no habla POP3: antes de pasar esas cuentas a IMAP se le pregunta a la persona, porque
    // IMAP deja los mensajes en el servidor y POP3 de Thunderbird quizá los borra al bajarlos.
    let a_imap = match texto(&peticion, "pop3") {
        "imap" => Some(true),
        "omitir" => Some(false),
        _ => None,
    };
    let pop3: Vec<&str> = cuentas
        .iter()
        .filter(|c| c["pop3"] == true)
        .map(|c| texto(c, "email"))
        .filter(|e| !existentes.iter().any(|x| x.email.eq_ignore_ascii_case(e)))
        .collect();
    if a_imap.is_none() && !pop3.is_empty() {
        return Ok(json!({"pregunta": "pop3", "cuentas": pop3}));
    }
    let mut nuevas = Vec::new();
    let mut oauth = 0;
    let mut oauth_pendientes = Vec::new();
    let mut secretos = 0;
    for datos in cuentas {
        let email = texto(datos, "email");
        if existentes
            .iter()
            .chain(nuevas.iter())
            .any(|c| c.email.eq_ignore_ascii_case(email))
        {
            omitidas.push(json!({"email": email, "motivo": "ya existe en SOLH Correo"}));
            continue;
        }
        if datos["pop3"] == true && a_imap != Some(true) {
            omitidas.push(json!({"email": email, "motivo": "POP3: se deja en Thunderbird"}));
            continue;
        }
        let smtp = texto(datos, "usuario_smtp");
        if !smtp.is_empty() && !smtp.eq_ignore_ascii_case(texto(datos, "usuario")) {
            omitidas
                .push(json!({"email": email, "motivo": "usa usuarios distintos para IMAP y SMTP"}));
            continue;
        }
        let mut datos = datos.clone();
        if datos["oauth_pendiente"] == true {
            datos["auth"] = json!("oauth2");
            // Las direcciones de Microsoft son públicas; falta solo el identificador de aplicación propio.
            let host = texto(&datos["imap"], "host").to_ascii_lowercase();
            if host == "outlook.office365.com" {
                datos["oauth"] = json!({
                    "nombre": "Microsoft",
                    "autorizar": "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
                    "token": "https://login.microsoftonline.com/common/oauth2/v2.0/token",
                    "alcances": "offline_access https://outlook.office.com/IMAP.AccessAsUser.All https://outlook.office.com/SMTP.Send",
                });
            } else if host == "imap.gmail.com" {
                datos["oauth"] = json!({
                    "nombre": "Google",
                    "autorizar": "https://accounts.google.com/o/oauth2/v2/auth",
                    "token": "https://oauth2.googleapis.com/token",
                    "alcances": "https://mail.google.com/",
                });
            }
        }
        let (mut cuenta, clave) = match leer_cuenta(&datos) {
            Ok(cuenta) => cuenta,
            Err(Error::Http(_, motivo)) => {
                omitidas.push(json!({"email": email, "motivo": motivo}));
                continue;
            }
        };
        cuenta.creada = ahora();
        if !clave.is_empty() {
            cuenta.secreto = config::cifrar(&clave).map_err(interno)?;
            secretos += 1;
        }
        if cuenta.auth == "oauth2" {
            oauth += 1;
            oauth_pendientes.push(cuenta.email.clone());
        }
        nuevas.push(cuenta);
    }

    let importadas = nuevas.len();
    if importadas > 0 {
        existentes.extend(nuevas);
        config::guardar_lista(&existentes).map_err(interno)?;
    }
    let mut guardados = 0;
    for contacto in contactos {
        if contactos::buscar_email(texto(contacto, "email")).is_none() {
            contactos::guardar(contacto).map_err(interno)?;
            guardados += 1;
        }
    }
    Ok(
        json!({"ok": true, "cuentas": importadas, "contactos": guardados, "oauth": oauth, "oauth_pendientes": oauth_pendientes, "secretos": secretos, "omitidas": omitidas}),
    )
}
