//! Bloquea la sesión con la pantalla propia de `acceso` (avatar, fondo y contraseña por PAM), como cliente de `ext-session-lock-v1`: el compositor solo dibuja
//! sus superficies y solo a él le da el teclado y el ratón, así que no se puede esquivar desde la interfaz web, y si el proceso muere la sesión sigue tapada.
//! Lo llaman solhd (botón y Ajustes), labwc (Super+L, Ctrl+Alt+L) y `solh-sesion vigia-bloqueo` (inactividad y `loginctl lock-session`). El proceso vive mientras
//! dura el bloqueo, que es lo que el vigía necesita para no lanzar dos; un segundo pedido mientras tanto termina enseguida (`acceso::bloquear` usa un cerrojo).

pub fn ejecutar() -> i32 {
    crate::acceso::bloquear().unwrap_or_else(|| {
        eprintln!("No se puede bloquear: faltan los recursos de la pantalla de acceso o PAM.");
        1
    })
}
