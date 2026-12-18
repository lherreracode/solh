//! Detección PCI preliminar. La validación del cómputo corresponde a Vulkan.

use std::fs;
use std::io;
use std::path::Path;

use serde_json::{json, Value};

pub use ia_vulkan::es_rtx_3070;

pub fn estado(simulado: bool) -> Value {
    estado_en(simulado, Path::new("/sys/bus/pci/devices"))
}

/// Igual que [`estado`], con el bus PCI en `pci` (así se prueba con un sysfs falso).
fn estado_en(simulado: bool, pci: &Path) -> Value {
    let (gpus, mensaje) = if simulado {
        (
            vec![],
            "Diagnóstico de GPU desactivado en modo simulación.".to_owned(),
        )
    } else {
        match detectar(pci) {
            Ok(gpus) if gpus.is_empty() => (
                gpus,
                "Se requiere una NVIDIA GeForce RTX 3070. No se detectó una en el bus PCI."
                    .to_owned(),
            ),
            Ok(gpus) => (
                gpus,
                "RTX 3070 detectada. Ejecutá solh-ia vector-add para validar el cómputo."
                    .to_owned(),
            ),
            Err(error) => (
                vec![],
                format!(
                    "No se pudo consultar el bus PCI ({}): {error}",
                    pci.display()
                ),
            ),
        }
    };
    let controladores_pci: Vec<_> = gpus
        .iter()
        .map(|direccion| {
            let controlador = fs::read_link(pci.join(direccion).join("driver"))
                .ok()
                .and_then(|ruta| {
                    ruta.file_name()
                        .map(|nombre| nombre.to_string_lossy().into_owned())
                });
            json!({ "direccion": direccion, "controlador": controlador })
        })
        .collect();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "simulado": simulado,
        "backend": "no disponible",
        "gpus": gpus,
        "controladores_pci": controladores_pci,
        "mensaje": mensaje
    })
}

/// Las GPU NVIDIA del bus que son una RTX 3070. Un dispositivo que no se puede leer (se quitó mientras se recorría, o el
/// núcleo no expone su `vendor`) se salta: no debe impedir ver las demás. Solo falla si no se puede listar el bus.
fn detectar(pci: &Path) -> io::Result<Vec<String>> {
    let mut gpus = Vec::new();
    for entrada in fs::read_dir(pci)? {
        let Ok(entrada) = entrada else { continue };
        let ruta = entrada.path();
        let Ok(fabricante) = fs::read_to_string(ruta.join("vendor")) else {
            continue;
        };
        let Ok(dispositivo) = fs::read_to_string(ruta.join("device")) else {
            continue;
        };
        let id = |valor: &str| u32::from_str_radix(valor.trim().strip_prefix("0x")?, 16).ok();
        if id(&fabricante)
            .zip(id(&dispositivo))
            .is_some_and(|(v, d)| es_rtx_3070(v, d))
        {
            gpus.push(entrada.file_name().to_string_lossy().into_owned());
        }
    }
    gpus.sort_unstable();
    Ok(gpus)
}

