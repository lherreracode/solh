//! Correr el resultado de una tarea (PHP o JS) para descartar las que fallan: una función que no existe, una variable sin definir,
//! un `ReferenceError`. Es código que escribió un modelo, así que corre en `bwrap`: sin red ni ningún otro espacio de nombres
//! compartido, con el sistema de solo lectura, una carpeta propia de solo lectura con el archivo, `/tmp` vacío, sin variables de
//! entorno y con 5 s de tope. Solo para armar datos (`solh-ia datos generar`): el agente que escribe no ejecuta nada.
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TIEMPO: Duration = Duration::from_secs(5);
const NODE: &str = "/opt/solh/node";

/// Lo que un script del navegador usa y en Node no existe (o sale a la red): esos no se corren.
const DEL_NAVEGADOR: &[&str] = &[
    "document",
    "window",
    "navigator",
    "localStorage",
    "sessionStorage",
    "alert(",
    "fetch(",
    "XMLHttpRequest",
    "location.",
    "customElements",
    "requestAnimationFrame",
    "HTMLElement",
    "Image(",
    "Worker(",
];

/// Errores de PHP que dicen que el código está mal (los avisos de red o de archivos que no existen en la caja no cuentan).
const ERRORES_PHP: &[&str] = &[
    "Fatal error",
    "Parse error",
    "Uncaught",
    "Undefined variable",
    "Undefined array key",
    "Undefined index",
    "Undefined property",
    "Undefined constant",
];

pub fn disponible() -> bool {
    Command::new("bwrap")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// `Ok(true)`: corrió sin errores; `Ok(false)`: no se corre (HTML, CSS o JS del navegador); `Err`: falló.
pub fn correr(lenguaje: &str, archivo: &str, codigo: &str) -> Result<bool, String> {
    ejecutar(lenguaje, archivo, codigo, false).map(|r| r.is_some())
}

/// Como `correr`, pero devuelve lo que el programa escribió en la salida estándar (hasta 64 KiB): `Ok(None)` si no se corre.
pub fn salida_de(lenguaje: &str, archivo: &str, codigo: &str) -> Result<Option<String>, String> {
    ejecutar(lenguaje, archivo, codigo, true)
}

/// Tope de lo que se guarda de la salida estándar; el resto se descarta (se sigue leyendo para que el programa no se trabe).
const MAX_SALIDA: u64 = 64 * 1024;

fn ejecutar(
    lenguaje: &str,
    archivo: &str,
    codigo: &str,
    capturar: bool,
) -> Result<Option<String>, String> {
    let programa: &[&str] = match lenguaje {
        "php" => &[
            "php",
            "-d",
            "display_errors=stderr",
            "-d",
            "error_reporting=E_ALL",
        ],
        "js" if !DEL_NAVEGADOR.iter().any(|g| codigo.contains(g)) => &["node"],
        _ => return Ok(None),
    };
    let nombre = Path::new(archivo)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archivo");
    let dir = solh_complemento::seguridad::carpeta_temporal("solh-ia-correr")?;
    let r = (|| {
        std::fs::write(dir.join(nombre), codigo).map_err(|e| e.to_string())?;
        let dir_s = dir.to_str().ok_or("carpeta temporal no UTF-8")?;
        let mut c = Command::new("bwrap");
        c.args([
            "--unshare-all",
            "--die-with-parent",
            "--new-session",
            "--clearenv",
        ])
        .args([
            "--ro-bind",
            "/usr",
            "/usr",
            "--symlink",
            "usr/bin",
            "/bin",
            "--symlink",
            "usr/lib",
            "/lib",
        ])
        .args([
            "--symlink",
            "usr/lib64",
            "/lib64",
            "--ro-bind",
            "/etc",
            "/etc",
            "--ro-bind-try",
            NODE,
            NODE,
        ])
        .args([
            "--proc",
            "/proc",
            "--dev",
            "/dev",
            "--tmpfs",
            "/tmp",
            "--ro-bind",
            dir_s,
            "/trabajo",
            "--chdir",
            "/trabajo",
        ])
        .args(["--setenv", "PATH", &format!("/usr/bin:{NODE}/bin")])
        .args(programa)
        .arg(nombre)
        .stdin(Stdio::null())
        .stdout(if capturar {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::piped());
        let mut hijo = c.spawn().map_err(|e| format!("bwrap: {e}"))?;
        // Se lee en otro hilo: con la salida llena el programa se trabaría esperando que alguien la lea.
        let lector = hijo.stdout.take().map(|mut s| {
            std::thread::spawn(move || {
                use std::io::Read as _;
                let mut guardado = Vec::new();
                let _ = (&mut s).take(MAX_SALIDA).read_to_end(&mut guardado);
                let _ = std::io::copy(&mut s, &mut std::io::sink());
                guardado
            })
        });
        let t0 = Instant::now();
        loop {
            if let Some(estado) = hijo.try_wait().map_err(|e| e.to_string())? {
                let mut err = String::new();
                if let Some(mut s) = hijo.stderr.take() {
                    use std::io::Read as _;
                    let _ = s.read_to_string(&mut err);
                }
                let primera = |t: &str| {
                    t.lines()
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("")
                        .chars()
                        .take(200)
                        .collect::<String>()
                };
                if let Some(l) = err
                    .lines()
                    .find(|l| ERRORES_PHP.iter().any(|e| l.contains(e)))
                {
                    return Err(l.chars().take(200).collect());
                }
                if !estado.success() {
                    let linea = err
                        .lines()
                        .find(|l| l.contains("Error"))
                        .map_or_else(|| primera(&err), |l| l.chars().take(200).collect());
                    return Err(format!("salió con {estado}: {linea}"));
                }
                let salida = lector
                    .and_then(|l| l.join().ok())
                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                    .unwrap_or_default();
                return Ok(Some(salida));
            }
            if t0.elapsed() > TIEMPO {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return Err("tardó más de 5 s".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    })();
    let _ = std::fs::remove_dir_all(&dir);
    r
}

