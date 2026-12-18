//! Configuración (solh.json). Rechaza claves desconocidas y valores inválidos para detectar errores de escritura.
use crate::sistema::R;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::Path;

pub const ACCEL: [&str; 5] = ["auto", "kvm", "hvf", "whpx", "tcg"];
pub const GPU: [&str; 3] = ["auto", "3d", "2d"];
pub const DISPLAY: [&str; 4] = ["auto", "gtk", "sdl", "cocoa"];
pub const AUDIO: [&str; 8] = [
    "auto",
    "none",
    "pipewire",
    "pa",
    "alsa",
    "coreaudio",
    "dsound",
    "sdl",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Cfg {
    pub graphics: bool,
    pub fullscreen: bool,
    pub memory_mib: i64,
    pub cpus: i64,
    pub accel: String,
    pub gpu: String,
    pub display: String,
    pub audio: String,
    pub ephemeral: bool,
    pub image_dir: Option<String>,
    pub state_dir: Option<String>,
    pub qemu_dir: Option<String>,
    pub machine: BTreeMap<String, String>,
    pub cpu_model: Option<String>,
    pub kernel_cmdline: String,
    pub disk_interface: String,
    pub ancho: i64,
    /// Salidas de video de la VM (`--monitores N`): sirve para probar varios monitores sin tener varios.
    pub monitores: i64,
    pub alto: i64,
    /// Tal como se escribe: `1.25`, `2`, `1.0`. Se pasa al invitado en `solh.escala=`.
    pub escala: serde_json::Number,
    pub gdk_backend: Option<String>,
    pub net_enabled: bool,
    pub net_model: String,
    pub net_mode: String,
    /// Puerto de tu PC (solo 127.0.0.1) que llega al SSH de la VM; 0 lo desactiva. Solo con red `user`.
    pub net_ssh_port: u16,
    pub rng: bool,
    pub usb_devices: Vec<String>,
    pub extra_qemu_args: Vec<String>,
}

fn por_omision() -> Value {
    json!({
        "graphics": true, "fullscreen": true, "memory_mib": 4096, "cpus": 2, "accel": "auto", "gpu": "auto", "display": "auto", "audio": "auto",
        "ephemeral": false, "image_dir": null, "state_dir": null, "qemu_dir": null,
        "machine": {"amd64": "q35", "arm64": "virt"}, "cpu_model": null,
        "kernel_cmdline": "root=/dev/vda rw rootfstype=ext4 quiet splash loglevel=3 vt.global_cursor_default=0", "disk_interface": "virtio",
        "resolucion": {"ancho": 1280, "alto": 800}, "escala": 1.0, "gdk_backend": null,
        "network": {"enabled": true, "model": "virtio-net-pci", "mode": "user", "ssh_port": 0},
        "rng": true, "usb_devices": ["usb-kbd", "usb-tablet"], "extra_qemu_args": [],
    })
}

impl Cfg {
    #[cfg(test)]
    pub fn por_omision() -> Cfg {
        tipado(&por_omision()).expect("los valores por omisión son válidos")
    }
}

fn texto(v: &Value, k: &str) -> R<String> {
    v[k].as_str()
        .map(String::from)
        .ok_or_else(|| format!("solh.json: '{k}' debe ser un texto."))
}
fn texto_opc(v: &Value, k: &str) -> R<Option<String>> {
    match &v[k] {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s.clone())),
        _ => Err(format!("solh.json: '{k}' debe ser un texto o null.")),
    }
}
fn booleano(v: &Value, k: &str) -> R<bool> {
    v[k].as_bool()
        .ok_or_else(|| format!("solh.json: '{k}' debe ser true o false."))
}
fn entero(v: &Value, k: &str) -> R<i64> {
    v[k].as_i64()
        .ok_or_else(|| format!("solh.json: '{}' debe ser un entero.", k.replace('/', ".")))
}
fn lista(v: &Value, k: &str) -> R<Vec<String>> {
    v[k].as_array()
        .and_then(|a| a.iter().map(|x| x.as_str().map(String::from)).collect())
        .ok_or_else(|| format!("solh.json: '{k}' debe ser una lista de textos."))
}

fn tipado(c: &Value) -> R<Cfg> {
    for (clave, permitidos) in [
        ("accel", &ACCEL[..]),
        ("gpu", &GPU[..]),
        ("display", &DISPLAY[..]),
        ("audio", &AUDIO[..]),
    ] {
        if !c[clave].as_str().is_some_and(|s| permitidos.contains(&s)) {
            return Err(format!(
                "solh.json: '{clave}' debe ser uno de {}.",
                permitidos.join(", ")
            ));
        }
    }
    if !c["fullscreen"].is_boolean() {
        return Err("solh.json: 'fullscreen' debe ser true o false.".into());
    }
    let (memory_mib, cpus) = (entero(c, "memory_mib")?, entero(c, "cpus")?);
    if memory_mib < 256 || cpus < 1 {
        return Err("solh.json: usar al menos 256 MiB y una CPU.".into());
    }
    let mut dim = [0i64; 2];
    for (i, k) in ["ancho", "alto"].iter().enumerate() {
        match c["resolucion"][k]
            .as_i64()
            .filter(|n| (320..=7680).contains(n))
        {
            Some(n) => dim[i] = n,
            None => {
                return Err(format!(
                    "solh.json: 'resolucion.{k}' debe ser un entero entre 320 y 7680."
                ))
            }
        }
    }
    let escala = match &c["escala"] {
        Value::Number(n) if n.as_f64().is_some_and(|f| (0.5..=4.0).contains(&f)) => n.clone(),
        _ => return Err("solh.json: 'escala' debe ser un número entre 0,5 y 4.".into()),
    };
    let gdk_backend = texto_opc(c, "gdk_backend")?;
    if !matches!(gdk_backend.as_deref(), None | Some("x11") | Some("wayland")) {
        return Err("solh.json: 'gdk_backend' debe ser null, x11 o wayland.".into());
    }
    let machine: BTreeMap<String, String> = c["machine"]
        .as_object()
        .ok_or("solh.json: 'machine' debe ser un objeto.")?
        .iter()
        .map(|(k, v)| {
            v.as_str()
                .map(|s| (k.clone(), s.to_string()))
                .ok_or_else(|| format!("solh.json: 'machine.{k}' debe ser un texto."))
        })
        .collect::<R<_>>()?;
    let net = &c["network"];
    let net_ssh_port = match entero(net, "ssh_port")? { 0 => 0, n @ 1024..=65535 => n as u16, _ => return Err("solh.json: 'network.ssh_port' debe ser 0 (sin reenvío) o un puerto entre 1024 y 65535.".into()) };
    Ok(Cfg {
        graphics: booleano(c, "graphics")?,
        fullscreen: booleano(c, "fullscreen")?,
        memory_mib,
        cpus,
        accel: texto(c, "accel")?,
        gpu: texto(c, "gpu")?,
        display: texto(c, "display")?,
        audio: texto(c, "audio")?,
        ephemeral: booleano(c, "ephemeral")?,
        image_dir: texto_opc(c, "image_dir")?,
        state_dir: texto_opc(c, "state_dir")?,
        qemu_dir: texto_opc(c, "qemu_dir")?,
        machine,
        cpu_model: texto_opc(c, "cpu_model")?,
        kernel_cmdline: texto(c, "kernel_cmdline")?,
        disk_interface: texto(c, "disk_interface")?,
        ancho: dim[0],
        alto: dim[1],
        monitores: 1,
        escala,
        gdk_backend,
        net_enabled: booleano(net, "enabled")?,
        net_model: texto(net, "model")?,
        net_mode: texto(net, "mode")?,
        net_ssh_port,
        rng: booleano(c, "rng")?,
        usb_devices: lista(c, "usb_devices")?,
        extra_qemu_args: lista(c, "extra_qemu_args")?,
    })
}

/// Mezcla los valores por omisión con solh.json. Sin archivo, se usan los de por omisión.
pub fn cargar(ruta: Option<&Path>) -> R<Cfg> {
    let mut cfg = por_omision();
    let Some(ruta) = ruta.filter(|r| r.is_file()) else {
        return tipado(&cfg);
    };
    let texto = std::fs::read_to_string(ruta).map_err(|e| e.to_string())?;
    let datos: Value =
        serde_json::from_str(&texto).map_err(|e| format!("solh.json no es JSON válido: {e}"))?;
    let Value::Object(datos) = datos else {
        return Err("solh.json debe ser un objeto.".into());
    };
    let base = cfg.as_object_mut().unwrap();
    for (clave, valor) in datos {
        let Some(actual) = base.get_mut(&clave) else {
            return Err(format!("solh.json: clave desconocida '{clave}'."));
        };
        match (actual.as_object_mut(), valor) {
            (Some(destino), Value::Object(nuevo)) => {
                let mut desconocidas: Vec<&String> =
                    nuevo.keys().filter(|k| !destino.contains_key(*k)).collect();
                if !desconocidas.is_empty() {
                    desconocidas.sort();
                    return Err(format!(
                        "solh.json: claves desconocidas en '{clave}': {}",
                        desconocidas
                            .iter()
                            .map(|s| s.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                destino.extend(nuevo.into_iter().collect::<Map<String, Value>>());
            }
            (Some(_), _) => return Err(format!("solh.json: '{clave}' debe ser un objeto.")),
            (None, v) => *actual = v,
        }
    }
    tipado(&cfg)
}

