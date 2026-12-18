//! `solh-visor --alt-tab [atras]`: el atajo Alt+Tab (y Alt+Mayús+Tab) de labwc. Busca el visor de esta sesión (mismo usuario, mismo `WAYLAND_DISPLAY`) y le
//! manda SIGUSR1 (siguiente ventana) o SIGUSR2 (anterior); el visor trae el escritorio al frente y el shell muestra el selector de ventanas.
//! `solh-visor --cerrar-ventana` (Alt+F4 sobre el escritorio) usa la misma búsqueda y manda SIGURG: se eligió porque un visor que no la atienda la ignora.
//! Es un proceso cortísimo: no inicia GTK ni WebKit.
use std::fs;
use std::path::Path;

const NOMBRE: &str = "solh-visor";

/// PIDs de los visores del usuario `uid` en la sesión Wayland `display`, leídos de un `/proc`. Excluye `propio` (este mismo proceso, que también se llama solh-visor).
pub fn visores(proc_: &Path, uid: u32, display: &str, propio: u32) -> Vec<u32> {
    let Ok(d) = fs::read_dir(proc_) else {
        return Vec::new();
    };
    let mut pids: Vec<u32> = d
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|pid| *pid != propio)
        .filter(|pid| {
            let base = proc_.join(pid.to_string());
            let comm = fs::read_to_string(base.join("comm")).unwrap_or_default();
            if comm.trim_end() != NOMBRE {
                return false;
            }
            let argumentos = fs::read(base.join("cmdline")).unwrap_or_default();
            if matches!(
                argumentos.split(|b| *b == 0).nth(1),
                Some(b"--alt-tab" | b"--cerrar-ventana" | b"--archivo-local" | b"--imprimir-pdf")
            ) {
                return false;
            }
            // Dueño real del proceso: la línea «Uid:» de status.
            let status = fs::read_to_string(base.join("status")).unwrap_or_default();
            let dueno = status
                .lines()
                .find_map(|l| l.strip_prefix("Uid:"))
                .and_then(|r| r.split_whitespace().next())
                .and_then(|u| u.parse::<u32>().ok());
            if dueno != Some(uid) {
                return false;
            }
            // Mismo WAYLAND_DISPLAY (si no se puede leer el entorno, se acepta: es del mismo usuario).
            match fs::read(base.join("environ")) {
                Ok(env) => env
                    .split(|b| *b == 0)
                    .find_map(|v| v.strip_prefix(b"WAYLAND_DISPLAY="))
                    .is_none_or(|v| v == display.as_bytes()),
                Err(_) => true,
            }
        })
        .collect();
    pids.sort_unstable();
    pids
}

