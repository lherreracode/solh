//! Utilidades comunes de los subcomandos de sesión.
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};

/// Carpeta con los programas de SOLH (la generación de desarrollo, o /usr/local/bin).
pub fn bin_dir() -> PathBuf {
    std::env::var_os("SOLH_BIN").map_or_else(|| PathBuf::from("/usr/local/bin"), PathBuf::from)
}

/// Lanza un programa en segundo plano y deja un hilo esperándolo, para que al terminar no quede como proceso zombi (nadie más va a hacer `wait`).
pub fn en_segundo_plano(orden: &mut std::process::Command) -> std::io::Result<()> {
    let mut hijo = orden.spawn()?;
    std::thread::spawn(move || {
        let _ = hijo.wait();
    });
    Ok(())
}

pub fn yo() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| bin_dir().join("solh-sesion"))
}

pub fn casa() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME").map_or_else(|| casa().join(".config"), PathBuf::from)
}

/// `${XDG_STATE_HOME:-$HOME/.local/state}/solh`
pub fn estado_dir() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map_or_else(|| casa().join(".local/state"), PathBuf::from)
        .join("solh")
}

pub fn ejecucion_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from)
}

pub fn en_path(programa: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(programa).is_file()))
}

/// Ejecuta una herramienta del sistema como lo hace `solh-admin` (root): con un PATH fijo, no el que traiga quien lo llama. Devuelve la salida estándar
/// sin espacios en los bordes, o su salida de errores si falla.
pub fn ejecutar_admin(prog: &str, args: &[&str]) -> Result<String, String> {
    let o = std::process::Command::new(prog)
        .args(args)
        .env("PATH", "/usr/sbin:/sbin:/usr/bin:/bin")
        .output()
        .map_err(|e| format!("No se pudo ejecutar {prog}: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
    } else {
        Err(format!(
            "{prog} falló: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

/// Archivo en modo «agregar», para registros.
pub fn registro(ruta: &Path) -> std::io::Result<File> {
    if let Some(d) = ruta.parent() {
        fs::create_dir_all(d)?;
    }
    OpenOptions::new().create(true).append(true).open(ruta)
}

/// Lee `CLAVE=valor` (con comillas opcionales; `#` comenta). Es el formato de /etc/solh/kiosk.conf.
pub fn leer_conf(texto: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for l in texto.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = l.split_once('=') {
            let v = v.trim();
            let v = if v.len() >= 2
                && ((v.starts_with('"') && v.ends_with('"'))
                    || (v.starts_with('\'') && v.ends_with('\'')))
            {
                &v[1..v.len() - 1]
            } else {
                v
            };
            if !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                m.insert(k.to_string(), v.to_string());
            }
        }
    }
    m
}

pub fn kiosk_conf() -> HashMap<String, String> {
    fs::read_to_string("/etc/solh/kiosk.conf")
        .map(|t| leer_conf(&t))
        .unwrap_or_default()
}

pub fn cmdline() -> String {
    fs::read_to_string("/proc/cmdline").unwrap_or_default()
}

/// ¿Aparece `palabra` completa en la línea de comandos del kernel?
pub fn tiene_palabra(cmdline: &str, palabra: &str) -> bool {
    cmdline.split_whitespace().any(|p| p == palabra)
}

/// Valor de `clave=` en la línea de comandos (el último), limitado a dígitos y puntos.
pub fn escala_de(cmdline: &str) -> Option<String> {
    let v = cmdline
        .split_whitespace()
        .filter_map(|p| p.strip_prefix("solh.escala="))
        .next_back()?;
    let v: String = v
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    (!v.is_empty()).then_some(v)
}

pub fn ahora_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `%F %T` en hora local, para los registros.
pub fn fecha_hora() -> String {
    // SAFETY: time acepta un puntero nulo.
    let t = unsafe { libc::time(std::ptr::null_mut()) };
    // SAFETY: Estructura de enteros: todo en cero es un valor válido.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `t` y `tm` son válidos y propios durante la llamada; localtime_r no usa estado global.
    unsafe { libc::localtime_r(&t, &mut tm) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

pub fn hora() -> String {
    fecha_hora().split(' ').nth(1).unwrap_or("").to_string()
}

/// Código de salida como lo informa un shell: el del proceso, o 128 + señal.
pub fn codigo(estado: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    estado
        .code()
        .unwrap_or_else(|| 128 + estado.signal().unwrap_or(0))
}

