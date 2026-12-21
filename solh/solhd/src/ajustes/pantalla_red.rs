use super::*;

/// Modos de una salida agrupados por tamaño (en el orden en que el servidor los declara), con sus frecuencias como texto («59.88»).
pub fn agrupar_modos(modos: &[solh_comun::pantalla::Modo]) -> Vec<(u32, u32, Vec<String>)> {
    let mut grupos: Vec<(u32, u32, Vec<String>)> = Vec::new();
    for m in modos {
        let f = m.frecuencia_texto();
        match grupos
            .iter_mut()
            .find(|(w, h, _)| *w == m.ancho && *h == m.alto)
        {
            Some((_, _, fs)) => {
                if !fs.contains(&f) {
                    fs.push(f)
                }
            }
            None => grupos.push((m.ancho, m.alto, vec![f])),
        }
    }
    grupos
}

pub(crate) fn brillo(b: &Brillo) -> Value {
    b.nivel().map_or(
        Value::Null,
        |n| json!({"porcentaje": n.actual * 100 / n.maximo, "modificable": n.modificable}),
    )
}

pub fn pantalla(x: &X, b: &Brillo, sis: &Sistema) -> Value {
    let salidas = match x.salidas() {
        Ok(s) => s,
        // El brillo sale de /sys/class/backlight: no depende del compositor, así que se informa aunque falle la consulta de pantallas.
        Err(e) => return json!({"disponible": false, "motivo": e.to_string(), "brillo": brillo(b)}),
    };
    let desconectadas: Vec<String> = salidas
        .iter()
        .filter(|o| !o.conectada)
        .map(|o| o.nombre.clone())
        .collect();
    let salidas: Vec<_> = salidas.into_iter().filter(|o| o.conectada).map(|o| {
        let actual = o.actual.as_ref().map(|m| json!({
            "ancho": m.ancho, "alto": m.alto, "frecuencia": m.frecuencia_texto(),
        }));
        let modos: Vec<_> = agrupar_modos(&o.modos).into_iter().map(|(ancho, alto, frecuencias)| json!({
            "ancho": ancho, "alto": alto, "frecuencias": frecuencias,
        })).collect();
        let monitor = o.edid.as_ref().map(|e| json!({
            "fabricante": e.fabricante, "modelo": e.modelo, "serie": e.serie, "anio": e.anio, "pulgadas": e.diagonal_pulgadas,
        }));
        json!({"nombre": o.nombre, "rotacion": o.rotacion, "actual": actual, "modos": modos, "monitor": monitor, "mm": [o.mm.0, o.mm.1], "tarjeta": tarjeta_de(&o.nombre, sis)})
    }).collect();
    json!({"disponible": true, "brillo": brillo(b), "salidas": salidas, "desconectadas": desconectadas, "simulado": x.simulado()})
}

pub fn fijar_pantalla(
    salida: &str,
    ancho: u32,
    alto: u32,
    frecuencia: &str,
    rotacion: &str,
    x: &X,
) -> Resultado {
    if !["normal", "left", "right", "inverted"].contains(&rotacion) {
        return Err(Error::Http(400, "Rotación no válida.".into()));
    }
    let salidas = x.salidas().map_err(|e| Error::Http(503, e.to_string()))?;
    // Solo se aceptan combinaciones que la pantalla declara: nunca se pasa texto libre al servidor.
    let s_ok = salidas
        .iter()
        .find(|o| o.conectada && o.nombre == salida)
        .ok_or(Error::Http(
            400,
            "Esa pantalla no está conectada.".to_string(),
        ))?;
    let modo = s_ok
        .modos
        .iter()
        .find(|m| m.ancho == ancho && m.alto == alto && m.frecuencia_texto() == frecuencia)
        .ok_or(Error::Http(
            400,
            "La pantalla no admite esa resolución o frecuencia.".to_string(),
        ))?;
    x.fijar_modo(salida, modo.id, rotacion)
        .map_err(|e| Error::Http(500, e.to_string()))?;
    Ok(json!({"ok": true, "simulado": x.simulado()}))
}

pub fn fijar_brillo(porcentaje: u32, b: &Brillo) -> Resultado {
    if porcentaje > 100 {
        return Err(Error::Http(400, "El brillo va de 0 a 100.".into()));
    }
    let n = b.nivel().ok_or(Error::Http(
        503,
        "Esta pantalla no tiene brillo ajustable.".to_string(),
    ))?;
    // Nunca se apaga del todo: un 0 % puede dejar la pantalla inutilizable.
    let valor = ((porcentaje.max(5) as u64) * n.maximo / 100).max(1);
    b.fijar(valor)
        .map_err(|e| Error::Http(403, format!("Sin permiso para cambiar el brillo: {}", e)))?;
    Ok(json!({"ok": true, "simulado": b.simulado()}))
}

// ---------------------------------------------------------------- Red

pub fn hex_a_ip(h: &str) -> Option<String> {
    let n = u32::from_str_radix(h, 16).ok()?;
    let b = n.to_le_bytes();
    Some(format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]))
}

pub(crate) fn puerta_enlace(interfaz: &str) -> Option<String> {
    leer("/proc/net/route")?.lines().skip(1).find_map(|l| {
        let c: Vec<&str> = l.split_whitespace().collect();
        (c.len() > 2 && c[0] == interfaz && c[1] == "00000000")
            .then(|| hex_a_ip(c[2]))
            .flatten()
    })
}

pub(crate) fn servidores_dns() -> Vec<String> {
    let t = leer("/run/systemd/resolve/resolv.conf")
        .or_else(|| leer("/etc/resolv.conf"))
        .unwrap_or_default();
    t.lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix("nameserver ")
                .map(|x| x.trim().to_string())
        })
        .collect()
}

/// Direcciones IPv4 de una interfaz, como «10.0.2.15/24» (lo que mostraba `ip -4 -o addr`).
pub fn ipv4_de(interfaz: &str) -> Vec<String> {
    let mut direcciones = Vec::new();
    // SAFETY: getifaddrs rellena una lista que solo se recorre antes de liberarla con freeifaddrs, una vez al final. Cada entrada se lee tras comprobar que sus punteros no son nulos, y una dirección AF_INET es un sockaddr_in.
    unsafe {
        let mut lista: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut lista) != 0 {
            return direcciones;
        }
        let mut p = lista;
        while !p.is_null() {
            let i = &*p;
            if !i.ifa_addr.is_null()
                && !i.ifa_netmask.is_null()
                && (*i.ifa_addr).sa_family as i32 == libc::AF_INET
                && std::ffi::CStr::from_ptr(i.ifa_name).to_bytes() == interfaz.as_bytes()
            {
                let (a, m) = (
                    *(i.ifa_addr as *const libc::sockaddr_in),
                    *(i.ifa_netmask as *const libc::sockaddr_in),
                );
                direcciones.push(format!(
                    "{}/{}",
                    std::net::Ipv4Addr::from(u32::from_be(a.sin_addr.s_addr)),
                    u32::from_be(m.sin_addr.s_addr).count_ones()
                ));
            }
            p = i.ifa_next;
        }
        libc::freeifaddrs(lista);
    }
    direcciones
}

/// Nombre del usuario que ejecuta el servicio.
pub fn usuario_actual() -> Option<String> {
    // SAFETY: getpwuid_r escribe en `pw` y `buf`, vivos durante la llamada; `pw_name` apunta dentro de `buf` y se copia antes de soltarlo, tras comprobar que el resultado no es nulo.
    unsafe {
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0 as libc::c_char; 4096];
        let mut resultado: *mut libc::passwd = std::ptr::null_mut();
        if libc::getpwuid_r(
            libc::getuid(),
            &mut pw,
            buf.as_mut_ptr(),
            buf.len(),
            &mut resultado,
        ) != 0
            || resultado.is_null()
        {
            return None;
        }
        Some(
            std::ffi::CStr::from_ptr(pw.pw_name)
                .to_string_lossy()
                .into_owned(),
        )
    }
}

/// Fecha y hora local como «2026-11-19T09:03:00».
pub fn fecha_iso_local() -> String {
    // SAFETY: time acepta un puntero nulo; `t` y `tm` son válidos y propios, y localtime_r no usa estado global.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }
}

pub fn red() -> Value {
    let d = match fs::read_dir("/sys/class/net") {
        Ok(d) => d,
        Err(e) => return no_disponible(format!("No se pudo leer las interfaces de red: {}", e)),
    };
    let mut nombres: Vec<String> = d
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n != "lo")
        .collect();
    nombres.sort();
    let mut wifi = false;
    let interfaces: Vec<_> = nombres
        .iter()
        .map(|n| {
            let base = format!("/sys/class/net/{}", n);
            let es_wifi = fs::metadata(format!("{}/wireless", base)).is_ok() || fs::metadata(format!("{}/phy80211", base)).is_ok();
            wifi |= es_wifi;
            let tipo = if es_wifi { "wifi" } else if n.starts_with("en") || n.starts_with("eth") { "ethernet" } else { "otra" };
            json!({
                "nombre": n,
                "tipo": tipo,
                "estado": leer(&format!("{}/operstate", base)).map(|t| t.trim().to_string()).unwrap_or_default(),
                "mac": leer(&format!("{}/address", base)).map(|t| t.trim().to_string()).unwrap_or_default(),
                "ipv4": ipv4_de(n),
                "puerta_enlace": puerta_enlace(n),
            })
        })
        .collect();
    let gestor = ["/usr/bin/nmcli"].iter().any(|p| fs::metadata(p).is_ok());
    json!({
        "disponible": true, "interfaces": interfaces, "dns": servidores_dns(),
        "wifi_presente": wifi, "gestor_wifi": gestor,
    })
}

/// Distingue "sin salida" (no se llega a internet) de "sin DNS" (se llega, pero no se resuelven nombres).
/// Solo abre conexiones TCP a servidores públicos; no envía datos.
pub fn comprobar_internet() -> Value {
    let inicio = Instant::now();
    let conecta =
        |dir: SocketAddr| TcpStream::connect_timeout(&dir, Duration::from_secs(3)).is_ok();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let r = ("deb.debian.org", 443)
            .to_socket_addrs()
            .ok()
            .and_then(|mut a| a.next());
        let _ = tx.send(r);
    });
    let resuelto = rx.recv_timeout(Duration::from_secs(4)).ok().flatten();
    let estado = match resuelto {
        Some(dir) if conecta(dir) => "ok",
        Some(_) => "sin-salida",
        None => {
            if conecta(SocketAddr::from(([1, 1, 1, 1], 443)))
                || conecta(SocketAddr::from(([8, 8, 8, 8], 443)))
            {
                "sin-dns"
            } else {
                "sin-salida"
            }
        }
    };
    json!({"estado": estado, "ms": inicio.elapsed().as_millis() as i64})
}

// ---------------------------------------------------------------- varios monitores

fn nombre_de_salida_valido(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Archivo donde se recuerda qué pantalla eligió el usuario como principal (lo lee `solh-sesion` al acomodar los monitores).
fn archivo_principal() -> Option<std::path::PathBuf> {
    crate::entorno::casa().map(|c| c.join(".config/solh/pantalla-principal"))
}

/// Los monitores encendidos con su posición y tamaño en el escritorio y cuál es la principal: el shell dibuja el fondo en cada uno y los menús solo en la principal.
pub fn monitores(x: &X) -> Value {
    match x.monitores() {
        Ok((m, (ancho, alto))) => {
            let principal = m
                .iter()
                .find(|x| x.primario)
                .or(m.first())
                .map(|x| x.nombre.clone());
            let lista: Vec<Value> = m.iter().map(|x| json!({"nombre": x.nombre, "x": x.x, "y": x.y, "ancho": x.ancho, "alto": x.alto, "primario": Some(&x.nombre) == principal.as_ref()})).collect();
            json!({"disponible": true, "escritorio": {"ancho": ancho, "alto": alto}, "monitores": lista, "principal": principal})
        }
        Err(e) => json!({"disponible": false, "motivo": e.to_string()}),
    }
}

fn posiciones_de(m: &[solh_comun::pantalla::Monitor]) -> String {
    m.iter()
        .map(|m| format!("{} {} {}", m.nombre, m.x, m.y))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Acomoda los monitores. Si falla a mitad de camino, vuelve a dejarlos como estaban. Con `guardar`, se recuerda para los próximos arranques.
pub fn fijar_distribucion(posiciones: &str, guardar: bool, x: &X) -> Resultado {
    let anterior = posiciones_de(
        &x.monitores()
            .map_err(|e| Error::Http(503, e.to_string()))?
            .0,
    );
    let ya_aplicada = guardar
        && posiciones.lines().count() == anterior.lines().count()
        && anterior
            .lines()
            .all(|linea| posiciones.lines().any(|pedida| pedida == linea));
    let archivo = archivo_principal().map(|a| a.with_file_name("pantalla-distribucion"));
    // `solh-sesion pantalla` vuelve a imponer la distribución guardada cada 2 s: mientras no se confirme, se le avisa cuál está en prueba.
    // Se escribe antes de aplicar, para que no la deshaga en el medio.
    let prueba = archivo
        .as_ref()
        .map(|a| a.with_file_name("pantalla-distribucion.prueba"));
    if !guardar {
        if let Some(p) = &prueba {
            std::fs::create_dir_all(p.parent().unwrap())
                .and_then(|_| std::fs::write(p, posiciones))
                .map_err(|e| Error::Http(500, e.to_string()))?;
        }
    }
    if !ya_aplicada {
        if let Err(e) = x.organizar(posiciones) {
            if let Some(p) = &prueba {
                let _ = std::fs::remove_file(p);
            }
            if x.monitores()
                .ok()
                .is_some_and(|(ms, _)| posiciones_de(&ms) != anterior)
            {
                let _ = x.organizar(&anterior);
            }
            return Err(Error::Http(400, e.to_string()));
        }
    }
    if guardar {
        let archivo = archivo
            .ok_or_else(|| Error::Http(500, "No se encontró la carpeta personal.".into()))?;
        std::fs::create_dir_all(archivo.parent().unwrap())
            .and_then(|_| std::fs::write(archivo, posiciones))
            .map_err(|e| Error::Http(500, e.to_string()))?;
        if let Some(p) = &prueba {
            let _ = std::fs::remove_file(p);
        }
    }
    Ok(json!({"ok": true, "simulado": x.simulado()}))
}

/// Elige la pantalla principal (la de los menús). Se aplica ya y se recuerda para los próximos arranques y cuando se conecte o quite un monitor.
pub fn fijar_principal(salida: &str, x: &X) -> Resultado {
    if !nombre_de_salida_valido(salida) {
        return Err(Error::Http(400, "Pantalla no válida.".into()));
    }
    x.fijar_principal(salida)
        .map_err(|e| Error::Http(400, e.to_string()))?;
    if let Some(a) = archivo_principal() {
        if let Some(d) = a.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(a, format!("{salida}\n"));
    }
    Ok(json!({"ok": true, "simulado": x.simulado()}))
}

/// Nombre legible de la placa de video que maneja una salida (`HDMI-A-1`, `DP-2`, `Virtual-1`…): se busca en /sys/class/drm la tarjeta que tiene esa salida
/// y se le pide el nombre a `lspci`. Sin /sys o sin `lspci` queda el controlador del kernel; si no hay nada, `None`.
/// La placa de video PCI (clase 0x03) cuyo controlador es `nvidia`, si hay una: su carpeta en /sys/bus/pci/devices.
fn placa_nvidia() -> Option<std::path::PathBuf> {
    fs::read_dir("/sys/bus/pci/devices")
        .ok()?
        .flatten()
        .map(|e| e.path())
        .find(|d| {
            fs::read_to_string(d.join("class")).is_ok_and(|c| c.trim().starts_with("0x03"))
                && fs::read_to_string(d.join("uevent"))
                    .is_ok_and(|u| u.lines().any(|l| l == "DRIVER=nvidia"))
        })
}

fn tarjeta_de(salida: &str, sis: &Sistema) -> Option<String> {
    // Un nombre de salida puede venir sin la «A» del tipo de conector (`HDMI-1` contra `HDMI-A-1` del kernel): se compara sin ella ni los guiones.
    let norma = |t: &str| t.to_lowercase().replace("-a-", "-").replace("-b-", "-");
    let buscada = norma(salida);
    let entradas = fs::read_dir("/sys/class/drm").ok()?;
    let mut hallada = None;
    for e in entradas.flatten() {
        let nombre = e.file_name().to_string_lossy().into_owned();
        let Some((tarjeta, conector)) = nombre.split_once('-') else {
            continue;
        };
        if tarjeta.starts_with("card") && norma(conector) == buscada {
            hallada = Some(e.path().join("device"));
            break;
        }
    }
    // Con el driver propietario de NVIDIA (sin modeset) la placa no crea conectores en /sys/class/drm: la salida se atribuye a la placa que usa el driver `nvidia`.
    let dispositivo = hallada.or_else(placa_nvidia)?;
    let uevent = fs::read_to_string(dispositivo.join("uevent")).ok()?;
    let valor = |clave: &str| {
        uevent
            .lines()
            .find_map(|l| l.strip_prefix(clave))
            .map(str::to_string)
    };
    let controlador = valor("DRIVER=");
    let ranura = valor("PCI_SLOT_NAME=").filter(|r| {
        r.bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
    });
    let lspci = |r: String| {
        Orden::nueva("lspci").args(["-s", &r, "-mm"]).plazo(Duration::from_secs(3))
        .si_simula(format!("{r} \"VGA compatible controller\" \"Intel Corporation\" \"UHD Graphics (simulada)\""))
    };
    let nombre = ranura
        .and_then(|r| sis.ejecutar(&lspci(r)).ok())
        .and_then(|t| {
            // "00:02.0" "VGA compatible controller" "Intel Corporation" "UHD Graphics 630" …
            let campos: Vec<&str> = t.lines().next()?.split('"').skip(1).step_by(2).collect();
            Some(format!("{} {}", campos.get(1)?, campos.get(2)?))
        });
    match (nombre, controlador) {
        (Some(n), Some(c)) => Some(format!("{n} ({c})")),
        (Some(n), None) => Some(n),
        (None, c) => c,
    }
}

#[cfg(test)]
mod pruebas_de_vista_previa {
    use super::*;

    #[test]
    fn aplicar_sin_guardar_avisa_a_la_sesion_y_guardar_lo_quita() {
        let casa = std::env::temp_dir().join(format!("solh-previa-{}", std::process::id()));
        std::fs::create_dir_all(&casa).unwrap();
        let x: X = std::sync::Arc::new(crate::servidor_x::XSimulado::default());
        let prueba = casa.join(".config/solh/pantalla-distribucion.prueba");
        crate::entorno::con_casa(&casa, || {
            fijar_distribucion("HDMI-A-1 0 0", false, &x).unwrap();
            assert_eq!(std::fs::read_to_string(&prueba).unwrap(), "HDMI-A-1 0 0");
            fijar_distribucion("HDMI-A-1 0 0", true, &x).unwrap();
            assert!(!prueba.exists());
        });
        let _ = std::fs::remove_dir_all(&casa);
    }
}
