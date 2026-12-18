use super::*;

// ------------------------------------------------------------------ Utilidades de red

pub(super) fn autenticar_imap(
    c: &config::Cuenta,
    imap: &mut dyn Buzon,
    credencial: &str,
) -> Result<(), Error> {
    if c.auth == "oauth2" {
        imap.autenticar_oauth(usuario(c), credencial)
            .map_err(|e| Error::Http(502, e))
    } else {
        imap.autenticar(usuario(c), credencial)
            .map_err(|e| Error::Http(502, e))
    }
}

pub(super) fn conectar_imap(c: &config::Cuenta, piezas: &Piezas) -> Result<Box<dyn Buzon>, Error> {
    let clave = clave_cuenta(c, piezas)?;
    let mut imap = abrir_imap(c, piezas.red.as_ref())?;
    autenticar_imap(c, imap.as_mut(), &clave)?;
    Ok(imap)
}

/// Abre la conexión IMAP reintentando el establecimiento (no la autenticación: una contraseña errónea
/// no se arregla sola y repetirla solo retrasaría el aviso).
pub(super) fn abrir_imap(
    c: &config::Cuenta,
    red: &dyn Servidores,
) -> Result<Box<dyn Buzon>, Error> {
    con_reintentos(3, || red.imap(&c.imap.host, c.imap.puerto, &c.imap.tls))
        .map_err(|e| Error::Http(502, e))
}

pub(super) fn especial(cuenta: &str, flag: &str) -> Option<String> {
    almacen::carpetas(cuenta).into_iter().find_map(|c| {
        let flags = c["flags"].as_str().unwrap_or("");
        let nombre = c["nombre"].as_str()?.to_string();
        flags
            .to_ascii_lowercase()
            .contains(&flag.to_ascii_lowercase())
            .then_some(nombre)
    })
}

pub(super) fn ahora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
