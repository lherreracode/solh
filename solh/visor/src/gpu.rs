//! ¿Dibuja el escritorio con GPU? Lo decide Chromium solo; esto solo sirve para avisarle al shell (`<html data-gpu="0">`, que apaga los desenfoques) y para
//! respetar `SOLH_VISOR_GPU=0` (`--disable-gpu`).
//!
//! Del visor de WebKit se porta la detección (`SOLH_VISOR_GPU`, nodo `/dev/dri/renderD*` y driver probado). Se descartan los ajustes que solo existían por
//! WebKitGTK: `GSK_RENDERER`, `LIBGL_ALWAYS_SOFTWARE`, `WEBKIT_DISABLE_COMPOSITING_MODE` y `WEBKIT_WEB_RENDER_DEVICE_FILE` (elegir la placa principal en
//! equipos de dos GPU: Chromium elige el dispositivo por su cuenta con ANGLE/Vulkan).
#![cfg_attr(not(feature = "gui"), allow(dead_code))]
use std::path::Path;

/// `SOLH_VISOR_GPU=0` (o `no`) apaga la GPU; `1` (o `si`) la fuerza. Sin la variable, `None`.
pub fn orden() -> Option<bool> {
    match std::env::var("SOLH_VISOR_GPU").as_deref() {
        Ok("0") | Ok("no") => Some(false),
        Ok("1") | Ok("si") => Some(true),
        _ => None,
    }
}

/// ¿Se espera que el dibujo sea por GPU? Con nodo de render y alguna placa con un driver probado.
pub fn usar_gpu() -> bool {
    if let Some(o) = orden() {
        return o;
    }
    let hay_render = std::fs::read_dir("/dev/dri").is_ok_and(|d| {
        d.flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("renderD") && e.path().exists())
    });
    hay_render && gpu_probada(&placas(Path::new("/sys/class/drm")))
}

/// ¿Hay una placa Intel con su driver (`i915` o `xe`)? Solo ahí se pide la decodificación de video por hardware (VA-API con `intel-media-va-driver`).
pub fn hay_intel() -> bool {
    placas(Path::new("/sys/class/drm"))
        .iter()
        .any(|(v, d)| v == "0x8086" && matches!(d.as_str(), "i915" | "xe"))
}

/// (vendor, driver) de cada `cardN` de `drm` (sin los conectores `cardN-HDMI-A-1`…).
fn placas(drm: &Path) -> Vec<(String, String)> {
    let Ok(d) = std::fs::read_dir(drm) else {
        return Vec::new();
    };
    d.flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with("card") && !n.contains('-'))
        })
        .map(|e| {
            let disp = e.path().join("device");
            let vendor = std::fs::read_to_string(disp.join("vendor"))
                .map(|v| v.trim().to_string())
                .unwrap_or_default();
            let driver = std::fs::read_link(disp.join("driver"))
                .ok()
                .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            (vendor, driver)
        })
        .collect()
}

/// Drivers con los que se probó dibujar por GPU: virtio (QEMU con virgl), AMD, Intel o el NVIDIA propietario.
fn driver_con_gpu(vendor: &str, driver: &str) -> bool {
    vendor == "0x1af4"
        || matches!(
            driver,
            "virtio_gpu" | "virtio-pci" | "amdgpu" | "i915" | "xe" | "nvidia"
        )
}

fn gpu_probada(placas: &[(String, String)]) -> bool {
    !placas.iter().any(|(_, d)| d == "nouveau") && placas.iter().any(|(v, d)| driver_con_gpu(v, d))
}

