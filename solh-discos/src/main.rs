//! solh-discos: el módulo Discos de SOLH como programa aparte, para poder instalarlo (o no) desde la Tienda.
//!
//! No es un servidor web: `solhd` recibe la petición del shell (con su token y su control de origen) y, si Discos está instalado, se la pasa a este
//! servicio por un socket Unix privado (`$XDG_RUNTIME_DIR/solh-discos.sock`, modo 0600, solo el mismo usuario; ver `solh-complemento`).
//! `solhd` lo arranca cuando hace falta (`solh-discos servir`) y el servicio termina solo tras 3 minutos sin peticiones ni formateos en curso.
mod discos;

use std::sync::Arc;
use std::time::Duration;

// Los mismos nombres de módulo que este código tenía dentro de solhd, para no tocar sus `use crate::…`.
pub use solh_complemento::{bloquear, error, http, respuesta_valor};

fn main() {
    // El estado del servicio (formateos, caché, pendrive de ejemplo): uno solo, para todas las peticiones.
    let estado = Arc::new(discos::Estado::default());
    let simulado: Arc<dyn discos::Udisks> = Arc::new(discos::UdisksSimulado {
        pausa: Duration::from_millis(800),
        ejemplo: estado.ejemplo.clone(),
    });
    let para_ocupado = estado.clone();
    solh_complemento::servicio::principal(
        "discos",
        env!("CARGO_PKG_VERSION"),
        Duration::from_secs(180),
        // El único lugar que mira el modo: udisks2 de verdad (por D-Bus, con las órdenes del servicio) o el de mentira del equipo de ejemplo.
        Arc::new(move |p, ctx: &solh_complemento::servicio::Contexto| {
            let u: Arc<dyn discos::Udisks> = if ctx.es_simulado() {
                simulado.clone()
            } else {
                Arc::new(discos::Dbus::nuevo(ctx.ordenes.clone()))
            };
            discos::rutas(p, ctx, &u, &estado)
        }),
        Arc::new(move || para_ocupado.hay_trabajo_activo()),
    );
}
