//! Procesos hijos: espera, mata y lee procesos del sistema. Esperar y matar vienen de `solh-base` (la misma pieza que usan los complementos).
//!
//! Regla: quien lanza un proceso lo espera o lo mata con estas funciones, nunca con `kill()`/`wait()` sueltos. Así ningún hijo queda
//! vivo ocupando memoria cuando su dueño se rinde (plazo vencido, tarea cancelada, ventana cerrada).
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::Duration;

// Esperar, vigilar y matar con todo el grupo viven en `solh-base` (los comparten los complementos): se reexportan para que todo SOLH siga usando
// `solh_comun::procesos::…`. Acá queda lo propio de SOLH: `ejecutar` y el lector de `/proc`.
pub use solh_base::procesos::{en_grupo, esperar, matar, matar_sin_esperar, vigilar, Fin};

/// Ejecuta un programa con plazo y devuelve su salida estándar, o un error legible (con su salida de errores).
pub fn ejecutar(
    programa: &str,
    args: &[&str],
    entorno: &[(String, String)],
    plazo: Duration,
) -> Result<String, String> {
    ejecutar_hasta(programa, args, entorno, plazo, 4 * 1024 * 1024).map(|(salida, _)| salida)
}

/// Como [`ejecutar`], pero falla si la salida estándar pasa de `tope` bytes: para quien decide algo según la salida y no puede
/// trabajar con una parte.
pub fn ejecutar_completo(
    programa: &str,
    args: &[&str],
    entorno: &[(String, String)],
    plazo: Duration,
    tope: u64,
) -> Result<String, String> {
    match ejecutar_hasta(programa, args, entorno, plazo, tope)? {
        (salida, false) => Ok(salida),
        (_, true) => Err(format!("La salida de {} es demasiado grande", programa)),
    }
}

/// Devuelve la salida estándar (hasta `tope` bytes) y si quedó cortada.
fn ejecutar_hasta(
    programa: &str,
    args: &[&str],
    entorno: &[(String, String)],
    plazo: Duration,
    tope: u64,
) -> Result<(String, bool), String> {
    let mut orden = Command::new(programa);
    orden
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in entorno {
        orden.env(k, v);
    }
    let mut hijo = orden.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("Falta {}", programa)
        } else {
            format!("No se pudo ejecutar {}: {}", programa, e)
        }
    })?;
    fn recoger<T: Read + Send + 'static>(
        canal: Option<T>,
        tope: u64,
    ) -> std::thread::JoinHandle<(String, bool)> {
        std::thread::spawn(move || {
            let mut salida = Vec::new();
            // Se lee un byte de más para saber si había más de lo permitido.
            if let Some(canal) = canal {
                let _ = canal.take(tope.saturating_add(1)).read_to_end(&mut salida);
            }
            let cortada = salida.len() as u64 > tope;
            if cortada {
                salida.truncate(tope as usize);
            }
            (String::from_utf8_lossy(&salida).into_owned(), cortada)
        })
    }
    let salida = recoger(hijo.stdout.take(), tope);
    let error = recoger(hijo.stderr.take(), 4 * 1024 * 1024);
    let estado = match esperar(&mut hijo, plazo) {
        Ok(Some(estado)) => estado,
        resultado => {
            matar(&mut hijo);
            return Err(match resultado {
                Err(e) => e.to_string(),
                _ => format!("{} no respondió a tiempo", programa),
            });
        }
    };
    if estado.success() {
        Ok(salida.join().unwrap_or_default())
    } else {
        let (e, _) = error.join().unwrap_or_default();
        let e = e.trim();
        Err(if e.is_empty() {
            format!("{} terminó con error", programa)
        } else {
            e.to_string()
        })
    }
}

/// Lo que SOLH usa de `/proc/<pid>/stat`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stat {
    pub pid: u32,
    pub nombre: String,
    pub estado: char,
    pub ppid: u32,
    pub sesion: u32,
    /// utime + stime, en ticks de reloj.
    pub ticks: u64,
    /// Momento de arranque en ticks desde el inicio del sistema: junto al PID identifica al proceso aunque el PID se reutilice.
    pub inicio: u64,
    pub hilos: u32,
    pub rss_paginas: u64,
}

/// Interpreta `/proc/<pid>/stat`. El nombre va entre paréntesis y puede traer espacios y paréntesis, así que se corta en el último «)».
pub fn parsear_stat(pid: u32, texto: &str) -> Option<Stat> {
    let (a, b) = (texto.find('(')?, texto.rfind(')')?);
    if b < a {
        return None;
    }
    let r: Vec<&str> = texto[b + 1..].split_whitespace().collect();
    Some(Stat {
        pid,
        nombre: texto[a + 1..b].to_string(),
        estado: r.first()?.chars().next()?,
        ppid: r.get(1)?.parse().ok()?,
        sesion: r.get(3)?.parse().ok()?,
        ticks: r
            .get(11)?
            .parse::<u64>()
            .ok()?
            .checked_add(r.get(12)?.parse().ok()?)?,
        hilos: r.get(17)?.parse().ok()?,
        inicio: r.get(19)?.parse().ok()?,
        rss_paginas: r.get(21)?.parse::<i64>().ok()?.max(0) as u64,
    })
}

/// Lee el `stat` de un proceso, si todavía existe.
pub fn leer_stat(pid: u32) -> Option<Stat> {
    parsear_stat(
        pid,
        &std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?,
    )
}

/// Todos los procesos visibles en `/proc`.
pub fn listar() -> Vec<Stat> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(leer_stat)
        .collect()
}

/// Descendientes de `raices` en `tabla` (hijos, nietos…), sin las raíces y sin repetir.
pub fn descendientes(tabla: &[Stat], raices: &[u32]) -> Vec<u32> {
    let mut hijos: std::collections::HashMap<u32, Vec<u32>> = std::collections::HashMap::new();
    for p in tabla {
        hijos.entry(p.ppid).or_default().push(p.pid);
    }
    let mut vistos: std::collections::HashSet<u32> = raices.iter().copied().collect();
    let (mut salida, mut pila) = (Vec::new(), raices.to_vec());
    while let Some(n) = pila.pop() {
        for &h in hijos.get(&n).into_iter().flatten() {
            if vistos.insert(h) {
                salida.push(h);
                pila.push(h);
            }
        }
    }
    salida
}

