//! Inactividad y apagado de pantalla.
//! - La inactividad la avisa el compositor (`ext-idle-notify-v1`): sin sondeos ni temporizadores propios.
//! - Apagar y encender los monitores es `wlr-output-power-management`.
use crate::{e, Conn, R};
use std::collections::HashMap;
use std::time::Duration;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
    self, ExtIdleNotificationV1,
};
use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;
use wayland_protocols_wlr::output_power_management::v1::client::zwlr_output_power_manager_v1::ZwlrOutputPowerManagerV1;
use wayland_protocols_wlr::output_power_management::v1::client::zwlr_output_power_v1::{
    self, Mode, ZwlrOutputPowerV1,
};

#[derive(Default)]
pub struct Datos {
    /// Cambios de inactividad pendientes de atender: `true` = pasó el plazo sin entrada, `false` = volvió la actividad.
    cambio: Option<Inactividad>,
    modos: HashMap<wayland_client::backend::ObjectId, Mode>,
}

impl Dispatch<ExtIdleNotifierV1, ()> for crate::Estado {
    fn event(
        _: &mut Self,
        _: &ExtIdleNotifierV1,
        _: <ExtIdleNotifierV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        _: &ExtIdleNotificationV1,
        ev: ext_idle_notification_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            ext_idle_notification_v1::Event::Idled => {
                est.energia.cambio = Some(Inactividad::Inactivo)
            }
            ext_idle_notification_v1::Event::Resumed => {
                est.energia.cambio = Some(Inactividad::Activo)
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwlrOutputPowerManagerV1, ()> for crate::Estado {
    fn event(
        _: &mut Self,
        _: &ZwlrOutputPowerManagerV1,
        _: <ZwlrOutputPowerManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrOutputPowerV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        salida: &ZwlrOutputPowerV1,
        ev: zwlr_output_power_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            zwlr_output_power_v1::Event::Mode {
                mode: WEnum::Value(modo),
            } => {
                est.energia.modos.insert(salida.id(), modo);
            }
            zwlr_output_power_v1::Event::Failed => {
                est.energia.modos.remove(&salida.id());
            }
            _ => {}
        }
    }
}

/// Enciende o apaga todos los monitores. Devuelve cuántos confirmaron el modo solicitado.
pub fn pantallas(c: &Conn, encendidas: bool) -> R<usize> {
    c.ronda()?;
    let salidas: Vec<_> = c
        .estado()
        .salidas_wl
        .iter()
        .map(|s| s.obj.clone())
        .collect();
    let gestor: ZwlrOutputPowerManagerV1 = c
        .lista()
        .bind(&c.qh, 1..=1, ())
        .map_err(|_| "El compositor no ofrece wlr-output-power-management.".to_string())?;
    let modo = if encendidas { Mode::On } else { Mode::Off };
    let objetos: Vec<_> = salidas
        .iter()
        .map(|o| gestor.get_output_power(o, &c.qh, ()))
        .collect();
    gestor.destroy();
    c.ronda()?;
    for o in &objetos {
        let actual = c.estado().energia.modos.get(&o.id()).copied();
        if actual.is_some_and(|actual| actual != modo) {
            o.set_mode(modo);
        }
    }
    c.ronda()?;
    let mut confirmadas = 0;
    for o in objetos {
        if c.estado().energia.modos.remove(&o.id()) == Some(modo) {
            confirmadas += 1;
        }
        o.destroy();
    }
    c.flush()?;
    Ok(confirmadas)
}

/// Un cambio de inactividad.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inactividad {
    /// Pasó el plazo sin que nadie tocara el teclado ni el ratón.
    Inactivo,
    /// Volvió la actividad.
    Activo,
}

/// Cada cuánto se llama a `mientras_inactiva` en [`vigilar_inactividad`]: lo bastante seguido para que un monitor que se reconecta solo no llegue a despertarse.
pub const REVISION_INACTIVA: Duration = Duration::from_millis(250);

/// Avisa de los cambios de inactividad hasta que falle la conexión. `plazo` se consulta cada segundo y dice cuánto esperar (`None` = nunca avisar): si cambia, se reemplaza
/// el aviso, así un cambio en Ajustes vale enseguida. Con el plazo cumplido llama a `alterar(Inactivo)` y al volver la actividad, a `alterar(Activo)`. Mientras dura la
/// inactividad llama a `mientras_inactiva` cada [`REVISION_INACTIVA`]: hay monitores que al apagarse cortan la señal de conexión (HPD), el compositor los toma por
/// monitores nuevos y los enciende; ahí se vuelven a apagar.
pub fn vigilar_inactividad(
    c: &Conn,
    mut plazo: impl FnMut() -> Option<Duration>,
    mut alterar: impl FnMut(Inactividad),
    mut mientras_inactiva: impl FnMut(),
) -> R<()> {
    let notificador: ExtIdleNotifierV1 = c
        .lista()
        .bind(&c.qh, 1..=1, ())
        .map_err(|_| "El compositor no ofrece ext-idle-notify.".to_string())?;
    let asiento = c
        .asiento
        .clone()
        .ok_or("No hay asiento (teclado ni ratón).")?;
    let mut vigente: Option<(Duration, ExtIdleNotificationV1)> = None;
    let mut inactiva = false;
    loop {
        let pedido = plazo();
        if vigente.as_ref().map(|(d, _)| *d) != pedido {
            if let Some((_, n)) = vigente.take() {
                n.destroy();
            }
            c.estado().energia.cambio = None;
            if inactiva {
                inactiva = false;
                alterar(Inactividad::Activo);
            }
            if let Some(d) = pedido {
                vigente = Some((
                    d,
                    notificador.get_idle_notification(
                        d.as_millis().min(u32::MAX as u128) as u32,
                        &asiento,
                        &c.qh,
                        (),
                    ),
                ));
            }
            c.flush()?;
        }
        c.esperar_con_plazo(if inactiva {
            REVISION_INACTIVA
        } else {
            Duration::from_secs(1)
        })
        .map_err(e)?;
        let cambio = c.estado().energia.cambio.take();
        if let Some(cambio) = cambio {
            inactiva = cambio == Inactividad::Inactivo;
            alterar(cambio);
        } else if inactiva {
            mientras_inactiva();
        }
    }
}

/// Segundos de inactividad que pide la configuración (`~/.config/solh/bloqueo`, en minutos): 0 = nunca; 10 por omisión. Los valores permitidos son los de Ajustes.
pub fn plazo_de_minutos(contenido: Option<&str>) -> Option<Duration> {
    const MINUTOS: [u32; 8] = [0, 1, 2, 5, 10, 15, 30, 60];
    let m = contenido
        .and_then(|t| t.lines().next())
        .and_then(|l| l.trim().parse().ok())
        .filter(|m| MINUTOS.contains(m))
        .unwrap_or(10);
    (m > 0).then(|| Duration::from_secs(m as u64 * 60))
}

