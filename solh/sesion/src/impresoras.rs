//! `solh-admin impresora …`: ayudante con privilegios de Ajustes → Impresoras (lo llama `solhd` con `sudo -n`). Solo hace cinco cosas, cada una con sus
//! argumentos validados por `solh_comun::impresoras` (el mismo código que valida `solhd`):
//!   dispositivos                         `lpinfo -l -v` (necesita root) y, para cada uno, el driver que CUPS sugiere; JSON por la salida estándar
//!   agregar URI NOMBRE DRIVER DESCRIPCION `lpadmin -p NOMBRE -E -v URI -m DRIVER` (sin compartir en la red); si no había predeterminada, pasa a serlo
//!   quitar NOMBRE                        `lpadmin -x NOMBRE`
//!   predeterminada NOMBRE                `lpadmin -d NOMBRE`
//!   reanudar NOMBRE                      `cupsenable` + `cupsaccept` (CUPS pausa la cola cuando la impresora falla, p. ej. si estaba apagada)
//! Nunca usa `lpadmin -P` (un PPD desde un archivo) ni direcciones `file:`.
use solh_comun::impresoras as imp;
use std::process::{Command, Stdio};

/// La orden del sistema que usa el ayudante. En producción la ejecuta `Real`; una prueba pone la suya y comprueba qué se le pide a
/// CUPS (y qué no) sin tocar ninguna impresora.
trait Sistema {
    /// Ejecuta y devuelve la salida estándar; si falla, lo que dijo el programa.
    fn orden(&mut self, prog: &str, args: &[&str]) -> Result<String, String>;
}

/// Ejecuta las órdenes de verdad.
struct Real;

impl Sistema for Real {
    fn orden(&mut self, prog: &str, args: &[&str]) -> Result<String, String> {
        let o = Command::new(prog)
            .args(args)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("{prog}: {e}"))?;
        if o.status.success() {
            return Ok(String::from_utf8_lossy(&o.stdout).into_owned());
        }
        let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("{prog} terminó con error")
        } else {
            err
        })
    }
}

fn cola_existe(s: &mut dyn Sistema, nombre: &str) -> bool {
    s.orden("lpstat", &["-p", nombre]).is_ok()
}

fn dispositivos(s: &mut dyn Sistema) -> Result<serde_json::Value, String> {
    // El backend dnssd tarda en contestar: CUPS espera como mucho este plazo.
    let lista = imp::leer_lpinfo_v(&s.orden("lpinfo", &["-l", "--timeout", "8", "-v"])?);
    let v: Vec<serde_json::Value> = lista.iter().map(|d| {
        let sugerido = if imp::sin_driver(&d.uri) { Some(("everywhere".to_string(), "Sin driver (IPP Everywhere)".to_string())) } else {
            let por_id = (!d.id.is_empty()).then(|| s.orden("lpinfo", &["--device-id", &d.id, "-m"]).ok()).flatten().and_then(|t| imp::primer_driver(&t));
            por_id.or_else(|| {
                let mm = if d.modelo.is_empty() || d.modelo == "Unknown" { &d.info } else { &d.modelo };
                (!mm.is_empty()).then(|| s.orden("lpinfo", &["--make-and-model", mm, "-m"]).ok()).flatten().and_then(|t| imp::primer_driver(&t))
            })
        };
        serde_json::json!({
            "uri": d.uri, "clase": d.clase, "info": d.info, "modelo": d.modelo,
            "driver": sugerido.as_ref().map(|s| s.0.clone()), "driver_nombre": sugerido.map(|s| s.1),
        })
    }).collect();
    Ok(serde_json::Value::Array(v))
}

fn agregar(
    s: &mut dyn Sistema,
    uri: &str,
    nombre: &str,
    driver: &str,
    descripcion: &str,
) -> Result<(), String> {
    if !imp::uri_valida(uri) {
        return Err("Dirección de impresora no válida.".into());
    }
    if !imp::nombre_valido(nombre) {
        return Err("Nombre de impresora no válido.".into());
    }
    if !imp::driver_valido(driver) {
        return Err("Driver no válido.".into());
    }
    if !imp::descripcion_valida(descripcion) {
        return Err("Descripción no válida.".into());
    }
    if cola_existe(s, nombre) {
        return Err("Ya hay una impresora con ese nombre.".into());
    }
    let habia_predeterminada = s
        .orden("lpstat", &["-d"])
        .is_ok_and(|t| t.contains("system default destination:"));
    s.orden(
        "lpadmin",
        &[
            "-p",
            nombre,
            "-E",
            "-v",
            uri,
            "-m",
            driver,
            "-D",
            descripcion,
            "-o",
            "printer-is-shared=false",
        ],
    )?;
    if !habia_predeterminada {
        s.orden("lpadmin", &["-d", nombre])?;
    }
    Ok(())
}

fn con_cola(
    s: &mut dyn Sistema,
    nombre: &str,
    f: impl FnOnce(&mut dyn Sistema, &str) -> Result<(), String>,
) -> Result<(), String> {
    if !imp::nombre_valido(nombre) {
        return Err("Nombre de impresora no válido.".into());
    }
    if !cola_existe(s, nombre) {
        return Err("Esa impresora no existe.".into());
    }
    f(s, nombre)
}

pub fn ejecutar(args: &[String]) -> i32 {
    ejecutar_con(&mut Real, args)
}

fn ejecutar_con(s: &mut dyn Sistema, args: &[String]) -> i32 {
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("impresora necesita permisos de administrador.");
        return 2;
    }
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match a.as_slice() {
        ["dispositivos"] => match dispositivos(s) {
            Ok(v) => {
                println!("{v}");
                Ok(())
            }
            Err(e) => Err(e),
        },
        ["agregar", uri, nombre, driver, descripcion] => {
            agregar(s, uri, nombre, driver, descripcion)
        }
        ["quitar", n] => con_cola(s, n, |s, n| s.orden("lpadmin", &["-x", n]).map(drop)),
        ["predeterminada", n] => con_cola(s, n, |s, n| s.orden("lpadmin", &["-d", n]).map(drop)),
        ["reanudar", n] => con_cola(s, n, |s, n| {
            s.orden("cupsenable", &[n])?;
            s.orden("cupsaccept", &[n]).map(drop)
        }),
        _ => {
            eprintln!("Uso: solh-admin impresora dispositivos|agregar URI NOMBRE DRIVER DESCRIPCION|quitar NOMBRE|predeterminada NOMBRE|reanudar NOMBRE");
            return 2;
        }
    };
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Anota lo que se le pide a CUPS; ninguna cola existe.
    #[derive(Default)]
    struct Espia(Vec<String>);
    impl Sistema for Espia {
        fn orden(&mut self, prog: &str, args: &[&str]) -> Result<String, String> {
            self.0.push(format!("{prog} {}", args.join(" ")));
            if prog == "lpstat" && args[0] == "-p" {
                Err("no existe".into())
            } else {
                Ok(String::new())
            }
        }
    }

    #[test]
    fn un_argumento_invalido_no_llega_a_cups() {
        let mut s = Espia::default();
        let uri = "ipp://impresora.local/ipp/print";
        assert!(agregar(&mut s, "file:///etc/shadow", "p", "everywhere", "x").is_err());
        assert!(agregar(&mut s, uri, "-x", "everywhere", "x").is_err());
        assert!(agregar(&mut s, uri, "p", "-Pdriver.ppd", "x").is_err());
        assert!(con_cola(&mut s, "a b", |_, _| Ok(())).is_err());
        assert!(s.0.is_empty(), "{:?}", s.0);
        agregar(&mut s, uri, "sala", "everywhere", "Sala").unwrap();
        assert!(
            s.0.iter()
                .any(|o| o.starts_with("lpadmin -p sala -E -v ipp://")
                    && o.ends_with("printer-is-shared=false")),
            "{:?}",
            s.0
        );
    }
}
