//! Ajustes → Impresoras. Leer el estado (`lpstat`), imprimir una página de prueba (`lp`) y cancelar trabajos propios (`cancel`) no necesita privilegios.
//! Buscar dispositivos, agregar, quitar, elegir la predeterminada y reanudar sí: eso lo hace `sudo -n solh-admin impresora …` (ver `sesion/src/impresoras.rs`),
//! con los mismos validadores de `solh_comun::impresoras` que se aplican aquí antes de llamarlo. `--simular` valida igual y no toca CUPS.
use super::*;
use solh_comun::impresoras as imp;

const PAGINA_PRUEBA: &str = "/usr/share/cups/data/testprint";

/// Una orden de CUPS sin privilegios, con su salida en inglés (la que se sabe leer).
fn cups(
    sis: &Sistema,
    programa: &str,
    args: &[&str],
    plazo: Duration,
    simulada: &str,
) -> Result<String, String> {
    sis.ejecutar(
        &Orden::nueva(programa)
            .args(args)
            .env("LC_ALL", "C")
            .plazo(plazo)
            .si_simula(simulada),
    )
    .map_err(|f| match f {
        Fallo::NoArranco(e) => e,
        f => f.texto(programa),
    })
}

fn lpstat(sis: &Sistema, args: &[&str], simulada: &str) -> Result<String, String> {
    cups(sis, "lpstat", args, Duration::from_secs(10), simulada)
}

fn ayudante(
    sis: &Sistema,
    args: &[&str],
    plazo: Duration,
    simulada: &str,
) -> Result<String, Error> {
    let prog =
        std::env::var("SOLH_AYUDANTE").unwrap_or_else(|_| "/usr/local/sbin/solh-admin".into());
    let orden = Orden::sudo([prog.as_str(), "impresora"])
        .args(args)
        .env("LC_ALL", "C")
        .plazo(plazo)
        .si_simula(simulada);
    sis.ejecutar(&orden).map_err(|f| {
        let e = match f { Fallo::NoArranco(e) => e, f => f.texto("solh-admin") };
        if e.contains("password is required") || e.contains("contraseña") {
            Error::Http(500, "Falta el permiso de administrador para impresoras (/etc/sudoers.d/solh-admin): actualizá la imagen de SOLH.".into())
        } else { Error::Http(500, e) }
    })
}

// Lo que responden lpstat y el ayudante en `--simular`: una Brother USB ya configurada y una HP de red sin configurar.
const COLA_SIMULADA: &str = "Brother_HL-1210W_series";
const LPSTAT_P_SIMULADO: &str = "printer Brother_HL-1210W_series is idle.  enabled since Sat 28 Nov 2026 10:00:00\n\tDescription: Brother HL-1210W series\n";
const LPSTAT_V_SIMULADO: &str =
    "device for Brother_HL-1210W_series: usb://Brother/HL-1210W%20series?serial=SIMULADA\n";
const DISPOSITIVOS_SIMULADOS: &str = r#"[{"uri": "usb://Brother/HL-1210W%20series?serial=SIMULADA", "clase": "direct", "info": "Brother HL-1210W series", "modelo": "Brother HL-1210W series", "driver": "drv:///brlaser.drv/br1200.ppd", "driver_nombre": "Brother HL-1200 series, using brlaser v6"},
 {"uri": "dnssd://HP%20DeskJet%202700._ipp._tcp.local/?uuid=simulada", "clase": "network", "info": "HP DeskJet 2700", "modelo": "HP DeskJet 2700", "driver": "everywhere", "driver_nombre": "Sin driver (IPP Everywhere)"}]"#;

/// Colas creadas, o «no disponible» si falta CUPS o no está en marcha.
fn colas(sis: &Sistema) -> Result<Vec<imp::Cola>, Value> {
    match lpstat(sis, &["-r"], "scheduler is running\n") {
        Err(e) if e.starts_with("Falta") => {
            return Err(json!({"disponible": false, "falta_cups": true,
            "motivo": "falta el servicio de impresión (CUPS). Instalalo desde Ajustes → Drivers: aparece al enchufar una impresora USB."}))
        }
        Ok(t) if !t.contains("not running") => {}
        _ => {
            return Err(no_disponible(
                "el servicio de impresión (CUPS) no está en marcha.",
            ))
        }
    }
    // Sin impresoras `lpstat -p` termina con error («No destinations added»): es una lista vacía.
    let p = lpstat(sis, &["-l", "-p"], LPSTAT_P_SIMULADO).unwrap_or_default();
    let d = lpstat(
        sis,
        &["-d"],
        &format!("system default destination: {COLA_SIMULADA}\n"),
    )
    .unwrap_or_default();
    let v = lpstat(sis, &["-v"], LPSTAT_V_SIMULADO).unwrap_or_default();
    let o = lpstat(sis, &["-o"], "").unwrap_or_default();
    Ok(imp::leer_lpstat(&p, &d, &v, &o))
}

/// ¿Está la impresora de esta URI al alcance? `lpstat` dice «idle» aunque el aparato esté apagado o desenchufado, así que se mira aparte:
/// USB en `/sys/bus/usb` (fabricante, modelo o serie) y red con una conexión TCP corta. `None` si no se puede saber (p. ej. `dnssd:`).
fn conectada(uri: &str) -> Option<bool> {
    let (esquema, resto) = uri.split_once("://")?;
    match esquema {
        "usb" => Some(usb_presente(resto)),
        "ipp" | "ipps" | "http" | "https" | "socket" | "lpd" => {
            let autoridad = resto.split(['/', '?']).next()?;
            let autoridad = autoridad.rsplit('@').next()?;
            let (host, puerto) = match autoridad.rsplit_once(':') {
                Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) && !p.is_empty() => {
                    (h, p.parse().ok()?)
                }
                _ => (
                    autoridad,
                    match esquema {
                        "socket" => 9100,
                        "lpd" => 515,
                        "http" => 80,
                        "https" => 443,
                        _ => 631,
                    },
                ),
            };
            let host = host.trim_matches(['[', ']']);
            let direccion = (host, puerto)
                .to_socket_addrs()
                .ok()
                .and_then(|mut d| d.next());
            Some(direccion.is_some_and(|d| {
                TcpStream::connect_timeout(&d, Duration::from_millis(800)).is_ok()
            }))
        }
        _ => None,
    }
}

fn decodificar_uri(t: &str) -> String {
    let b = t.as_bytes();
    let mut fuera = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&t[i + 1..i + 3], 16) {
                fuera.push(v);
                i += 3;
                continue;
            }
        }
        fuera.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&fuera).to_lowercase()
}

/// `usb://Brother/HL-1210W%20series?serial=XXX`: busca un dispositivo USB conectado con ese fabricante y modelo (o esa serie).
fn usb_presente(resto: &str) -> bool {
    let (ruta, consulta) = resto.split_once('?').unwrap_or((resto, ""));
    let (marca, modelo) = ruta.split_once('/').unwrap_or((ruta, ""));
    let (marca, modelo) = (decodificar_uri(marca), decodificar_uri(modelo));
    let serie = consulta
        .split('&')
        .find_map(|p| p.strip_prefix("serial="))
        .map(decodificar_uri)
        .filter(|s| !s.is_empty());
    let Ok(dir) = fs::read_dir("/sys/bus/usb/devices") else {
        return true;
    };
    let leer = |d: &std::path::Path, f: &str| {
        fs::read_to_string(d.join(f))
            .map(|t| t.trim().to_lowercase())
            .unwrap_or_default()
    };
    dir.flatten().any(|e| {
        let d = e.path();
        let (fab, prod, ser) = (
            leer(&d, "manufacturer"),
            leer(&d, "product"),
            leer(&d, "serial"),
        );
        if prod.is_empty() {
            return false;
        }
        if let Some(s) = &serie {
            if !ser.is_empty() {
                return &ser == s;
            }
        }
        let modelo_ok = modelo.is_empty() || prod.contains(&modelo) || modelo.contains(&prod);
        let marca_ok = marca.is_empty() || fab.contains(&marca) || prod.contains(&marca);
        modelo_ok && marca_ok
    })
}

fn cola_json(c: &imp::Cola, simulada: bool) -> Value {
    let conectada = if simulada { None } else { conectada(&c.uri) };
    json!({"conectada": conectada, "nombre": c.nombre, "descripcion": c.descripcion, "uri": c.uri, "estado": c.estado, "mensaje": c.mensaje, "predeterminada": c.predeterminada,
        "trabajos": c.trabajos, "sin_driver": imp::sin_driver(&c.uri)})
}

pub fn estado(sis: &Sistema) -> Value {
    match colas(sis) {
        Ok(v) => {
            json!({"disponible": true, "simulado": sis.simulado(), "colas": v.iter().map(|c| cola_json(c, sis.simulado())).collect::<Vec<_>>()})
        }
        Err(e) => e,
    }
}

pub fn dispositivos(sis: &Sistema) -> Resultado {
    let actuales = colas(sis).map_err(|e| {
        Error::Http(
            503,
            format!(
                "Impresoras no disponible: {}",
                e["motivo"].as_str().unwrap_or("")
            ),
        )
    })?;
    let t = ayudante(
        sis,
        &["dispositivos"],
        Duration::from_secs(90),
        DISPOSITIVOS_SIMULADOS,
    )?;
    let mut lista: Vec<Value> = serde_json::from_str(t.trim())
        .map_err(|_| Error::Http(500, "El ayudante devolvió una lista ilegible.".into()))?;
    for d in &mut lista {
        let uri = d["uri"].as_str().unwrap_or("").to_string();
        d["configurada"] = json!(actuales.iter().any(|c| c.uri == uri));
        d["sin_driver"] = json!(imp::sin_driver(&uri));
    }
    // Primero las que funcionan sin driver, después las que tienen uno y al final las que no tienen ninguno.
    lista.sort_by_key(|d| {
        (
            !d["sin_driver"].as_bool().unwrap_or(false),
            d["driver"].is_null(),
        )
    });
    Ok(json!({"dispositivos": lista, "simulado": sis.simulado()}))
}

pub fn agregar(uri: &str, driver: &str, descripcion: &str, sis: &Sistema) -> Resultado {
    let descripcion = descripcion.trim();
    if !imp::uri_valida(uri) {
        return Err(Error::Http(400, "Dirección de impresora no válida.".into()));
    }
    if !imp::driver_valido(driver) {
        return Err(Error::Http(
            400,
            "No hay un driver para esta impresora: instalá el de su marca desde Ajustes → Drivers."
                .into(),
        ));
    }
    if !imp::descripcion_valida(descripcion) {
        return Err(Error::Http(
            400,
            "Poné un nombre para la impresora (hasta 127 caracteres).".into(),
        ));
    }
    let existentes: Vec<String> = colas(sis)
        .map_err(|_| Error::Http(503, "El servicio de impresión no está disponible.".into()))?
        .into_iter()
        .map(|c| c.nombre)
        .collect();
    let nombre = imp::nombre_para(descripcion, &existentes);
    // Con «everywhere» CUPS le pregunta sus capacidades a la impresora: puede tardar.
    ayudante(
        sis,
        &["agregar", uri, &nombre, driver, descripcion],
        Duration::from_secs(120),
        "",
    )?;
    Ok(json!({"ok": true, "nombre": nombre, "simulado": sis.simulado()}))
}

pub fn accion(accion: &str, nombre: &str, sis: &Sistema) -> Resultado {
    if !imp::nombre_valido(nombre) {
        return Err(Error::Http(400, "Nombre de impresora no válido.".into()));
    }
    if !matches!(
        accion,
        "quitar" | "predeterminada" | "reanudar" | "prueba" | "cancelar"
    ) {
        return Err(Error::Http(400, "Acción de impresora no válida.".into()));
    }
    match accion {
        "prueba" => {
            if !std::path::Path::new(PAGINA_PRUEBA).is_file() {
                return Err(Error::Http(
                    500,
                    "Falta la página de prueba de CUPS.".into(),
                ));
            }
            cups(
                sis,
                "lp",
                &[
                    "-d",
                    nombre,
                    "-t",
                    "Página de prueba de SOLH",
                    PAGINA_PRUEBA,
                ],
                Duration::from_secs(20),
                "",
            )
            .map_err(|e| Error::Http(500, e))?;
        }
        // Solo cancela los trabajos de este usuario: no hace falta ser administrador.
        "cancelar" => {
            cups(sis, "cancel", &["-a", nombre], Duration::from_secs(10), "")
                .map_err(|e| Error::Http(500, e))?;
        }
        _ => {
            ayudante(sis, &[accion, nombre], Duration::from_secs(30), "")?;
        }
    }
    Ok(json!({"ok": true, "simulado": sis.simulado()}))
}

