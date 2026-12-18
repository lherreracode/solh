//! Qué motor web tiene instalado el equipo: CEF (`solh-cef`, en `/usr/lib/solh-cef`) o WebKitGTK (`solh-webkit`).
//!
//! Durante el cambio de motor (so/PLAN-CHROMIUM.md, decisión 8) la sesión y solhd tienen que funcionar con los dos: lo que cambia según el motor
//! (entorno del visor, pantalla virtual, precarga) se decide acá, mirando lo instalado. Nunca hay los dos (`solh-cef` rompe y reemplaza a `solh-webkit`).
use std::path::{Path, PathBuf};

/// Carpeta donde instala CEF el paquete `solh-cef`, dentro de `lib` (`/usr/lib` en el sistema).
pub fn carpeta_cef(lib: &Path) -> PathBuf {
    lib.join("solh-cef")
}

/// ¿Está instalado CEF? Se mira `libcef.so` en `<lib>/solh-cef`.
pub fn cef_instalado(lib: &Path) -> bool {
    carpeta_cef(lib).join("libcef.so").is_file()
}

/// [`cef_instalado`] en el sistema (`/usr/lib`).
pub fn cef_en_el_sistema() -> bool {
    cef_instalado(Path::new("/usr/lib"))
}

