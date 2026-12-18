//! solh-correo: el módulo Correo de SOLH como programa aparte, para poder instalarlo (o no) desde la Tienda.
//!
//! `solhd` recibe la petición del shell (con su token y su control de origen) y, si Correo está instalado, se la pasa a este servicio por un socket
//! Unix privado (ver `solh-complemento`). El servicio sigue vivo mientras haya una sincronización en curso o envíos pendientes en la cola de salida
//! (que se reintentan cada minuto) y se apaga solo después de un rato sin uso.
mod correo;

use std::sync::Arc;

// Los mismos nombres de módulo que el código de Correo tenía dentro de solhd, para no tocar sus `use crate::…`.
pub use solh_complemento::{bloquear, entorno, error, http, respuesta_valor, seguridad};

pub mod sistema {
    pub use solh_complemento::espacio::comprobar_espacio;
}

pub mod rutas {
    use std::path::Path;

    /// ¿Se puede escribir en esta carpeta? Dentro de la carpeta personal, siempre; fuera, solo en unidades montadas a nombre del usuario.
    pub fn escribible(ruta: &Path) -> bool {
        // Se decide sobre el destino real: `~/../otro` o un enlace que sale de la carpeta personal no cuentan por cómo están escritos.
        let Ok(ruta) = std::fs::canonicalize(ruta) else {
            return false;
        };
        if solh_complemento::entorno::casa()
            .and_then(|c| std::fs::canonicalize(c).ok())
            .is_some_and(|c| ruta.starts_with(c))
        {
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
        std::fs::read_to_string("/proc/self/mountinfo")
            .is_ok_and(|m| en_unidad(&ruta, &usuario, &m))
    }

    /// Montajes de unidades extraíbles del usuario (`/media/<usuario>/…`, `/run/media/<usuario>/…`, `/mnt/<usuario>/…`).
    pub(crate) fn en_unidad(ruta: &Path, usuario: &str, montajes: &str) -> bool {
        let raices = [
            format!("/media/{usuario}"),
            format!("/run/media/{usuario}"),
            format!("/mnt/{usuario}"),
        ];
        montajes
            .lines()
            .filter_map(|l| l.split_whitespace().nth(4))
            .any(|punto| {
                raices.iter().any(|r| Path::new(punto).starts_with(r)) && ruta.starts_with(punto)
            })
    }
}


pub mod archivos_ops {
    use serde_json::{json, Value};
    use solh_complemento::error::{Error, Resultado};
    use solh_complemento::ordenes::{Orden, Sistema};
    use std::os::unix::fs::MetadataExt;
    use std::time::Duration;

    /// Abre un adjunto con el programa asociado del escritorio, solo para tipos inofensivos (nunca ejecutables).
    /// `xdg-open` va por las órdenes del servicio (en simulado no se lanza nada).
    pub fn abrir_externo(ruta: &str, sis: &Sistema) -> Resultado<Value> {
        let invalido = |m: &str| Error::de(400, m);
        let ruta = std::fs::canonicalize(ruta).map_err(|e| Error::de(404, e.to_string()))?;
        let m = std::fs::metadata(&ruta).map_err(|e| Error::de(404, e.to_string()))?;
        let ext = ruta
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .unwrap_or("")
            .to_ascii_lowercase();
        let permitidos = [
            "png", "jpg", "jpeg", "webp", "gif", "pdf", "txt", "odt", "ods", "odp", "docx", "xlsx",
            "pptx", "mp3", "wav", "ogg", "mp4", "webm", "mkv",
        ];
        if !m.is_file() || m.mode() & 0o111 != 0 || !permitidos.contains(&ext.as_str()) {
            return Err(invalido(
                "Este tipo de archivo no se abre con un programa externo.",
            ));
        }
        // Si xdg-open termina enseguida, su estado dice si había un programa asociado; si sigue vivo, el programa ya se está abriendo.
        let (aviso, fin) = std::sync::mpsc::channel();
        let orden = Orden::nueva("xdg-open").arg(ruta.to_string_lossy());
        sis.soltar_y_avisar(
            &orden,
            Box::new(move |bien| {
                let _ = aviso.send(bien);
            }),
        )
        .map_err(|e| Error::de(500, e.texto("xdg-open")))?;
        match fin.recv_timeout(Duration::from_millis(300)) {
            Ok(false) => Err(invalido("No hay un programa asociado a este archivo.")),
            Ok(true) | Err(_) => Ok(json!({ "ok": true, "simulado": sis.simulado() })),
        }
    }
}

/// Las piezas de Correo para este contexto: los servidores de verdad o los de ejemplo, y las órdenes del servicio. El único lugar
/// que mira el modo (los de ejemplo guardan su buzón: se crean una sola vez y se comparten).
fn piezas(
    ctx: &solh_complemento::servicio::Contexto,
    ejemplo: &correo::servidores::ServidoresDeEjemplo,
    estado: &Arc<correo::Estado>,
) -> correo::servidores::Piezas {
    let red: Arc<dyn correo::servidores::Servidores> = if ctx.es_simulado() {
        Arc::new(ejemplo.clone())
    } else {
        Arc::new(correo::servidores::Red)
    };
    correo::servidores::Piezas {
        red,
        ordenes: ctx.ordenes.clone(),
        estado: estado.clone(),
    }
}

fn main() {
    let ejemplo = correo::servidores::ServidoresDeEjemplo::default();
    // El estado del servicio (sincronizaciones, contraseñas en memoria, autorizaciones de OAuth): uno solo, para todas las peticiones.
    let estado = Arc::new(correo::Estado::default());
    let para_ocupado = estado.clone();
    if std::env::args().nth(1).as_deref() == Some("servir") {
        // Reintenta los envíos pendientes cada minuto, aunque no haya nadie mirando; con las mismas piezas que el resto del servicio.
        correo::iniciar_cola(piezas(
            &solh_complemento::servicio::Contexto::del_entorno(),
            &ejemplo,
            &estado,
        ));
    }
    // Sin cuentas no hay cola que reintentar: el arranque automático no deja el servicio una hora sin nada que hacer.
    let inactividad = std::time::Duration::from_secs(if correo::config::cuentas().is_empty() {
        300
    } else {
        3600
    });
    solh_complemento::servicio::principal(
        "correo",
        env!("CARGO_PKG_VERSION"),
        inactividad,
        Arc::new(move |p, ctx: &solh_complemento::servicio::Contexto| {
            correo::rutas(p, &piezas(ctx, &ejemplo, &estado))
        }),
        Arc::new(move || correo::ocupado(&para_ocupado)),
    );
}
