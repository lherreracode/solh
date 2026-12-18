//! Pedidos al Navegador SOLH desde fuera del escritorio. El navegador es una ventana del shell (sus páginas las dibuja `solh-visor`), así que quien quiera abrir una
//! dirección (`xdg-open`, `solh-sesion navegador`, `solhd`) se la manda al visor por un socket Unix en `$XDG_RUNTIME_DIR` (carpeta 0700 del usuario), uno por sesión Wayland.
//!
//! El protocolo es una sola línea: `abrir` (abre o trae el navegador) o `abrir <url>` (además abre la dirección en una pestaña nueva). La dirección cumple
//! [`crate::url_externa::es_valida`]: el visor la vuelve a validar al recibirla.
use crate::url_externa::{es_valida, MAX_URL};
use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Lo más largo que puede medir un pedido: la orden, un espacio, la dirección y el salto de línea.
pub const MAX_PEDIDO: usize = MAX_URL + 16;

/// Socket del navegador de la sesión `display` (el `WAYLAND_DISPLAY`) dentro de `runtime`. Del nombre de la pantalla solo se toma lo que es seguro en un nombre de archivo.
pub fn ruta_socket(runtime: &Path, display: &str) -> PathBuf {
    let limpio: String = display
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(64)
        .collect();
    let limpio = limpio.trim_start_matches('.');
    let limpio = if limpio.is_empty() {
        "sin-pantalla"
    } else {
        limpio
    };
    runtime.join(format!("solh-navegador-{limpio}.sock"))
}

/// El pedido para abrir el navegador (y, si se da, una dirección). `None` si la dirección no es válida.
pub fn pedido(url: Option<&str>) -> Option<String> {
    match url {
        None => Some("abrir\n".into()),
        Some(u) if es_valida(u) => Some(format!("abrir {u}\n")),
        Some(_) => None,
    }
}

/// Interpreta un pedido: `Some(None)` abre el navegador, `Some(Some(url))` abre además la dirección; `None` si no es un pedido válido.
pub fn leer(texto: &str) -> Option<Option<String>> {
    let linea = texto.strip_suffix('\n').unwrap_or(texto);
    if linea.len() > MAX_PEDIDO || linea.contains('\n') {
        return None;
    }
    match linea.strip_prefix("abrir") {
        Some("") => Some(None),
        Some(resto) => resto
            .strip_prefix(' ')
            .filter(|u| es_valida(u))
            .map(|u| Some(u.to_string())),
        None => None,
    }
}

/// Manda el pedido al visor de esta sesión (lee `XDG_RUNTIME_DIR` y `WAYLAND_DISPLAY` del entorno).
pub fn pedir(url: Option<&str>) -> io::Result<()> {
    let mensaje = pedido(url).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "solo se abren direcciones http o https sin usuario ni contraseña",
        )
    })?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "falta XDG_RUNTIME_DIR"))?;
    let display = std::env::var("WAYLAND_DISPLAY")
        .ok()
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "no hay una sesión Wayland (falta WAYLAND_DISPLAY)",
            )
        })?;
    let mut conexion = UnixStream::connect(ruta_socket(Path::new(&runtime), &display))?;
    conexion.set_write_timeout(Some(Duration::from_secs(2)))?;
    conexion.write_all(mensaje.as_bytes())
}

