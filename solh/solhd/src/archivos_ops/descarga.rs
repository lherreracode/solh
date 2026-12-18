use super::*;

// ---------------------------------------------------------------- descargar un vídeo de YouTube
// La orden «descargar-youtube» (la pide el Reproductor con el vídeo que se está viendo) usa `yt-dlp` (paquete yt-dlp de Debian). Nada que venga del navegador llega a la orden tal cual:
// de la dirección solo se toma el identificador del vídeo (11 caracteres seguros) y se vuelve a armar la dirección de YouTube; el resto de los argumentos son fijos, `--ignore-config`
// evita configuraciones ajenas y el programa corre con una carpeta temporal privada como directorio actual. Lo descargado se publica (sin pisar nada) al terminar bien.
// Calidad: el mp4 completo que YouTube ya trae (audio y vídeo juntos, hasta 720p); así no hace falta ffmpeg para unirlos. El audio se baja aparte y se convierte a mp3 con GStreamer;
// si no hay pista de audio sola, se baja el mp4 y GStreamer le saca el audio igual.
//
// El yt-dlp de Debian 13 (2025.04.30) quedó viejo frente a YouTube: con sus clientes por omisión responde «The page needs to be reloaded». Se le pide además el
// cliente `android`, que hoy sigue dando el mp4 completo (360p); con un yt-dlp más nuevo los clientes por omisión vuelven a andar y se usa el mejor de todos.
// YouTube a veces falla una vez y anda a la siguiente: ese error puntual se reintenta.
const CLIENTES: &str = "youtube:player_client=default,android";
const INTENTOS: usize = 3;

// Desde 2025.11.12 yt-dlp resuelve los desafíos de YouTube con un motor de JavaScript externo (los scripts vienen en el paquete) y por omisión solo busca deno, que
// Debian no trae: se le indica el Node de SOLH (/opt/solh/node, Node 22) o, si no está, el de Debian. Una versión anterior no conoce la opción y la rechazaría.
const VERSION_CON_JS: (u32, u32, u32) = (2025, 11, 12);
const NODE_SOLH: &str = "/opt/solh/node/bin/node";

/// `2026.10.26` (o `2026.10.26.1`, con un sufijo de compilación) → (2026, 10, 26).
pub(crate) fn version_de(texto: &str) -> Option<(u32, u32, u32)> {
    let mut partes = texto.trim().split('.').map(|p| p.parse::<u32>().ok());
    Some((partes.next()??, partes.next()??, partes.next()??))
}

/// Argumentos para el motor de JavaScript, si este yt-dlp los entiende.
fn motor_js(sis: &Sistema) -> Vec<String> {
    let version = sis
        .ejecutar(
            &Orden::nueva(programa())
                .arg("--version")
                .plazo(Duration::from_secs(10))
                .si_simula("2026.10.26\n"),
        )
        .ok()
        .and_then(|s| version_de(&s));
    if version.is_none_or(|v| v < VERSION_CON_JS) {
        return Vec::new();
    }
    let node = if Path::new(NODE_SOLH).is_file() {
        format!("node:{NODE_SOLH}")
    } else {
        "node".into()
    };
    vec!["--js-runtimes".into(), node]
}

const PLAZO: Duration = Duration::from_secs(4 * 3600);

fn programa() -> String {
    // Solo las pruebas cambian el programa.
    #[cfg(test)]
    if let Some(p) = std::env::var_os("SOLH_PRUEBA_YTDLP") {
        return p.to_string_lossy().into_owned();
    }
    "yt-dlp".into()
}

/// Identificador de un vídeo de YouTube (`watch?v=ID`, `youtu.be/ID` o `shorts/ID`), o nada si la dirección no es de uno. El ID tiene 11 caracteres de `[A-Za-z0-9_-]`.
pub(crate) fn id_de_video(direccion: &str) -> Option<String> {
    let u = url::Url::parse(direccion).ok()?;
    if u.scheme() != "https" || u.username() != "" || u.password().is_some() {
        return None;
    }
    let candidato = match u.host_str()? {
        "www.youtube.com" | "youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            if u.path() == "/watch" {
                u.query_pairs()
                    .find(|(k, _)| k == "v")
                    .map(|(_, v)| v.into_owned())?
            } else {
                u.path()
                    .strip_prefix("/shorts/")?
                    .trim_end_matches('/')
                    .to_string()
            }
        }
        "youtu.be" => u.path().trim_matches('/').to_string(),
        _ => return None,
    };
    (candidato.len() == 11
        && candidato
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'))
    .then_some(candidato)
}

/// Carpeta de destino: ~/Vídeos (o Videos); si no existe, ~/Descargas; si tampoco, la carpeta personal.
fn carpeta_destino_videos() -> Resultado<PathBuf> {
    let casa = editor::casa().ok_or_else(|| invalido("Falta la carpeta personal."))?;
    let dir = ["Vídeos", "Videos", "Descargas", "Downloads"]
        .iter()
        .map(|n| casa.join(n))
        .find(|p| p.is_dir())
        .unwrap_or(casa);
    carpeta_destino(&dir.to_string_lossy())
}

fn tamano_total(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name() != "registro.txt")
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum()
        })
        .unwrap_or(0)
}

pub(crate) fn descargar_youtube(datos: &Value, t: &Trabajo, sis: &Sistema) -> Resultado<Value> {
    let id = id_de_video(texto(datos, "url"))
        .ok_or_else(|| invalido("Esta página no es un vídeo de YouTube."))?;
    let audio = match texto(datos, "modo") {
        "video" | "" => false,
        "audio" => true,
        _ => return Err(invalido("Modo de descarga no válido.")),
    };
    let destino = carpeta_destino_videos()?;
    *crate::bloquear(&t.actual) = format!("YouTube {id}");
    t.entrada()?;
    let trabajo_dir = Temporal::nuevo(&destino)?;
    let registro = trabajo_dir.0.join("registro.txt");
    let formato = if audio {
        "ba[ext=m4a]/ba/b[ext=mp4]/b"
    } else {
        "b[ext=mp4][height<=720]/b[height<=720]/b"
    };
    let motor = motor_js(sis);
    let mut intento = 0;
    let estado = loop {
        intento += 1;
        // En simulado, «yt-dlp» deja un vídeo de ejemplo con el nombre que usaría el de verdad.
        let ejemplo = trabajo_dir.0.join(format!("Vídeo de ejemplo [{id}].mp4"));
        let orden = Orden::nueva(programa())
            .args([
                "--ignore-config",
                "--no-playlist",
                "--no-warnings",
                "--no-progress",
                "--extractor-args",
                CLIENTES,
            ])
            .args(&motor)
            .args(["-f", formato, "-o", "%(title).150B [%(id)s].%(ext)s", "--"])
            .arg(format!("https://www.youtube.com/watch?v={id}"))
            .carpeta(trabajo_dir.0.to_string_lossy())
            .plazo(PLAZO)
            .registro(&registro)
            .al_simular(move || {
                let _ = fs::write(&ejemplo, b"\0\0\0\x18ftypmp42 simulado");
            });
        let mut cortado = None;
        let mut paso = || match t.paso() {
            Ok(()) => {
                t.progreso
                    .store(tamano_total(&trabajo_dir.0), Ordering::Relaxed);
                true
            }
            Err(e) => {
                cortado = Some(e);
                false
            }
        };
        let fin = sis
            .vigilar(&orden, Duration::from_millis(300), &mut paso)
            .map_err(|f| match f {
                Fallo::NoArranco(m) if m.starts_with("Falta ") => Error::Http(
                    503,
                    "Falta yt-dlp: instálalo con «sudo apt install yt-dlp».".into(),
                ),
                f => Error::Http(500, f.texto("yt-dlp")),
            })?;
        let exito = match fin {
            Fin::Termino(bien) => bien,
            Fin::Cortado => {
                return Err(
                    cortado.unwrap_or_else(|| Error::Http(409, "Operación cancelada.".into()))
                )
            }
            Fin::Vencio => {
                return Err(Error::Http(
                    504,
                    "La descarga tardó demasiado y se canceló.".into(),
                ))
            }
        };
        let recargar = !exito
            && fs::read_to_string(&registro).is_ok_and(|r| r.contains("needs to be reloaded"));
        if !recargar || intento >= INTENTOS {
            break exito;
        }
        std::thread::sleep(Duration::from_secs(2));
    };
    // El archivo descargado: el más grande de la carpeta que no sea el registro ni un parcial.
    let archivo = fs::read_dir(&trabajo_dir.0)
        .map_err(io)?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n != "registro.txt"
                && !n.ends_with(".part")
                && !n.ends_with(".ytdl")
                && !n.ends_with(".temp")
        })
        .filter_map(|e| {
            e.metadata()
                .ok()
                .filter(|m| m.is_file() && m.len() > 0)
                .map(|m| (m.len(), e.path()))
        })
        .max()
        .map(|(_, p)| p);
    let Some(archivo) = archivo.filter(|_| estado) else {
        let detalle = fs::read_to_string(&registro).unwrap_or_default();
        let resumen: String = detalle
            .lines()
            .rev()
            .find(|l| l.contains("ERROR"))
            .unwrap_or("")
            .trim_start_matches("ERROR:")
            .trim()
            .chars()
            .take(220)
            .collect();
        return Err(Error::Http(
            500,
            format!(
                "No se pudo descargar el vídeo{}",
                if resumen.is_empty() {
                    ".".into()
                } else {
                    format!(": {resumen}")
                }
            ),
        ));
    };
    t.progreso
        .store(tamano_total(&trabajo_dir.0), Ordering::Relaxed);
    let nombre = archivo
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let nombre_final = if audio {
        let base = archivo
            .file_stem()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| id.clone());
        extraer_mp3(&archivo, &destino, &format!("{base}.mp3"), t, sis)?
    } else {
        publicar_con_nombre_libre(&archivo, &destino.join(&nombre))?
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or(nombre)
    };
    Ok(json!({"hechos": 1, "salida": nombre_final, "carpeta": destino.display().to_string()}))
}
