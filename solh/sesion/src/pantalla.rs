//! Hace que la resolución del invitado siga al tamaño de la ventana del anfitrión, sin escalar (la imagen no pierde nitidez ni
//! se estira). QEMU informa del tamaño de la ventana por EDID y el kernel avisa con un evento DRM; el compositor actualiza la lista de
//! modos y marca el nuevo tamaño como preferido, pero no cambia solo: eso lo hace este programa con `wlr-output-management`. Se ejecuta
//! dentro de la sesión, como usuario solh.
use solh_comun::pantalla::Salida;
use solh_wayland::pantallas::Plan;
use solh_wayland::{monitores, pantallas, Conn};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::sync::mpsc;
use std::time::Duration;

/// Salidas encendidas cuyo modo preferido cambió desde la última vez y no es el que están usando: (salida, modo a poner).
/// Solo se reacciona cuando el preferido CAMBIA (la ventana cambió de tamaño). Así se respeta una resolución elegida a mano en
/// Ajustes hasta que la ventana vuelva a cambiar.
pub fn pendientes(
    salidas: &[Salida],
    conocido: &mut HashMap<String, (u32, u32)>,
) -> Vec<(String, u32)> {
    let mut cambios = Vec::new();
    for s in salidas.iter().filter(|s| s.conectada) {
        let (Some(actual), Some(pref)) = (&s.actual, &s.preferido) else {
            continue;
        };
        let tam = (pref.ancho, pref.alto);
        if conocido.get(&s.nombre) == Some(&tam) {
            continue;
        }
        conocido.insert(s.nombre.clone(), tam);
        if (actual.ancho, actual.alto) != tam {
            cambios.push((s.nombre.clone(), pref.id));
        }
    }
    cambios
}

/// Lo que dura una distribución sin confirmar: más que la cuenta atrás de Ajustes (10 s).
const VIGENCIA_PRUEBA: Duration = Duration::from_secs(20);

/// Las posiciones que hay que respetar ahora: las que Ajustes tiene en prueba, mientras duren, o las guardadas.
fn distribucion_vigente(dir: &std::path::Path, ahora: std::time::SystemTime) -> Option<String> {
    let prueba = dir.join("pantalla-distribucion.prueba");
    let reciente = std::fs::metadata(&prueba)
        .and_then(|m| m.modified())
        .is_ok_and(|escrita| {
            ahora
                .duration_since(escrita)
                .is_ok_and(|edad| edad < VIGENCIA_PRUEBA)
        });
    if reciente {
        if let Ok(posiciones) = std::fs::read_to_string(prueba) {
            return Some(posiciones);
        }
    }
    std::fs::read_to_string(dir.join("pantalla-distribucion")).ok()
}

/// Varios monitores: se acomodan en una fila (la principal primero) y se define el monitor lógico que abarca todo el escritorio, para que el kiosco los cubra. Con un
/// solo monitor no hace nada. `SOLH_MONITORES=0` en /etc/solh/kiosk.conf lo desactiva. Lo llama `solh-sesion pantalla` y también `wsession`, antes de la pantalla de acceso.
pub fn acomodar_monitores(c: &Conn) {
    if crate::util::kiosk_conf()
        .get("SOLH_MONITORES")
        .is_none_or(|v| v != "0")
    {
        let preferida =
            std::fs::read_to_string(crate::util::config_dir().join("solh/pantalla-principal"))
                .ok()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty());
        let posiciones = distribucion_vigente(
            &crate::util::config_dir().join("solh"),
            std::time::SystemTime::now(),
        );
        if posiciones
            .as_deref()
            .is_none_or(|p| monitores::organizar_en(c, preferida.as_deref(), Some(p)).is_err())
        {
            let _ = monitores::organizar(c, preferida.as_deref());
        }
    }
}

/// Vuelve a mandar la configuración actual de todas las salidas, sin cambios, para que el compositor las confirme de nuevo. Arreglo para la
/// salida de la segunda GPU (labwc dibuja en la AMD y copia a la NVIDIA), que quedaba en negro al cerrarse la pantalla de acceso aunque el
/// compositor la daba por encendida; aplicar la distribución desde Ajustes la recuperaba. Lo llama `wsession` tras la contraseña correcta.
pub fn reactivar_salidas(c: &Conn) -> Result<(), String> {
    if pantallas::salidas(c)?
        .iter()
        .filter(|s| s.conectada)
        .count()
        < 2
    {
        return Ok(());
    }
    pantallas::aplicar(c, &[])
}

fn aplicar(c: &Conn, conocido: &mut HashMap<String, (u32, u32)>) -> Result<(), String> {
    for (salida, modo) in pendientes(&pantallas::salidas(c)?, conocido) {
        let _ = pantallas::fijar(c, &salida, modo, None);
    }
    acomodar_monitores(c);
    Ok(())
}

// ---------------------------------------------------------------- avisos del kernel (uevent por netlink)
/// ¿Es el aviso de un cambio en el subsistema DRM? Acepta el formato del kernel («accion@ruta\0CLAVE=valor\0…») y el de udev
/// (cabecera «libudev\0» y las propiedades más adelante).
pub fn es_aviso_drm(mensaje: &[u8]) -> bool {
    let propiedades: &[u8] = if mensaje.starts_with(b"libudev\0") && mensaje.len() >= 24 {
        let desde =
            u32::from_ne_bytes([mensaje[16], mensaje[17], mensaje[18], mensaje[19]]) as usize;
        mensaje.get(desde..).unwrap_or(&[])
    } else {
        mensaje
    };
    propiedades
        .split(|b| *b == 0)
        .any(|p| p == b"SUBSYSTEM=drm")
}

/// Escucha los eventos del kernel y de udev; manda un aviso por cada uno de DRM. Si no se puede abrir el socket, devuelve el error
/// y el programa sigue solo con la revisión periódica.
fn escuchar_uevents(envia: mpsc::Sender<()>) -> std::io::Result<()> {
    // SAFETY: socket, bind, recv y close sobre un descriptor que solo este bloque y su hilo manejan: se cierra si bind falla o cuando el hilo termina.
    // `dir` es un sockaddr_nl en cero con su tamaño real, y `buf` vive tanto como el hilo y se pasa con su largo.
    unsafe {
        let fd = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
            libc::NETLINK_KOBJECT_UEVENT,
        );
        if fd < 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut dir: libc::sockaddr_nl = std::mem::zeroed();
        dir.nl_family = libc::AF_NETLINK as u16;
        dir.nl_groups = 3; // 1: eventos del kernel, 2: eventos ya procesados por udev
        if libc::bind(
            fd,
            &dir as *const _ as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_nl>() as u32,
        ) < 0
        {
            let e = std::io::Error::last_os_error();
            libc::close(fd);
            return Err(e);
        }
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 16384];
            loop {
                let n = libc::recv(fd, buf.as_mut_ptr() as *mut _, buf.len(), 0);
                if n < 0 {
                    if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    break;
                }
                if es_aviso_drm(&buf[..n as usize]) && envia.send(()).is_err() {
                    break;
                }
            }
            libc::close(fd);
        });
    }
    Ok(())
}

/// `solh-sesion monitores`: los monitores encendidos y, con `aplicar`, el acomodo en una fila. Sirve para probar y diagnosticar sin reiniciar la sesión.
pub fn monitores_cli(args: &[String]) -> i32 {
    let Ok(c) = Conn::abrir() else {
        eprintln!("No hay compositor Wayland (WAYLAND_DISPLAY).");
        return 1;
    };
    let preferida =
        std::fs::read_to_string(crate::util::config_dir().join("solh/pantalla-principal"))
            .ok()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
    if args.first().map(String::as_str) == Some("aplicar") {
        return match monitores::organizar(&c, preferida.as_deref()) {
            Ok(cambio) => {
                println!(
                    "{}",
                    if cambio {
                        "Acomodado."
                    } else {
                        "Ya estaba acomodado (o hay un solo monitor)."
                    }
                );
                0
            }
            Err(e) => {
                eprintln!("{e}");
                1
            }
        };
    }
    match monitores::monitores(&c) {
        Ok(v) => {
            println!("escritorio: {:?}", monitores::escritorio(&v));
            println!("monitores encendidos:");
            for m in &v {
                println!(
                    "  {:<10} {}x{} en ({}, {}){}",
                    m.nombre,
                    m.ancho,
                    m.alto,
                    m.x,
                    m.y,
                    if m.primario { "  [principal]" } else { "" }
                );
            }
            println!(
                "principal elegida en Ajustes: {}",
                preferida.as_deref().unwrap_or("(ninguna)")
            );
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// Coordina los cambios automáticos de distribución con el apagado por inactividad.
pub(crate) fn reservar_salidas(esperar: bool) -> io::Result<File> {
    let archivo = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(crate::util::ejecucion_dir().join("solh-energia.lock"))?;
    let operacion = if esperar {
        libc::LOCK_EX
    } else {
        libc::LOCK_EX | libc::LOCK_NB
    };
    loop {
        // SAFETY: `archivo` es dueño de un descriptor abierto durante la llamada; flock no accede a la memoria.
        if unsafe { libc::flock(archivo.as_raw_fd(), operacion) } == 0 {
            return Ok(archivo);
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

/// Modos que se prueban, en orden, para encender una salida: el preferido, el que tenía y luego los demás de mayor a menor tamaño (como máximo 4).
/// El compositor acepta o rechaza el cambio entero (con dos placas de video distintas, un modo puede fallar al encender); si el preferido no entra, otro sí.
pub fn modos_a_probar(s: &Salida) -> Vec<u32> {
    let mut resto: Vec<_> = s.modos.iter().collect();
    resto.sort_by_key(|m| std::cmp::Reverse(u64::from(m.ancho) * u64::from(m.alto)));
    let mut v: Vec<u32> = Vec::new();
    for id in s
        .preferido
        .iter()
        .chain(s.actual.iter())
        .map(|m| m.id)
        .chain(resto.iter().map(|m| m.id))
    {
        if !v.contains(&id) {
            v.push(id);
        }
    }
    v.truncate(4);
    v
}

/// Un monitor que se apagó y volvió a enchufarse (o a encender) reaparece conectado pero **apagado**. Se lo vuelve a encender solo a él, sin tocar las demás salidas:
/// si el acomodo de todas juntas fuera rechazado (todo o nada), el monitor se quedaría sin imagen hasta reiniciar. `fallos` evita repetir el mismo aviso cada revisión.
fn reencender_apagadas(c: &Conn, fallos: &mut HashMap<String, String>) {
    let Ok(salidas) = pantallas::salidas(c) else {
        return;
    };
    fallos.retain(|nombre, _| {
        salidas
            .iter()
            .any(|s| &s.nombre == nombre && s.conectada && s.crtc == 0)
    });
    for s in salidas.iter().filter(|s| s.conectada && s.crtc == 0) {
        // A la derecha de lo que ya está encendido; si no hay nada encendido, en el origen.
        let x = monitores::monitores(c).map_or(0, |v| {
            v.iter()
                .map(|m| m.x.max(0) + m.ancho as i32)
                .max()
                .unwrap_or(0)
        });
        let mut ultimo = String::from("sin modos");
        let mut encendida = false;
        for modo in modos_a_probar(s) {
            match pantallas::aplicar(
                c,
                &[Plan {
                    nombre: s.nombre.clone(),
                    encendida: true,
                    modo: Some(modo),
                    x,
                    y: 0,
                    rotacion: None,
                }],
            ) {
                Ok(()) => {
                    encendida = true;
                    break;
                }
                Err(e) => ultimo = e,
            }
        }
        if encendida {
            fallos.remove(&s.nombre);
            eprintln!(
                "pantalla: {} estaba apagada y se volvió a encender.",
                s.nombre
            );
        } else if fallos.get(&s.nombre) != Some(&ultimo) {
            eprintln!(
                "pantalla: no se pudo volver a encender {}: {ultimo}",
                s.nombre
            );
            fallos.insert(s.nombre.clone(), ultimo);
        }
    }
}

/// ¿Alguna batería se está descargando (el equipo funciona sin cargador)?
fn a_bateria() -> bool {
    std::fs::read_dir("/sys/class/power_supply").is_ok_and(|d| {
        d.flatten().any(|e| {
            let p = e.path();
            std::fs::read_to_string(p.join("type")).is_ok_and(|t| t.trim() == "Battery")
                && std::fs::read_to_string(p.join("status"))
                    .is_ok_and(|s| s.trim() == "Discharging")
        })
    })
}

pub fn ejecutar() -> i32 {
    let mut conocido = HashMap::new();
    let mut fallos: HashMap<String, String> = HashMap::new();
    let mut conexion: Option<Conn> = None;
    let mut revisar = |conocido: &mut HashMap<String, (u32, u32)>| {
        let _reserva = match reservar_salidas(false) {
            Ok(archivo) => archivo,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
            Err(e) => {
                eprintln!("pantalla: no se pudo reservar el control de las salidas: {e}");
                return;
            }
        };
        if conexion.is_none() {
            conexion = Conn::abrir().ok();
        }
        if let Some(c) = &conexion {
            if aplicar(c, conocido).is_err() {
                conexion = None;
            }
            // se reconecta la próxima vez
            else {
                reencender_apagadas(c, &mut fallos);
            }
        }
    };
    revisar(&mut conocido);
    // Se reacciona al aviso del kernel (inmediato) y, como respaldo, se revisa cada 2 s: si el aviso no llegara, la imagen no se
    // quedaría estirada. La revisión solo lee.
    let (envia, recibe) = mpsc::channel::<()>();
    let con_avisos = escuchar_uevents(envia).is_ok(); // sin netlink: solo la revisión periódica
    loop {
        // A batería (y con el aviso del kernel funcionando) el respaldo se espacia: cada despertar impide que la CPU duerma profundo.
        let espera = if con_avisos && a_bateria() { 20 } else { 2 };
        match recibe.recv_timeout(Duration::from_secs(espera)) {
            Ok(()) => std::thread::sleep(Duration::from_millis(300)), // agrupa las ráfagas de eventos
            Err(mpsc::RecvTimeoutError::Timeout) => {} // pasaron 2 s sin eventos: solo se revisa
            Err(mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_secs(2)),
        }
        while recibe.try_recv().is_ok() {}
        revisar(&mut conocido);
    }
}

#[cfg(test)]
mod pruebas_de_distribucion {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn la_vista_previa_manda_hasta_que_vence() {
        let dir = std::env::temp_dir().join(format!("solh-distribucion-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pantalla-distribucion"), "guardada").unwrap();
        std::fs::write(dir.join("pantalla-distribucion.prueba"), "en prueba").unwrap();
        let ahora = SystemTime::now();
        let durante = distribucion_vigente(&dir, ahora);
        let despues = distribucion_vigente(&dir, ahora + Duration::from_secs(60));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(durante.as_deref(), Some("en prueba"));
        assert_eq!(despues.as_deref(), Some("guardada"));
    }
}
