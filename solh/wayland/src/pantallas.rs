//! Salidas, modos y rotación con `wlr-output-management`, con los tipos de `solh_comun::pantalla`.
//!
//! Dos particularidades de Wayland, que quedan escondidas aquí:
//! - Un modo de Wayland solo existe mientras dura la conexión, y `solhd` abre una conexión por pedido. Por eso el `id` de un [`Modo`] **no** es el del protocolo sino
//!   un número estable calculado con el tamaño y la frecuencia ([`id_modo`]): lo que devuelve `salidas` sirve para un `fijar` en otra conexión.
//! - Wayland no entrega el EDID crudo: el fabricante, el modelo y la serie salen de `make`, `model` y `serial_number` de la salida.
use crate::{e, Conn, R};
use solh_comun::pantalla::{en_uso, Edid, Modo, Salida};
use std::collections::HashMap;
use wayland_client::protocol::wl_output::Transform;
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_configuration_head_v1::ZwlrOutputConfigurationHeadV1;
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_configuration_v1::{
    self, ZwlrOutputConfigurationV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_head_v1::{
    self, ZwlrOutputHeadV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_manager_v1::{
    self, ZwlrOutputManagerV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_mode_v1::{
    self, ZwlrOutputModeV1,
};

pub type Gestor = ZwlrOutputManagerV1;

pub(crate) struct ModoCrudo {
    obj: ZwlrOutputModeV1,
    ancho: i32,
    alto: i32,
    /// En milihercios, como lo informa el protocolo (0 = no declarada).
    refresco: i32,
    preferido: bool,
}

pub(crate) struct Cabeza {
    obj: ZwlrOutputHeadV1,
    nombre: String,
    fabricante: String,
    modelo: String,
    serie: String,
    mm: (u32, u32),
    activa: bool,
    modos: Vec<u32>,
    actual: Option<u32>,
    x: i32,
    y: i32,
    transformacion: Transform,
    escala: f64,
}

#[derive(Default)]
pub struct Datos {
    cabezas: Vec<Cabeza>,
    modos: HashMap<u32, ModoCrudo>,
    serie: u32,
    hecho: bool,
    resultado: Option<Resultado>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Resultado {
    Aplicada,
    Rechazada,
    Cancelada,
}

fn id_de<P: Proxy>(p: &P) -> u32 {
    p.id().protocol_id()
}

impl Datos {
    /// (nombre, x, y) de cada salida, como las informó el compositor.
    pub(crate) fn posiciones(&self) -> Vec<(String, i32, i32)> {
        self.cabezas
            .iter()
            .map(|c| (c.nombre.clone(), c.x, c.y))
            .collect()
    }

    fn cabeza(&mut self, id: u32) -> Option<&mut Cabeza> {
        self.cabezas.iter_mut().find(|c| id_de(&c.obj) == id)
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        _: &ZwlrOutputManagerV1,
        ev: zwlr_output_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let d = &mut est.salidas;
        match ev {
            zwlr_output_manager_v1::Event::Head { head } => d.cabezas.push(Cabeza {
                obj: head,
                nombre: String::new(),
                fabricante: String::new(),
                modelo: String::new(),
                serie: String::new(),
                mm: (0, 0),
                activa: false,
                modos: vec![],
                actual: None,
                x: 0,
                y: 0,
                transformacion: Transform::Normal,
                escala: 1.0,
            }),
            zwlr_output_manager_v1::Event::Done { serial } => {
                d.serie = serial;
                d.hecho = true;
            }
            _ => {}
        }
    }
    event_created_child!(crate::Estado, ZwlrOutputManagerV1, [
        zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        h: &ZwlrOutputHeadV1,
        ev: zwlr_output_head_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_output_head_v1::Event as E;
        let d = &mut est.salidas;
        let id = id_de(h);
        match ev {
            E::Mode { mode } => {
                let m = id_de(&mode);
                d.modos.entry(m).or_insert(ModoCrudo {
                    obj: mode,
                    ancho: 0,
                    alto: 0,
                    refresco: 0,
                    preferido: false,
                });
                if let Some(c) = d.cabeza(id) {
                    c.modos.push(m);
                }
            }
            E::Finished => d.cabezas.retain(|c| id_de(&c.obj) != id),
            other => {
                let Some(c) = d.cabeza(id) else { return };
                match other {
                    E::Name { name } => c.nombre = name,
                    E::Make { make } => c.fabricante = make,
                    E::Model { model } => c.modelo = model,
                    E::SerialNumber { serial_number } => c.serie = serial_number,
                    E::PhysicalSize { width, height } => {
                        c.mm = (width.max(0) as u32, height.max(0) as u32)
                    }
                    E::Enabled { enabled } => c.activa = enabled != 0,
                    E::CurrentMode { mode } => c.actual = Some(id_de(&mode)),
                    E::Position { x, y } => {
                        c.x = x;
                        c.y = y;
                    }
                    E::Transform {
                        transform: WEnum::Value(t),
                    } => c.transformacion = t,
                    E::Scale { scale } => c.escala = scale,
                    _ => {}
                }
            }
        }
    }
    event_created_child!(crate::Estado, ZwlrOutputHeadV1, [
        zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputModeV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        m: &ZwlrOutputModeV1,
        ev: zwlr_output_mode_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(modo) = est.salidas.modos.get_mut(&id_de(m)) else {
            return;
        };
        match ev {
            zwlr_output_mode_v1::Event::Size { width, height } => {
                modo.ancho = width;
                modo.alto = height;
            }
            zwlr_output_mode_v1::Event::Refresh { refresh } => modo.refresco = refresh,
            zwlr_output_mode_v1::Event::Preferred => modo.preferido = true,
            _ => {}
        }
    }
}

impl Dispatch<ZwlrOutputConfigurationV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        _: &ZwlrOutputConfigurationV1,
        ev: zwlr_output_configuration_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        est.salidas.resultado = Some(match ev {
            zwlr_output_configuration_v1::Event::Succeeded => Resultado::Aplicada,
            zwlr_output_configuration_v1::Event::Failed => Resultado::Rechazada,
            _ => Resultado::Cancelada,
        });
    }
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, ()> for crate::Estado {
    fn event(
        _: &mut Self,
        _: &ZwlrOutputConfigurationHeadV1,
        _: <ZwlrOutputConfigurationHeadV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Espera a que el compositor termine de describir todas las salidas (el primer `done`).
pub(crate) fn esperar_estado(c: &Conn) -> R<()> {
    for _ in 0..50 {
        if c.estado().salidas.hecho {
            break;
        }
        c.esperar_evento()?;
    }
    if !c.estado().salidas.hecho {
        return Err("El compositor no describió las pantallas.".into());
    }
    c.ronda()
}

/// Un número estable para un modo (tamaño y frecuencia): FNV-1a de 32 bits. Es lo que se usa como `Modo::id`.
pub fn id_modo(ancho: i32, alto: i32, refresco_mhz: i32) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in ancho
        .to_le_bytes()
        .into_iter()
        .chain(alto.to_le_bytes())
        .chain(refresco_mhz.to_le_bytes())
    {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    h
}

/// Un identificador estable para una salida (su nombre).
pub fn id_salida(nombre: &str) -> u32 {
    nombre.bytes().fold(0x811c_9dc5u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    })
}

pub fn nombre_rotacion(t: Transform) -> &'static str {
    match t {
        Transform::_90 | Transform::Flipped90 => "left",
        Transform::_180 | Transform::Flipped180 => "inverted",
        Transform::_270 | Transform::Flipped270 => "right",
        _ => "normal",
    }
}

pub fn rotacion_de(nombre: &str) -> Option<Transform> {
    Some(match nombre {
        "normal" => Transform::Normal,
        "left" => Transform::_90,
        "inverted" => Transform::_180,
        "right" => Transform::_270,
        _ => return None,
    })
}

fn modo_de(d: &Datos, id: u32) -> Option<Modo> {
    let m = d.modos.get(&id)?;
    Some(Modo {
        id: id_modo(m.ancho, m.alto, m.refresco),
        ancho: m.ancho.max(0) as u32,
        alto: m.alto.max(0) as u32,
        frecuencia: m.refresco as f64 / 1000.0,
    })
}

fn salida_de(d: &Datos, c: &Cabeza) -> Salida {
    let modos: Vec<Modo> = c.modos.iter().filter_map(|i| modo_de(d, *i)).collect();
    let preferido = c
        .modos
        .iter()
        .find(|i| d.modos.get(i).is_some_and(|m| m.preferido))
        .and_then(|i| modo_de(d, *i));
    let edid = if c.fabricante.is_empty() && c.modelo.is_empty() && c.serie.is_empty() {
        None
    } else {
        let diagonal = ((c.mm.0 as f64).hypot(c.mm.1 as f64) / 25.4 * 10.0).round() / 10.0;
        Some(Edid {
            fabricante: c.fabricante.clone(),
            modelo: c.modelo.clone(),
            serie: c.serie.clone(),
            diagonal_pulgadas: diagonal,
            ..Default::default()
        })
    };
    let actual = if c.activa {
        c.actual.and_then(|i| modo_de(d, i))
    } else {
        None
    };
    Salida {
        id: id_salida(&c.nombre),
        nombre: c.nombre.clone(),
        // Una cabeza existe mientras el monitor está conectado; `en_uso` aplica la regla común de `solh_comun::pantalla`.
        conectada: en_uso(true, actual.is_some()),
        // `crtc` es de RandR: aquí solo dice si la salida está encendida (distinto de 0).
        crtc: u32::from(c.activa),
        actual,
        rotacion: nombre_rotacion(c.transformacion),
        modos,
        preferido,
        mm: c.mm,
        edid,
    }
}

/// Todas las salidas conectadas con sus modos, ordenadas por nombre.
pub fn salidas(c: &Conn) -> R<Vec<Salida>> {
    if c.gestor_salidas.is_none() {
        return Err("El compositor no ofrece wlr-output-management.".into());
    }
    c.ronda()?;
    let est = c.estado();
    let mut v: Vec<Salida> = est
        .salidas
        .cabezas
        .iter()
        .map(|h| salida_de(&est.salidas, h))
        .collect();
    v.sort_by(|a, b| a.nombre.cmp(&b.nombre));
    Ok(v)
}

/// El compositor no necesita que se le pida un sondeo (como `xrandr` sin `--current`): avisa solo de los cambios.
pub fn sondear(_c: &Conn) -> R<()> {
    Ok(())
}

/// Qué debe quedar una salida después de aplicar una configuración.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub nombre: String,
    pub encendida: bool,
    /// `Modo::id` (de [`id_modo`]); `None` = el modo que ya tiene.
    pub modo: Option<u32>,
    pub x: i32,
    pub y: i32,
    pub rotacion: Option<&'static str>,
}

/// Aplica de una vez la configuración de **todas** las salidas (las que no aparecen en `planes` conservan lo que tienen). El compositor la acepta o la rechaza entera.
pub fn aplicar(c: &Conn, planes: &[Plan]) -> R<()> {
    let gestor = c
        .gestor_salidas
        .as_ref()
        .ok_or("El compositor no ofrece wlr-output-management.")?;
    c.ronda()?;
    let serie = {
        let mut est = c.estado();
        est.salidas.resultado = None;
        est.salidas.serie
    };
    let config = gestor.create_configuration(serie, &c.qh, ());
    {
        let est = c.estado();
        let d = &est.salidas;
        for plan in planes {
            if !d.cabezas.iter().any(|h| h.nombre == plan.nombre) {
                return Err(format!("La pantalla {} no está conectada.", plan.nombre));
            }
        }
        for h in &d.cabezas {
            let plan = planes.iter().find(|p| p.nombre == h.nombre);
            let encendida = plan.map_or(h.activa, |p| p.encendida);
            if !encendida {
                config.disable_head(&h.obj);
                continue;
            }
            let ch = config.enable_head(&h.obj, &c.qh, ());
            let modo = match plan.and_then(|p| p.modo) {
                Some(id) => Some(
                    h.modos
                        .iter()
                        .find(|i| {
                            d.modos
                                .get(i)
                                .is_some_and(|m| id_modo(m.ancho, m.alto, m.refresco) == id)
                        })
                        .ok_or_else(|| format!("La pantalla {} no admite ese modo.", h.nombre))?,
                ),
                None => h
                    .actual
                    .as_ref()
                    .or_else(|| {
                        h.modos
                            .iter()
                            .find(|i| d.modos.get(i).is_some_and(|m| m.preferido))
                    })
                    .or(h.modos.first()),
            };
            match modo.and_then(|i| d.modos.get(i)) {
                Some(m) => ch.set_mode(&m.obj),
                None => return Err(format!("La pantalla {} no tiene modos.", h.nombre)),
            }
            ch.set_position(plan.map_or(h.x, |p| p.x), plan.map_or(h.y, |p| p.y));
            ch.set_transform(
                plan.and_then(|p| p.rotacion)
                    .and_then(rotacion_de)
                    .unwrap_or(h.transformacion),
            );
            ch.set_scale(h.escala);
        }
    }
    config.apply();
    for _ in 0..50 {
        let respuesta = c.estado().salidas.resultado;
        if let Some(r) = respuesta {
            config.destroy();
            return match r {
                Resultado::Aplicada => c.ronda(),
                Resultado::Rechazada => Err("El compositor rechazó el cambio de pantalla.".into()),
                Resultado::Cancelada => Err(
                    "El estado de las pantallas cambió mientras se aplicaba; volver a intentar."
                        .into(),
                ),
            };
        }
        c.esperar_evento()?;
    }
    Err("El compositor no respondió al cambio de pantalla.".into())
}

/// Cambia el modo y, si se pide, la rotación de una salida. Las demás quedan como estaban. `modo` es un `Modo::id`.
pub fn fijar(c: &Conn, salida: &str, modo: u32, rotacion: Option<&str>) -> R<()> {
    let rotacion = match rotacion {
        None => None,
        Some(r) => Some(
            ["normal", "left", "inverted", "right"]
                .into_iter()
                .find(|n| *n == r)
                .ok_or_else(|| format!("Rotación no válida: {r}."))?,
        ),
    };
    let actual = salidas(c)?
        .into_iter()
        .find(|s| s.nombre == salida)
        .ok_or_else(|| format!("La pantalla {salida} no está conectada."))?;
    if !actual.modos.iter().any(|m| m.id == modo) {
        return Err("Esa pantalla no admite ese modo.".into());
    }
    let (x, y) = {
        let est = c.estado();
        est.salidas
            .cabezas
            .iter()
            .find(|h| h.nombre == salida)
            .map_or((0, 0), |h| (h.x, h.y))
    };
    aplicar(
        c,
        &[Plan {
            nombre: salida.into(),
            encendida: true,
            modo: Some(modo),
            x,
            y,
            rotacion,
        }],
    )
    .map_err(e)
}

