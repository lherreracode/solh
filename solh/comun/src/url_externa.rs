//! ¿Se puede entregar esta dirección al navegador? Es la regla única de SOLH: la usan `solhd` (`/api/navegador/abrir?url=`) y `solh-sesion` (`navegador navegador <url>`), y la
//! prueba de `solh-visor` comprueba que todo lo que su política envía al navegador la cumple. Antes cada uno tenía su propia copia.
//!
//! Solo `http`/`https`, ASCII visible (sin espacios ni caracteres de control), sin usuario ni contraseña y de tamaño acotado. Empieza siempre por el esquema, así que nunca
//! puede tomarse por una opción de línea de órdenes; se pasa como argumento de proceso, nunca por una shell.

/// Tope de longitud de una dirección.
pub const MAX_URL: usize = 8192;

pub fn es_valida(url: &str) -> bool {
    let Some(resto) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return false;
    };
    let autoridad = resto.split(['/', '?', '#']).next().unwrap_or("");
    url.len() <= MAX_URL
        && !autoridad.is_empty()
        && !autoridad.contains('@')
        && url.bytes().all(|b| b.is_ascii_graphic())
}

