//! Piezas comunes de los complementos de SOLH: los servicios que se instalan aparte desde la Tienda (Discos, Correo, Bases de datos…).
//!
//! Cada complemento es un programa propio que `solhd` arranca cuando hace falta y al que le pasa las peticiones de su parte de la API por un socket Unix
//! privado (ver [`servicio`]). Esta biblioteca reúne lo que todos necesitan: los tipos de petición y respuesta, el servidor del socket, el entorno inyectable
//! (para probar sin tocar `HOME`), los secretos cifrados en disco y la comprobación de espacio libre.
pub mod espacio;
// Procesos, órdenes externas, entorno inyectable, `bloquear` y los secretos cifrados viven en `solh-base` (compartidos con solhd): se reexportan para
// que los complementos sigan usando `solh_complemento::…`.
pub use solh_base::{bloquear, entorno, ordenes, procesos, rutas, seguridad};
pub mod servicio;

pub mod error {
    use serde_json::Value;

    pub type Resultado<T = Value> = Result<T, Error>;

    /// Un error de la API: código HTTP y mensaje para el usuario.
    #[derive(Debug)]
    pub enum Error {
        Http(u16, String),
    }

    impl From<(u16, String)> for Error {
        fn from((codigo, mensaje): (u16, String)) -> Self {
            Error::Http(codigo, mensaje)
        }
    }

    impl From<(u16, &str)> for Error {
        fn from((codigo, mensaje): (u16, &str)) -> Self {
            Error::Http(codigo, mensaje.into())
        }
    }

    impl From<std::io::Error> for Error {
        fn from(e: std::io::Error) -> Self {
            Error::io(&e, "completar la operación")
        }
    }

    impl Error {
        pub fn de(codigo: u16, mensaje: impl Into<String>) -> Self {
            Error::Http(codigo, mensaje.into())
        }
        /// Un error de entrada/salida con el mensaje de siempre de SOLH.
        pub fn io(e: &std::io::Error, accion: &str) -> Self {
            match e.kind() {
                std::io::ErrorKind::NotFound => Error::Http(404, "No existe.".into()),
                std::io::ErrorKind::PermissionDenied => {
                    Error::Http(403, format!("Sin permiso para {accion}."))
                }
                std::io::ErrorKind::AlreadyExists => Error::Http(409, "Ya existe.".into()),
                _ => Error::Http(500, format!("No se pudo {accion}: {e}")),
            }
        }
        /// Conserva el código pero sustituye el texto.
        pub fn con_mensaje(self, mensaje: impl Into<String>) -> Self {
            Error::Http(self.codigo(), mensaje.into())
        }
        pub fn codigo(&self) -> u16 {
            let Error::Http(c, _) = self;
            *c
        }
        pub fn mensaje(&self) -> &str {
            let Error::Http(_, m) = self;
            m
        }
    }
}

pub mod http {
    /// Lo que `solhd` le pasa al servicio: la petición ya validada (token y origen).
    pub struct Peticion {
        pub metodo: String,
        pub ruta: String,
        pub consulta: Vec<(String, String)>,
        pub cabeceras: Vec<(String, String)>,
        pub cuerpo: Vec<u8>,
    }

    impl Peticion {
        pub fn param(&self, nombre: &str) -> Option<&str> {
            self.consulta
                .iter()
                .find(|(k, _)| k == nombre)
                .map(|(_, v)| v.as_str())
        }
        pub fn cabecera(&self, nombre: &str) -> Option<&str> {
            self.cabeceras
                .iter()
                .find(|(k, _)| k == nombre)
                .map(|(_, v)| v.as_str())
        }
    }

    pub struct Respuesta {
        pub estado: u16,
        pub cuerpo: String,
        /// Contenido binario (un PDF, una imagen): su tipo y sus bytes. Viaja en base64 por el socket y solhd solo lo entrega si el tipo es uno de los permitidos.
        pub binario: Option<(&'static str, Vec<u8>)>,
        /// Cabeceras extra. Solo se respeta `Cache-Control`.
        pub extra: Vec<(&'static str, String)>,
    }

    impl Respuesta {
        /// Respuesta con un cuerpo JSON ya serializado.
        pub fn json(estado: u16, cuerpo: String) -> Self {
            Respuesta {
                estado,
                cuerpo,
                binario: None,
                extra: Vec::new(),
            }
        }
        /// Respuesta con contenido binario (por ejemplo `application/pdf`).
        pub fn bytes(estado: u16, tipo: &'static str, cuerpo: Vec<u8>) -> Self {
            Respuesta {
                estado,
                cuerpo: String::new(),
                binario: Some((tipo, cuerpo)),
                extra: Vec::new(),
            }
        }
        pub fn error(estado: u16, mensaje: &str) -> Self {
            Respuesta::json(estado, serde_json::json!({ "error": mensaje }).to_string())
        }
    }
}

use error::{Error, Resultado};
use http::Respuesta;

/// La única conversión de un resultado de la API a respuesta: JSON en caso de éxito, `{"error": …}` con su código si falla.
pub fn respuesta_valor(r: Resultado) -> Respuesta {
    match r {
        Ok(v) => Respuesta::json(200, v.to_string()),
        Err(Error::Http(codigo, mensaje)) => Respuesta::error(codigo, &mensaje),
    }
}

#[cfg(test)]
mod pruebas;
