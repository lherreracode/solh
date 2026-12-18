//! solh-oficina: Documentos (DOCX) y Hojas (XLSX) de SOLH como programa aparte, para poder instalarlos (o no) desde la Tienda.
//!
//! `solhd` recibe la petición del shell (con su token y su control de origen) y, si el paquete está instalado, se la pasa a este servicio por un
//! socket Unix privado (ver `solh-complemento`); la API es `/api/oficina/*`. Los archivos de terceros se procesan en procesos **ayudante** con
//! memoria y tiempo limitados (este mismo binario, `solh-oficina --ayudante oficina …`): si un archivo es hostil, muere el ayudante y no el servicio.
mod oficina;

use std::sync::Arc;
use std::time::Duration;

// Los mismos nombres de módulo que este código tenía dentro de solhd, para no tocar sus `use crate::…`.
pub use solh_complemento::{bloquear, error, http, respuesta_valor};

pub mod entorno {
    pub use solh_complemento::entorno::*;
}

pub mod archivos {
    use crate::error::Error;
    use std::io::ErrorKind;
    use std::path::PathBuf;

    /// Ruta absoluta y canónica; falla con un mensaje claro si no existe o no se puede abrir.
    pub fn normalizar(ruta: &str) -> Result<PathBuf, Error> {
        if ruta.is_empty() || !ruta.starts_with('/') || ruta.contains('\0') {
            return Err(Error::Http(400, "La ruta debe ser absoluta.".into()));
        }
        std::fs::canonicalize(ruta).map_err(|e| match e.kind() {
            ErrorKind::NotFound => Error::Http(404, "No existe esa carpeta.".into()),
            ErrorKind::PermissionDenied => Error::Http(403, "Sin permiso para entrar.".into()),
            _ => Error::Http(400, format!("No se pudo abrir: {}", e)),
        })
    }
}

/// Política de escritura de SOLH: solo la carpeta personal y las unidades montadas a nombre del usuario.
pub mod rutas {
    use crate::error::Error;
    use std::path::{Path, PathBuf};

    pub const SIN_PERMISO: &str =
        "Solo se puede modificar la carpeta personal y las unidades montadas por tu usuario.";

    fn nombre_valido(n: &str) -> bool {
        !n.is_empty() && n.len() <= 255 && n != "." && n != ".." && !n.contains(['/', '\0'])
    }

    pub fn escribible(ruta: &Path) -> bool {
        if solh_complemento::entorno::casa().is_some_and(|c| ruta.starts_with(&c)) {
            return true;
        }
        let Ok(usuario) = std::env::var("USER") else {
            return false;
        };
        if usuario.is_empty()
            || !usuario
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        {
            return false;
        }
        std::fs::read_to_string("/proc/self/mountinfo").is_ok_and(|m| en_unidad(ruta, &usuario, &m))
    }

    fn en_unidad(ruta: &Path, usuario: &str, montajes: &str) -> bool {
        let raices = [
            format!("/media/{usuario}"),
            format!("/run/media/{usuario}"),
            format!("/mnt/{usuario}"),
        ];
        montajes
            .lines()
            .filter_map(|l| l.split_whitespace().nth(4))
            .any(|punto| {
                raices.iter().any(|r| punto.starts_with(r.as_str())) && ruta.starts_with(punto)
            })
    }

    /// Carpeta de destino y nombre de un archivo que se va a crear: la carpeta debe existir y ser escribible.
    pub fn destino_escritura(ruta: &str) -> Result<(PathBuf, String), Error> {
        if ruta.is_empty() || !ruta.starts_with('/') || ruta.contains('\0') {
            return Err(Error::Http(400, "La ruta debe ser absoluta.".into()));
        }
        let p = Path::new(ruta);
        let nombre = p
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| nombre_valido(n))
            .ok_or(Error::Http(400, "Nombre no válido.".into()))?;
        let padre = p
            .parent()
            .ok_or(Error::Http(400, "Ruta no válida.".to_string()))?;
        let padre = std::fs::canonicalize(padre).map_err(|e| Error::io(&e, "abrir la carpeta"))?;
        if !escribible(&padre) {
            return Err(Error::Http(403, SIN_PERMISO.into()));
        }
        Ok((padre, nombre.into()))
    }
}

pub mod comprimidos {
    /// Orden para lanzar este mismo binario como ayudante (`solh-oficina --ayudante NOMBRE …`).
    pub fn ayudante_comando_para(nombre: &str) -> std::io::Result<std::process::Command> {
        let mut c = std::process::Command::new(std::env::current_exe()?);
        c.args(["--ayudante", nombre]);
        Ok(c)
    }

    /// Tope del espacio de direcciones del ayudante.
    pub const MEMORIA_MAX: libc::rlim_t = 512 << 20;

    /// Solo para el proceso ayudante real: limita el espacio de direcciones a [`MEMORIA_MAX`]. Si no se puede, falla: el ayudante abre
    /// archivos de terceros y no tiene que correr sin tope.
    pub fn limitar_memoria() -> std::io::Result<()> {
        let l = libc::rlimit {
            rlim_cur: MEMORIA_MAX,
            rlim_max: MEMORIA_MAX,
        };
        // SAFETY: `l` es un `rlimit` válido que vive durante la llamada; `setrlimit` solo lo lee.
        if unsafe { libc::setrlimit(libc::RLIMIT_AS, &l) } == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        let mut actual = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: `actual` es nuestra y vive durante la llamada; `getrlimit` solo escribe en ella.
        let vigente = (unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut actual) } == 0)
            .then_some(actual.rlim_cur);
        if alcanza(vigente) {
            Ok(())
        } else {
            Err(error)
        }
    }

    /// Falló `setrlimit`: ¿el tope que ya rige (`vigente`, si se pudo leer) es igual o menor que [`MEMORIA_MAX`]? Pasa cuando quien lanzó el
    /// proceso puso uno más bajo, que no se puede subir.
    pub fn alcanza(vigente: Option<libc::rlim_t>) -> bool {
        vigente.is_some_and(|v| v <= MEMORIA_MAX)
    }

}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    // Modo «ayudante»: el mismo binario hace de proceso aparte para procesar un archivo de terceros con la memoria limitada.
    if argv.get(1).map(String::as_str) == Some("--ayudante") {
        match argv.get(2).map(String::as_str) {
            Some("oficina") => {
                if let Err(e) = comprimidos::limitar_memoria() {
                    eprintln!("solh-oficina: no se pudo limitar la memoria del ayudante: {e}");
                    std::process::exit(1);
                }
                std::process::exit(oficina::ayudante(&argv[3..]));
            }
            _ => std::process::exit(2),
        }
    }
    solh_complemento::servicio::principal(
        "documentos",
        env!("CARGO_PKG_VERSION"),
        Duration::from_secs(600),
        Arc::new(|p, _ctx: &solh_complemento::servicio::Contexto| oficina::rutas(p)),
        Arc::new(oficina::ocupado),
    );
}
