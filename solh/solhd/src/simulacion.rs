//! Política del modo `--simular`: **en simulado el sistema es de mentira, no se saltea**.
//!
//! 1. `main.rs` es el único lugar que mira el modo. Ahí elige, para cada cosa del sistema, la pieza real o la simulada y las guarda en
//!    `Config`: órdenes externas (`ordenes`), el compositor (`servidor_x`, `portapapeles`), D-Bus (`perfiles`, `wifi`), lecturas de `/sys` y
//!    `/etc` (`lecturas`), el brillo (`retroiluminacion`), la marca de arranque y el entorno de los
//!    servicios de complementos (`SOLH_SIMULAR=1`).
//! 2. Los módulos no preguntan por el modo: validan, arman lo que piden y se lo mandan a esa pieza. Así la validación, los lectores de
//!    salidas y el estado corren igual en los dos modos. `simulado()` solo existe para avisar a la interfaz (`"simulado": true`).
//! 3. Las piezas simuladas responden con el mismo formato que las reales y guardan un estado de ejemplo que cambia con lo que se pide
//!    (lo instalado, el Wi-Fi, el perfil de energía…). Lo instalado se comparte aquí: [`instalado_de_ejemplo`].
//! 4. Lo que solo escribe en la carpeta personal corre igual en simulado, y las condiciones del entorno (una sesión Wayland, solh-sesion) se
//!    exigen igual.

use crate::error::{Error, Resultado};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Lo que figura instalado en `--simular`: programas de la Tienda, herramientas y agentes (por id o comando), y paquetes de drivers. Lo leen las salidas de
/// ejemplo de dpkg (Tienda) y de la detección de agentes, y lo cambian las instalaciones simuladas (`Orden::al_simular`).
static INSTALADO: OnceLock<Mutex<BTreeSet<String>>> = OnceLock::new();

pub(crate) fn instalado_de_ejemplo() -> MutexGuard<'static, BTreeSet<String>> {
    crate::bloquear(INSTALADO.get_or_init(|| {
        Mutex::new(
            [
                "vlc",
                "htop",
                "gimp",
                "claude",
                "codex",
                "opencode",
                "firmware-iwlwifi",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        )
    }))
}

/// ¿`id` figura instalado en el estado de ejemplo?
pub(crate) fn instalado(id: &str) -> bool {
    instalado_de_ejemplo().contains(id)
}

/// Cuerpo JSON de las acciones que reciben un payload. Wi-Fi y Capturas usaban el mismo límite y
/// los mismos mensajes; ahora hay una sola implementación, también para la rama simulada.
pub(crate) fn cuerpo(cuerpo: &[u8]) -> Resultado<Value> {
    if cuerpo.len() > 4096 {
        return Err(Error::Http(413, "La petición es demasiado larga.".into()));
    }
    if cuerpo.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(cuerpo).map_err(|_| Error::Http(400, "Petición no válida.".to_string()))
}

