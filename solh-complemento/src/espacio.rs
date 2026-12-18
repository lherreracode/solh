//! Espacio libre del destino antes de escribir: avisa con un mensaje claro en vez de fallar a mitad de la escritura.
use crate::error::{Error, Resultado};
use std::path::Path;

pub use solh_base::espacio::{espacio_libre, falta_espacio};

/// Chequeo previo a copiar, crear o extraer. Si no se puede medir el espacio se sigue como antes y el error de `ENOSPC` lo dará el kernel.
pub fn comprobar_espacio(ruta: &Path, necesario: u64) -> Resultado<()> {
    let Some(libre) = espacio_libre(ruta) else {
        return Ok(());
    };
    if let Some(faltan) = falta_espacio(libre, necesario) {
        return Err(Error::de(
            507,
            format!(
                "No hay espacio suficiente en el destino: faltan {} MiB.",
                faltan / (1 << 20) + 1
            ),
        ));
    }
    Ok(())
}

