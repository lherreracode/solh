//! Grabaciones de vídeo de un rectángulo del escritorio con `wf-recorder` (paquete de la imagen base), guardadas como MP4 en «Vídeos/Grabaciones de pantalla».
//! Las usa el simulador de dispositivos del Editor y del Navegador para grabar el marco con su página. Hay una sola grabación a la vez en todo el escritorio.
use crate::error::{Error, Resultado};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct EnCurso {
    hijo: Child,
    ruta: PathBuf,
    registro: PathBuf,
}

static GRABACION: Mutex<Option<EnCurso>> = Mutex::new(None);

/// Lado máximo de la zona a grabar, en píxeles (el mismo límite que las capturas).
const LADO_MAXIMO: i64 = 16384;
/// Cuánto tiene `wf-recorder` para cerrar el MP4 después de SIGINT antes de matarlo.
const PLAZO_CIERRE: Duration = Duration::from_secs(15);

/// El rectángulo pedido (`x`, `y`, `ancho`, `alto`, en píxeles del escritorio) recortado a la pantalla (`ancho_pantalla`, `alto_pantalla`) y con lados pares,
/// que es lo que exige el códec H.264.
pub fn rectangulo(
    datos: &Value,
    (ancho_pantalla, alto_pantalla): (i64, i64),
) -> Result<(i64, i64, i64, i64), String> {
    let n = |c: &str| datos.get(c).and_then(Value::as_i64);
    let invalido = || "La zona a grabar no tiene un tamaño válido.".to_string();
    let (Some(x), Some(y), Some(ancho), Some(alto)) = (n("x"), n("y"), n("ancho"), n("alto"))
    else {
        return Err(invalido());
    };
    if x < 0 || y < 0 || !(1..=LADO_MAXIMO).contains(&ancho) || !(1..=LADO_MAXIMO).contains(&alto) {
        return Err(invalido());
    }
    let ancho = ancho.min(ancho_pantalla - x) & !1;
    let alto = alto.min(alto_pantalla - y) & !1;
    if ancho < 2 || alto < 2 {
        return Err("La zona a grabar está fuera de la pantalla.".into());
    }
    Ok((x, y, ancho, alto))
}

/// `wf-recorder -g` toma la zona como «X,Y ANCHOxALTO».
pub fn geometria((x, y, ancho, alto): (i64, i64, i64, i64)) -> String {
    format!("{x},{y} {ancho}x{alto}")
}

/// El primer nombre libre «Grabación de pantalla FECHA[ (n)].mp4» en `carpeta`.
pub fn nombre_libre(carpeta: &Path, fecha: &str) -> Option<PathBuf> {
    (1..1000)
        .map(|i| {
            let n = if i == 1 {
                String::new()
            } else {
                format!(" ({i})")
            };
            carpeta.join(format!("Grabación de pantalla {fecha}{n}.mp4"))
        })
        .find(|r| !r.exists())
}

/// La última línea no vacía que `wf-recorder` dejó en su registro, para explicar un fallo.
fn ultima_linea(registro: &Path) -> String {
    fs::read_to_string(registro)
        .ok()
        .and_then(|t| {
            t.lines()
                .rev()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| "wf-recorder terminó sin decir por qué.".into())
}

fn sigue(en_curso: &mut EnCurso) -> bool {
    matches!(en_curso.hijo.try_wait(), Ok(None))
}

/// Si hay una grabación en marcha.
pub fn estado() -> Value {
    let mut g = GRABACION.lock().unwrap_or_else(|e| e.into_inner());
    json!({"grabando": g.as_mut().is_some_and(sigue)})
}

/// Empieza a grabar el rectángulo de `datos` (ver `rectangulo`).
pub fn iniciar(datos: &Value, x: &dyn crate::servidor_x::ServidorX) -> Resultado {
    if x.simulado() {
        return Err(Error::Http(
            400,
            "La grabación de vídeo solo funciona en el escritorio de SOLH.".into(),
        ));
    }
    let mut g = GRABACION.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_mut().is_some_and(sigue) {
        return Err(Error::Http(409, "Ya hay una grabación en curso.".into()));
    }
    *g = None;
    let pantalla = x.tamano().map_err(|e| Error::Http(400, e.to_string()))?;
    let zona = rectangulo(datos, pantalla).map_err(|e| Error::Http(400, e))?;
    let carpeta = crate::captura::carpeta_de_usuario(
        "XDG_VIDEOS_DIR",
        "Vídeos",
        "Grabaciones de pantalla",
        "La carpeta de grabaciones debe estar dentro de tu carpeta personal.",
    )
    .map_err(|e| Error::Http(400, e.to_string()))?;
    fs::create_dir_all(&carpeta)?;
    let ruta = nombre_libre(&carpeta, &crate::captura::fecha_local()).ok_or_else(|| {
        Error::Http(
            500,
            "No se encontró un nombre libre para la grabación.".into(),
        )
    })?;
    let registro = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("solh-grabacion.log");
    let log = File::create(&registro)?;
    let mut hijo = Command::new("wf-recorder")
        .arg("-g")
        .arg(geometria(zona))
        .arg("-f")
        .arg(&ruta)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Error::Http(
                    400,
                    "Falta wf-recorder: instalá ese paquete para grabar vídeo.".into(),
                )
            } else {
                Error::Http(500, format!("No se pudo empezar a grabar: {e}"))
            }
        })?;
    // Si no puede arrancar (sin screencopy, una zona que rechaza) sale enseguida: se avisa con lo que dijo.
    std::thread::sleep(Duration::from_millis(400));
    if !matches!(hijo.try_wait(), Ok(None)) {
        let _ = fs::remove_file(&ruta);
        return Err(Error::Http(
            500,
            format!("No se pudo empezar a grabar: {}", ultima_linea(&registro)),
        ));
    }
    *g = Some(EnCurso {
        hijo,
        ruta,
        registro,
    });
    Ok(json!({"grabando": true}))
}

/// Detiene la grabación y devuelve dónde quedó el MP4.
pub fn detener() -> Resultado {
    let en_curso = GRABACION.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(mut en_curso) = en_curso else {
        return Err(Error::Http(
            409,
            "No hay ninguna grabación en curso.".into(),
        ));
    };
    if sigue(&mut en_curso) {
        // Con SIGINT wf-recorder cierra bien el MP4 (con SIGKILL el archivo queda inservible).
        // SAFETY: el pid es de un hijo propio que todavía no se recogió (`sigue` acaba de verlo en marcha).
        unsafe { libc::kill(en_curso.hijo.id() as libc::pid_t, libc::SIGINT) };
        let limite = Instant::now() + PLAZO_CIERRE;
        loop {
            match en_curso.hijo.try_wait() {
                Ok(None) if Instant::now() < limite => {
                    std::thread::sleep(Duration::from_millis(100))
                }
                Ok(Some(_)) => break,
                _ => {
                    let _ = en_curso.hijo.kill();
                    let _ = en_curso.hijo.wait();
                    break;
                }
            }
        }
    }
    let EnCurso { ruta, registro, .. } = en_curso;
    if fs::metadata(&ruta).map_or(0, |m| m.len()) == 0 {
        let _ = fs::remove_file(&ruta);
        return Err(Error::Http(
            500,
            format!(
                "La grabación no produjo un vídeo: {}",
                ultima_linea(&registro)
            ),
        ));
    }
    let carpeta = ruta
        .parent()
        .map(|c| c.display().to_string())
        .unwrap_or_default();
    let nombre = ruta
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(json!({"ruta": ruta.display().to_string(), "carpeta": carpeta, "nombre": nombre}))
}

