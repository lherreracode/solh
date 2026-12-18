use super::*;

use crate::lecturas::Equipo;
use crate::ordenes::{Orden, Sistema};

/// `ruta_sysfs` es el destino de `/sys/class/block/<nombre>`: cuelga de `.../usb<N>/...` si el disco está en el bus USB.
pub(crate) fn es_bus_usb(ruta_sysfs: &Path) -> bool {
    ruta_sysfs.components().any(|c| {
        c.as_os_str().to_str().is_some_and(|n| {
            n.len() > 3 && n.starts_with("usb") && n[3..].bytes().all(|b| b.is_ascii_digit())
        })
    })
}

/// SOLH en USB: solo se montan unidades del bus USB, nunca el disco interno del equipo.
pub(crate) fn montaje_permitido(dispositivo: &Path, equipo: &Equipo) -> Resultado<()> {
    if !equipo.usb_en_vivo() {
        return Ok(());
    }
    let nombre = dispositivo
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let destino = equipo.sysfs_de_bloque(nombre).ok_or_else(|| {
        Error::Http(
            403,
            "No se pudo comprobar de qué bus es la unidad.".to_string(),
        )
    })?;
    if es_bus_usb(&destino) {
        Ok(())
    } else {
        Err(Error::Http(
            403,
            "SOLH en USB no monta los discos internos del equipo.".into(),
        ))
    }
}

/// Lo montado en `--simular` (lo cambian `udisksctl mount|unmount` simulados y lo lee el `lsblk` de ejemplo).
static MONTADAS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// `lsblk --json` del equipo de ejemplo: un disco SATA con el sistema y un pendrive.
fn lsblk_simulado() -> String {
    let montadas = crate::bloquear(&MONTADAS);
    let punto = |ruta: &str, donde: &str| {
        if montadas.iter().any(|m| m == ruta) {
            json!(donde)
        } else {
            Value::Null
        }
    };
    json!({ "blockdevices": [
        { "path": "/dev/sda", "label": null, "type": "disk", "fstype": null, "mountpoint": null, "fsavail": null, "size": 512_110_190_592u64 },
        { "path": "/dev/sda1", "label": null, "type": "part", "fstype": "ext4", "mountpoint": "/", "fsavail": 301_000_000_000u64, "size": 512_109_142_016u64 },
        { "path": "/dev/sdb", "label": null, "type": "disk", "fstype": null, "mountpoint": null, "fsavail": null, "size": 15_938_355_200u64 },
        { "path": "/dev/sdb1", "label": "PENDRIVE", "type": "part", "fstype": "vfat", "mountpoint": punto("/dev/sdb1", "/media/solh/PENDRIVE"),
          "fsavail": if montadas.is_empty() { Value::Null } else { json!(9_400_000_000u64) }, "size": 15_937_306_624u64, "hotplug": true },
    ] }).to_string()
}

pub fn unidades(p: &http::Peticion, sis: &Sistema, equipo: &Equipo) -> Resultado<Value> {
    if p.metodo == "POST" {
        let accion = p.param("accion").unwrap_or("");
        let ruta = p.param("ruta").unwrap_or("");
        if !matches!(accion, "mount" | "unmount")
            || !Path::new(ruta).starts_with("/dev")
            || !equipo.es_bloque(Path::new(ruta))
        {
            return Err(invalido("Unidad o acción no válida."));
        }
        if accion == "mount" {
            montaje_permitido(Path::new(ruta), equipo)?;
        }
        let (montar, dispositivo) = (accion == "mount", ruta.to_string());
        let orden = Orden::nueva("udisksctl")
            .args([accion, "-b", ruta, "--no-user-interaction"])
            .al_simular(move || {
                let mut m = crate::bloquear(&MONTADAS);
                m.retain(|x| *x != dispositivo);
                if montar {
                    m.push(dispositivo.clone());
                }
            });
        if let Err(e) = sis.ejecutar(&orden) {
            let texto = e.texto("udisksctl");
            // La lista de una ventana abierta puede estar atrasada (otra ventana, otra app o `udisksctl` montó o desmontó antes). Si la unidad ya
            // está como se pidió, no hay error: se devuelve la lista actual y la interfaz se pone al día.
            let ya_estaba = if montar {
                texto.contains("UDisks2.Error.AlreadyMounted")
            } else {
                texto.contains("UDisks2.Error.NotMounted")
            };
            if !ya_estaba {
                return Err(Error::Http(403, texto));
            }
        }
    }
    let consulta = Orden::nueva("lsblk")
        .args([
            "--json",
            "--bytes",
            "--list",
            "--output",
            "PATH,LABEL,TYPE,FSTYPE,MOUNTPOINT,FSAVAIL,SIZE,HOTPLUG",
        ])
        .si_simula(lsblk_simulado());
    let salida = sis
        .ejecutar(&consulta)
        .map_err(|_| Error::Http(500, "No se pudieron consultar las unidades.".into()))?;
    serde_json::from_str(&salida)
        .map_err(|_| Error::Http(500, "Respuesta inválida de lsblk.".into()))
}
