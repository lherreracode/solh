//! Lecturas del sistema (`/sys`, `/proc`, `/etc`, `/var/lib`) detrás de un trait, como `ordenes.rs` con los programas externos.
//!
//! - [`LecturasReales`] lee los archivos del equipo.
//! - [`LecturasSimuladas`] responde con un equipo de ejemplo. Lo usan `solhd --simular` y las pruebas.
//!
//! Solo están las lecturas que deciden algo distinto según el modo. Lo que se interpreta después (qué drivers hacen falta, qué
//! ofrece el instalador) corre igual en los dos.
use solh_comun::drivers::{Dispositivo, DispositivoUsb};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(crate) type Equipo = Arc<dyn Lecturas>;

/// El hardware que mira Ajustes → Drivers.
pub(crate) struct Hardware {
    pub(crate) pci: Vec<Dispositivo>,
    pub(crate) usb: Vec<DispositivoUsb>,
    /// El texto de `/proc/cpuinfo`.
    pub(crate) cpuinfo: String,
}

pub(crate) trait Lecturas: Send + Sync + std::panic::RefUnwindSafe {
    /// Dispositivos PCI y USB, y el procesador.
    fn hardware(&self) -> Hardware;
    /// ¿Es el USB en vivo de SOLH? La marca `/etc/solh/usb` la pone el constructor de la imagen USB y el instalador la quita del sistema instalado.
    fn usb_en_vivo(&self) -> bool;
    /// ¿Hay listas de paquetes de apt descargadas? Sin ellas no se sabe qué hay para actualizar hasta buscar.
    fn indices_apt(&self) -> bool;
    /// ¿Es `ruta` (bajo `/dev`) un dispositivo de bloques?
    fn es_bloque(&self, ruta: &Path) -> bool;
    /// Dónde está de verdad `/sys/class/block/NOMBRE` (cuelga de `.../usb<N>/...` si el disco es USB).
    fn sysfs_de_bloque(&self, nombre: &str) -> Option<PathBuf>;
}

// ---------------------------------------------------------------- real

pub(crate) const MARCA_USB: &str = "/etc/solh/usb";

pub(crate) struct LecturasReales;

impl Lecturas for LecturasReales {
    fn hardware(&self) -> Hardware {
        let sys = Path::new("/sys");
        Hardware {
            pci: solh_comun::drivers::dispositivos_pci(sys),
            usb: solh_comun::drivers::dispositivos_usb(sys),
            cpuinfo: std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default(),
        }
    }

    fn usb_en_vivo(&self) -> bool {
        Path::new(MARCA_USB).exists()
    }

    fn indices_apt(&self) -> bool {
        std::fs::read_dir("/var/lib/apt/lists").is_ok_and(|d| {
            d.flatten()
                .any(|e| e.file_name().to_string_lossy().contains("_Packages"))
        })
    }

    fn es_bloque(&self, ruta: &Path) -> bool {
        use std::os::unix::fs::FileTypeExt;
        std::fs::metadata(ruta).is_ok_and(|m| m.file_type().is_block_device())
    }

    fn sysfs_de_bloque(&self, nombre: &str) -> Option<PathBuf> {
        std::fs::canonicalize(Path::new("/sys/class/block").join(nombre)).ok()
    }
}

// ---------------------------------------------------------------- simulado

/// Un portátil de ejemplo: placa NVIDIA (con nouveau), Wi-Fi Intel, un controlador SMBus sin driver, una Brother HL-1210W por USB
/// y un procesador Intel. Es el USB en vivo (así el instalador se puede probar) y tiene los índices de apt. Sus discos son los del
/// `lsblk` de ejemplo de Archivos: `sda` (SATA, interno) y `sdb` (un pendrive).
pub(crate) struct LecturasSimuladas;

fn pci(
    ranura: &str,
    vendor: u16,
    device: u16,
    clase: u32,
    controlador: Option<&str>,
) -> Dispositivo {
    Dispositivo {
        ranura: ranura.into(),
        vendor,
        device,
        clase,
        controlador: controlador.map(String::from),
    }
}

impl Lecturas for LecturasSimuladas {
    fn hardware(&self) -> Hardware {
        Hardware {
            pci: vec![
                pci("0000:00:00.0", 0x8086, 0x9b54, 0x060000, None), // puente del chipset: nunca tiene controlador propio
                pci("0000:00:14.3", 0x8086, 0x06f0, 0x028000, Some("iwlwifi")),
                pci("0000:00:1f.4", 0x8086, 0x06a3, 0x0c0500, None),
                pci("0000:01:00.0", 0x10de, 0x1f95, 0x030000, Some("nouveau")),
            ],
            usb: vec![DispositivoUsb {
                ruta: "1-2".into(), vendor: 0x04f9, producto: 0x0042, fabricante: Some("Brother".into()), nombre: Some("HL-1210W series".into()), interfaces: vec![(0x07, 0x02)],
            }],
            cpuinfo: "processor\t: 0\nvendor_id\t: GenuineIntel\nmodel name\t: Intel(R) Core(TM) i5-10210U (simulado)\n".into(),
        }
    }

    fn usb_en_vivo(&self) -> bool {
        true
    }

    fn indices_apt(&self) -> bool {
        true
    }

    fn es_bloque(&self, ruta: &Path) -> bool {
        ruta.to_str()
            .and_then(|r| r.strip_prefix("/dev/"))
            .is_some_and(|n| self.sysfs_de_bloque(n).is_some())
    }

    fn sysfs_de_bloque(&self, nombre: &str) -> Option<PathBuf> {
        let base = match nombre {
            "sda" | "sda1" => "/sys/devices/pci0000:00/0000:00:17.0/ata1/host0/target0:0:0/0:0:0:0/block/sda",
            "sdb" | "sdb1" => "/sys/devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/target6:0:0/6:0:0:0/block/sdb",
            _ => return None,
        };
        Some(if nombre.ends_with('1') {
            Path::new(base).join(nombre)
        } else {
            PathBuf::from(base)
        })
    }
}
