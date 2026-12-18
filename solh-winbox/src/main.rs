//! solh-winbox: Winbox LH de SOLH como programa aparte, para poder instalarlo (o no) desde la Tienda.
//!
//! `solhd` recibe la petición del shell (con su token y su control de origen) y, si Winbox está instalado, se la pasa a este servicio por un
//! socket Unix privado (ver `solh-complemento`). Las credenciales del router viven solo en la memoria del servicio: mientras haya una conexión
//! abierta no se apaga; si no, lo hace tras 30 minutos sin uso.
mod winbox;

use std::sync::Arc;
use std::time::Duration;

// Los mismos nombres de módulo que este código tenía dentro de solhd, para no tocar sus `use crate::…`.
pub use solh_complemento::{bloquear, error, http, respuesta_valor};

fn main() {
    let simulado = Arc::new(winbox::RouterSimulado::default());
    solh_complemento::servicio::principal(
        "winbox",
        env!("CARGO_PKG_VERSION"),
        Duration::from_secs(1800),
        // El único lugar que mira el modo: la red de verdad o el router de ejemplo.
        Arc::new(move |p, ctx: &solh_complemento::servicio::Contexto| {
            let con: &dyn winbox::Conector = if ctx.es_simulado() {
                &*simulado
            } else {
                &winbox::Red
            };
            winbox::rutas(p, con)
        }),
        Arc::new(winbox::ocupado),
    );
}
