//! Errores de la API y única conversión a respuesta HTTP.
//!
//! Antes cada módulo devolvía `(u16, String)` y `main` desempaquetaba la tupla.
//! Ahora todos los módulos usan `Resultado`/`Error`, y `respuesta_valor` es el
//! único punto que transforma un fallo en `Respuesta`. Los mensajes y códigos
//! son los mismos que había antes; `Error::de` elige la variante por código.

use crate::http::Respuesta;
use serde_json::Value;

/// Resultado de una operación de API. `T` suele ser `serde_json::Value`.
pub type Resultado<T = Value> = Result<T, Error>;

/// Fallo de un adaptador (compositor, captura) que no decide el código HTTP: el handler lo traduce al de su ruta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FalloAdaptador(String);

impl FalloAdaptador {
    pub fn nuevo(mensaje: impl Into<String>) -> Self {
        Self(mensaje.into())
    }
}

impl std::fmt::Display for FalloAdaptador {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for FalloAdaptador {
    fn from(mensaje: String) -> Self {
        Self(mensaje)
    }
}

impl From<&str> for FalloAdaptador {
    fn from(mensaje: &str) -> Self {
        Self(mensaje.to_string())
    }
}

impl From<std::io::Error> for FalloAdaptador {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}

#[derive(Debug)]
pub enum Error {
    Invalido(String),
    NoAutorizado(String),
    Permiso(String),
    NoEncontrado(String),
    Metodo(String),
    Conflicto(String),
    Limite(String),
    NoSoportado(String),
    Rango(String),
    /// Códigos poco frecuentes (410, 412, 421, 429, 502, 503, 504…).
    Http(u16, String),
}

impl Error {
    /// Construye el error conservando el código y el mensaje originales.
    pub fn de(codigo: u16, mensaje: impl Into<String>) -> Self {
        let mensaje = mensaje.into();
        match codigo {
            400 => Self::Invalido(mensaje),
            401 => Self::NoAutorizado(mensaje),
            403 => Self::Permiso(mensaje),
            404 => Self::NoEncontrado(mensaje),
            405 => Self::Metodo(mensaje),
            409 => Self::Conflicto(mensaje),
            413 => Self::Limite(mensaje),
            415 => Self::NoSoportado(mensaje),
            416 => Self::Rango(mensaje),
            _ => Self::Http(codigo, mensaje),
        }
    }

    /// Igual que el antiguo `error_io`: mantiene los cuatro mensajes de siempre.
    pub fn io(e: &std::io::Error, accion: &str) -> Self {
        match e.kind() {
            std::io::ErrorKind::NotFound => Self::NoEncontrado("No existe.".into()),
            std::io::ErrorKind::PermissionDenied => {
                Self::Permiso(format!("Sin permiso para {}.", accion))
            }
            std::io::ErrorKind::AlreadyExists => Self::Conflicto("Ya existe.".into()),
            _ => Self::Http(500, format!("No se pudo {}: {}", accion, e)),
        }
    }

    pub fn codigo(&self) -> u16 {
        match self {
            Self::Invalido(_) => 400,
            Self::NoAutorizado(_) => 401,
            Self::Permiso(_) => 403,
            Self::NoEncontrado(_) => 404,
            Self::Metodo(_) => 405,
            Self::Conflicto(_) => 409,
            Self::Limite(_) => 413,
            Self::NoSoportado(_) => 415,
            Self::Rango(_) => 416,
            Self::Http(codigo, _) => *codigo,
        }
    }

    pub fn mensaje(&self) -> &str {
        match self {
            Self::Invalido(m)
            | Self::NoAutorizado(m)
            | Self::Permiso(m)
            | Self::NoEncontrado(m)
            | Self::Metodo(m)
            | Self::Conflicto(m)
            | Self::Limite(m)
            | Self::NoSoportado(m)
            | Self::Rango(m)
            | Self::Http(_, m) => m,
        }
    }

    /// Conserva el código pero sustituye el texto (mensajes con prefijo/sufijo).
    pub fn con_mensaje(self, mensaje: impl Into<String>) -> Self {
        Self::de(self.codigo(), mensaje)
    }
}

impl From<(u16, String)> for Error {
    fn from((codigo, mensaje): (u16, String)) -> Self {
        Self::de(codigo, mensaje)
    }
}

impl From<(u16, &str)> for Error {
    fn from((codigo, mensaje): (u16, &str)) -> Self {
        Self::de(codigo, mensaje)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::io(&e, "completar la operación")
    }
}

impl From<Error> for Respuesta {
    fn from(e: Error) -> Self {
        Respuesta::error(e.codigo(), e.mensaje())
    }
}

/// Conversión única de un resultado de API a respuesta HTTP.
pub fn respuesta_valor(r: Resultado) -> Respuesta {
    match r {
        Ok(v) => Respuesta::json(200, v.to_string()),
        Err(e) => e.into(),
    }
}

