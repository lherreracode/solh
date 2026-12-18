//! La regla de una contraseña nueva del usuario `solh`: la que se elige en el instalador (la valida `solhd` y otra vez `solh-admin`, como root) y la que se
//! pone en Ajustes → Bloqueo.

/// Mínimo de caracteres. Es también la contraseña de `sudo`: con una de 1 a 3 letras, cualquier programa que corra como el usuario la adivina enseguida.
/// Se eligió 4 (antes 8) para que sea cómoda de escribir al arrancar; más larga sigue siendo más segura.
pub const MINIMO: usize = 4;
pub const MAXIMO: usize = 128;

/// Entre `MINIMO` y `MAXIMO` caracteres y sin caracteres de control (se pasa a `chpasswd` como `usuario:clave` en una línea).
pub fn valida(s: &str) -> bool {
    (MINIMO..=MAXIMO).contains(&s.chars().count()) && !s.chars().any(char::is_control)
}

/// El motivo para mostrarle a la persona cuando `valida` falla.
pub fn motivo() -> String {
    format!("La contraseña debe tener entre {MINIMO} y {MAXIMO} caracteres, sin saltos de línea ni caracteres de control.")
}

