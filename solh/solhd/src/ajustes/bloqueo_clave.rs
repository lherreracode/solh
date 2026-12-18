use super::*;

/// Minutos de inactividad antes de bloquear (0 = nunca). Solo estos valores: `solh-sesion vigia-bloqueo` los lee de `~/.config/solh/bloqueo`.
pub(crate) const MINUTOS_BLOQUEO: [u32; 8] = [0, 1, 2, 5, 10, 15, 30, 60];
pub(crate) const BLOQUEO_PREDETERMINADO: u32 = 10;

/// El bloqueador: `solh-sesion bloquear` (ext-session-lock + PAM), en `SOLH_BIN` o en `/usr/local/bin`.
pub(crate) fn bloqueador() -> std::path::PathBuf {
    std::env::var_os("SOLH_BIN")
        .map_or_else(
            || std::path::PathBuf::from("/usr/local/bin"),
            std::path::PathBuf::from,
        )
        .join("solh-sesion")
}

pub(crate) fn archivo_bloqueo() -> Option<String> {
    crate::entorno::casa_texto().map(|c| format!("{}/.config/solh/bloqueo", c))
}

pub fn minutos_bloqueo() -> u32 {
    archivo_bloqueo()
        .and_then(|a| leer(&a))
        .and_then(|t| t.trim().parse().ok())
        .filter(|m| MINUTOS_BLOQUEO.contains(m))
        .unwrap_or(BLOQUEO_PREDETERMINADO)
}

pub fn bloqueo_estado() -> Value {
    let instalado = bloqueador().exists();
    let motivo = (!instalado).then_some("Falta solh-sesion: sin él no hay bloqueo de la sesión.");
    json!({
        "disponible": instalado, "motivo": motivo, "minutos": minutos_bloqueo(),
        "clave_cambiada": clave_cambiada(), "opciones": MINUTOS_BLOQUEO,
    })
}

/// Lanza `solh-sesion bloquear` (ext-session-lock con PAM: pide la contraseña del usuario). No se confirma el desbloqueo: el bloqueador es quien decide.
pub(crate) fn bloquear(sis: &Sistema) -> Resultado {
    let bloqueador = bloqueador();
    if !bloqueador.exists() {
        return Err(Error::Http(
            503,
            "Falta solh-sesion: sin él no hay bloqueo de la sesión.".into(),
        ));
    }
    let entorno = entorno_grafico().ok_or(Error::Http(
        503,
        "No hay una sesión gráfica (Wayland).".to_string(),
    ))?;
    // El script vive mientras la sesión está bloqueada; `soltar` recoge su fin para no dejar procesos zombi.
    sis.soltar(
        &Orden::nueva(bloqueador.display().to_string())
            .arg("bloquear")
            .envs(entorno),
    )
    .map_err(|e| {
        Error::Http(
            503,
            format!("No se pudo iniciar el bloqueo: {}", e.texto("solh-sesion")),
        )
    })?;
    Ok(json!({"ok": true, "simulado": sis.simulado()}))
}

pub fn fijar_bloqueo(minutos: &str, x: &X) -> Resultado {
    let m: u32 = minutos
        .parse()
        .map_err(|_| Error::Http(400, "Tiempo no válido.".to_string()))?;
    if !MINUTOS_BLOQUEO.contains(&m) {
        return Err(Error::Http(400, "Tiempo no válido.".into()));
    }
    if let Some(a) = archivo_bloqueo() {
        if let Some(dir) = std::path::Path::new(&a).parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(&a, format!("{}\n", m));
    }
    Ok(json!({"ok": true, "simulado": x.simulado()}))
}

// ---------------------------------------------------------------- Contraseña del usuario

pub(crate) fn marca_clave() -> Option<String> {
    crate::entorno::casa_texto().map(|c| format!("{}/.config/solh/clave-cambiada", c))
}

/// La imagen se construye con la contraseña de la construcción (aleatoria o `SOLH_PASSWORD`). La marca solo dice si se cambió desde Ajustes:
/// no se comprueba la contraseña real (probarla ensuciaría el registro de autenticación).
pub fn clave_cambiada() -> bool {
    marca_clave().is_some_and(|m| std::path::Path::new(&m).exists())
}

pub(crate) fn clave_valida(c: &str) -> bool {
    !c.is_empty() && c.chars().count() <= 128 && !c.chars().any(|ch| ch.is_control())
}

/// Cambia la contraseña de quien ejecuta solhd. Se exige la actual (la valida `sudo`, que ya la pide a este usuario);
/// ambas viajan por la entrada estándar del proceso, nunca como argumentos ni en la URL.
pub fn cambiar_clave(cuerpo: &[u8], sis: &Sistema) -> Resultado {
    static UNO_A_LA_VEZ: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let v: serde_json::Value = serde_json::from_slice(cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    let actual = v["actual"].as_str().unwrap_or("");
    let nueva = v["nueva"].as_str().unwrap_or("");
    if !clave_valida(actual) {
        return Err(Error::Http(400, "Escribe la contraseña actual.".into()));
    }
    if !solh_comun::clave::valida(nueva) {
        return Err(Error::Http(400, solh_comun::clave::motivo()));
    }
    if nueva == actual {
        return Err(Error::Http(
            400,
            "La contraseña nueva es igual a la actual.".into(),
        ));
    }
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let usuario = usuario_actual().ok_or(Error::Http(
        500,
        "No se pudo identificar al usuario.".to_string(),
    ))?;
    if usuario.is_empty()
        || !usuario
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(Error::Http(
            500,
            "No se pudo identificar al usuario.".into(),
        ));
    }
    // `-k`: nunca se reutiliza una autorización anterior, así que sudo siempre lee la contraseña actual de la primera línea.
    let orden = Orden::nueva("sudo")
        .args(["-k", "-S", "-p", "", "/usr/sbin/chpasswd"])
        .env("LC_ALL", "C")
        .entrada(format!("{}\n{}:{}\n", actual, usuario, nueva))
        .plazo(Duration::from_secs(15));
    let err = match sis.ejecutar(&orden) {
        Ok(_) => {
            if let Some(m) = marca_clave() {
                if let Some(dir) = std::path::Path::new(&m).parent() {
                    let _ = fs::create_dir_all(dir);
                }
                let _ = fs::write(&m, "1\n");
            }
            return Ok(json!({"ok": true, "simulado": sis.simulado()}));
        }
        Err(Fallo::Vencio) => {
            return Err(Error::Http(
                504,
                "El cambio tardó demasiado y se canceló.".into(),
            ))
        }
        Err(Fallo::NoArranco(e)) => {
            return Err(Error::Http(503, format!("No se pudo ejecutar sudo: {}", e)))
        }
        Err(Fallo::Salio { errores, .. }) => errores,
    };
    let e = err.to_lowercase();
    if e.contains("incorrect password")
        || e.contains("no password was provided")
        || e.contains("try again")
    {
        std::thread::sleep(Duration::from_secs(1)); // frena los intentos repetidos
        return Err(Error::Http(
            403,
            "La contraseña actual no es correcta.".into(),
        ));
    }
    let detalle = err
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("el sistema rechazó el cambio");
    Err(Error::Http(
        500,
        format!("No se pudo cambiar la contraseña: {}", detalle),
    ))
}

// ---------------------------------------------------------------- Pantalla
