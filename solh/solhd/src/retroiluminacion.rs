//! El brillo de la pantalla (`/sys/class/backlight`) detrás de un trait, como `lecturas.rs` con el resto de `/sys`. Va aparte porque
//! además de leer, escribe.
//!
//! - [`RetroiluminacionSys`] usa la primera retroiluminación del equipo que declara un máximo.
//! - [`RetroiluminacionSimulada`] es una pantalla de portátil en memoria. La usan `solhd --simular` y las pruebas.
//!
//! El porcentaje, el mínimo y la validación quedan en `ajustes::pantalla_red`, iguales en los dos modos.
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(crate) type Brillo = Arc<dyn Retroiluminacion>;

/// Nivel actual y máximo, en las unidades del controlador.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Nivel {
    pub(crate) actual: u64,
    pub(crate) maximo: u64,
    /// ¿Este usuario puede cambiarlo? (la regla de udev de la imagen da permiso al grupo `video`).
    pub(crate) modificable: bool,
}

pub(crate) trait Retroiluminacion: Send + Sync + std::panic::RefUnwindSafe {
    /// `None` si la pantalla no tiene brillo ajustable.
    fn nivel(&self) -> Option<Nivel>;
    /// Pone el nivel, en las unidades del controlador (ya calculado y dentro del máximo).
    fn fijar(&self, valor: u64) -> Result<(), String>;
    /// Solo para informar a la interfaz, nunca para decidir.
    fn simulado(&self) -> bool;
}

// ---------------------------------------------------------------- real

pub(crate) struct RetroiluminacionSys;

fn numero(ruta: PathBuf) -> Option<u64> {
    fs::read_to_string(ruta).ok()?.trim().parse().ok()
}

/// La carpeta de la primera retroiluminación con un máximo válido, y ese máximo.
fn primera() -> Option<(PathBuf, u64)> {
    fs::read_dir("/sys/class/backlight")
        .ok()?
        .flatten()
        .find_map(|e| {
            let maximo = numero(e.path().join("max_brightness")).filter(|m| *m > 0)?;
            Some((e.path(), maximo))
        })
}

impl Retroiluminacion for RetroiluminacionSys {
    fn nivel(&self) -> Option<Nivel> {
        let (ruta, maximo) = primera()?;
        let actual = numero(ruta.join("brightness"))?;
        let modificable = fs::OpenOptions::new()
            .write(true)
            .open(ruta.join("brightness"))
            .is_ok();
        Some(Nivel {
            actual,
            maximo,
            modificable,
        })
    }

    fn fijar(&self, valor: u64) -> Result<(), String> {
        let (ruta, _) = primera().ok_or("Esta pantalla no tiene brillo ajustable.")?;
        fs::write(ruta.join("brightness"), valor.to_string()).map_err(|e| e.to_string())
    }

    fn simulado(&self) -> bool {
        false
    }
}

// ---------------------------------------------------------------- simulado

/// Una pantalla de portátil con máximo 1000 que empieza al 60 %.
pub(crate) struct RetroiluminacionSimulada {
    actual: Mutex<u64>,
}

impl Default for RetroiluminacionSimulada {
    fn default() -> Self {
        RetroiluminacionSimulada {
            actual: Mutex::new(600),
        }
    }
}

impl Retroiluminacion for RetroiluminacionSimulada {
    fn nivel(&self) -> Option<Nivel> {
        Some(Nivel {
            actual: *crate::bloquear(&self.actual),
            maximo: 1000,
            modificable: true,
        })
    }

    fn fijar(&self, valor: u64) -> Result<(), String> {
        *crate::bloquear(&self.actual) = valor;
        Ok(())
    }

    fn simulado(&self) -> bool {
        true
    }
}
