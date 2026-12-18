//! Cliente mínimo de `wlr-output-management` (etapa 0, tarea 1.5; base de la tarea 5.1): lista y configura las salidas.
//!   salidas                                        lista las salidas con su modo, posición y estado
//!   salidas fijar NOMBRE ANCHO ALTO X Y            enciende NOMBRE con ese tamaño (modo existente o personalizado) y posición
//!   salidas apagar NOMBRE                          apaga NOMBRE (para el compositor es como desconectar el monitor)
//! Las demás salidas conservan su estado.
use std::collections::HashMap;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle};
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

#[derive(Default, Clone)]
struct Modo {
    ancho: i32,
    alto: i32,
    refresco: i32,
}

#[derive(Default)]
struct Cabeza {
    obj: Option<ZwlrOutputHeadV1>,
    nombre: String,
    activa: bool,
    modos: Vec<u32>,
    actual: Option<u32>,
    x: i32,
    y: i32,
}

#[derive(Default)]
struct Estado {
    cabezas: Vec<Cabeza>,
    modos: HashMap<u32, (ZwlrOutputModeV1, Modo)>,
    serie: u32,
    hecho: bool,
    resultado: Option<&'static str>,
}

impl Estado {
    fn cabeza(&mut self, id: u32) -> &mut Cabeza {
        if let Some(i) = self
            .cabezas
            .iter()
            .position(|c| c.obj.as_ref().is_some_and(|o| o.id().protocol_id() == id))
        {
            return &mut self.cabezas[i];
        }
        self.cabezas.push(Cabeza::default());
        self.cabezas.last_mut().unwrap()
    }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &ZwlrOutputManagerV1,
        ev: zwlr_output_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            zwlr_output_manager_v1::Event::Head { head } => {
                let c = Cabeza {
                    obj: Some(head),
                    ..Default::default()
                };
                e.cabezas.push(c);
            }
            zwlr_output_manager_v1::Event::Done { serial } => {
                e.serie = serial;
                e.hecho = true;
            }
            _ => {}
        }
    }
    event_created_child!(Estado, ZwlrOutputManagerV1, [
        zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for Estado {
    fn event(
        e: &mut Self,
        h: &ZwlrOutputHeadV1,
        ev: zwlr_output_head_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_output_head_v1::Event as E;
        let id = h.id().protocol_id();
        match ev {
            E::Name { name } => e.cabeza(id).nombre = name,
            E::Enabled { enabled } => e.cabeza(id).activa = enabled != 0,
            E::Position { x, y } => {
                let c = e.cabeza(id);
                c.x = x;
                c.y = y;
            }
            E::Mode { mode } => {
                let m = mode.id().protocol_id();
                e.modos.entry(m).or_insert_with(|| (mode, Modo::default()));
                e.cabeza(id).modos.push(m);
            }
            E::CurrentMode { mode } => e.cabeza(id).actual = Some(mode.id().protocol_id()),
            E::Finished => e
                .cabezas
                .retain(|c| c.obj.as_ref().is_none_or(|o| o.id().protocol_id() != id)),
            _ => {}
        }
    }
    event_created_child!(Estado, ZwlrOutputHeadV1, [
        zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
    ]);
}

impl Dispatch<ZwlrOutputModeV1, ()> for Estado {
    fn event(
        e: &mut Self,
        m: &ZwlrOutputModeV1,
        ev: zwlr_output_mode_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some((_, modo)) = e.modos.get_mut(&m.id().protocol_id()) else {
            return;
        };
        match ev {
            zwlr_output_mode_v1::Event::Size { width, height } => {
                modo.ancho = width;
                modo.alto = height;
            }
            zwlr_output_mode_v1::Event::Refresh { refresh } => modo.refresco = refresh,
            _ => {}
        }
    }
}

impl Dispatch<ZwlrOutputConfigurationV1, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &ZwlrOutputConfigurationV1,
        ev: zwlr_output_configuration_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        e.resultado = Some(match ev {
            zwlr_output_configuration_v1::Event::Succeeded => "aplicada",
            zwlr_output_configuration_v1::Event::Failed => "RECHAZADA por el compositor",
            _ => "cancelada (cambió el estado; reintentar)",
        });
    }
}

impl Dispatch<ZwlrOutputConfigurationHeadV1, ()> for Estado {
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

impl Dispatch<WlRegistry, GlobalListContents> for Estado {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wayland_client::protocol::wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let c = Connection::connect_to_env().expect("conexión");
    let (g, mut cola) = registry_queue_init::<Estado>(&c).expect("registro");
    let qh = cola.handle();
    let gestor: ZwlrOutputManagerV1 = g.bind(&qh, 1..=4, ()).expect("zwlr_output_manager_v1");
    let mut e = Estado::default();
    while !e.hecho {
        cola.blocking_dispatch(&mut e).expect("ronda");
    }
    cola.roundtrip(&mut e).expect("ronda");
    let orden = a.get(1).map(String::as_str).unwrap_or("");
    if orden.is_empty() {
        for h in &e.cabezas {
            let m = h
                .actual
                .and_then(|i| e.modos.get(&i))
                .map(|(_, m)| format!("{}×{}@{:.1}", m.ancho, m.alto, m.refresco as f64 / 1000.0))
                .unwrap_or("-".into());
            println!(
                "{:<12} {:<9} modo {:<18} pos {},{}  ({} modos)",
                h.nombre,
                if h.activa { "encendida" } else { "apagada" },
                m,
                h.x,
                h.y,
                h.modos.len()
            );
        }
        return;
    }
    let nombre = a.get(2).cloned().unwrap_or_default();
    let entero = |i: usize| {
        a.get(i)
            .and_then(|s| s.parse::<i32>().ok())
            .unwrap_or_else(|| {
                eprintln!("Falta el argumento {i}");
                std::process::exit(64)
            })
    };
    let config = gestor.create_configuration(e.serie, &qh, ());
    for h in &e.cabezas {
        let obj = h.obj.as_ref().unwrap();
        let es_la = h.nombre == nombre;
        if es_la && orden == "apagar" || !es_la && !h.activa {
            config.disable_head(obj);
            continue;
        }
        let ch = config.enable_head(obj, &qh, ());
        if es_la && orden == "fijar" {
            let (w, hh, x, y) = (entero(3), entero(4), entero(5), entero(6));
            // Un modo que ya exista (con la mayor frecuencia) o, si no hay, uno personalizado.
            let existente = h
                .modos
                .iter()
                .filter_map(|i| e.modos.get(i))
                .filter(|(_, m)| m.ancho == w && m.alto == hh)
                .max_by_key(|(_, m)| m.refresco);
            match existente {
                Some((mo, _)) => ch.set_mode(mo),
                None => ch.set_custom_mode(w, hh, 0),
            }
            ch.set_position(x, y);
        } else if let Some((mo, _)) = h.actual.and_then(|i| e.modos.get(&i)) {
            ch.set_mode(mo);
            ch.set_position(h.x, h.y);
        }
    }
    config.apply();
    while e.resultado.is_none() {
        cola.blocking_dispatch(&mut e).expect("ronda");
    }
    println!("configuración {}", e.resultado.unwrap());
}
