//! Supervisor del kiosk. Ejecutar como usuario solh, en tty1, con sesión de logind. Inicia labwc (Wayland) + el visor del escritorio (WebKitGTK); si falla 5 veces seguidas en menos de 10 s, se rinde y deja la consola para reparar.
use crate::util::*;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// Variables del entorno de la sesión según el modo (normal o desarrollo con carpetas compartidas).
pub struct Entorno {
    pub bin: String,
    /// Carpeta de configuración de labwc (`rc.xml`, `themerc-override` y, en desarrollo, `tema/`).
    pub labwc: String,
    pub estaticos: String,
}

pub fn entorno_normal() -> Entorno {
    Entorno {
        bin: "/usr/local/bin".into(),
        labwc: "/etc/solh/labwc".into(),
        estaticos: "/usr/share/solh/shell".into(),
    }
}

/// En desarrollo, `--dev-update` publica la configuración de labwc junto a los binarios (`<generación>/labwc`); si una generación vieja no la trae, se usa la instalada.
pub fn entorno_desarrollo(generacion: &str) -> Entorno {
    let bin = format!("/mnt/solh-runtime/{generacion}");
    let propia = format!("{bin}/labwc");
    let labwc = if Path::new(&propia).join("rc.xml").is_file() {
        propia
    } else {
        entorno_normal().labwc
    };
    Entorno {
        labwc,
        bin,
        estaticos: "/mnt/solh-shell".into(),
    }
}

/// La única sesión es Wayland. Un `SOLH_SESION` que no sea `wayland` (por ejemplo, el `x11` de antes) devuelve el texto a anotar en el registro.
pub fn aviso_sesion(conf: &std::collections::HashMap<String, String>) -> Option<String> {
    match conf.get("SOLH_SESION").map(|v| v.trim()) {
        None | Some("") | Some("wayland") => None,
        Some("x11") => Some(
            "SOLH_SESION=x11 en kiosk.conf: la sesión X11 ya no existe, se usa Wayland.".into(),
        ),
        Some(otro) => Some(format!(
            "SOLH_SESION={otro} en kiosk.conf no se reconoce: se usa Wayland."
        )),
    }
}

/// Usa el compositor instalado por el paquete: un `labwc` de la carpeta personal puede limitar la sesión a una sola placa de video.
/// Con `-S` el compositor termina cuando termina `wsession`, y entonces el supervisor reintenta.
pub fn orden_labwc(bin: &str, configuracion: &str) -> Vec<String> {
    vec![
        "/usr/bin/labwc".into(),
        "-S".into(),
        format!("{bin}/solh-sesion wsession"),
        "-C".into(),
        configuracion.into(),
    ]
}

/// Sin `/dev/dri/renderD*` no hay GPU para dibujar: labwc usa el renderizador por software (QEMU con vídeo 2D), igual que el visor.
pub fn sin_gpu(dri: &Path) -> bool {
    !std::fs::read_dir(dri).is_ok_and(|d| {
        d.flatten()
            .any(|e| e.file_name().to_string_lossy().starts_with("renderD"))
    })
}

/// La distribución de teclado de la imagen cuando no se eligió ninguna (o lo guardado no es válido).
pub const TECLADO_POR_OMISION: &str = "es";

/// Distribución y variante de `~/.config/solh/teclado` («distribución variante»); solo letras, números y «_». `None` si no hay o no son válidas.
pub fn teclado_xkb(contenido: &str) -> Option<(String, Option<String>)> {
    let mut p = contenido.lines().next().unwrap_or("").split_whitespace();
    let (layout, variante) = (p.next()?, p.next());
    let valido = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !valido(layout) || variante.is_some_and(|v| !valido(v)) || layout.is_empty() {
        return None;
    }
    Some((layout.to_string(), variante.map(String::from)))
}

/// Variables con las que arranca labwc, además del entorno de la sesión: la distribución de teclado de `~/.config/solh/teclado` (`teclado`; sin archivo o con uno
/// inválido, la de la imagen), la placa de video que sí funciona (`tarjeta`, de `gpu::tarjeta_utilizable`), el renderizador por software cuando no hay GPU
/// (`sin_gpu`) y el cursor dibujado por labwc (`cursor_por_software`: en una máquina virtual o con varias placas de video, ver `gpu::varias_placas`).
pub fn entorno_labwc(
    teclado: Option<&str>,
    tarjeta: Option<&str>,
    sin_gpu: bool,
    cursor_por_software: bool,
) -> Vec<(&'static str, String)> {
    let mut v = vec![
        ("XDG_CURRENT_DESKTOP", "SOLH".to_string()),
        ("XDG_SESSION_TYPE", "wayland".to_string()),
        ("XCURSOR_THEME", "Adwaita".to_string()),
        ("XCURSOR_SIZE", "24".to_string()),
    ];
    let (layout, variante) = teclado
        .and_then(teclado_xkb)
        .unwrap_or_else(|| (TECLADO_POR_OMISION.to_string(), None));
    v.push(("XKB_DEFAULT_LAYOUT", layout));
    if let Some(var) = variante {
        v.push(("XKB_DEFAULT_VARIANT", var));
    }
    if let Some(t) = tarjeta {
        v.push(("WLR_DRM_DEVICES", t.to_string()));
    }
    if sin_gpu {
        v.push(("WLR_RENDERER", "pixman".to_string()));
    }
    // En una máquina virtual el cursor por hardware sale invertido y desplazado (ver `gpu::es_virtual`), y con varias placas de video deja monitores en negro
    // (ver `gpu::varias_placas`): lo dibuja labwc.
    if cursor_por_software {
        v.push(("WLR_NO_HARDWARE_CURSORS", "1".to_string()));
    }
    v
}

/// En desarrollo el tema de ventanas viaja en `<configuración>/tema` y no está instalado en /usr/share/themes: se enlaza en ~/.themes/SOLH/openbox-3, donde labwc
/// lo busca (labwc usa el formato de temas de Openbox).
fn enlazar_tema_de_desarrollo(configuracion: &str) {
    let tema = Path::new(configuracion).join("tema");
    let Some(casa) = std::env::var_os("HOME") else {
        return;
    };
    if !tema.join("themerc").is_file() {
        return;
    }
    let destino = PathBuf::from(casa).join(".themes/SOLH");
    if std::fs::create_dir_all(&destino).is_ok() {
        let enlace = destino.join("openbox-3");
        let _ = std::fs::remove_file(&enlace);
        let _ = std::os::unix::fs::symlink(&tema, &enlace);
    }
}

pub fn ejecutar() -> i32 {
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::getuid() } == 0 {
        eprintln!("Iniciar la sesión gráfica como usuario solh, no como root.");
        return 1;
    }
    let ejecucion = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| Path::new(d).is_dir());
    let Some(ejecucion) = ejecucion.map(PathBuf::from) else {
        eprintln!("Falta la sesión de logind. Volver a iniciar sesión en tty1.");
        return 1;
    };
    let log_dir = estado_dir();
    let _ = std::fs::create_dir_all(&log_dir);
    let log_ruta = log_dir.join("kiosk.log");
    if let Some(aviso) = aviso_sesion(&kiosk_conf()) {
        if let Ok(mut l) = registro(&log_ruta) {
            let _ = writeln!(l, "{} {aviso}", fecha_hora());
        }
    }
    std::env::set_var("XDG_SESSION_TYPE", "wayland");
    std::env::set_var("XDG_CURRENT_DESKTOP", "SOLH");
    let salida = ejecucion.join("solh-app.exit");
    let listo = ejecucion.join("solh-arranque-listo");
    std::env::set_var("SOLH_ARRANQUE_LISTO", &listo);
    // Servicios de audio del usuario (sin esperar a que terminen de arrancar): se piden a systemd por D-Bus.
    if let Err(m) = iniciar_audio() {
        if let Ok(mut l) = registro(&log_ruta) {
            let _ = writeln!(
                l,
                "{} No se pudieron iniciar los servicios de audio: {m}",
                fecha_hora()
            );
        }
    }
    let desarrollo = tiene_palabra(&cmdline(), "solh.dev=1");
    // Antes de elegir placa de video se espera a que terminen de cargar sus drivers (gpu.rs): si no, una placa a medio cargar parece «sin driver».
    let espera = crate::gpu::esperar_placas(
        Path::new("/sys"),
        Duration::from_secs(15),
        Duration::from_secs(2),
    );
    if espera >= Duration::from_millis(200) {
        if let Ok(mut l) = registro(&log_ruta) {
            let _ = writeln!(
                l,
                "{} Esperando el driver de la placa de video: {:.1} s",
                fecha_hora(),
                espera.as_secs_f32()
            );
        }
    }
    let mut fallos = 0;
    while fallos < 5 {
        let mut env = entorno_normal();
        if desarrollo {
            let generacion = std::fs::read_to_string("/mnt/solh-runtime/actual")
                .unwrap_or_default()
                .trim()
                .to_string();
            let xs = format!("/mnt/solh-runtime/{generacion}/solh-sesion");
            if !es_ejecutable(&xs) || !Path::new("/mnt/solh-shell/index.html").is_file() {
                eprintln!("No se pudieron leer las carpetas de desarrollo. Consultar journalctl -u solh-dev.service.");
                return 1;
            }
            env = entorno_desarrollo(&generacion);
            enlazar_tema_de_desarrollo(&env.labwc);
            std::env::set_var("SOLH_GENERACION", &generacion);
        }
        std::env::set_var("SOLH_BIN", &env.bin);
        std::env::set_var("SOLH_ESTATICOS", &env.estaticos);
        let inicio = ahora_s();
        let _ = std::fs::remove_file(&salida);
        let _ = std::fs::remove_file(&listo);
        let log = registro(&log_ruta).ok();
        // Con varias placas de video y la primaria sin driver (p. ej. NVIDIA sin su módulo + Radeon integrada) se le indica a labwc la que sí funciona (gpu.rs).
        let tarjeta = crate::gpu::tarjeta_utilizable(Path::new("/sys"));
        if let (Some(t), Ok(mut l)) = (&tarjeta, registro(&log_ruta)) {
            let _ = writeln!(
                l,
                "{} Hay una placa de video sin driver: labwc usará {t}",
                fecha_hora()
            );
        }
        let mut orden = Command::new("dbus-run-session");
        let teclado = std::fs::read_to_string(config_dir().join("solh/teclado")).ok();
        for (k, v) in entorno_labwc(
            teclado.as_deref(),
            tarjeta.as_deref(),
            sin_gpu(Path::new("/dev/dri")),
            crate::gpu::es_virtual(Path::new("/sys"))
                || crate::gpu::varias_placas(Path::new("/sys")),
        ) {
            orden.env(k, v);
        }
        orden.arg("--").args(orden_labwc(&env.bin, &env.labwc)); // la entrada estándar se hereda (la terminal)
        if let Some(l) = &log {
            orden
                .stdout(l.try_clone().unwrap())
                .stderr(l.try_clone().unwrap());
        }
        let codigo_compositor = orden.status().map(codigo).unwrap_or(127);
        let codigo_app = std::fs::read_to_string(&salida)
            .ok()
            .and_then(|t| t.trim().parse::<i32>().ok())
            .unwrap_or(codigo_compositor);
        if desarrollo && codigo_app == 75 {
            fallos = 0;
            continue;
        }
        if codigo_app == 0 {
            return 0;
        }
        if ahora_s().saturating_sub(inicio) < 10 {
            fallos += 1
        } else {
            fallos = 0
        }
        if let Ok(mut l) = registro(&log_ruta) {
            let _ = writeln!(
                l,
                "{} labwc/visor terminó con código {} (fallos seguidos: {})",
                fecha_hora(),
                codigo_app,
                fallos
            );
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    // Plymouth sigue tapando la consola si la sesión gráfica nunca arrancó: se cierra para que el aviso y el login de rescate se vean.
    let _ = Command::new("plymouth")
        .arg("quit")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    eprintln!("SOLH: la sesión gráfica (labwc) falló 5 veces seguidas. Registro: ~/.local/state/solh/kiosk.log");
    eprintln!("Si la placa de video no funciona con Wayland, revisar el driver (Ajustes → Drivers) o pedir ayuda. Rescate: aquí abajo o en Ctrl+Alt+F2, con tu contraseña.");
    1
}

fn es_ejecutable(ruta: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(ruta).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// `systemctl --user --no-block start pipewire.socket pipewire-pulse.socket wireplumber.service`
fn iniciar_audio() -> Result<(), String> {
    zbus::block_on(async {
        let c = zbus::Connection::session()
            .await
            .map_err(|e| e.to_string())?;
        let p = zbus::Proxy::new(
            &c,
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
        )
        .await
        .map_err(|e| e.to_string())?;
        for unidad in [
            "pipewire.socket",
            "pipewire-pulse.socket",
            "wireplumber.service",
        ] {
            let _: zbus::OwnedObjectPath = p
                .call("StartUnit", &(unidad, "replace"))
                .await
                .map_err(|e| format!("{unidad}: {e}"))?;
        }
        Ok(())
    })
}

