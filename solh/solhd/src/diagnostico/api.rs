//! Rutas de la API: el informe estructurado y la prueba de persistencia.
use super::*;

pub(super) fn nombre_estado(e: Estado) -> &'static str {
    match e {
        Estado::Ok => "ok",
        Estado::Aviso => "aviso",
        Estado::Fallo => "falla",
        Estado::Info => "info",
    }
}

/// El informe completo del equipo, estructurado para la interfaz y como texto. Con `guardar`, también lo deja en la carpeta personal.
pub fn informe_json(guardar: bool, sis: &Sistema) -> Value {
    let s = informe(&Entorno::real(), registro_kernel(sis), sis);
    let fecha = crate::ajustes::fecha_iso_local();
    let texto = format!("Diagnóstico de SOLH en USB — {fecha}\n{}", a_texto(&s));
    let contar = |e: Estado| {
        s.iter()
            .flat_map(|x| &x.items)
            .filter(|i| i.estado == e)
            .count()
    };
    let ruta = if guardar {
        let home = crate::entorno::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let d = home.join(format!(
            "diagnostico-usb-{}.txt",
            fecha.replace([':', ' ', 'T'], "-")
        ));
        fs::write(&d, &texto).ok().map(|_| d.display().to_string())
    } else {
        None
    };
    json!({
        "fecha": fecha, "texto": texto, "ruta": ruta,
        "fallas": contar(Estado::Fallo), "avisos": contar(Estado::Aviso), "correctos": contar(Estado::Ok),
        "secciones": s.iter().map(|x| json!({ "titulo": x.titulo, "items": x.items.iter().map(|i| json!({ "estado": nombre_estado(i.estado), "texto": i.texto })).collect::<Vec<_>>() })).collect::<Vec<_>>(),
    })
}

pub(super) fn nombre_de_paquete_valido(p: &str) -> bool {
    (2..=60).contains(&p.len())
        && p.bytes()
            .next()
            .is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && p.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'+' | b'.' | b'-')
        })
}

/// `GET /api/diagnostico` (informe, que además se guarda) y `POST /api/diagnostico/persistencia` con `{"accion":"iniciar"|"verificar","paquete":"…","reiniciar":bool}`.
pub(crate) fn rutas(p: &crate::http::Peticion, sis: &Sistema) -> Option<crate::http::Respuesta> {
    match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/diagnostico") => Some(crate::respuesta_valor(Ok(informe_json(true, sis)))),
        ("POST", "/api/diagnostico/persistencia") => {
            Some(crate::respuesta_valor(persistencia_api(p, sis)))
        }
        _ => None,
    }
}

pub(super) fn persistencia_api(p: &crate::http::Peticion, sis: &Sistema) -> Resultado {
    let cuerpo: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    let mut args = vec![cuerpo["accion"]
        .as_str()
        .ok_or(Error::Http(400, "Falta la acción.".to_string()))?
        .to_string()];
    if args[0] == "iniciar" {
        if let Some(paq) = cuerpo["paquete"].as_str().filter(|x| !x.is_empty()) {
            if !nombre_de_paquete_valido(paq) {
                return Err(Error::Http(
                    400,
                    "El nombre del paquete no es válido (minúsculas, números, + . -).".into(),
                ));
            }
            args.push(paq.to_string());
        }
        if cuerpo["reiniciar"].as_bool() == Some(true) {
            args.push("--reiniciar".into());
        }
    }
    let home = crate::entorno::var_os("HOME")
        .map(PathBuf::from)
        .ok_or(Error::Http(500, "No hay carpeta personal.".to_string()))?;
    match persistencia(&args, &home, &Entorno::real(), &|p| {
        paquete_instalado(p, sis)
    }) {
        Ok((texto, ok)) => Ok(json!({ "texto": texto, "ok": ok })),
        Err(m) => Err(Error::Http(409, m)),
    }
}
