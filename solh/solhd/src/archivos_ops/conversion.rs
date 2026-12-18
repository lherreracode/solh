use super::*;

// ---------------------------------------------------------------- vídeo → mp3
// Extrae el audio de un vídeo a un mp3 en la misma carpeta, con `gst-launch-1.0` (paquete gstreamer1.0-tools; los decodificadores y `lamemp3enc` ya vienen con GStreamer).
// Nada que escriba el usuario entra en la descripción de la tubería: el origen se enlaza con un nombre fijo dentro de una carpeta temporal privada y la salida se escribe allí; el
// programa corre con esa carpeta como directorio actual y la salida solo se publica (sin pisar nada) cuando termina bien.

const VIDEOS: [&str; 10] = [
    "mp4", "m4v", "webm", "mkv", "avi", "mov", "ogv", "ogm", "mpg", "mpeg",
];
/// Tope de una conversión: más allá de esto algo anda mal (un archivo enorme o la tubería colgada).
const PLAZO: Duration = Duration::from_secs(3 * 3600);

fn programa() -> String {
    // Solo las pruebas cambian el programa.
    #[cfg(test)]
    if let Some(p) = std::env::var_os("SOLH_PRUEBA_GST") {
        return p.to_string_lossy().into_owned();
    }
    "gst-launch-1.0".into()
}

pub(crate) fn es_video(ruta: &Path) -> bool {
    ruta.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| VIDEOS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Descripción de la tubería, un argumento por pieza (gst-launch las une con espacios). Solo lleva nombres fijos.
fn tuberia() -> Vec<&'static str> {
    vec![
        "-q",
        "filesrc",
        "location=entrada",
        "!",
        "decodebin",
        "!",
        "audioconvert",
        "!",
        "audioresample",
        "!",
        "lamemp3enc",
        "target=quality",
        "quality=2",
        "!",
        "id3v2mux",
        "!",
        "filesink",
        "location=salida.mp3",
    ]
}

pub(crate) fn convertir_mp3(datos: &Value, t: &Trabajo, sis: &Sistema) -> Resultado<Value> {
    let seleccion = rutas(datos)?;
    if seleccion.len() != 1 {
        return Err(invalido("Elige un solo vídeo para convertir."));
    }
    let origen = fs::canonicalize(destino_modificable(seleccion[0])?).map_err(io)?;
    if !origen.is_file() || !es_video(&origen) {
        return Err(invalido("Solo se convierten archivos de vídeo."));
    }
    let carpeta = origen
        .parent()
        .ok_or_else(|| invalido("Ruta no válida."))?
        .to_owned();
    let nombre_mp3 = format!(
        "{}.mp3",
        origen.file_stem().unwrap_or_default().to_string_lossy()
    );
    t.entrada()?;
    let nombre = extraer_mp3(&origen, &carpeta, &nombre_mp3, t, sis)?;
    Ok(json!({"hechos": 1, "salida": nombre}))
}

/// Extrae el audio de `origen` (el que sea que GStreamer sepa decodificar) a un mp3 llamado `nombre_mp3` dentro de `carpeta`, sin pisar uno existente. Devuelve el nombre final.
pub(crate) fn extraer_mp3(
    origen: &Path,
    carpeta: &Path,
    nombre_mp3: &str,
    t: &Trabajo,
    sis: &Sistema,
) -> Resultado<String> {
    *crate::bloquear(&t.actual) = nombre_mp3.to_string();
    let trabajo_dir = Temporal::nuevo(carpeta)?;
    std::os::unix::fs::symlink(origen, trabajo_dir.0.join("entrada")).map_err(io)?;
    let registro = trabajo_dir.0.join("registro.txt");
    let salida = trabajo_dir.0.join("salida.mp3");
    // En simulado, «gst-launch» deja un mp3 de ejemplo (unos bytes con la cabecera ID3), como lo dejaría el de verdad.
    let ejemplo = salida.clone();
    let orden = Orden::nueva(programa())
        .args(tuberia())
        .carpeta(trabajo_dir.0.to_string_lossy())
        .plazo(PLAZO)
        .registro(&registro)
        .al_simular(move || {
            let _ = fs::write(&ejemplo, b"ID3\x04\0\0\0\0\0\0mp3 simulado");
        });
    let mut cortado = None;
    let mut paso = || match t.paso() {
        Ok(()) => {
            t.progreso.store(
                fs::metadata(&salida).map_or(0, |m| m.len()),
                Ordering::Relaxed,
            );
            true
        }
        Err(e) => {
            cortado = Some(e);
            false
        }
    };
    let fin = sis.vigilar(&orden, Duration::from_millis(250), &mut paso).map_err(|f| match f {
        Fallo::NoArranco(m) if m.starts_with("Falta ") => Error::Http(503, "Falta gst-launch-1.0 (paquete gstreamer1.0-tools): instálalo con «sudo apt install gstreamer1.0-tools».".into()),
        f => Error::Http(500, f.texto("gst-launch-1.0")),
    })?;
    let exito = match fin {
        Fin::Termino(bien) => bien,
        Fin::Cortado => {
            return Err(cortado.unwrap_or_else(|| Error::Http(409, "Operación cancelada.".into())))
        }
        Fin::Vencio => {
            return Err(Error::Http(
                504,
                "La conversión tardó demasiado y se canceló.".into(),
            ))
        }
    };
    let tamano = fs::metadata(&salida).map_or(0, |m| m.len());
    if !exito || tamano == 0 {
        let detalle = fs::read_to_string(&registro).unwrap_or_default();
        let resumen: String = detalle
            .lines()
            .rev()
            .find(|l| l.to_lowercase().contains("error"))
            .unwrap_or("")
            .chars()
            .take(200)
            .collect();
        return Err(Error::Http(
            500,
            format!(
                "No se pudo convertir el vídeo{}",
                if resumen.is_empty() {
                    ".".into()
                } else {
                    format!(": {resumen}")
                }
            ),
        ));
    }
    t.progreso.store(tamano, Ordering::Relaxed);
    let final_ = publicar_con_nombre_libre(&salida, &carpeta.join(nombre_mp3))?;
    Ok(final_
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| nombre_mp3.to_string()))
}

/// Como `publicar`, pero devuelve la ruta en que quedó: `nombre.mp3`, o `nombre (2).mp3`, `nombre (3).mp3`… si ya existía (nunca pisa nada).
pub(crate) fn publicar_con_nombre_libre(origen: &Path, destino: &Path) -> Resultado<PathBuf> {
    let mut siguiente = destino.to_owned();
    for i in 2..1002 {
        match renombrar_sin_pisar(origen, &siguiente) {
            Ok(()) => return Ok(siguiente),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                siguiente = alternativo(destino, i)
            }
            Err(e) => return Err(io(e)),
        }
    }
    Err(Error::Http(409, "No se encontró un nombre libre.".into()))
}
