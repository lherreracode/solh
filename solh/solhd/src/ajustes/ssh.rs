use super::*;

/// ¿Está encendido el acceso remoto (el servicio o su socket)? Consultarlo no necesita permisos. `activo: null` si no se pudo comprobar.
pub fn ssh_estado(sis: &Sistema) -> Value {
    let orden = Orden::nueva("systemctl")
        .args(["is-active", "ssh.service", "ssh.socket"])
        .env("LC_ALL", "C")
        .plazo(Duration::from_secs(5))
        .si_simula("inactive\ninactive\n");
    let activo = match sis.ejecutar(&orden) {
        Ok(s) => Some(s.lines().any(|l| l.trim() == "active")),
        // 3: ninguna unidad activa; 4: no existen.
        Err(Fallo::Salio {
            codigo: Some(3 | 4),
            ..
        }) => Some(false),
        Err(_) => None,
    };
    json!({"activo": activo, "simulado": sis.simulado()})
}

/// Enciende o apaga SSH. Siempre exige la contraseña (la valida `sudo`), que viaja por la entrada estándar.
pub fn cambiar_ssh(cuerpo: &[u8], sis: &Sistema) -> Resultado {
    static UNO_A_LA_VEZ: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let v: Value = serde_json::from_slice(cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    let activar = v["activar"]
        .as_bool()
        .ok_or(Error::Http(400, "Petición no válida.".to_string()))?;
    let clave = v["clave"].as_str().unwrap_or("");
    if !bloqueo_clave::clave_valida(clave) {
        return Err(Error::Http(400, "Escribe tu contraseña.".into()));
    }
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let accion = if activar { "activar" } else { "apagar" };
    let orden = Orden::nueva("sudo")
        .args([
            "-k",
            "-S",
            "-p",
            "",
            "/usr/local/sbin/solh-admin",
            "ssh",
            accion,
        ])
        .env("LC_ALL", "C")
        .entrada(format!("{clave}\n"))
        .plazo(Duration::from_secs(30));
    let errores = match sis.ejecutar(&orden) {
        Ok(_) => return Ok(json!({"ok": true, "activo": activar, "simulado": sis.simulado()})),
        Err(Fallo::Vencio) => {
            return Err(Error::Http(
                504,
                "El cambio tardó demasiado y se canceló.".into(),
            ))
        }
        Err(Fallo::NoArranco(e)) => {
            return Err(Error::Http(503, format!("No se pudo ejecutar sudo: {e}")))
        }
        Err(Fallo::Salio { errores, .. }) => errores,
    };
    let e = errores.to_lowercase();
    if e.contains("incorrect password")
        || e.contains("no password was provided")
        || e.contains("try again")
    {
        std::thread::sleep(Duration::from_secs(1)); // frena los intentos repetidos
        return Err(Error::Http(403, "La contraseña no es correcta.".into()));
    }
    let detalle = errores
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("el sistema rechazó el cambio");
    Err(Error::Http(
        500,
        format!("No se pudo cambiar SSH: {detalle}"),
    ))
}
