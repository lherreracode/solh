//! Rutas de sesión, audio de PipeWire/PulseAudio y política de energía local.
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::ordenes::{Fallo, Orden, Sistema};
use crate::perfiles::Energia;
use crate::{ajustes, respuesta_valor};
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::Duration;

static CAMBIO: Mutex<()> = Mutex::new(());

// ---------------------------------------------------------------- actualización del núcleo
// El paquete `solh-base` (solhd, solh-sesion, el shell, el catálogo…) deja su versión en un archivo. Este proceso recuerda la que había al arrancar:
// si después cambia (apt actualizó el paquete), la sesión corre con código viejo y hay que reiniciarla para estrenar el nuevo.
const ARCHIVO_VERSION: &str = "/usr/share/solh/version";
static VERSION_AL_ARRANCAR: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

fn version_instalada() -> Option<String> {
    let ruta = crate::entorno::var("SOLH_VERSION_BASE").unwrap_or_else(|| ARCHIVO_VERSION.into());
    std::fs::read_to_string(ruta)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && v.len() < 64)
}

/// Anota la versión del núcleo con la que arrancó este proceso. Se llama una vez al empezar.
pub(crate) fn recordar_version_al_arrancar() {
    let _ = VERSION_AL_ARRANCAR.set(version_instalada());
}

/// ¿Se actualizó el núcleo después de arrancar? También cuenta la primera instalación del paquete en una imagen que no lo traía.
pub(crate) fn reinicio_pendiente() -> bool {
    let Some(inicial) = VERSION_AL_ARRANCAR.get() else {
        return false;
    };
    version_instalada().is_some_and(|actual| inicial.as_deref() != Some(actual.as_str()))
}

/// Reinicia la sesión gráfica (cierra las aplicaciones y vuelve a entrar con el núcleo nuevo): relanza el login automático de tty1.
/// Responde antes de hacerlo, porque la propia orden termina este proceso.
fn reiniciar_sesion(sis: &Sistema) -> Respuesta {
    let sis2 = sis.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        let _ = sis2.ejecutar(&Orden::sudo([
            "/usr/bin/systemctl",
            "restart",
            "getty@tty1.service",
        ]));
    });
    Respuesta::json(
        202,
        json!({"ok": true, "simulado": sis.simulado()}).to_string(),
    )
}
const TIEMPO: Duration = Duration::from_secs(4);

pub(crate) fn rutas(p: &Peticion, sis: &Sistema) -> Option<Respuesta> {
    let accion = p.ruta.strip_prefix("/api/sesion/")?;
    if p.metodo != "POST" {
        return Some(Respuesta::error(405, "Método no permitido"));
    }
    Some(match accion {
        "bloquear" => respuesta_valor(ajustes::bloquear(sis)),
        "reiniciar-sesion" => reiniciar_sesion(sis),
        "poweroff" | "reboot" => ordenar_energia(accion, sis),
        _ => Respuesta::error(404, "Acción desconocida"),
    })
}

fn ordenar_energia(accion: &str, sis: &Sistema) -> Respuesta {
    match sis.ejecutar(&Orden::sudo(["/usr/bin/systemctl", accion])) {
        Ok(_) => Respuesta::json(
            202,
            json!({"ok": true, "simulado": sis.simulado()}).to_string(),
        ),
        Err(Fallo::NoArranco(e)) => {
            Respuesta::error(500, &format!("No se pudo ejecutar systemctl: {}", e))
        }
        Err(Fallo::Salio { errores, .. }) if errores.trim().is_empty() => {
            Respuesta::error(500, "El sistema rechazó la orden.")
        }
        Err(f) => Respuesta::error(500, &f.texto("systemctl")),
    }
}

/// `pactl` con su salida en inglés y un plazo corto. En simulado responde `simulada`.
fn pactl(sis: &Sistema, args: &[&str], simulada: &str) -> Result<String, String> {
    let orden = Orden::nueva("pactl")
        .args(args)
        .env("LC_ALL", "C")
        .plazo(TIEMPO)
        .si_simula(simulada);
    sis.ejecutar(&orden).map_err(|f| match f {
        Fallo::NoArranco(e) => e,
        f => f.texto("pactl"),
    })
}

/// Dispositivos de ejemplo para `--simular` (en el formato de `pactl --format=json list`).
const SALIDAS_SIMULADAS: &str = r#"[{"name":"alsa_output.simulada","description":"Parlantes (simulados)","mute":false,"volume":{"front-left":{"value":45875},"front-right":{"value":45875}}}]"#;
const ENTRADAS_SIMULADAS: &str = r#"[{"name":"alsa_input.simulada","description":"Micrófono (simulado)","mute":false,"volume":{"mono":{"value":32768}}},{"name":"alsa_output.simulada.monitor"}]"#;

fn invalido(mensaje: &str) -> Error {
    Error::Http(400, mensaje.to_string())
}

fn audio_error(mensaje: String) -> Error {
    Error::Http(503, mensaje)
}

#[derive(Clone, Copy)]
enum Audio {
    Salida,
    Entrada,
}

impl Audio {
    fn direccion(self) -> &'static str {
        match self {
            Self::Salida => "sink",
            Self::Entrada => "source",
        }
    }

    fn por_defecto(self) -> &'static str {
        match self {
            Self::Salida => "@DEFAULT_SINK@",
            Self::Entrada => "@DEFAULT_SOURCE@",
        }
    }
}

fn dispositivos(direccion: Audio, sis: &Sistema) -> Result<Vec<Value>, String> {
    let tipo = direccion.direccion();
    let (lista, predeterminado) = match direccion {
        Audio::Salida => (SALIDAS_SIMULADAS, "alsa_output.simulada"),
        Audio::Entrada => (ENTRADAS_SIMULADAS, "alsa_input.simulada"),
    };
    let salida = pactl(sis, &["--format=json", "list", &format!("{tipo}s")], lista)?;
    let mut dispositivos = parsear_dispositivos(&salida, direccion)?;
    let predeterminado =
        pactl(sis, &[&format!("get-default-{tipo}")], predeterminado).unwrap_or_default();
    for dispositivo in &mut dispositivos {
        dispositivo["predeterminado"] =
            json!(dispositivo["nombre"].as_str() == Some(predeterminado.trim()));
    }
    Ok(dispositivos)
}

fn parsear_dispositivos(salida: &str, direccion: Audio) -> Result<Vec<Value>, String> {
    let lista: Vec<Value> = serde_json::from_str(salida)
        .map_err(|_| "La respuesta de audio no es válida.".to_string())?;
    Ok(lista
        .into_iter()
        .filter_map(|d| {
            let nombre = d["name"].as_str()?;
            if nombre == "auto_null"
                || (matches!(direccion, Audio::Entrada) && nombre.ends_with(".monitor"))
            {
                return None;
            }
            let volumen = d["volume"]
                .as_object()
                .and_then(|canales| canales.values().filter_map(|v| v["value"].as_u64()).max())
                .map(|v| (v.saturating_mul(100).saturating_add(32768) / 65536).min(150));
            Some(json!({
                "nombre": nombre, "descripcion": d["description"].as_str().unwrap_or(nombre),
                "silencio": d["mute"].as_bool().unwrap_or(false), "volumen": volumen,
            }))
        })
        .collect())
}

pub fn sonido(sis: &Sistema) -> Value {
    match (
        dispositivos(Audio::Salida, sis),
        dispositivos(Audio::Entrada, sis),
    ) {
        (Ok(salidas), Ok(entradas)) => {
            json!({"disponible":true,"salidas":salidas,"entradas":entradas,"simulado":sis.simulado()})
        }
        (Err(motivo), _) | (_, Err(motivo)) => json!({"disponible":false,"motivo":motivo}),
    }
}

pub fn cambiar_sonido(direccion: &str, accion: &str, valor: &str, sis: &Sistema) -> Resultado {
    let direccion = match direccion {
        "salida" => Audio::Salida,
        "entrada" => Audio::Entrada,
        _ => return Err(invalido("Dirección de audio no válida.")),
    };
    let tipo = direccion.direccion();

    let argumentos = match accion {
        "volumen" => {
            let porcentaje = valor
                .parse::<u8>()
                .ok()
                .filter(|v| *v <= 100)
                .ok_or_else(|| invalido("El volumen debe estar entre 0 y 100."))?;
            vec![
                format!("set-{tipo}-volume"),
                direccion.por_defecto().into(),
                format!("{porcentaje}%"),
            ]
        }
        "silencio" if matches!(valor, "0" | "1") => {
            vec![
                format!("set-{tipo}-mute"),
                direccion.por_defecto().into(),
                valor.into(),
            ]
        }
        "dispositivo"
            if !valor.is_empty()
                && valor.len() <= 255
                && !valor.starts_with('-')
                && valor
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b)) =>
        {
            if !dispositivos(direccion, sis)
                .map_err(audio_error)?
                .iter()
                .any(|d| d["nombre"].as_str() == Some(valor))
            {
                return Err(invalido("El dispositivo ya no está disponible."));
            }
            vec![format!("set-default-{tipo}"), valor.into()]
        }
        _ => return Err(invalido("Acción de sonido no válida.")),
    };
    let _cambio = crate::bloquear(&CAMBIO);
    let comando: Vec<_> = argumentos.iter().map(|s| s.as_str()).collect();
    pactl(sis, &comando, "").map_err(audio_error)?;
    Ok(sonido(sis))
}

pub fn energia(e: &Energia) -> Value {
    let (actual, perfiles) = e.leer().unwrap_or_default();
    let disponibles: Vec<_> = perfiles
        .iter()
        .map(String::as_str)
        .filter(|n| matches!(*n, "balanced" | "power-saver" | "performance"))
        .collect();
    let bateria = crate::sistema::bateria();
    json!({"perfil":actual.trim(),"perfiles":disponibles,"bateria":bateria,"simulado":e.simulado()})
}

pub fn fijar_perfil(perfil: &str, e: &Energia) -> Resultado {
    if !matches!(perfil, "balanced" | "power-saver" | "performance") {
        return Err(invalido("Perfil de energía no válido."));
    }
    e.fijar(perfil).map_err(audio_error)?;
    Ok(json!({"perfil":perfil,"simulado":e.simulado()}))
}

