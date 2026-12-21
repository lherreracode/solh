//! `solh-admin puertos abrir N | cerrar N | cerrar todos` (Docker → Exponer puertos). `abrir` no está en sudoers sin contraseña: abrir el equipo a la
//! red siempre la exige. `cerrar` sí: quien vigila los contenedores tiene que poder cerrar solo. Las reglas van en `/run` (solo root escribe ahí y se
//! vacía al reiniciar) y `/etc/solh/nftables.conf` las incluye.
use std::fs;
use std::path::Path;
use std::process::Command;

const REGLAS: &str = "/run/solh-puertos";
const USO: &str = "Uso: solh-admin puertos abrir PUERTO | cerrar PUERTO|todos";

#[derive(Debug, PartialEq)]
enum Pedido {
    Abrir(u16),
    Cerrar(u16),
    CerrarTodos,
}

fn puerto(texto: &str) -> Option<u16> {
    // Solo dígitos: `parse` aceptaría un «+». Los puertos de sistema (SSH y demás) no se abren por aquí.
    (!texto.is_empty() && texto.bytes().all(|b| b.is_ascii_digit()))
        .then(|| texto.parse::<u16>().ok())
        .flatten()
        .filter(|p| *p >= 1024)
}

fn interpretar(args: &[String]) -> Option<Pedido> {
    match args {
        [a, n] if a == "abrir" => puerto(n).map(Pedido::Abrir),
        [a, n] if a == "cerrar" && n == "todos" => Some(Pedido::CerrarTodos),
        [a, n] if a == "cerrar" => puerto(n).map(Pedido::Cerrar),
        _ => None,
    }
}

fn archivo(reglas: &Path, puerto: u16) -> std::path::PathBuf {
    reglas.join(format!("puerto-{puerto}.nft"))
}

fn quitar(ruta: &Path) -> Result<(), String> {
    match fs::remove_file(ruta) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("No se pudo cerrar el puerto: {e}"))
        }
        _ => Ok(()),
    }
}

/// Aplica el cortafuegos. Si no está en marcha no hay nada que recargar: el equipo no filtra la entrada.
fn recargar(correr: &mut dyn FnMut(&[&str]) -> bool) -> bool {
    !correr(&["is-active", "--quiet", "nftables.service"])
        || correr(&["reload", "nftables.service"])
}

fn aplicar(
    pedido: Pedido,
    reglas: &Path,
    correr: &mut dyn FnMut(&[&str]) -> bool,
) -> Result<(), String> {
    match pedido {
        Pedido::Abrir(p) => {
            let ruta = archivo(reglas, p);
            fs::create_dir_all(reglas)
                .and_then(|()| fs::write(&ruta, format!("tcp dport {p} accept\n")))
                .map_err(|e| format!("No se pudo abrir el puerto: {e}"))?;
            if !recargar(correr) {
                let _ = fs::remove_file(&ruta);
                return Err("No se pudo recargar el cortafuegos: el puerto no se abrió.".into());
            }
            return Ok(());
        }
        Pedido::Cerrar(p) => quitar(&archivo(reglas, p))?,
        Pedido::CerrarTodos => {
            let Ok(entradas) = fs::read_dir(reglas) else {
                return Ok(());
            };
            let mut hubo = false;
            for e in entradas.flatten() {
                if e.file_name().to_string_lossy().starts_with("puerto-") {
                    quitar(&e.path())?;
                    hubo = true;
                }
            }
            if !hubo {
                return Ok(());
            }
        }
    }
    // Se recarga aunque el archivo ya no estuviera: así reintentar completa un cierre que quedó a medias.
    if recargar(correr) {
        Ok(())
    } else {
        Err("No se pudo recargar el cortafuegos: el puerto puede seguir abierto.".into())
    }
}

pub fn ejecutar_cli(args: &[String]) -> i32 {
    let Some(pedido) = interpretar(args) else {
        eprintln!("{USO}");
        return 2;
    };
    let mut systemctl = |a: &[&str]| {
        Command::new("/usr/bin/systemctl")
            .args(a)
            .status()
            .is_ok_and(|s| s.success())
    };
    match aplicar(pedido, Path::new(REGLAS), &mut systemctl) {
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

    fn pedido(a: &str) -> Option<Pedido> {
        interpretar(&a.split(' ').map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn solo_puertos_de_usuario_bien_escritos() {
        assert_eq!(pedido("abrir 8080"), Some(Pedido::Abrir(8080)));
        assert_eq!(pedido("cerrar 1024"), Some(Pedido::Cerrar(1024)));
        assert_eq!(pedido("cerrar todos"), Some(Pedido::CerrarTodos));
        for malo in [
            "abrir 22",
            "abrir 1023",
            "abrir +8080",
            "abrir 65536",
            "abrir todos",
            "abrir 80;reboot",
            "abrir 8080 9090",
        ] {
            assert_eq!(pedido(malo), None, "{malo}");
        }
    }
}
