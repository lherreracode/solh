//! El socket por el que llegan los pedidos de fuera del escritorio (`xdg-open`, `solh-sesion navegador`, `solhd`; el protocolo está en `solh_comun::navegador`).
use crate::motor::registrar;
use crate::vistas;
use std::path::Path;

/// Escucha los pedidos de fuera del escritorio (`solh_comun::navegador`) en el socket de esta sesión. Un hilo acepta las conexiones, lee una línea corta de cada una
/// y le pasa al hilo de interfaz de CEF los pedidos válidos.
pub(crate) fn escuchar() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    let (Some(runtime), Some(display)) = (
        std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()),
        std::env::var("WAYLAND_DISPLAY")
            .ok()
            .filter(|v| !v.is_empty()),
    ) else {
        registrar("navegador: sin XDG_RUNTIME_DIR o WAYLAND_DISPLAY no se reciben enlaces de otros programas.");
        return;
    };
    let ruta = solh_comun::navegador::ruta_socket(Path::new(&runtime), &display);
    // Un socket que quedó de un visor anterior se reemplaza: el escritorio de esta sesión es este proceso.
    let _ = std::fs::remove_file(&ruta);
    let escucha = match UnixListener::bind(&ruta) {
        Ok(e) => e,
        Err(e) => {
            eprintln!(
                "solh-visor: navegador: no se pudo abrir {}: {e}",
                ruta.display()
            );
            return;
        }
    };
    let _ = std::fs::set_permissions(&ruta, std::fs::Permissions::from_mode(0o600));
    std::thread::spawn(move || {
        for conexion in escucha.incoming() {
            let Ok(conexion) = conexion else { continue };
            // Un cliente que no escribe no traba a los demás más de dos segundos.
            let _ = conexion.set_read_timeout(Some(std::time::Duration::from_secs(2)));
            match leer_pedido(conexion) {
                Some(url) => vistas::en_ui(move || {
                    super::pedir_abrir(url.as_deref());
                }),
                None => registrar("navegador: se descartó un pedido inválido del socket."),
            }
        }
    });
}

/// Lee un pedido de una conexión: a lo sumo `MAX_PEDIDO` bytes en UTF-8. `None` si no es válido.
fn leer_pedido(conexion: impl std::io::Read) -> Option<Option<String>> {
    use std::io::Read;
    let mut texto = Vec::new();
    conexion
        .take(solh_comun::navegador::MAX_PEDIDO as u64 + 1)
        .read_to_end(&mut texto)
        .ok()?;
    solh_comun::navegador::leer(std::str::from_utf8(&texto).ok()?)
}

