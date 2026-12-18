//! Perfiles de energía detrás de un trait, como `ordenes.rs` con los programas externos y `servidor_x.rs` con el compositor.
//!
//! - [`PerfilesDbus`] habla con power-profiles-daemon por el bus del sistema (con su nombre nuevo o el viejo).
//! - [`PerfilesSimulados`] guarda el perfil en memoria. Lo usan `solhd --simular` y las pruebas.
//!
//! La validación del nombre del perfil queda en `sesion::fijar_perfil`, antes de llegar aquí, igual en los dos modos.
use std::sync::{Arc, Mutex};

pub(crate) type Energia = Arc<dyn Perfiles>;

pub(crate) trait Perfiles: Send + Sync + std::panic::RefUnwindSafe {
    /// El perfil activo y los que ofrece el servicio, del de mayor al de menor consumo.
    fn leer(&self) -> Result<(String, Vec<String>), String>;
    /// Cambia el perfil activo. El nombre ya viene validado.
    fn fijar(&self, perfil: &str) -> Result<(), String>;
    /// Solo para informar a la interfaz, nunca para decidir.
    fn simulado(&self) -> bool;
}

// ---------------------------------------------------------------- real

/// Servicio de perfiles de energía (power-profiles-daemon), por D-Bus.
const SERVICIOS: [(&str, &str); 2] = [
    (
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
    ),
    ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
];

pub(crate) struct PerfilesDbus;

impl Perfiles for PerfilesDbus {
    fn leer(&self) -> Result<(String, Vec<String>), String> {
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| e.to_string())?;
            let mut ultimo = String::from("power-profiles-daemon no está disponible.");
            for (nombre, ruta) in SERVICIOS {
                let p = match zbus::Proxy::new(&c, nombre, ruta, nombre).await {
                    Ok(p) => p,
                    Err(e) => {
                        ultimo = e.to_string();
                        continue;
                    }
                };
                let actual: String = match p.get_property("ActiveProfile").await {
                    Ok(a) => a,
                    Err(e) => {
                        ultimo = e.to_string();
                        continue;
                    }
                };
                let perfiles: Vec<std::collections::HashMap<String, zbus::OwnedVariant>> = p
                    .get_property("Profiles")
                    .await
                    .map_err(|e| e.to_string())?;
                let mut nombres: Vec<String> = perfiles
                    .iter()
                    .filter_map(|d| {
                        d.get("Profile")
                            .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
                    })
                    .collect();
                nombres.reverse();
                return Ok((actual, nombres));
            }
            Err(ultimo)
        })
    }

    fn fijar(&self, perfil: &str) -> Result<(), String> {
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| e.to_string())?;
            let mut ultimo = String::from("power-profiles-daemon no está disponible.");
            for (nombre, ruta) in SERVICIOS {
                let Ok(p) = zbus::Proxy::new(&c, nombre, ruta, nombre).await else {
                    continue;
                };
                match p.set_property("ActiveProfile", perfil.to_string()).await {
                    Ok(()) => return Ok(()),
                    Err(e) => ultimo = e.to_string(),
                }
            }
            Err(ultimo)
        })
    }

    fn simulado(&self) -> bool {
        false
    }
}

// ---------------------------------------------------------------- simulado

/// Un power-profiles-daemon de mentira con los tres perfiles de siempre. Empieza en `balanced`.
pub(crate) struct PerfilesSimulados {
    actual: Mutex<String>,
}

impl Default for PerfilesSimulados {
    fn default() -> Self {
        PerfilesSimulados {
            actual: Mutex::new("balanced".into()),
        }
    }
}

impl Perfiles for PerfilesSimulados {
    fn leer(&self) -> Result<(String, Vec<String>), String> {
        let actual = crate::bloquear(&self.actual).clone();
        Ok((
            actual,
            ["performance", "balanced", "power-saver"]
                .map(String::from)
                .to_vec(),
        ))
    }

    fn fijar(&self, perfil: &str) -> Result<(), String> {
        *crate::bloquear(&self.actual) = perfil.to_string();
        Ok(())
    }

    fn simulado(&self) -> bool {
        true
    }
}
