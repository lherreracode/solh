use super::*;

/// Servicio de fecha y hora de systemd (`org.freedesktop.timedate1`), por D-Bus. Solo lecturas: los cambios siguen pasando por sudo.
pub(crate) fn timedate<T>(
    f: impl for<'a> FnOnce(
            zbus::Proxy<'a>,
        ) -> std::pin::Pin<
            Box<dyn std::future::Future<Output = zbus::Result<T>> + Send + 'a>,
        > + Send,
) -> Result<T, String> {
    zbus::block_on(async {
        let c = zbus::Connection::system().await?;
        let p = zbus::Proxy::new(
            &c,
            "org.freedesktop.timedate1",
            "/org/freedesktop/timedate1",
            "org.freedesktop.timedate1",
        )
        .await?;
        f(p).await
    })
    .map_err(|e: zbus::Error| format!("No se pudo consultar la hora del sistema: {e}"))
}

pub fn hora() -> Value {
    let (zona, ntp, puede_ntp, sincronizado) = match timedate(|p| {
        Box::pin(async move {
            Ok((
                p.get_property::<String>("Timezone").await?,
                p.get_property::<bool>("NTP").await?,
                p.get_property::<bool>("CanNTP").await?,
                p.get_property::<bool>("NTPSynchronized").await?,
            ))
        })
    }) {
        Ok(v) => v,
        Err(e) => return no_disponible(e),
    };
    let ahora = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    json!({
        "disponible": true, "zona": zona, "ntp": ntp, "puede_ntp": puede_ntp,
        "sincronizado": sincronizado, "ahora_ms": ahora,
    })
}

pub(crate) fn zonas() -> Result<Vec<String>, String> {
    timedate(|p| Box::pin(async move { p.call::<_, _, Vec<String>>("ListTimezones", &()).await }))
}

pub fn lista_zonas() -> Value {
    match zonas() {
        Ok(z) => json!({"disponible": true, "zonas": z}),
        Err(e) => no_disponible(e),
    }
}

pub(crate) fn cambiar_hora(p: &Peticion, sis: &Sistema) -> Resultado {
    let (orden, valor, codigo_error) = match p.ruta.as_str() {
        "/api/ajustes/hora/zona" => {
            let zona = p.param("zona").unwrap_or("");
            let validas = zonas().map_err(|e| Error::Http(503, e))?;
            if !validas.iter().any(|z| z == zona) {
                return Err(Error::Http(400, "Zona horaria desconocida.".into()));
            }
            ("set-timezone", zona.to_owned(), 500)
        }
        "/api/ajustes/hora/ntp" => {
            let activo = if p.param("activo") == Some("1") {
                "true"
            } else {
                "false"
            };
            ("set-ntp", activo.to_owned(), 500)
        }
        "/api/ajustes/hora/fecha" => {
            let fecha = p.param("fecha").unwrap_or("");
            let hora = p.param("hora").unwrap_or("");
            let valor = validar_fecha_hora(fecha, hora).map_err(|e| Error::Http(400, e))?;
            ("set-time", valor, 409)
        }
        _ => return Err(Error::Http(404, "No encontrado".into())),
    };
    sis.ejecutar(&Orden::sudo(["/usr/bin/timedatectl", orden, &valor]))
        .map_err(|e| Error::Http(codigo_error, e.texto("timedatectl")))?;
    Ok(json!({"ok": true, "simulado": sis.simulado()}))
}

/// Valida "AAAA-MM-DD" y "HH:MM[:SS]" y devuelve "AAAA-MM-DD HH:MM:SS".
pub fn validar_fecha_hora(fecha: &str, hora: &str) -> Result<String, String> {
    let nums = |t: &str, sep: char, n: usize| -> Option<Vec<u32>> {
        let p: Vec<&str> = t.split(sep).collect();
        (p.len() == n
            && p.iter()
                .all(|x| !x.is_empty() && x.len() <= 4 && x.bytes().all(|b| b.is_ascii_digit())))
        .then(|| p.iter().map(|x| x.parse().unwrap()).collect())
    };
    let f = nums(fecha, '-', 3).ok_or("Fecha no válida (AAAA-MM-DD).")?;
    let h = nums(hora, ':', 3)
        .or_else(|| {
            nums(hora, ':', 2).map(|mut v| {
                v.push(0);
                v
            })
        })
        .ok_or("Hora no válida (HH:MM).")?;
    let (a, m, d) = (f[0], f[1], f[2]);
    let dias = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (a % 4 == 0 && a % 100 != 0) || a % 400 == 0 => 29,
        2 => 28,
        _ => return Err("Mes no válido.".into()),
    };
    if !(1970..=2100).contains(&a) || d < 1 || d > dias || h[0] > 23 || h[1] > 59 || h[2] > 59 {
        return Err("Fecha u hora fuera de rango.".into());
    }
    Ok(format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        a, m, d, h[0], h[1], h[2]
    ))
}

// ---------------------------------------------------------------- Teclado
