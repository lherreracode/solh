//! `solh-sesion lan-mouse`: mouse y teclado compartidos de Ajustes → Equipos enlazados. Lo lanza `wsession` y vive lo que dura la sesión.
//!
//! - Sin equipo enlazado, Lan Mouse no queda corriendo: solo se lo arranca un momento si falta su certificado, porque `solhd` necesita la huella
//!   para generar o usar un token.
//! - Con un equipo enlazado y el mouse encendido en Ajustes (`~/.config/solh/equipos.json`, lo escribe `solhd`), corre `lan-mouse daemon` con una configuración generada aquí:
//!   solo acepta la huella del otro equipo y solo se conecta a su IP, del lado elegido. Si se cae, se lo vuelve a arrancar; si el enlace cambia o se
//!   borra, se lo reinicia o se lo para.
//!
//! La configuración va en `$XDG_RUNTIME_DIR/solh-lan-mouse/` (se borra al cerrar la sesión). El certificado queda donde lo busca `solhd`.
use crate::util::*;
use std::fs;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const BINARIO: &str = "/usr/lib/solh/lan-mouse";
pub const PUERTO: u16 = 4242;
const VUELTA: Duration = Duration::from_secs(2);
const ESPERA_REINICIO: Duration = Duration::from_secs(5);
const ESPERA_CERTIFICADO: Duration = Duration::from_secs(15);

/// Lo que hace falta del equipo enlazado. Solo datos ya validados: nada del archivo llega tal cual a la configuración de Lan Mouse.
#[derive(Debug, PartialEq, Clone)]
pub struct Enlazado {
    pub huella: String,
    pub ip: Ipv4Addr,
    /// El lado como lo escribe Lan Mouse: `left`, `right`, `top` o `bottom`.
    pub posicion: &'static str,
}

fn huella_valida(h: &str) -> bool {
    h.len() == 95
        && h.split(':').count() == 32
        && h.split(':').all(|p| {
            p.len() == 2
                && p.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

/// Lee `equipos.json` (el formato de `solhd/src/enlace/mod.rs`, `guardar`). `None` si no hay equipo, si el mouse y teclado compartidos están
/// apagados (`"mouse": false`; sin el campo, un enlace anterior al interruptor, cuenta como encendido) o si algo no es válido.
pub fn leer(texto: &str) -> Option<Enlazado> {
    let v: serde_json::Value = serde_json::from_str(texto).ok()?;
    if v["mouse"].as_bool() == Some(false) {
        return None;
    }
    let huella = v["huella"].as_str().filter(|h| huella_valida(h))?;
    let ip = v["ip"]
        .as_str()?
        .parse::<Ipv4Addr>()
        .ok()
        .filter(Ipv4Addr::is_private)?;
    let posicion = match v["lado"].as_str()? {
        "izquierda" => "left",
        "derecha" => "right",
        "arriba" => "top",
        "abajo" => "bottom",
        _ => return None,
    };
    Some(Enlazado {
        huella: huella.into(),
        ip,
        posicion,
    })
}

/// La configuración de Lan Mouse. Sin equipo: ningún cliente ni huella autorizada (solo sirve para crear el certificado).
pub fn configuracion(e: Option<&Enlazado>) -> String {
    let mut t = format!(
        "port = {PUERTO}\ncapture_backend = \"layer-shell\"\nemulation_backend = \"wlroots\"\n"
    );
    if let Some(e) = e {
        t += &format!(
            "\n[authorized_fingerprints]\n\"{}\" = \"equipo-enlazado\"\n",
            e.huella
        );
        t += &format!("\n[[clients]]\nposition = \"{}\"\nips = [\"{}\"]\nport = {PUERTO}\nactivate_on_startup = true\n", e.posicion, e.ip);
    }
    t
}

fn archivo_equipos() -> PathBuf {
    casa().join(".config/solh/equipos.json")
}

/// Donde `solhd` busca el certificado (`huella_propia`): se le pasa a Lan Mouse con `--cert-path` para que no dependa de `XDG_CONFIG_HOME`.
fn certificado() -> PathBuf {
    casa().join(".config/lan-mouse/lan-mouse.pem")
}

fn carpeta() -> PathBuf {
    ejecucion_dir().join("solh-lan-mouse")
}

/// ¿Sigue la sesión gráfica? Sin el socket de Wayland, Lan Mouse no puede capturar ni emular: se termina.
pub(crate) fn sesion_viva() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| ejecucion_dir().join(d).exists())
}

fn escribir_configuracion(e: Option<&Enlazado>) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let dir = carpeta();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    let ruta = dir.join("config.toml");
    fs::write(&ruta, configuracion(e))?;
    Ok(ruta)
}

fn arrancar(binario: &Path, e: Option<&Enlazado>) -> std::io::Result<Child> {
    let config = escribir_configuracion(e)?;
    Command::new(binario)
        .arg("--config")
        .arg(&config)
        .arg("--cert-path")
        .arg(certificado())
        .arg("daemon")
        .env("LAN_MOUSE_LOG_LEVEL", "warn")
        .stdin(Stdio::null())
        .spawn()
}

fn parar(hijo: &mut Option<Child>) {
    if let Some(mut h) = hijo.take() {
        let _ = h.kill();
        let _ = h.wait();
    }
}

/// Sin equipo enlazado y sin certificado: Lan Mouse se arranca solo hasta que lo crea.
fn crear_certificado(binario: &Path) {
    let Ok(mut h) = arrancar(binario, None) else {
        return;
    };
    let hasta = Instant::now() + ESPERA_CERTIFICADO;
    while !certificado().exists() && Instant::now() < hasta && h.try_wait().ok().flatten().is_none()
    {
        std::thread::sleep(Duration::from_millis(200));
    }
    parar(&mut Some(h));
    if !certificado().exists() {
        eprintln!("{} lan-mouse: no creó su certificado.", hora());
    }
}

pub fn ejecutar() -> i32 {
    let binario =
        PathBuf::from(std::env::var_os("SOLH_LAN_MOUSE").unwrap_or_else(|| BINARIO.into()));
    if !binario.is_file() {
        eprintln!(
            "{} lan-mouse: no está instalado ({}); Equipos enlazados no comparte mouse ni teclado.",
            hora(),
            binario.display()
        );
        return 1;
    }
    let mut hijo: Option<Child> = None;
    let mut actual: Option<Enlazado> = None;
    let mut reintentar_desde: Option<Instant> = None;
    while sesion_viva() {
        let deseado = fs::read_to_string(archivo_equipos())
            .ok()
            .as_deref()
            .and_then(leer);
        if deseado != actual {
            parar(&mut hijo);
            actual = deseado;
            reintentar_desde = Some(Instant::now());
        }
        if actual.is_none() && hijo.is_none() && !certificado().exists() {
            crear_certificado(&binario);
        }
        // Se cayó: se espera un poco antes de volver a arrancarlo, para no girar si falla siempre.
        if let Some(h) = hijo.as_mut() {
            if let Ok(Some(estado)) = h.try_wait() {
                eprintln!(
                    "{} lan-mouse terminó ({estado}); se reinicia en {} s.",
                    hora(),
                    ESPERA_REINICIO.as_secs()
                );
                hijo = None;
                reintentar_desde = Some(Instant::now() + ESPERA_REINICIO);
            }
        }
        if let Some(e) = actual.as_ref() {
            if hijo.is_none() && reintentar_desde.is_none_or(|t| Instant::now() >= t) {
                match arrancar(&binario, Some(e)) {
                    Ok(h) => hijo = Some(h),
                    Err(err) => {
                        eprintln!("{} lan-mouse: no se pudo arrancar: {err}", hora());
                        reintentar_desde = Some(Instant::now() + ESPERA_REINICIO);
                    }
                }
            }
        }
        std::thread::sleep(VUELTA);
    }
    parar(&mut hijo);
    0
}

