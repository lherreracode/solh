//! Lo que toca el sistema (programas, entorno, impresión), detrás de un rasgo para poder probar el flujo sin QEMU.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub type R<T> = Result<T, String>;

pub trait Sistema {
    /// Sistema operativo en los nombres de siempre: Linux, Darwin o Windows.
    fn so(&self) -> &'static str;
    fn arquitectura(&self) -> Option<&'static str>;
    fn variable(&self, nombre: &str) -> Option<String>;
    fn buscar(&self, programa: &str) -> Option<PathBuf>;
    fn kvm_disponible(&self) -> bool;
    /// Ejecuta un programa heredando la terminal; devuelve su código de salida.
    fn ejecutar(&mut self, args: &[String], entorno: &[(String, String)]) -> R<i32>;
    /// Ejecuta un programa y devuelve su salida estándar y de errores juntas (con plazo).
    fn capturar(&mut self, args: &[String], plazo: Duration) -> R<String>;
    fn probar_acelerador(
        &mut self,
        _qemu: &str,
        _accel: &str,
        _maquina: &str,
        _firmware: &str,
    ) -> bool {
        false
    }
    fn imprimir(&mut self, texto: &str);
}

pub struct Real;

impl Sistema for Real {
    fn so(&self) -> &'static str {
        match std::env::consts::OS {
            "linux" => "Linux",
            "macos" => "Darwin",
            "windows" => "Windows",
            _ => "Otro",
        }
    }
    fn arquitectura(&self) -> Option<&'static str> {
        match std::env::consts::ARCH {
            "x86_64" => Some("amd64"),
            "aarch64" => Some("arm64"),
            _ => None,
        }
    }
    fn variable(&self, nombre: &str) -> Option<String> {
        std::env::var(nombre).ok().filter(|v| !v.is_empty())
    }
    fn buscar(&self, programa: &str) -> Option<PathBuf> {
        std::env::var_os("PATH").and_then(|p| {
            std::env::split_paths(&p)
                .map(|d| d.join(programa))
                .find(|r| r.is_file())
        })
    }
    fn kvm_disponible(&self) -> bool {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/kvm")
            .is_ok()
    }
    fn ejecutar(&mut self, args: &[String], entorno: &[(String, String)]) -> R<i32> {
        let (programa, resto) = args.split_first().ok_or("Orden vacía.")?;
        let estado = Command::new(programa)
            .args(resto)
            .envs(entorno.iter().map(|(k, v)| (k, v)))
            .status()
            .map_err(|e| format!("No se pudo ejecutar {programa}: {e}"))?;
        Ok(estado.code().unwrap_or(-1))
    }
    fn capturar(&mut self, args: &[String], plazo: Duration) -> R<String> {
        capturar(args, plazo, None)
    }
    fn probar_acelerador(
        &mut self,
        qemu: &str,
        accel: &str,
        maquina: &str,
        firmware: &str,
    ) -> bool {
        let args = [
            qemu,
            "-L",
            firmware,
            "-machine",
            maquina,
            "-accel",
            accel,
            "-nodefaults",
            "-display",
            "none",
            "-S",
            "-qmp",
            "stdio",
        ]
        .map(str::to_string);
        let entrada =
            b"{\"execute\":\"qmp_capabilities\"}\n{\"execute\":\"quit\",\"id\":\"solh-prueba\"}\n";
        capturar(&args, Duration::from_secs(5), Some(entrada)).is_ok_and(|salida| {
            salida
                .lines()
                .filter_map(|linea| serde_json::from_str::<serde_json::Value>(linea).ok())
                .any(|respuesta| {
                    respuesta["id"] == "solh-prueba" && respuesta.get("return").is_some()
                })
        })
    }
    fn imprimir(&mut self, texto: &str) {
        println!("{texto}");
    }
}

fn capturar(args: &[String], plazo: Duration, entrada: Option<&[u8]>) -> R<String> {
    let (programa, resto) = args.split_first().ok_or("Orden vacía.")?;
    let stdin = if entrada.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut hijo = Command::new(programa)
        .args(resto)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut canal = hijo.stdin.take();
    if let (Some(entrada), Some(stdin)) = (entrada, canal.as_mut()) {
        let _ = stdin.write_all(entrada);
    }
    let (mut o, mut e) = (hijo.stdout.take().unwrap(), hijo.stderr.take().unwrap());
    let (t1, t2) = (
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = std::io::Read::read_to_string(&mut o, &mut s);
            s
        }),
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = std::io::Read::read_to_string(&mut e, &mut s);
            s
        }),
    );
    let limite = Instant::now() + plazo;
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < limite => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return Err("El programa tardó demasiado.".into());
            }
        }
    }
    Ok(format!(
        "{}\n{}",
        t1.join().unwrap_or_default(),
        t2.join().unwrap_or_default()
    ))
}

/// `nombre` con la extensión que corresponda al sistema.
pub fn con_extension(nombre: &str, so: &str) -> String {
    if so == "Windows" {
        format!("{nombre}.exe")
    } else {
        nombre.to_string()
    }
}

pub fn escapar_coma(p: &Path) -> String {
    p.display().to_string().replace(',', ",,")
}
