//! Elección de la placa de video para el compositor (labwc) cuando el equipo tiene más de una y la primaria no sirve.
//!
//! Caso real: una RTX 3070 (la que la BIOS usa para arrancar, `boot_vga`) sin su driver cargado y una Radeon integrada con `amdgpu` funcionando: el servidor gráfico
//! toma la primaria y no arranca aunque la otra placa esté sana. Si hay una placa de video PCI **sin** dispositivo DRM y otra **con** él, se le indica a labwc
//! (`WLR_DRM_DEVICES`) los dispositivos que sí funcionan. Si todo está normal, no se toca nada.
//!
//! Con **varias** placas que funcionan (p. ej. la misma RTX 3070 con el driver `nvidia` y la Radeon integrada, cada una con monitores), dejar que labwc las
//! detectara solo dejaba monitores en negro: se le pasan todas en `WLR_DRM_DEVICES` (primero la de arranque, que dibuja) y el puntero lo dibuja el compositor
//! (`WLR_NO_HARDWARE_CURSORS`, ver `varias_placas`), porque el cursor por hardware entre placas distintas falla. Era el arreglo que había que escribir a mano en
//! `/etc/solh/labwc/environment` después de instalar.
//!
//! Antes de decidir se espera a que los drivers terminen de cargar (`esperar_placas`): `nvidia_drm` lo carga `systemd-modules-load` y puede llegar en el mismo
//! segundo en que arranca la sesión. Si se decidía antes, la placa a medio cargar parecía «sin driver» y labwc quedaba atado a una sola: los monitores de la otra
//! quedaban en negro.
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

fn leer(ruta: &Path) -> String {
    fs::read_to_string(ruta)
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// Dispositivos `cardN` del subsistema DRM (sin las salidas `cardN-HDMI-A-1`), ordenados por número.
fn tarjetas(sysfs: &Path) -> Vec<String> {
    let mut v: Vec<(u32, String)> = fs::read_dir(sysfs.join("class/drm"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            let num = n.strip_prefix("card")?.parse::<u32>().ok()?;
            Some((num, n))
        })
        .collect();
    v.sort();
    v.into_iter().map(|(_, n)| n).collect()
}

fn con_monitor(sysfs: &Path, tarjeta: &str) -> bool {
    fs::read_dir(sysfs.join("class/drm"))
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.starts_with(&format!("{tarjeta}-")) && leer(&e.path().join("status")) == "connected"
        })
}

/// Una placa de video PCI (clase `0x03`): su `cardN` si ya tiene dispositivo DRM, si tiene un driver asociado y si la BIOS arrancó con ella (`boot_vga`).
struct Placa {
    tarjeta: Option<String>,
    con_driver: bool,
    arranque: bool,
}

fn placas(sysfs: &Path) -> Vec<Placa> {
    let Ok(dir) = fs::read_dir(sysfs.join("bus/pci/devices")) else {
        return Vec::new();
    };
    dir.flatten()
        .filter(|e| leer(&e.path().join("class")).starts_with("0x03"))
        .map(|e| {
            let p = e.path();
            let tarjeta = fs::read_dir(p.join("drm"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|x| x.file_name().to_string_lossy().into_owned())
                .find(|n| {
                    n.strip_prefix("card")
                        .is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
                });
            Placa {
                tarjeta,
                con_driver: p.join("driver").exists(),
                arranque: leer(&p.join("boot_vga")) == "1",
            }
        })
        .collect()
}

/// ¿Hay que seguir esperando? Una placa con driver pero todavía sin DRM está cargando (p. ej. `nvidia` ya está y `nvidia_drm` no): se la espera hasta
/// `con_driver`. Una sin driver puede estar a la espera de udev: se la espera hasta `sin_driver`, más corto, porque en el caso real (driver no instalado) no llega nunca.
fn hay_que_esperar(
    sysfs: &Path,
    pasado: Duration,
    con_driver: Duration,
    sin_driver: Duration,
) -> bool {
    placas(sysfs)
        .iter()
        .filter(|p| p.tarjeta.is_none())
        .any(|p| pasado < if p.con_driver { con_driver } else { sin_driver })
}

/// Espera (consultando `/sys` cada 100 ms) a que las placas de video terminen de cargar su driver DRM, con los topes de `hay_que_esperar`. Devuelve lo esperado.
pub fn esperar_placas(sysfs: &Path, con_driver: Duration, sin_driver: Duration) -> Duration {
    let inicio = Instant::now();
    while hay_que_esperar(sysfs, inicio.elapsed(), con_driver, sin_driver) {
        std::thread::sleep(Duration::from_millis(100));
    }
    inicio.elapsed()
}

/// `/dev/dri/cardN[:/dev/dri/cardM…]` que el compositor debe usar (en `WLR_DRM_DEVICES`), si hay una placa de video PCI sin DRM y otra con él, o dos o más con DRM
/// (`varias_placas`). Con una sola placa que funciona y ninguna rota no se toca nada. Van **todas** las
/// placas PCI que funcionan (no los `cardN` sin placa PCI, como `simpledrm`), para que ningún monitor quede en negro. La primera es la que dibuja (wlroots
/// renderiza con ella): la de arranque si funciona, si no una con monitor, si no la de número menor.
pub fn tarjeta_utilizable(sysfs: &Path) -> Option<String> {
    let lista = placas(sysfs);
    if !lista.iter().any(|p| p.tarjeta.is_none())
        && lista.iter().filter(|p| p.tarjeta.is_some()).count() < 2
    {
        return None;
    }
    let mut utiles: Vec<(bool, bool, u32, &str)> = lista
        .iter()
        .filter_map(|p| {
            let t = p.tarjeta.as_deref()?;
            let n = t.strip_prefix("card")?.parse().ok()?;
            Some((!p.arranque, !con_monitor(sysfs, t), n, t))
        })
        .collect();
    utiles.sort();
    if utiles.is_empty() {
        return None;
    }
    Some(
        utiles
            .iter()
            .map(|(_, _, _, t)| format!("/dev/dri/{t}"))
            .collect::<Vec<_>>()
            .join(":"),
    )
}

/// ¿Hay dos o más placas de video PCI con DRM? Entonces labwc dibuja el puntero (`WLR_NO_HARDWARE_CURSORS`): el cursor por hardware entre placas distintas
/// (NVIDIA + Radeon) dejaba la sesión sin arrancar o con monitores en negro.
pub fn varias_placas(sysfs: &Path) -> bool {
    placas(sysfs).iter().filter(|p| p.tarjeta.is_some()).count() >= 2
}

/// Fabricantes PCI de las placas de video de las máquinas virtuales: QEMU/virtio, la VGA estándar de QEMU (bochs), QXL, VMware y VirtualBox.
const VIRTUALES: [&str; 5] = ["0x1af4", "0x1234", "0x1b36", "0x15ad", "0x80ee"];

/// ¿La placa de video es la de una máquina virtual? En ellas el «plano de cursor» de la GPU virtual muestra el puntero de Wayland invertido y con la punta en otro
/// lugar (los clics caen donde no se ve el puntero): el compositor debe dibujarlo él mismo (`WLR_NO_HARDWARE_CURSORS`). En un equipo real se deja el cursor por hardware.
pub fn es_virtual(sysfs: &Path) -> bool {
    tarjetas(sysfs).iter().any(|t| {
        VIRTUALES.contains(&leer(&sysfs.join("class/drm").join(t).join("device/vendor")).as_str())
    })
}

