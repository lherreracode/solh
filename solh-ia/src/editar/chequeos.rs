//! Los chequeos del agente que escribe (E3 de `docs/editar.md`): después de proponer, IA LH comprueba que los archivos que
//! quedan en el borrador estén bien formados y le devuelve los errores al modelo para que corrija. El modelo nunca arma un
//! comando: el programa sale de la extensión del archivo, el archivo se escribe en una carpeta temporal propia (con el mismo
//! nombre y solo el contenido del borrador) y los intérpretes corren con la carpeta temporal de directorio y sin variables de
//! entorno heredadas. `php -l` y `node --check` solo analizan sintaxis: no ejecutan el archivo.
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::borrador::Cambio;

/// Tiempo máximo de cada chequeo externo.
const TIEMPO: Duration = Duration::from_secs(10);

/// Un problema encontrado en un archivo del borrador.
#[derive(Debug, PartialEq)]
pub struct Problema {
    pub ruta: String,
    pub texto: String,
}

/// Chequea los archivos que quedan (los borrados no). Lo que no se puede chequear (falta el intérprete, extensión sin chequeo) no es
/// un problema.
pub fn chequear(cambios: &[Cambio]) -> Vec<Problema> {
    let mut v = Vec::new();
    for c in cambios {
        let Some(t) = &c.despues else { continue };
        let ext = c.ruta.rsplit('.').next().unwrap_or("").to_lowercase();
        let r = match ext.as_str() {
            "php" => externo("php", &["-l", "-n"], &c.ruta, t),
            "js" | "mjs" | "cjs" => externo("node", &["--check"], &c.ruta, t),
            "json" => serde_json::from_str::<serde_json::Value>(t)
                .map(|_| ())
                .map_err(|e| format!("JSON inválido: {e}")),
            "css" => llaves_css(t),
            _ => Ok(()),
        };
        if let Err(texto) = r {
            v.push(Problema {
                ruta: c.ruta.clone(),
                texto,
            });
        }
    }
    v
}

/// El texto que se le devuelve al modelo.
pub fn informe(problemas: &[Problema]) -> String {
    let mut s = String::from("Los chequeos de sintaxis encontraron errores en lo que cambiaste; corregilos con las herramientas:\n");
    for p in problemas {
        s.push_str(&format!("- {}: {}\n", p.ruta, p.texto));
    }
    s
}

fn externo(programa: &str, args: &[&str], ruta: &str, texto: &str) -> Result<(), String> {
    let dir = solh_complemento::seguridad::carpeta_temporal("solh-ia-chequeo")?;
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
    let archivo = dir.join(nombre);
    let r = std::fs::write(&archivo, texto)
        .map_err(|e| e.to_string())
        .and_then(|_| correr(programa, args, &dir, &archivo, nombre));
    let _ = std::fs::remove_dir_all(&dir);
    r
}

fn correr(
    programa: &str,
    args: &[&str],
    dir: &Path,
    archivo: &Path,
    nombre: &str,
) -> Result<(), String> {
    let mut hijo = match Command::new(programa)
        .args(args)
        .arg(archivo)
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin:/opt/solh/node/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(h) => h,
        // sin intérprete no hay chequeo
        Err(_) => return Ok(()),
    };
    let t0 = Instant::now();
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() > TIEMPO => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return Ok(());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => return Ok(()),
        }
    }
    let s = hijo.wait_with_output().map_err(|e| e.to_string())?;
    if s.status.success() {
        return Ok(());
    }
    let mut salida = String::from_utf8_lossy(&s.stdout).into_owned();
    salida.push_str(&String::from_utf8_lossy(&s.stderr));
    let ruta_completa = archivo.display().to_string();
    let limpio: Vec<String> = salida
        .lines()
        .map(|l| l.replace(&ruta_completa, nombre))
        .filter(|l| !l.trim().is_empty() && !l.starts_with("Errors parsing"))
        .take(6)
        .collect();
    Err(limpio.join(" | "))
}

/// Llaves del CSS balanceadas, fuera de comentarios y de textos.
fn llaves_css(t: &str) -> Result<(), String> {
    let (mut prof, mut linea) = (0i32, 1usize);
    let mut it = t.chars().peekable();
    let mut texto: Option<char> = None;
    while let Some(c) = it.next() {
        if c == '\n' {
            linea += 1;
        }
        match (texto, c) {
            (Some(q), c) if c == q => texto = None,
            (Some(_), '\\') => {
                it.next();
            }
            (Some(_), _) => {}
            (None, '"' | '\'') => texto = Some(c),
            (None, '/') if it.peek() == Some(&'*') => {
                it.next();
                let mut prev = ' ';
                for d in it.by_ref() {
                    if d == '\n' {
                        linea += 1;
                    }
                    if prev == '*' && d == '/' {
                        break;
                    }
                    prev = d;
                }
            }
            (None, '{') => prof += 1,
            (None, '}') => {
                prof -= 1;
                if prof < 0 {
                    return Err(format!("llave «}}» de más en la línea {linea}"));
                }
            }
            _ => {}
        }
    }
    if prof > 0 {
        return Err(format!("falta cerrar {prof} llave(s) «{{»"));
    }
    Ok(())
}

