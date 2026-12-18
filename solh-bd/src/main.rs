//! solh-bd: el módulo Bases de datos de SOLH como programa aparte, para poder instalarlo (o no) desde la Tienda.
//!
//! `solhd` recibe la petición del shell (con su token y su control de origen) y, si Bases de datos está instalado, se la pasa a este servicio por un socket
//! Unix privado (ver `solh-complemento`). Las contraseñas de conexión que no se guardan viven solo en la memoria de este proceso, así que el servicio no se
//! apaga mientras haya una consulta en curso y espera varias horas sin uso antes de hacerlo.
mod bd;
mod bd_export;

use std::sync::Arc;
use std::time::Duration;

// Los mismos nombres de módulo que este código tenía dentro de solhd, para no tocar sus `use crate::…`.
pub use solh_complemento::{bloquear, entorno, error, http, respuesta_valor, seguridad};

pub mod editor {
    use std::path::Path;

    /// ¿Está la ruta dentro de la carpeta personal del usuario?
    pub fn dentro_de_casa(ruta: &Path) -> bool {
        solh_complemento::entorno::casa().is_some_and(|c| ruta.starts_with(&c))
    }
}

fn main() {
    // El estado del servicio (contraseñas en memoria, caché de conexiones, consultas en curso): uno solo, para todas las peticiones.
    let estado = Arc::new(bd::Estado::default());
    let para_ocupado = estado.clone();
    solh_complemento::servicio::principal(
        "bd",
        env!("CARGO_PKG_VERSION"),
        Duration::from_secs(4 * 3600),
        Arc::new(move |p, _ctx: &solh_complemento::servicio::Contexto| bd::rutas(p, &estado)),
        Arc::new(move || para_ocupado.ocupado()),
    );
}
