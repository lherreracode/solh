//! Capturas PNG del escritorio (directamente desde el compositor, con `wlr-screencopy` vía solh-wayland) guardadas en «Imágenes/Capturas de pantalla» de la carpeta personal.
//! Se usa desde la API (`escritorio::captura`) y desde los atajos de labwc (`solhd --ayudante captura MODO atajo`, que avisa con una notificación).
use crate::error::FalloAdaptador;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::os::unix::io::AsRawFd;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

type R<T> = Result<T, FalloAdaptador>;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Qué se captura.
#[derive(Debug, PartialEq)]
pub enum Objetivo {
    Pantalla,
    /// Selección con el ratón sobre la pantalla congelada.
    Region,
    /// La ventana con el foco.
    Enfocada,
    /// Un rectángulo (x, y, ancho, alto) ya recortado a la pantalla.
    Rect(i32, i32, u32, u32),
    /// Un cuadrado de ese lado, en píxeles, alrededor del puntero del ratón (atajos Ctrl+F12 y Ctrl+F11).
    Puntero(u32),
}

/// Lado del cuadrado que captura el modo «puntero» (Ctrl+F12).
pub const LADO_PUNTERO: u32 = 400;
/// Lado del cuadrado que captura el modo «puntero-chico» (Ctrl+F11).
pub const LADO_PUNTERO_CHICO: u32 = 150;

/// Toma la captura del objetivo tras la espera dada: el PNG, o `None` si el usuario canceló la selección.
pub type Tomar<'a> = &'a dyn Fn(&Objetivo, Duration) -> R<Option<Vec<u8>>>;

/// Lo que cambia entre producción y pruebas: dónde se guarda, qué hora es y cómo se toma la captura (devuelve el PNG, o `None` si
/// el usuario canceló la selección).
pub struct Contexto<'a> {
    pub carpeta: PathBuf,
    pub ejecucion: PathBuf,
    pub fecha: String,
    pub geometria: &'a dyn Fn() -> R<(i64, i64)>,
    pub tomar: Tomar<'a>,
}

/// Normaliza `..` y `.` sin tocar el disco y resuelve los enlaces de lo que ya existe (como `Path.resolve()` de Python).
fn resolver(ruta: &Path) -> PathBuf {
    let mut limpia = PathBuf::new();
    for c in ruta.components() {
        match c {
            Component::ParentDir => {
                limpia.pop();
            }
            Component::CurDir => {}
            otro => limpia.push(otro),
        }
    }
    let mut existente = limpia.clone();
    let mut resto = Vec::new();
    while !existente.exists() {
        match existente.file_name() {
            Some(n) => resto.push(n.to_os_string()),
            None => break,
        }
        existente.pop();
    }
    let mut base = fs::canonicalize(&existente).unwrap_or(existente);
    for n in resto.into_iter().rev() {
        base.push(n);
    }
    base
}

pub fn carpeta_capturas() -> R<PathBuf> {
    carpeta_de_usuario(
        "XDG_PICTURES_DIR",
        "Imágenes",
        "Capturas de pantalla",
        "La carpeta de capturas debe estar dentro de tu carpeta personal.",
    )
}

/// `subcarpeta` dentro de la carpeta XDG `clave` del usuario (la de `user-dirs.dirs`; si no figura, `defecto`). Si queda fuera de la carpeta personal, falla
/// con `fuera`.
pub fn carpeta_de_usuario(clave: &str, defecto: &str, subcarpeta: &str, fuera: &str) -> R<PathBuf> {
    let casa = crate::entorno::casa().ok_or("No se encontró tu carpeta personal.")?;
    let casa = fs::canonicalize(casa).map_err(|e| e.to_string())?;
    let config = crate::entorno::var_os("XDG_CONFIG_HOME")
        .map_or_else(|| casa.join(".config"), PathBuf::from)
        .join("user-dirs.dirs");
    let mut base = casa.join(defecto);
    let prefijo = format!("{clave}=\"$HOME/");
    if let Ok(texto) = fs::read_to_string(config) {
        for linea in texto.lines() {
            // CLAVE="$HOME/Nombre"
            if let Some(v) = linea
                .trim_end()
                .strip_prefix(prefijo.as_str())
                .and_then(|r| r.strip_suffix('"'))
            {
                if !v.is_empty() && !v.contains(['"', '\\']) {
                    base = casa.join(v);
                    break;
                }
            }
        }
    }
    let salida = resolver(&base.join(subcarpeta));
    if !salida.starts_with(&casa) {
        return Err(fuera.into());
    }
    Ok(salida)
}

pub fn objetivo(modo: &str, datos: &Value, geometria: &dyn Fn() -> R<(i64, i64)>) -> R<Objetivo> {
    match modo {
        "pantalla" => Ok(Objetivo::Pantalla),
        "region" => Ok(Objetivo::Region),
        "enfocada" => Ok(Objetivo::Enfocada),
        "puntero" => Ok(Objetivo::Puntero(LADO_PUNTERO)),
        "puntero-chico" => Ok(Objetivo::Puntero(LADO_PUNTERO_CHICO)),
        "ventana" => {
            let n = |c: &str| datos.get(c).and_then(Value::as_i64);
            let (Some(x), Some(y), Some(mut ancho), Some(mut alto)) =
                (n("x"), n("y"), n("ancho"), n("alto"))
            else {
                return Err("La ventana no tiene un tamaño válido.".into());
            };
            if x < 0 || y < 0 || !(1..=16384).contains(&ancho) || !(1..=16384).contains(&alto) {
                return Err("La ventana no tiene un tamaño válido.".into());
            }
            let (ap, hp) = geometria()?;
            ancho = ancho.min(ap - x);
            alto = alto.min(hp - y);
            if ancho <= 0 || alto <= 0 {
                return Err("La ventana está fuera de la pantalla.".into());
            }
            Ok(Objetivo::Rect(
                x as i32,
                y as i32,
                ancho as u32,
                alto as u32,
            ))
        }
        _ => Err("Modo de captura desconocido.".into()),
    }
}

pub fn capturar(modo: &str, datos: &Value, ctx: &Contexto) -> R<Value> {
    let destino = objetivo(modo, datos, ctx.geometria)?;
    let salida = &ctx.carpeta;
    fs::create_dir_all(salida).map_err(|e| e.to_string())?;
    // En pruebas cada hilo usa su propio candado: así un test no hereda ni disputa el de otro.
    #[cfg(test)]
    let nombre_lock = format!(".solh-captura-{:?}.lock", std::thread::current().id());
    #[cfg(not(test))]
    let nombre_lock = ".solh-captura.lock".to_string();
    let bloqueo = File::options()
        .create(true)
        .append(true)
        .open(ctx.ejecucion.join(&nombre_lock))
        .map_err(|e| e.to_string())?;
    #[cfg(test)]
    let mut intentos = 0;
    loop {
        // SAFETY: El descriptor es de un File propio, abierto durante la llamada; flock no accede a la memoria.
        if unsafe { libc::flock(bloqueo.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            break;
        }
        let e = std::io::Error::last_os_error();
        if e.kind() == std::io::ErrorKind::WouldBlock {
            // En pruebas el candado es por hilo; un reintento breve evita carreras al soltarlo.
            #[cfg(test)]
            if intentos < 50 {
                intentos += 1;
                std::thread::sleep(std::time::Duration::from_millis(1));
                continue;
            }
            return Err("Ya hay una captura en curso.".into());
        }
        // Una señal puede interrumpir `flock`: solo se reintenta EINTR, no se confunde con otro capturador.
        if e.raw_os_error() != Some(libc::EINTR) {
            return Err(e.into());
        }
    }
    let trabajo = salida.join(format!(
        ".captura-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    ));
    fs::create_dir(&trabajo).map_err(|e| e.to_string())?;
    let r = (|| {
        let temporal = trabajo.join("captura.png");
        let png = match (ctx.tomar)(
            &destino,
            Duration::from_secs(if modo == "region" { 75 } else { 8 }),
        )? {
            Some(p) => p,
            None => return Ok(json!({"cancelada": true})), // se canceló la selección
        };
        fs::write(&temporal, &png).map_err(|e| e.to_string())?;
        let mut cabeza = [0u8; 8];
        File::open(&temporal)
            .and_then(|mut f| f.read(&mut cabeza))
            .map_err(|e| e.to_string())?;
        if cabeza != PNG[..] {
            return Err("La captura no produjo una imagen PNG.".into());
        }
        for i in 1..1000 {
            let nombre = format!(
                "Captura de pantalla {}{}",
                ctx.fecha,
                if i == 1 {
                    String::new()
                } else {
                    format!(" ({i})")
                }
            );
            let destino = salida.join(format!("{nombre}.png"));
            match fs::hard_link(&temporal, &destino) {
                Ok(()) => {
                    return Ok(
                        json!({"ruta": destino.display().to_string(), "carpeta": salida.display().to_string(), "nombre": format!("{nombre}.png")}),
                    )
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        Err("No se encontró un nombre libre para la captura.".into())
    })();
    let _ = fs::remove_dir_all(&trabajo);
    drop(bloqueo);
    r
}

// ---------------------------------------------------------------- producción
pub(crate) fn fecha_local() -> String {
    // SAFETY: time acepta un puntero nulo.
    let t = unsafe { libc::time(std::ptr::null_mut()) };
    // SAFETY: Estructura de enteros: todo en cero es un valor válido.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `t` y `tm` son válidos y propios durante la llamada; localtime_r no usa estado global.
    unsafe { libc::localtime_r(&t, &mut tm) };
    format!(
        "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

/// La captura de verdad (o la del escritorio de mentira, en `--simular`), guardada en la carpeta de capturas.
pub fn hacer(modo: &str, datos: &Value, x: &dyn crate::servidor_x::ServidorX) -> R<Value> {
    let ejecucion = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let carpeta = carpeta_capturas()?;
    let mut r = capturar(
        modo,
        datos,
        &Contexto {
            carpeta,
            ejecucion,
            fecha: fecha_local(),
            geometria: &|| x.tamano(),
            tomar: &|o, plazo| x.capturar(o, plazo),
        },
    )?;
    if x.simulado() {
        r["simulado"] = json!(true);
    }
    // Un límite de la sesión (por ejemplo, que en Wayland no se sabía dónde estaba la ventana enfocada y se guardó la pantalla entera) se le dice a quien pidió la captura.
    if let Some(aviso) = x.aviso_captura() {
        r["aviso"] = json!(aviso);
    }
    Ok(r)
}

/// `solhd --ayudante captura MODO [atajo]`: con «atajo» no se lee JSON de la entrada estándar. Escribe el resultado en JSON.
pub fn ayudante(args: &[String]) -> i32 {
    let r = (|| {
        let modo = args.first().ok_or("Falta el modo.")?;
        let datos = if args.get(1).map(String::as_str) == Some("atajo") {
            json!({})
        } else {
            let mut s = String::new();
            std::io::stdin()
                .take(4096)
                .read_to_string(&mut s)
                .map_err(|e| e.to_string())?;
            serde_json::from_str(&s).map_err(|_| "Petición no válida.".to_string())?
        };
        // El ayudante lo llama labwc dentro de la sesión: siempre es el escritorio de verdad.
        hacer(modo, &datos, crate::servidor_x::real().as_ref())
    })();
    // Desde un atajo nadie lee la salida: el resultado se avisa con una notificación del escritorio (el shell la muestra como aviso emergente).
    if args.get(1).map(String::as_str) == Some("atajo") {
        if let Some((titulo, cuerpo, urgencia)) = aviso_de_atajo(&r) {
            if let Err(e) = notificar(&titulo, &cuerpo, urgencia) {
                eprintln!("solhd captura: no se pudo avisar ({e})");
            }
        }
    }
    println!(
        "{}",
        match r {
            Ok(v) => v,
            Err(e) => json!({"error": e.to_string()}),
        }
    );
    0
}

/// Qué se avisa tras una captura por atajo: (título, cuerpo, urgencia). Una selección cancelada no avisa.
fn aviso_de_atajo(r: &R<Value>) -> Option<(String, String, u8)> {
    match r {
        Ok(v) if v.get("cancelada").is_some() => None,
        Ok(v) => {
            let mut cuerpo = format!(
                "{} — en Imágenes/Capturas de pantalla",
                v["nombre"].as_str().unwrap_or("Captura")
            );
            // Un límite de la sesión (p. ej. en Wayland no se supo dónde estaba la ventana enfocada) se dice en el aviso.
            if let Some(a) = v.get("aviso").and_then(Value::as_str) {
                cuerpo = format!("{cuerpo}. {a}");
            }
            Some(("Captura guardada".into(), cuerpo, 1))
        }
        Err(e) => Some(("No se pudo capturar".into(), e.to_string(), 1)),
    }
}

/// En SOLH, el atajo se comunica con el mismo servicio local que consulta el shell,
/// aunque el ayudante no vea al servidor de notificaciones en su bus D-Bus.
fn notificar(titulo: &str, cuerpo: &str, urgencia: u8) -> R<()> {
    let ruta = std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("solh.token"));
    if let Some(ruta) = ruta {
        match File::open(ruta) {
            Ok(archivo) => {
                let mut token = String::new();
                archivo
                    .take(64)
                    .read_to_string(&mut token)
                    .map_err(|e| e.to_string())?;
                let puerto = crate::PUERTO_PREDETERMINADO;
                let destino = SocketAddr::from((Ipv4Addr::LOCALHOST, puerto));
                let plazo = Duration::from_secs(2);
                let mut flujo =
                    TcpStream::connect_timeout(&destino, plazo).map_err(|e| e.to_string())?;
                flujo
                    .set_read_timeout(Some(plazo))
                    .map_err(|e| e.to_string())?;
                flujo
                    .set_write_timeout(Some(plazo))
                    .map_err(|e| e.to_string())?;
                enviar_aviso(&mut flujo, puerto, token.trim(), titulo, cuerpo, urgencia)?;
                let mut estado = String::new();
                BufReader::new(flujo)
                    .take(128)
                    .read_line(&mut estado)
                    .map_err(|e| e.to_string())?;
                return if estado.split_ascii_whitespace().nth(1) == Some("200") {
                    Ok(())
                } else {
                    Err("El servicio local no aceptó el aviso de captura.".into())
                };
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    notificar_dbus(titulo, cuerpo, urgencia)
}

fn enviar_aviso(
    mut salida: impl Write,
    puerto: u16,
    token: &str,
    titulo: &str,
    cuerpo: &str,
    urgencia: u8,
) -> R<()> {
    if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("El token local de notificaciones no es válido.".into());
    }
    let datos = json!({"app": "Capturas", "titulo": titulo, "cuerpo": cuerpo, "urgencia": urgencia, "transitoria": true}).to_string();
    write!(salida, "POST /api/notificaciones/notificar HTTP/1.1\r\nHost: 127.0.0.1:{puerto}\r\nX-Solh-Token: {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{datos}", datos.len())
        .map_err(FalloAdaptador::from)
}

/// Compatibilidad si se ejecuta fuera de una sesión de SOLH.
fn notificar_dbus(titulo: &str, cuerpo: &str, urgencia: u8) -> R<()> {
    use std::collections::HashMap;
    use zbus::Variant as V;
    zbus::block_on(async {
        let c = zbus::Connection::session()
            .await
            .map_err(|e| e.to_string())?;
        let hints: HashMap<&str, V> =
            HashMap::from([("transient", V::from(true)), ("urgency", V::from(urgencia))]);
        c.call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &(
                "Capturas",
                0u32,
                "",
                titulo,
                cuerpo,
                Vec::<&str>::new(),
                hints,
                -1i32,
            ),
        )
        .await
        .map_err(|e| e.to_string())?;
        Ok(())
    })
}

