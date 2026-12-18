//! Lo que se acepta de un perfil. Lo usan el servicio (usuario) y el ayudante (root), cada uno por su cuenta: el ayudante nunca confía en quien lo llama.

pub const PROTOCOLOS: [&str; 7] = ["anyconnect", "nc", "gp", "pulse", "f5", "fortinet", "array"];

/// `servidor`, `servidor:puerto` o `servidor/ruta` (los portales de GlobalProtect y algunos Cisco llevan ruta). Sin esquema ni espacios, y nunca empieza con `-`.
pub fn servidor(s: &str) -> Result<(), String> {
    let mal = || {
        Err("El servidor no es válido: usa un nombre como vpn.empresa.com, con puerto o ruta si hace falta.".to_string())
    };
    if s.is_empty()
        || s.len() > 253
        || s.starts_with(['-', '/', '.', ':'])
        || s.contains("//")
        || s.contains("..")
    {
        return mal();
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "-._:/~%".contains(c))
    {
        return mal();
    }
    Ok(())
}

/// Usuario o grupo de autenticación: texto sin controles ni comas raras, que no empieza con `-` (no puede pasar por opción).
pub fn texto_corto(s: &str, que: &str) -> Result<(), String> {
    if s.chars().count() > 128 || s.starts_with('-') || s.chars().any(char::is_control) {
        return Err(format!("{que} no es válido."));
    }
    Ok(())
}

pub fn protocolo(s: &str) -> Result<(), String> {
    if PROTOCOLOS.contains(&s) {
        Ok(())
    } else {
        Err("Protocolo desconocido.".into())
    }
}

/// Ruta absoluta sin controles ni `..` (los certificados y el script de verificación). El ayudante, además, comprueba de quién es el archivo.
pub fn ruta(s: &str, que: &str) -> Result<(), String> {
    if s.len() > 4096
        || !s.starts_with('/')
        || s.chars().any(char::is_control)
        || s.split('/').any(|c| c == "..")
    {
        return Err(format!("{que} no es una ruta válida (debe ser absoluta)."));
    }
    Ok(())
}

pub fn clave(s: &str) -> Result<(), String> {
    if s.is_empty() || s.chars().count() > 256 || s.chars().any(char::is_control) {
        return Err(
            "La contraseña no es válida (vacía, demasiado larga o con caracteres de control)."
                .into(),
        );
    }
    Ok(())
}

