//! Las variables de la sesión gráfica, en un solo lugar. `solh-sesion wsession` escribe `$XDG_RUNTIME_DIR/solh-sesion.env` al arrancar (`WAYLAND_DISPLAY` y el
//! `DISPLAY` de Xwayland, que labwc exporta a sus hijos) y `solhd` las importa al arrancar, porque no es hijo de labwc en todos los casos (`--dev-update`, reinicios).
//! La sesión es siempre Wayland: la línea `SOLH_SESION=wayland` queda para quien lea el archivo.
use std::path::Path;

/// Nombre del archivo, dentro de `$XDG_RUNTIME_DIR`.
pub const ARCHIVO: &str = "solh-sesion.env";

/// El texto completo del archivo: la sesión y las variables gráficas (`WAYLAND_DISPLAY`, `DISPLAY`, `XAUTHORITY`; las vacías no se escriben).
pub fn contenido(variables: &[(&str, &str)]) -> String {
    let mut t = String::from("SOLH_SESION=wayland\n");
    for (k, v) in variables.iter().filter(|(_, v)| !v.is_empty()) {
        t.push_str(&format!("{k}={v}\n"));
    }
    t
}

/// Escribe el archivo de la sesión en `dir` (por omisión `$XDG_RUNTIME_DIR`).
pub fn escribir(dir: &Path, variables: &[(&str, &str)]) -> std::io::Result<()> {
    std::fs::write(dir.join(ARCHIVO), contenido(variables))
}

