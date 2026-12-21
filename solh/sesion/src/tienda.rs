//! Ayudante con privilegios de la Tienda: `sudo solh-admin tienda ACCIÓN [PAQUETE…]`. `solhd` (que corre como el usuario `solh`) lo llama con
//! `sudo -n`; la regla de sudoers solo permite este subcomando, y aquí se decide qué se puede hacer:
//!
//!   indices                       apt-get update
//!   instalar PAQ…                 update + install (sin paquetes recomendados)
//!   instalar-completo PAQ…        igual, con los recomendados (para programas grandes como LibreOffice)
//!   quitar PAQ…                   remove --autoremove, y se aborta si apt quitaría algo crítico para SOLH
//!   actualizar [PAQ…]             sin paquetes: update + upgrade de todo el sistema; con paquetes: solo esos, si ya están instalados
//!
//! Los paquetes se validan contra el catálogo del sistema (`/usr/share/solh/tienda/catalogo.json`, propiedad de root): un paquete que no figure
//! ahí no se instala ni se quita, aunque `solhd` lo pida. El ayudante no ejecuta ningún programa que no sea `apt-get` (y `dpkg-query`, solo para leer).
//!
//! Una app del catálogo puede traer `"con_nvidia": [PAQ…]`: paquetes que se agregan al instalarla **solo si el equipo ya tiene el driver NVIDIA**
//! (`nvidia-driver` instalado). Es para IA LH, que necesita `nvidia-vulkan-icd`: como dependencia fija arrastraría `glx-alternative-nvidia`, que pasa
//! el GL del equipo a NVIDIA (prioridad 100) también en equipos AMD o Intel. Esos paquetes no se quitan al quitar la app: son parte del driver.
use std::collections::BTreeSet;
use std::process::{Command, Stdio};

const CATALOGO: &str = "/usr/share/solh/tienda/catalogo.json";
const MAX_PAQUETES: usize = 24;

/// Nombre de paquete de Debian: minúsculas, números, «+», «-» y «.»; empieza con letra o número.
pub fn nombre_valido(p: &str) -> bool {
    let b = p.as_bytes();
    !b.is_empty()
        && b.len() <= 100
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.')
        })
}

/// Todos los paquetes que menciona el catálogo.
pub fn paquetes_del_catalogo(json: &str) -> Result<BTreeSet<String>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("Catálogo no válido: {e}"))?;
    let apps = v["apps"].as_array().ok_or("El catálogo no tiene «apps».")?;
    let mut s = BTreeSet::new();
    for a in apps {
        for p in a["paquetes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str())
        {
            if !nombre_valido(p) {
                return Err(format!("Nombre de paquete no válido en el catálogo: {p}"));
            }
            s.insert(p.to_string());
        }
    }
    Ok(s)
}

/// Paquetes `con_nvidia` de las apps del catálogo que se piden (sin repetir y sin los ya pedidos). Valida los nombres igual que `paquetes_del_catalogo`.
pub fn paquetes_con_nvidia(json: &str, pedidos: &[String]) -> Result<Vec<String>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("Catálogo no válido: {e}"))?;
    let mut extra = Vec::new();
    for a in v["apps"].as_array().into_iter().flatten() {
        let pide = a["paquetes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str())
            .any(|p| pedidos.iter().any(|x| x == p));
        if !pide {
            continue;
        }
        for p in a["con_nvidia"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str())
        {
            if !nombre_valido(p) {
                return Err(format!("Nombre de paquete no válido en el catálogo: {p}"));
            }
            if !pedidos.iter().any(|x| x == p) && !extra.iter().any(|x: &String| x == p) {
                extra.push(p.to_string());
            }
        }
    }
    Ok(extra)
}

/// `true` si dpkg tiene el paquete instalado (salida de `dpkg-query -W -f ${Status}`).
fn instalado(paquete: &str) -> bool {
    Command::new("dpkg-query")
        .args(["-W", "-f", "${Status}", paquete])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|o| {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout).ends_with("install ok installed")
        })
}

/// Paquetes sin los que SOLH no arranca o no se puede administrar: si apt quisiera quitar alguno, no se sigue.
const CRITICOS: &[&str] = &[
    "labwc",
    "libwlroots",
    "xwayland",
    "network-manager",
    "systemd",
    "linux-image",
    "linux-base",
    "grub",
    "shim",
    "libc6",
    "libpam",
    "solh-cef",
    "gstreamer1.0-libav",
    "bubblewrap",
    "plymouth",
    "solh-base",
    "solhd",
    "solh-sesion",
    "dbus",
    "udev",
    "sudo",
    "apt",
    "dpkg",
    "bash",
    "coreutils",
    "docker",
    "docker.io",
    "libgl1-mesa-dri",
    "mesa-",
    "libx11",
    "initramfs-tools",
    "util-linux",
    "login",
    "passwd",
    "cryptsetup",
    "e2fsprogs",
    "firmware-",
    "pipewire",
    "wireplumber",
    "udisks2",
    "nodejs",
];

/// Nombres que apt dice que quitaría («Remv paquete [versión]»), en una simulación (`apt-get -s`).
pub fn quitaria(simulacion: &str) -> Vec<String> {
    simulacion
        .lines()
        .filter_map(|l| l.strip_prefix("Remv "))
        .filter_map(|r| r.split_whitespace().next())
        .map(String::from)
        .collect()
}

/// Nombres que apt dice que instalaría o actualizaría («Inst paquete …»), en una simulación (`apt-get -s`).
pub fn instalaria(simulacion: &str) -> Vec<String> {
    simulacion
        .lines()
        .filter_map(|l| l.strip_prefix("Inst "))
        .filter_map(|r| r.split_whitespace().next())
        .map(String::from)
        .collect()
}

/// El motor web del escritorio es `solh-cef`: solo se puede quitar si la misma operación instala `solh-webkit`, la vuelta atrás de `PLAN-CHROMIUM.md`.
const MOTOR_ACTUAL: &str = "solh-cef";
const MOTOR_ANTERIOR: &str = "solh-webkit";

fn es_de(p: &str, c: &str) -> bool {
    p == c || p.starts_with(&format!("{c}-")) || (c.ends_with('-') && p.starts_with(c))
}

/// Primer paquete crítico entre los que se quitarían, si lo hay (los pedidos explícitamente no cuentan: ya pasaron la validación del catálogo).
/// `instalaria` son los que la misma operación instala: con `solh-webkit` entre ellos, `solh-cef` deja de ser crítico.
pub fn critico_entre(
    quitaria: &[String],
    pedidos: &[String],
    instalaria: &[String],
) -> Option<String> {
    let vuelve_atras = instalaria.iter().any(|p| p == MOTOR_ANTERIOR);
    quitaria
        .iter()
        .filter(|p| !pedidos.contains(p))
        .filter(|p| !(vuelve_atras && es_de(p, MOTOR_ACTUAL)))
        .find(|p| CRITICOS.iter().any(|c| es_de(p, c)))
        .cloned()
}

fn validar(pedidos: &[String], permitidos: &BTreeSet<String>) -> Result<(), String> {
    if pedidos.is_empty() {
        return Err("Falta el nombre de al menos un paquete.".into());
    }
    if pedidos.len() > MAX_PAQUETES {
        return Err("Son demasiados paquetes.".into());
    }
    for p in pedidos {
        if !nombre_valido(p) {
            return Err(format!("Nombre de paquete no válido: {p}"));
        }
        if !permitidos.contains(p) {
            return Err(format!("«{p}» no figura en el catálogo de la Tienda."));
        }
    }
    Ok(())
}

/// Órdenes de `apt-get` (sin el programa) para una acción. `Err` si la acción o los paquetes no son válidos.
pub fn ordenes(
    accion: &str,
    pedidos: &[String],
    permitidos: &BTreeSet<String>,
) -> Result<Vec<Vec<String>>, String> {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let con = |base: &[&str]| {
        let mut o = v(base);
        o.extend(pedidos.iter().cloned());
        o
    };
    match accion {
        "indices" => Ok(vec![v(&["update"])]),
        "instalar" | "instalar-completo" => {
            validar(pedidos, permitidos)?;
            let base: &[&str] = if accion == "instalar" {
                &["install", "-y", "--no-install-recommends"]
            } else {
                &["install", "-y"]
            };
            Ok(vec![v(&["update"]), con(base)])
        }
        "quitar" => {
            validar(pedidos, permitidos)?;
            Ok(vec![con(&["remove", "-y", "--autoremove"])])
        }
        // `full-upgrade` puede quitar paquetes (así puede entrar un cambio de motor); `ejecutar` lo simula antes y frena si toca algo crítico.
        "actualizar" if pedidos.is_empty() => Ok(vec![v(&["update"]), v(&["full-upgrade", "-y"])]),
        "actualizar" => {
            validar(pedidos, permitidos)?;
            Ok(vec![con(&["install", "-y", "--only-upgrade"])])
        }
        _ => Err(format!("Acción de la Tienda desconocida: {accion}")),
    }
}

/// ¿Esta orden de apt puede quitar paquetes? Entonces se simula antes de hacerla (ver `critico_entre`).
pub fn se_simula(orden: &[String]) -> bool {
    matches!(
        orden.first().map(String::as_str),
        Some("remove" | "full-upgrade")
    )
}

fn apt(args: &[String]) -> Command {
    let mut c = Command::new("/usr/bin/apt-get");
    c.env("DEBIAN_FRONTEND", "noninteractive")
        .env("APT_LISTCHANGES_FRONTEND", "none")
        .env("LC_ALL", "es_AR.UTF-8")
        // Las actualizaciones automáticas pueden tener tomado dpkg: se espera en vez de fallar.
        .args([
            "-o",
            "DPkg::Lock::Timeout=300",
            "-o",
            "Dpkg::Options::=--force-confold",
            "-o",
            "Dpkg::Options::=--force-confdef",
            "-o",
            "Dpkg::Use-Pty=0",
        ])
        .args(args);
    c
}

pub fn ejecutar(args: &[String]) -> i32 {
    let Some(accion) = args.first() else {
        eprintln!("Uso: solh-admin tienda indices|instalar|instalar-completo|quitar|actualizar [PAQUETE…]");
        return 2;
    };
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("Este comando necesita privilegios (lo llama solhd con sudo).");
        return 1;
    }
    let pedidos = &args[1..];
    let (catalogo, permitidos) = match std::fs::read_to_string(CATALOGO)
        .map_err(|e| format!("No se pudo leer {CATALOGO}: {e}"))
        .and_then(|t| paquetes_del_catalogo(&t).map(|p| (t, p)))
    {
        Ok(c) => c,
        Err(m) => {
            eprintln!("{m}");
            return 1;
        }
    };
    let mut ordenes = match ordenes(accion, pedidos, &permitidos) {
        Ok(o) => o,
        Err(m) => {
            eprintln!("{m}");
            return 2;
        }
    };
    if accion.starts_with("instalar") && instalado("nvidia-driver") {
        match paquetes_con_nvidia(&catalogo, pedidos) {
            Ok(extra) if !extra.is_empty() => {
                println!(
                    "El equipo tiene el driver NVIDIA: se agrega {}.",
                    extra.join(", ")
                );
                if let Some(o) = ordenes.last_mut() {
                    o.extend(extra);
                }
            }
            Ok(_) => {}
            Err(m) => {
                eprintln!("{m}");
                return 1;
            }
        }
    }
    for o in &ordenes {
        // Lo que puede quitar paquetes se simula justo antes (después del `update`): si apt quitaría algo que SOLH necesita, no se hace.
        if se_simula(o) {
            let mut sim = o.clone();
            sim.insert(0, "-s".into());
            match apt(&sim).stdin(Stdio::null()).output() {
                Ok(r) if r.status.success() => {
                    let sim = String::from_utf8_lossy(&r.stdout);
                    if let Some(p) = critico_entre(&quitaria(&sim), pedidos, &instalaria(&sim)) {
                        let que = if accion == "quitar" {
                            "No se quita"
                        } else {
                            "No se actualiza"
                        };
                        eprintln!("{que}: apt también quitaría «{p}», que SOLH necesita.");
                        return 3;
                    }
                }
                Ok(r) => {
                    eprintln!("{}", String::from_utf8_lossy(&r.stderr));
                    return r.status.code().unwrap_or(1);
                }
                Err(e) => {
                    eprintln!("No se pudo ejecutar apt-get: {e}");
                    return 127;
                }
            }
        }
        println!("$ apt-get {}", o.join(" "));
        match apt(o).stdin(Stdio::null()).status() {
            Ok(s) if s.success() => {}
            Ok(s) => return s.code().unwrap_or(1),
            Err(e) => {
                eprintln!("No se pudo ejecutar apt-get: {e}");
                return 127;
            }
        }
    }
    0
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_se_instala_lo_del_catalogo() {
        let catalogo = BTreeSet::from(["gimp".to_string()]);
        let pedir = |accion: &str, p: &[&str]| {
            ordenes(
                accion,
                &p.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                &catalogo,
            )
        };
        assert!(pedir("instalar", &["gimp"]).is_ok());
        for malo in [&["bash"][..], &[], &["gimp", "-oAPT::x=1"], &["gimp;id"]] {
            assert!(pedir("instalar", malo).is_err(), "{malo:?}");
            assert!(pedir("quitar", malo).is_err(), "{malo:?}");
        }
        assert!(pedir("purgar", &["gimp"]).is_err());
    }

    #[test]
    fn no_se_puede_quitar_solh_base_ni_docker() {
        for paquete in ["solh-base", "docker.io", "docker-cli", "solh-cef", "libc6"] {
            assert_eq!(
                critico_entre(&[paquete.to_string()], &[], &[]).as_deref(),
                Some(paquete),
                "{paquete}"
            );
        }
        assert_eq!(critico_entre(&["solh-correo".to_string()], &[], &[]), None);
    }
}
