//! Bloqueo por inactividad y por `loginctl lock-session` (lo que hacía `xss-lock`): cuando el salvapantallas de X se activa, o cuando
//! logind manda la señal `Lock` de esta sesión, se lanza el bloqueador (por omisión `solh-sesion bloquear`).
//! Uso: `solh-sesion vigia-bloqueo [-- ORDEN ARGUMENTOS…]`.
use crate::util::*;
use futures_util::StreamExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Ruta D-Bus de una sesión de logind a partir de su identificador (`bus_label_escape`: lo que no es letra o cifra, y una cifra
/// inicial, se escriben como `_XX` en hexadecimal).
pub fn ruta_de_sesion(id: &str) -> String {
    let mut s = String::from("/org/freedesktop/login1/session/");
    if id.is_empty() {
        s.push('_');
    }
    for (i, b) in id.bytes().enumerate() {
        if b.is_ascii_alphabetic() || (b.is_ascii_digit() && i > 0) {
            s.push(b as char)
        } else {
            s.push_str(&format!("_{b:02x}"))
        }
    }
    s
}

pub fn orden_de(args: &[String]) -> Vec<String> {
    match args.iter().position(|a| a == "--") {
        Some(i) if i + 1 < args.len() => args[i + 1..].to_vec(),
        _ => vec![yo().display().to_string(), "bloquear".into()],
    }
}

/// Veces seguidas que se vuelve a lanzar un bloqueador que murió sin desbloquear.
const REINTENTOS_BLOQUEO: u32 = 5;

struct Lanzador {
    orden: Vec<String>,
    reintentos: std::sync::atomic::AtomicU32,
    /// Hay un bloqueador en marcha. Un hilo espera a cada bloqueador y lo apaga al terminar, así no queda como zombi hasta el próximo bloqueo.
    en_marcha: Arc<AtomicBool>,
}

impl Lanzador {
    /// Lanza el bloqueador si no hay uno en marcha.
    fn bloquear(self: &Arc<Self>) {
        if self.en_marcha.swap(true, Ordering::SeqCst) {
            return;
        }
        let Some((programa, args)) = self.orden.split_first() else {
            self.en_marcha.store(false, Ordering::SeqCst);
            return;
        };
        match Command::new(programa)
            .args(args)
            .stdin(Stdio::null())
            .spawn()
        {
            Ok(mut hijo) => {
                let (yo, en_marcha) = (self.clone(), self.en_marcha.clone());
                std::thread::spawn(move || {
                    let terminado = hijo.wait();
                    en_marcha.store(false, Ordering::SeqCst);
                    // Un bloqueador que termina sin éxito (lo mataron o falló) no desbloqueó la sesión: el compositor la sigue manteniendo tapada, y hay que
                    // volver a lanzar uno para poder volver a entrar. Con una pausa y un tope, para no entrar en bucle si el compositor no lo admite.
                    if !terminado.is_ok_and(|e| e.success())
                        && yo.reintentos.fetch_add(1, Ordering::SeqCst) < REINTENTOS_BLOQUEO
                    {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        yo.bloquear();
                    } else {
                        yo.reintentos.store(0, Ordering::SeqCst);
                    }
                });
            }
            Err(_) => self.en_marcha.store(false, Ordering::SeqCst),
        }
    }
}

pub fn ejecutar(args: &[String]) -> i32 {
    let lanzador = Arc::new(Lanzador {
        orden: orden_de(args),
        reintentos: std::sync::atomic::AtomicU32::new(0),
        en_marcha: Arc::new(AtomicBool::new(false)),
    });
    // logind: la señal Lock de nuestra sesión (`loginctl lock-session`).
    if let Ok(id) = std::env::var("XDG_SESSION_ID") {
        let (l, ruta) = (lanzador.clone(), ruta_de_sesion(&id));
        std::thread::spawn(move || {
            let _ = zbus::block_on(async move {
                let c = zbus::Connection::system().await?;
                let p = zbus::Proxy::new(
                    &c,
                    "org.freedesktop.login1",
                    ruta,
                    "org.freedesktop.login1.Session",
                )
                .await?;
                let mut lock = p.receive_signal("Lock").await?;
                while lock.next().await.is_some() {
                    l.bloquear();
                }
                Ok::<(), zbus::Error>(())
            });
        });
    }
    // El compositor avisa de la inactividad (ext-idle-notify). Con el plazo cumplido se bloquea y se apagan los monitores (y se los mantiene apagados aunque se reconecten);
    // con la primera entrada se encienden.
    vigilar_inactividad(&lanzador)
}

/// Inactividad. El plazo sale de `~/.config/solh/bloqueo` y se vuelve a leer cada segundo, así un cambio en Ajustes vale enseguida.
fn vigilar_inactividad(lanzador: &Arc<Lanzador>) -> i32 {
    use solh_wayland::energia::{self, Inactividad};
    let c = match solh_wayland::Conn::abrir() {
        Ok(c) => c,
        Err(m) => {
            eprintln!("vigia-bloqueo: {m}");
            return 1;
        }
    };
    let archivo = config_dir().join("solh/bloqueo");
    let plazo = || energia::plazo_de_minutos(std::fs::read_to_string(&archivo).ok().as_deref());
    let mut reserva = None;
    let mut fallo_avisado = false;
    let r = energia::vigilar_inactividad(
        &c,
        plazo,
        |cambio| {
            let encendidas = cambio == Inactividad::Activo;
            if !encendidas {
                lanzador.bloquear();
                // Primero el bloqueo, para que al despertar ya esté la pantalla de contraseña.
                std::thread::sleep(std::time::Duration::from_millis(500));
                if reserva.is_none() {
                    match crate::pantalla::reservar_salidas(true) {
                        Ok(archivo) => reserva = Some(archivo),
                        Err(e) => eprintln!(
                            "vigia-bloqueo: no se pudo reservar el control de las salidas: {e}"
                        ),
                    }
                }
            }
            let accion = if encendidas { "encendido" } else { "apagado" };
            match energia::pantallas(&c, encendidas) {
                Ok(0) => eprintln!("vigia-bloqueo: ningún monitor confirmó el {accion}"),
                Ok(_) => {}
                Err(e) => eprintln!("vigia-bloqueo: falló el {accion} de los monitores: {e}"),
            }
            if encendidas {
                reserva = None;
            }
        },
        || {
            // Un monitor que al dormirse corta la señal de conexión vuelve como monitor nuevo y encendido (el de la AMD, por HDMI): se lo apaga otra vez antes de que
            // se despierte. Solo cambia las salidas que no están apagadas, así que sin reconexiones no hace nada.
            match energia::pantallas(&c, false) {
                Ok(_) => fallo_avisado = false,
                Err(e) if !fallo_avisado => {
                    fallo_avisado = true;
                    eprintln!("vigia-bloqueo: no se pudo mantener apagados los monitores: {e}");
                }
                Err(_) => {}
            }
        },
    );
    match r {
        Ok(()) => 0,
        Err(m) => {
            eprintln!("vigia-bloqueo: {m}");
            1
        }
    }
}

