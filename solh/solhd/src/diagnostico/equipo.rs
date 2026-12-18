//! Secciones del informe: equipo, arranque, discos, pantallas, red, sonido, entrada y firmware.
use super::*;

pub fn equipo(e: &Entorno) -> Vec<Item> {
    let dmi = |c: &str| e.leer(&e.sys, &format!("class/dmi/id/{c}"));
    let cpu = fs::read_to_string(e.proc_.join("cpuinfo"))
        .unwrap_or_default()
        .lines()
        .find_map(|l| {
            l.strip_prefix("model name")
                .and_then(|r| r.split_once(':'))
                .map(|(_, v)| v.trim().to_string())
        })
        .unwrap_or_default();
    let ram_kb: f64 = fs::read_to_string(e.proc_.join("meminfo"))
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))
        .and_then(|r| r.split_whitespace().next()?.parse().ok())
        .unwrap_or(0.0);
    let uefi = e.sys.join("firmware/efi").exists();
    let sb = fs::read(
        e.sys
            .join("firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"),
    )
    .ok()
    .and_then(|b| b.get(4).copied());
    vec![
        item(Estado::Info, format!("Equipo: {} {} (BIOS {} del {})", dmi("sys_vendor"), dmi("product_name"), dmi("bios_version"), dmi("bios_date"))),
        item(Estado::Info, format!("Procesador: {cpu}; memoria: {:.1} GiB", ram_kb / 1024.0 / 1024.0)),
        item(Estado::Info, format!("Kernel {} — línea de arranque: {}", leer(&e.proc_.join("sys/kernel/osrelease")), leer(&e.proc_.join("cmdline")))),
        item(if uefi { Estado::Ok } else { Estado::Aviso }, if uefi { "Arrancó por UEFI." } else { "No arrancó por UEFI (BIOS heredada o una VM sin UEFI): la imagen USB es solo para UEFI." }),
        match sb { Some(1) => item(Estado::Info, "Secure Boot: activado (el cargador de SOLH no está firmado: si llegaste hasta aquí, el equipo lo permite)."), Some(_) => item(Estado::Info, "Secure Boot: desactivado."), None => item(Estado::Info, "Secure Boot: no se pudo leer.") },
    ]
}

/// Dispositivo de bloques donde está la raíz, resolviendo `/dev/root` con la línea de arranque.
pub(super) fn dispositivo_raiz(e: &Entorno) -> Option<PathBuf> {
    let montajes = fs::read_to_string(e.proc_.join("mounts")).ok()?;
    let fuente = montajes
        .lines()
        .filter_map(|l| {
            let mut c = l.split_whitespace();
            let f = c.next()?;
            (c.next()? == "/").then_some(f.to_string())
        })
        .next_back()?;
    let directo = PathBuf::from(&fuente);
    if directo != e.dev.join("root") && directo.starts_with(&e.dev) && directo.exists() {
        return fs::canonicalize(directo).ok();
    }
    let cmd = leer(&e.proc_.join("cmdline"));
    let raiz = cmd
        .split_whitespace()
        .find_map(|a| a.strip_prefix("root="))?;
    let ruta = if let Some(id) = raiz.strip_prefix("PARTUUID=") {
        e.dev.join("disk/by-partuuid").join(id.to_lowercase())
    } else if let Some(id) = raiz.strip_prefix("UUID=") {
        e.dev.join("disk/by-uuid").join(id)
    } else {
        e.dev.join(raiz.strip_prefix("/dev/")?)
    };
    fs::canonicalize(ruta).ok()
}

pub fn arranque_usb(e: &Entorno) -> Item {
    let Some(raiz) = dispositivo_raiz(e) else {
        return item(
            Estado::Aviso,
            "No se pudo saber en qué dispositivo está la raíz (/).",
        );
    };
    let mut nombre = raiz
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    // Raíz cifrada (LUKS): `/` es un dispositivo `dm-N`; se sigue hasta la partición que lo respalda.
    let mut cifrada = false;
    for _ in 0..4 {
        if !nombre.starts_with("dm-") {
            break;
        }
        let Some(base) = fs::read_dir(e.sys.join("class/block").join(&nombre).join("slaves"))
            .ok()
            .and_then(|mut r| r.next()?.ok())
            .map(|x| x.file_name().to_string_lossy().to_string())
        else {
            break;
        };
        nombre = base;
        cifrada = true;
    }
    let cifr = if cifrada {
        " Está cifrada (LUKS)."
    } else {
        ""
    };
    match disco_de(&e.sys, &nombre) {
        Some((disco, ruta)) if es_bus_usb(&ruta) => item(Estado::Ok, format!("La raíz (/) está en /dev/{nombre}, una partición del disco USB /dev/{disco} ({}).{cifr}", tamano_gb(e, &disco))),
        Some((disco, _)) => item(Estado::Aviso, format!("La raíz (/) está en /dev/{nombre} (disco /dev/{disco}), que NO es un disco USB: ¿se arrancó desde el USB?")),
        None => item(Estado::Info, format!("La raíz está en /dev/{nombre}, un dispositivo apilado (LUKS, LVM): no se puede decir de qué bus es.")),
    }
}

pub fn discos_internos(e: &Entorno) -> Vec<Item> {
    let montajes = fs::read_to_string(e.proc_.join("mounts")).unwrap_or_default();
    let swaps = fs::read_to_string(e.proc_.join("swaps")).unwrap_or_default();
    let mut en_uso: Vec<(String, String)> = Vec::new(); // (dispositivo, punto o «swap»)
    for l in montajes.lines() {
        let mut c = l.split_whitespace();
        if let (Some(f), Some(p)) = (c.next(), c.next()) {
            if Path::new(f).starts_with(&e.dev) {
                en_uso.push((f.to_string(), p.to_string()));
            }
        }
    }
    for l in swaps.lines().skip(1) {
        if let Some(f) = l
            .split_whitespace()
            .next()
            .filter(|f| Path::new(f).starts_with(&e.dev))
        {
            en_uso.push((f.to_string(), "swap".into()));
        }
    }
    let mut v = Vec::new();
    for d in discos(e) {
        let Some((_, ruta)) = disco_de(&e.sys, &d) else {
            continue;
        };
        if es_bus_usb(&ruta) {
            continue;
        }
        let mut particiones: Vec<String> = fs::read_dir(e.sys.join("block").join(&d))
            .map(|r| {
                r.flatten()
                    .filter(|x| x.path().join("partition").exists())
                    .map(|x| x.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        particiones.push(d.clone());
        let usadas: Vec<String> = particiones
            .iter()
            .flat_map(|p| {
                en_uso
                    .iter()
                    .filter(move |(f, _)| Path::new(f) == e.dev.join(p))
                    .map(|(f, m)| format!("{f} en {m}"))
            })
            .collect();
        if usadas.is_empty() {
            v.push(item(
                Estado::Ok,
                format!(
                    "Disco interno /dev/{d} ({}): sin particiones montadas ni swap.",
                    tamano_gb(e, &d)
                ),
            ));
        } else {
            v.push(item(
                Estado::Fallo,
                format!(
                    "Disco interno /dev/{d} ({}): en uso → {}",
                    tamano_gb(e, &d),
                    usadas.join(", ")
                ),
            ));
        }
    }
    if v.is_empty() {
        v.push(item(
            Estado::Info,
            "No hay discos internos visibles (solo el USB).",
        ));
    }
    v
}

pub fn pantalla(e: &Entorno) -> Vec<Item> {
    let mut v = Vec::new();
    let mut conectores: Vec<String> = fs::read_dir(e.sys.join("class/drm"))
        .map(|r| {
            r.flatten()
                .map(|x| x.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    conectores.sort();
    for t in conectores
        .iter()
        .filter(|n| n.starts_with("card") && !n.contains('-'))
    {
        let drv = nombre_enlace(&e.sys.join("class/drm").join(t).join("device/driver"));
        let (ven, dis) = (
            e.leer(&e.sys, &format!("class/drm/{t}/device/vendor")),
            e.leer(&e.sys, &format!("class/drm/{t}/device/device")),
        );
        let basico = matches!(
            drv.as_str(),
            "simple-framebuffer" | "simpledrm" | "efifb" | "vesafb" | ""
        );
        v.push(if basico { item(Estado::Aviso, format!("{t}: controlador gráfico básico ({}) [PCI {ven}:{dis}]: falta el controlador real o su firmware; la pantalla funciona pero sin aceleración.", if drv.is_empty() { "sin controlador" } else { &drv })) }
               else { item(Estado::Ok, format!("{t}: controlador {drv} [PCI {ven}:{dis}]")) });
    }
    let mut conectadas = 0;
    for c in conectores
        .iter()
        .filter(|n| n.starts_with("card") && n.contains('-'))
    {
        if e.leer(&e.sys, &format!("class/drm/{c}/status")) == "connected" {
            conectadas += 1;
            let modo = e
                .leer(&e.sys, &format!("class/drm/{c}/modes"))
                .lines()
                .next()
                .unwrap_or("?")
                .to_string();
            v.push(item(
                Estado::Info,
                format!("Pantalla conectada en {c}: modo preferido {modo}"),
            ));
        }
    }
    if conectores.is_empty() {
        v.push(item(
            Estado::Fallo,
            "No hay ningún dispositivo gráfico (DRM).",
        ));
    } else if conectadas == 0 {
        v.push(item(Estado::Aviso, "Ninguna pantalla figura conectada."));
    }
    v
}

pub fn red(e: &Entorno) -> Vec<Item> {
    let mut nombres: Vec<String> = fs::read_dir(e.sys.join("class/net"))
        .map(|r| {
            r.flatten()
                .map(|x| x.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    nombres.sort();
    let mut v = Vec::new();
    let (mut eth, mut wifi) = (0, 0);
    for n in nombres.iter().filter(|n| {
        !["lo", "docker", "veth", "br-", "virbr", "tun", "tap"]
            .iter()
            .any(|p| n.starts_with(p))
    }) {
        let base = e.sys.join("class/net").join(n);
        let esta_wifi = base.join("wireless").exists() || base.join("phy80211").exists();
        let drv = nombre_enlace(&base.join("device/driver"));
        let estado = e.leer(&e.sys, &format!("class/net/{n}/operstate"));
        if esta_wifi {
            wifi += 1;
        } else if e.leer(&e.sys, &format!("class/net/{n}/type")) == "1" {
            eth += 1;
        }
        v.push(item(
            if drv.is_empty() {
                Estado::Aviso
            } else {
                Estado::Ok
            },
            format!(
                "{} {n}: controlador {}, estado {}",
                if esta_wifi { "Wi-Fi" } else { "Ethernet" },
                if drv.is_empty() { "(ninguno)" } else { &drv },
                if estado.is_empty() { "?" } else { &estado }
            ),
        ));
    }
    if wifi == 0 {
        v.push(item(Estado::Aviso, "No hay ninguna interfaz Wi-Fi: o el equipo no tiene, o falta el controlador o su firmware (ver la sección de firmware)."));
    }
    if eth == 0 {
        v.push(item(Estado::Info, "No hay interfaz Ethernet."));
    }
    for r in fs::read_dir(e.sys.join("class/rfkill"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let (nombre, tipo, duro, suave) = (
            leer(&r.path().join("name")),
            leer(&r.path().join("type")),
            leer(&r.path().join("hard")),
            leer(&r.path().join("soft")),
        );
        if duro == "1" {
            v.push(item(
                Estado::Fallo,
                format!("{tipo} ({nombre}): bloqueado por un interruptor físico del equipo."),
            ));
        } else if suave == "1" {
            v.push(item(
                Estado::Aviso,
                format!("{tipo} ({nombre}): bloqueado por software (rfkill)."),
            ));
        }
    }
    v
}

pub fn audio(e: &Entorno) -> Vec<Item> {
    let t = fs::read_to_string(e.proc_.join("asound/cards")).unwrap_or_default();
    let tarjetas: Vec<&str> = t
        .lines()
        .filter(|l| {
            l.trim_start()
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_digit())
        })
        .collect();
    if tarjetas.is_empty() {
        return vec![item(Estado::Aviso, "No hay ninguna tarjeta de sonido: falta el controlador o su firmware (en equipos recientes, firmware-sof-signed).")];
    }
    tarjetas
        .iter()
        .map(|l| item(Estado::Ok, format!("Sonido: {}", l.trim())))
        .collect()
}

pub fn entrada(e: &Entorno) -> Vec<Item> {
    let t = fs::read_to_string(e.proc_.join("bus/input/devices")).unwrap_or_default();
    let (mut teclados, mut punteros) = (BTreeSet::new(), BTreeSet::new());
    for bloque in t.split("\n\n") {
        let nombre = bloque
            .lines()
            .find_map(|l| l.strip_prefix("N: Name="))
            .map(|n| n.trim_matches('"').to_string())
            .unwrap_or_default();
        let handlers = bloque
            .lines()
            .find_map(|l| l.strip_prefix("H: Handlers="))
            .unwrap_or("");
        if nombre.is_empty()
            || [
                "Power Button",
                "Sleep Button",
                "Video Bus",
                "Lid Switch",
                "PC Speaker",
                "HDA ",
                "Consumer Control",
                "System Control",
            ]
            .iter()
            .any(|x| nombre.contains(x))
        {
            continue;
        }
        if handlers.contains("kbd") && handlers.contains("leds") {
            teclados.insert(nombre.clone());
        }
        if handlers.contains("mouse") {
            punteros.insert(nombre);
        }
    }
    let lista = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>().join("; ");
    vec![
        if teclados.is_empty() {
            item(Estado::Aviso, "No se detectó ningún teclado.")
        } else {
            item(Estado::Ok, format!("Teclado: {}", lista(&teclados)))
        },
        if punteros.is_empty() {
            item(Estado::Aviso, "No se detectó ningún ratón ni panel táctil.")
        } else {
            item(Estado::Ok, format!("Puntero: {}", lista(&punteros)))
        },
    ]
}

/// Paquete de Debian que trae un firmware, por su nombre de archivo (selección de los casos habituales).
pub fn paquete_de_firmware(archivo: &str) -> Option<&'static str> {
    let f = archivo.trim_start_matches("updates/");
    const REGLAS: &[(&str, &str)] = &[
        ("iwlwifi", "firmware-iwlwifi"),
        ("rtl_nic/", "firmware-realtek"),
        ("rtl_bt/", "firmware-realtek"),
        ("rtlwifi/", "firmware-realtek"),
        ("rtw8", "firmware-realtek"),
        ("rtw8", "firmware-realtek"),
        ("rtl8", "firmware-realtek"),
        ("ath1", "firmware-atheros"),
        ("ath9k", "firmware-atheros"),
        ("ar3k/", "firmware-atheros"),
        ("ath3k", "firmware-atheros"),
        ("brcm/", "firmware-brcm80211"),
        ("cypress/", "firmware-brcm80211"),
        ("mediatek/", "firmware-mediatek"),
        ("mt7", "firmware-mediatek"),
        ("amdgpu/", "firmware-amd-graphics"),
        ("radeon/", "firmware-amd-graphics"),
        ("amd/", "firmware-amd-graphics"),
        ("i915/", "firmware-intel-graphics"),
        ("xe/", "firmware-intel-graphics"),
        ("intel/sof", "firmware-sof-signed"),
        ("intel/avs", "firmware-sof-signed"),
        ("intel/", "firmware-intel-misc"),
        ("nvidia/", "firmware-nvidia-graphics"),
        ("regulatory.db", "wireless-regdb"),
    ];
    REGLAS
        .iter()
        .find(|(p, _)| f.starts_with(p))
        .map(|(_, paq)| *paq)
}

/// Paquetes de firmware que ya vienen en la imagen USB (`profiles/kiosk/packages-usb.txt`).
pub(super) const INCLUIDOS: &[&str] = &[
    "firmware-amd-graphics",
    "firmware-intel-graphics",
    "firmware-intel-misc",
    "firmware-intel-sound",
    "firmware-sof-signed",
    "firmware-misc-nonfree",
    "firmware-iwlwifi",
    "firmware-realtek",
    "firmware-atheros",
    "firmware-brcm80211",
    "firmware-mediatek",
    "wireless-regdb",
];

/// Archivos de firmware que el kernel pidió y no encontró, según su registro.
pub fn firmware_faltante(registro: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for l in registro.lines() {
        let nombre = if let Some(r) = l.split("Direct firmware load for ").nth(1) {
            r.split_whitespace().next()
        } else if let Some(r) = l.split("firmware: failed to load ").nth(1) {
            r.split_whitespace().next()
        } else if let Some(r) = l.split("Failed to load firmware ").nth(1) {
            r.split_whitespace().next()
        } else {
            None
        };
        if let Some(n) = nombre
            .map(|n| n.trim_matches(|c| c == '"' || c == '\'' || c == ',' || c == '(' || c == ')'))
            .filter(|n| !n.is_empty())
        {
            if !v.iter().any(|x| x == n) {
                v.push(n.to_string());
            }
        }
    }
    v
}

pub fn firmware(registro: Result<String, String>) -> Vec<Item> {
    let r = match registro {
        Ok(r) => r,
        Err(m) => {
            return vec![item(
                Estado::Aviso,
                format!(
                    "No se pudo leer el registro del kernel ({m}): no se sabe qué firmware falta."
                ),
            )]
        }
    };
    let faltan = firmware_faltante(&r);
    if faltan.is_empty() {
        return vec![item(
            Estado::Ok,
            "El kernel no pidió ningún firmware que no encontrara.",
        )];
    }
    faltan.iter().map(|f| match paquete_de_firmware(f) {
        Some("wireless-regdb") => item(Estado::Info, format!("{f}: base de regulación inalámbrica (paquete wireless-regdb, ya incluido): no impide usar el Wi-Fi.")),
        Some(p) if INCLUIDOS.contains(&p) => item(Estado::Aviso, format!("{f}: lo trae {p}, que ya viene en la imagen: probablemente es una versión más nueva que la instalada, o un archivo opcional.")),
        Some(p) => item(Estado::Fallo, format!("{f}: lo trae {p}, que NO viene en la imagen: agregarlo a profiles/kiosk/packages-usb.txt y reconstruir.")),
        None => item(Estado::Aviso, format!("{f}: no se sabe qué paquete lo trae (búscalo con `apt-file search {f}`).")),
    }).collect()
}
