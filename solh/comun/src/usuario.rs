//! The rule for the desktop account name chosen in the installer (validated by `solhd` and again by `solh-admin`, as root). The live USB account is
//! `solh`; installing with another name renames that account on the new disk (`sesion/src/instalar.rs`).

use std::path::Path;

/// The account of the live USB, the one the installer renames.
pub const DE_FABRICA: &str = "solh";
pub const MAXIMO: usize = 32;

/// Debian's rule for a user name (`NAME_REGEX` of adduser): a lowercase letter, then lowercase letters, digits, `-` or `_`; at most 32 characters.
pub fn valido(s: &str) -> bool {
    let mut b = s.bytes();
    s.len() <= MAXIMO
        && b.next().is_some_and(|c| c.is_ascii_lowercase())
        && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
}

/// The reason to show when `valido` fails.
pub fn motivo() -> String {
    format!("El nombre de usuario debe empezar con una letra minúscula y tener solo letras minúsculas, números, «-» o «_» (hasta {MAXIMO} caracteres).")
}

/// Whether `nombre` is already a user or a group of the system at `raiz` (its /etc/passwd and /etc/group). The factory account does not count: keeping
/// it is always allowed. An unreadable file counts as taken, so a name is never accepted without checking.
pub fn ocupado(raiz: &Path, nombre: &str) -> bool {
    if nombre == DE_FABRICA {
        return false;
    }
    ["etc/passwd", "etc/group"].iter().any(|f| {
        std::fs::read_to_string(raiz.join(f)).map_or(true, |t| {
            t.lines().any(|l| l.split(':').next() == Some(nombre))
        })
    })
}

