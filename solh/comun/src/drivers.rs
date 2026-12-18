//! Qué drivers (controladores y firmware) necesita este equipo, según el hardware que el kernel ve. Lo comparten `solhd` (que muestra el estado en Ajustes y no
//! toca apt) y `solh-sesion` (el ayudante con privilegios, que solo instala lo que esta tabla dice que el equipo necesita: nunca un paquete que pida `solhd`).
//! La detección lee `/sys/bus/pci/devices`, `/sys/bus/usb/devices` (solo para las impresoras) y `/proc/cpuinfo`; no ejecuta nada.
use std::fs;
use std::path::Path;

/// Un driver que SOLH sabe instalar. `paquetes` son paquetes de Debian; `componente` es el componente de apt que los trae.
#[derive(Debug, PartialEq)]
pub struct Regla {
    pub id: &'static str,
    pub nombre: &'static str,
    pub detalle: &'static str,
    pub paquetes: &'static [&'static str],
    pub componente: &'static str,
    /// Hace falta reiniciar para que se use.
    pub reinicio: bool,
}

pub const REGLAS: &[Regla] = &[
    Regla { id: "nvidia", nombre: "Gráficos NVIDIA", detalle: "Driver propietario de la placa de video (el libre «nouveau» no inicia algunas placas modernas).", paquetes: &["nvidia-driver", "libnvidia-egl-gbm1", "libnvidia-allocator1", "nvidia-vulkan-icd"], componente: "non-free", reinicio: true },
    Regla { id: "amd-graficos", nombre: "Gráficos AMD", detalle: "Firmware de la placa de video AMD.", paquetes: &["firmware-amd-graphics"], componente: "non-free-firmware", reinicio: true },
    Regla { id: "wifi-intel", nombre: "Wi-Fi Intel", detalle: "Firmware de la tarjeta inalámbrica Intel.", paquetes: &["firmware-iwlwifi"], componente: "non-free-firmware", reinicio: true },
    Regla { id: "realtek", nombre: "Red Realtek", detalle: "Firmware de la tarjeta de red Realtek (Ethernet o Wi-Fi).", paquetes: &["firmware-realtek"], componente: "non-free-firmware", reinicio: true },
    Regla { id: "atheros", nombre: "Wi-Fi Atheros", detalle: "Firmware de la tarjeta inalámbrica Atheros.", paquetes: &["firmware-atheros"], componente: "non-free-firmware", reinicio: true },
    Regla { id: "broadcom", nombre: "Wi-Fi Broadcom", detalle: "Firmware de la tarjeta inalámbrica Broadcom.", paquetes: &["firmware-brcm80211"], componente: "non-free-firmware", reinicio: true },
    Regla { id: "mediatek", nombre: "Red MediaTek", detalle: "Firmware de la tarjeta de red MediaTek.", paquetes: &["firmware-misc-nonfree"], componente: "non-free-firmware", reinicio: true },
    Regla { id: "audio-intel", nombre: "Audio Intel", detalle: "Firmware de sonido de los procesadores Intel recientes (SOF).", paquetes: &["firmware-sof-signed"], componente: "non-free-firmware", reinicio: true },
    Regla { id: "microcodigo-intel", nombre: "Microcódigo Intel", detalle: "Correcciones de seguridad y estabilidad del procesador Intel.", paquetes: &["intel-microcode"], componente: "non-free-firmware", reinicio: true },
    Regla { id: "microcodigo-amd", nombre: "Microcódigo AMD", detalle: "Correcciones de seguridad y estabilidad del procesador AMD.", paquetes: &["amd64-microcode"], componente: "non-free-firmware", reinicio: true },
    // Bluetooth: BlueZ y el módulo de PipeWire para auriculares y parlantes, que se carga al reiniciar. Se maneja en Ajustes → Bluetooth.
    Regla { id: "bluetooth", nombre: "Servicio Bluetooth", detalle: "BlueZ: hace falta para usar teclados, mouse, auriculares y otros dispositivos Bluetooth.", paquetes: &["bluez", "libspa-0.2-bluetooth"], componente: "main", reinicio: true },
    // Impresoras USB: el servicio de impresión (CUPS) y, aparte, el driver de la marca. `ipp-usb` + `avahi-daemon` hacen que las impresoras modernas (IPP por USB)
    // funcionen sin driver; las demás usan el de su marca. Todo está en `main` y no pide reiniciar: la impresora se agrega después en Ajustes → Impresoras.
    Regla { id: "impresion", nombre: "Servicio de impresión", detalle: "CUPS: hace falta para imprimir con cualquier impresora.", paquetes: &["cups", "cups-filters", "ipp-usb", "avahi-daemon", "system-config-printer-udev"], componente: "main", reinicio: false },
    Regla { id: "impresora-hp", nombre: "Driver de impresoras HP", detalle: "Driver libre de HP (hpcups).", paquetes: &["printer-driver-hpcups"], componente: "main", reinicio: false },
    Regla { id: "impresora-epson", nombre: "Driver de impresoras Epson", detalle: "Driver de Epson para las de chorro de tinta (ESC/P-R).", paquetes: &["printer-driver-escpr"], componente: "main", reinicio: false },
    Regla { id: "impresora-brother", nombre: "Driver de impresoras Brother", detalle: "Driver libre para las láser monocromo de Brother (brlaser).", paquetes: &["printer-driver-brlaser"], componente: "main", reinicio: false },
    Regla { id: "impresora-canon", nombre: "Driver de impresoras Canon", detalle: "Gutenprint: cubre muchas Canon PIXMA y otras de chorro de tinta.", paquetes: &["printer-driver-gutenprint"], componente: "main", reinicio: false },
    Regla { id: "impresora-samsung", nombre: "Driver de impresoras Samsung", detalle: "Driver libre para las láser de Samsung y algunas Xerox (SpliX).", paquetes: &["printer-driver-splix"], componente: "main", reinicio: false },
    Regla { id: "impresora-otras", nombre: "Drivers de impresora variados", detalle: "Colección de drivers libres de Debian para marcas sin uno propio aquí.", paquetes: &["printer-driver-all"], componente: "main", reinicio: false },
];

pub fn regla(id: &str) -> Option<&'static Regla> {
    REGLAS.iter().find(|r| r.id == id)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dispositivo {
    pub ranura: String,
    pub vendor: u16,
    pub device: u16,
    /// Clase PCI de 24 bits (`0x030000` = controlador de video).
    pub clase: u32,
    pub controlador: Option<String>,
}

fn hex(ruta: &Path) -> Option<u32> {
    let t = fs::read_to_string(ruta).ok()?;
    u32::from_str_radix(t.trim().trim_start_matches("0x"), 16).ok()
}

/// Los dispositivos PCI de un sysfs (`/sys` en el equipo real), ordenados por ranura.
pub fn dispositivos_pci(sysfs: &Path) -> Vec<Dispositivo> {
    let Ok(d) = fs::read_dir(sysfs.join("bus/pci/devices")) else {
        return Vec::new();
    };
    let mut v: Vec<Dispositivo> = d
        .flatten()
        .filter_map(|e| {
            let r = e.path();
            let controlador = fs::read_link(r.join("driver"))
                .ok()
                .and_then(|l| l.file_name().map(|n| n.to_string_lossy().into_owned()));
            Some(Dispositivo {
                ranura: e.file_name().to_string_lossy().into_owned(),
                vendor: hex(&r.join("vendor"))? as u16,
                device: hex(&r.join("device"))? as u16,
                clase: hex(&r.join("class"))?,
                controlador,
            })
        })
        .collect();
    v.sort_by(|a, b| a.ranura.cmp(&b.ranura));
    v
}

/// Un dispositivo USB (`/sys/bus/usb/devices/1-7.2`) con las clases de sus interfaces. Solo interesa para encontrar impresoras.
#[derive(Clone, Debug, PartialEq)]
pub struct DispositivoUsb {
    pub ruta: String,
    pub vendor: u16,
    pub producto: u16,
    pub fabricante: Option<String>,
    pub nombre: Option<String>,
    /// `(clase, protocolo)` de cada interfaz.
    pub interfaces: Vec<(u8, u8)>,
}

impl DispositivoUsb {
    /// Tiene una interfaz de impresora (clase USB 0x07).
    pub fn es_impresora(&self) -> bool {
        self.interfaces.iter().any(|(c, _)| *c == 0x07)
    }
    /// Habla IPP por USB (protocolo 0x04): funciona sin driver con `ipp-usb`.
    pub fn ipp_usb(&self) -> bool {
        self.interfaces.contains(&(0x07, 0x04))
    }
    /// Es un adaptador Bluetooth (interfaz clase 0xE0, subclase de radio, protocolo 0x01).
    pub fn es_bluetooth(&self) -> bool {
        self.interfaces.contains(&(0xe0, 0x01))
    }
    /// «Brother HL-1210W series», o los ids si el dispositivo no se presenta.
    pub fn descripcion(&self) -> String {
        let f = self.fabricante.as_deref().unwrap_or("").trim();
        let n = self.nombre.as_deref().unwrap_or("").trim();
        let t = if n.is_empty() {
            f.to_string()
        } else if f.is_empty() || n.to_lowercase().starts_with(&f.to_lowercase()) {
            n.to_string()
        } else {
            format!("{f} {n}")
        };
        if t.is_empty() {
            format!("Impresora USB {:04x}:{:04x}", self.vendor, self.producto)
        } else {
            t
        }
    }
}

fn texto(ruta: &Path) -> Option<String> {
    let t = fs::read_to_string(ruta).ok()?;
    let t: String = t
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    (!t.is_empty()).then_some(t)
}

/// Los dispositivos USB de un sysfs, ordenados por ruta. Las interfaces (`1-7.2:1.0`) se cuelgan de su dispositivo.
pub fn dispositivos_usb(sysfs: &Path) -> Vec<DispositivoUsb> {
    let Ok(d) = fs::read_dir(sysfs.join("bus/usb/devices")) else {
        return Vec::new();
    };
    let entradas: Vec<(String, std::path::PathBuf)> = d
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    let mut v: Vec<DispositivoUsb> = entradas
        .iter()
        .filter(|(n, _)| !n.contains(':'))
        .filter_map(|(n, r)| {
            Some(DispositivoUsb {
                ruta: n.clone(),
                vendor: hex(&r.join("idVendor"))? as u16,
                producto: hex(&r.join("idProduct"))? as u16,
                fabricante: texto(&r.join("manufacturer")),
                nombre: texto(&r.join("product")),
                interfaces: Vec::new(),
            })
        })
        .collect();
    for (n, r) in entradas.iter().filter(|(n, _)| n.contains(':')) {
        let Some(padre) = n.split(':').next() else {
            continue;
        };
        let (Some(c), Some(p)) = (
            hex(&r.join("bInterfaceClass")),
            hex(&r.join("bInterfaceProtocol")),
        ) else {
            continue;
        };
        if let Some(d) = v.iter_mut().find(|d| d.ruta == padre) {
            d.interfaces.push((c as u8, p as u8));
        }
    }
    v.sort_by(|a, b| a.ruta.cmp(&b.ruta));
    v
}

/// `GenuineIntel` o `AuthenticAMD` de `/proc/cpuinfo`.
pub fn cpu_fabricante(cpuinfo: &str) -> Option<&'static str> {
    let l = cpuinfo.lines().find(|l| l.starts_with("vendor_id"))?;
    if l.contains("GenuineIntel") {
        Some("intel")
    } else if l.contains("AuthenticAMD") {
        Some("amd")
    } else {
        None
    }
}

/// Las reglas que este equipo necesita, cada una con el motivo (qué dispositivo la pide). No dice si ya están instaladas: eso lo ve quien llama con dpkg.
pub fn necesarios(
    pci: &[Dispositivo],
    usb: &[DispositivoUsb],
    cpuinfo: &str,
) -> Vec<(&'static Regla, String)> {
    let mut v: Vec<(&'static Regla, String)> = Vec::new();
    let mut poner = |id: &str, motivo: String| {
        if let Some(r) = regla(id) {
            if !v.iter().any(|(x, _)| x.id == id) {
                v.push((r, motivo));
            }
        }
    };
    for d in pci {
        let (video, red, audio) = (
            d.clase >> 16 == 0x03,
            d.clase >> 16 == 0x02,
            d.clase >> 8 == 0x0401 || d.clase >> 8 == 0x0403,
        );
        let id = format!("{:04x}:{:04x}", d.vendor, d.device);
        match (d.vendor, video, red, audio) {
            (0x10de, true, _, _) => poner("nvidia", format!("Placa de video NVIDIA ({id})")),
            (0x1002, true, _, _) => poner("amd-graficos", format!("Placa de video AMD ({id})")),
            (0x8086, _, true, _) if d.clase >> 8 == 0x0280 => {
                poner("wifi-intel", format!("Wi-Fi Intel ({id})"))
            }
            (0x10ec, _, true, _) => poner("realtek", format!("Red Realtek ({id})")),
            (0x168c, _, true, _) => poner("atheros", format!("Wi-Fi Atheros ({id})")),
            (0x14e4, _, true, _) if d.clase >> 8 == 0x0280 => {
                poner("broadcom", format!("Wi-Fi Broadcom ({id})"))
            }
            (0x14c3, _, true, _) => poner("mediatek", format!("Red MediaTek ({id})")),
            (0x8086, _, _, true) => poner("audio-intel", format!("Audio Intel ({id})")),
            _ => {}
        }
    }
    if let Some(u) = usb.iter().find(|u| u.es_bluetooth()) {
        poner(
            "bluetooth",
            format!("Adaptador Bluetooth ({:04x}:{:04x})", u.vendor, u.producto),
        );
    }
    if let Some(d) = pci.iter().find(|d| d.clase >> 8 == 0x0d11) {
        poner(
            "bluetooth",
            format!("Adaptador Bluetooth ({:04x}:{:04x})", d.vendor, d.device),
        );
    }
    for u in usb.iter().filter(|u| u.es_impresora()) {
        let motivo = format!(
            "Impresora {} ({:04x}:{:04x})",
            u.descripcion(),
            u.vendor,
            u.producto
        );
        poner("impresion", motivo.clone());
        // Las que hablan IPP por USB funcionan sin driver (ipp-usb): no se ofrece el de la marca.
        if u.ipp_usb() {
            continue;
        }
        let marca = match u.vendor {
            0x03f0 => "impresora-hp",
            0x04b8 => "impresora-epson",
            0x04f9 => "impresora-brother",
            0x04a9 => "impresora-canon",
            0x04e8 => "impresora-samsung",
            _ => "impresora-otras",
        };
        poner(marca, motivo);
    }
    match cpu_fabricante(cpuinfo) {
        Some("intel") => poner("microcodigo-intel", "Procesador Intel".into()),
        Some("amd") => poner("microcodigo-amd", "Procesador AMD".into()),
        _ => {}
    }
    v
}

/// Dispositivos PCI que ningún controlador del kernel está usando. Se ignoran los que nunca tienen uno propio: los puentes (clase 0x06) y los periféricos
/// de sistema del chipset (PIC, DMA, temporizador, reloj y el IOMMU, 0x0800-0x0804 y 0x0806), que el kernel maneja por dentro sin enlazarlos como controlador PCI.
pub fn sin_controlador(pci: &[Dispositivo]) -> Vec<&Dispositivo> {
    let del_chipset =
        |c: u32| c >> 16 == 0x06 || (c >> 8 >= 0x0800 && c >> 8 <= 0x0804) || c >> 8 == 0x0806;
    pci.iter()
        .filter(|d| d.controlador.is_none() && !del_chipset(d.clase))
        .collect()
}

/// Whether a device of PCI class `clase` (class, subclass, interface) matters for using the computer when it has no driver: storage (0x01), network (0x02),
/// video (0x03), sound and multimedia (0x04), wireless (0x0d), FireWire, USB and USB4/Thunderbolt (0x0c00, 0x0c03, 0x0c0a) and SD card readers (0x0805). The rest
/// (memory controllers, SMBus, SPI, signal processing, AI accelerators and other chipset parts) is used by the firmware or not at all: missing a driver is normal.
pub fn importante(clase: u32) -> bool {
    matches!(clase >> 16, 0x01..=0x04 | 0x0d)
        || matches!(clase >> 8, 0x0c00 | 0x0c03 | 0x0c0a | 0x0805)
}

