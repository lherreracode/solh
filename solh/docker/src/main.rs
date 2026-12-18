//! solh-docker: el módulo Docker de SOLH como programa aparte, para poder instalarlo (o no) desde la Tienda.
//!
//! `solhd` recibe la petición del shell (con su token y su control de origen) y, si Docker está instalado, se la pasa a este servicio por un
//! socket Unix privado (ver `solh-complemento`). El servicio sigue vivo mientras haya una descarga, una compilación o un `compose` en curso y
//! se apaga solo después de un rato sin uso. El motor es el de Docker sin root del usuario (`docker-rootless.socket`, en `$XDG_RUNTIME_DIR/docker.sock`):
//! corre con los permisos del usuario, así que usarlo no da control del equipo (el usuario no está en el grupo `docker`).
mod docker;
mod exponer;

use std::sync::Arc;
use std::time::Duration;

// Los mismos nombres de módulo que este código tenía dentro de solhd, para no tocar sus `use crate::…`.
pub use solh_complemento::{bloquear, error, http, respuesta_valor};

pub mod entorno {
    pub use solh_complemento::entorno::*;
    use std::path::Path;

    /// ¿Está esta ruta dentro de la carpeta personal?
    pub fn dentro_de_casa(ruta: &Path) -> bool {
        casa().is_some_and(|c| ruta.starts_with(&c))
    }

    /// El motor al que hablar: `DOCKER_HOST` o, si no está, el de Docker sin root del usuario (`$XDG_RUNTIME_DIR/docker.sock`).
    pub fn docker_host() -> String {
        var("DOCKER_HOST")
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| host_por_omision(var("XDG_RUNTIME_DIR").as_deref()))
    }

    /// Sin `DOCKER_HOST`: el socket del motor sin root en la carpeta de ejecución del usuario. Sin esa carpeta (fuera de una sesión) se usa la de
    /// systemd para el uid actual, nunca el motor del sistema.
    pub fn host_por_omision(xdg_runtime: Option<&str>) -> String {
        match xdg_runtime.filter(|d| d.starts_with('/')) {
            Some(d) => format!("unix://{}/docker.sock", d.trim_end_matches('/')),
            None => {
                use std::os::unix::fs::MetadataExt;
                format!(
                    "unix:///run/user/{}/docker.sock",
                    std::fs::metadata("/proc/self").map_or(1000, |m| m.uid())
                )
            }
        }
    }

    /// Ámbito de prueba con un motor Docker concreto (equivale a cambiar `DOCKER_HOST`).
    #[cfg(test)]
    pub fn con_docker_host<T>(host: &str, f: impl FnOnce() -> T) -> T {
        con_vars([("DOCKER_HOST", host.to_string())], f)
    }
}

fn main() {
    solh_complemento::servicio::principal(
        "docker",
        env!("CARGO_PKG_VERSION"),
        Duration::from_secs(600),
        Arc::new(
            |p: &http::Peticion, ctx: &solh_complemento::servicio::Contexto| {
                exponer::rutas(p, ctx.es_simulado()).or_else(|| docker::rutas(p))
            },
        ),
        Arc::new(|| docker::ocupado() || exponer::activo()),
    );
}
