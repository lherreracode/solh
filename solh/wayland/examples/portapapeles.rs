//! Cliente mínimo de `wlr-data-control` (etapa 0, tarea 1.8): copiar y leer el portapapeles sin tener el foco.
//!   portapapeles copiar TEXTO [SEGUNDOS] [secreto]   se vuelve dueño del portapapeles con TEXTO (por omisión 10 s) y atiende los pedidos de pegado
//!   portapapeles leer                      imprime el texto que ofrece el portapapeles actual (text/plain;charset=utf-8)
//!   portapapeles ofertas                   lista los tipos MIME del portapapeles actual (para ver, p. ej., x-kde-passwordManagerHint)
use std::io::{Read, Write};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_device_v1::{
    self, ZwlrDataControlDeviceV1,
};
use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_manager_v1::ZwlrDataControlManagerV1;
use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_offer_v1::{
    self, ZwlrDataControlOfferV1,
};
use wayland_protocols_wlr::data_control::v1::client::zwlr_data_control_source_v1::{
    self, ZwlrDataControlSourceV1,
};

const TEXTO: &str = "text/plain;charset=utf-8";

#[derive(Default)]
struct Estado {
    texto: String,
    mimes: std::collections::HashMap<u32, Vec<String>>,
    seleccion: Option<Option<ZwlrDataControlOfferV1>>,
    reemplazada: bool,
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &ZwlrDataControlDeviceV1,
        ev: zwlr_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_device_v1::Event::Selection { id } = ev {
            e.seleccion = Some(id);
        }
    }
    event_created_child!(Estado, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ZwlrDataControlOfferV1, ()> for Estado {
    fn event(
        e: &mut Self,
        o: &ZwlrDataControlOfferV1,
        ev: zwlr_data_control_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = ev {
            e.mimes
                .entry(o.id().protocol_id())
                .or_default()
                .push(mime_type);
        }
    }
}

impl Dispatch<ZwlrDataControlSourceV1, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &ZwlrDataControlSourceV1,
        ev: zwlr_data_control_source_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            zwlr_data_control_source_v1::Event::Send { mime_type, fd } if mime_type == TEXTO => {
                let _ = std::fs::File::from(fd).write_all(e.texto.as_bytes());
            }
            zwlr_data_control_source_v1::Event::Cancelled => e.reemplazada = true,
            _ => {}
        }
    }
}

macro_rules! sin_eventos {
    ($($t:ty),*) => { $(impl Dispatch<$t, ()> for Estado {
        fn event(_: &mut Self, _: &$t, _: <$t as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    })* };
}
sin_eventos!(WlSeat, ZwlrDataControlManagerV1);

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
    let orden = a.get(1).map(String::as_str).unwrap_or("");
    let c = Connection::connect_to_env().expect("conexión");
    let (globales, mut cola) = registry_queue_init::<Estado>(&c).expect("registro");
    let qh = cola.handle();
    let gestor: ZwlrDataControlManagerV1 = globales
        .bind(&qh, 1..=2, ())
        .expect("zwlr_data_control_manager_v1");
    let seat: WlSeat = globales.bind(&qh, 1..=9, ()).expect("wl_seat");
    let dispositivo = gestor.get_data_device(&seat, &qh, ());
    let mut e = Estado::default();
    match orden {
        "copiar" => {
            e.texto = a.get(2).cloned().unwrap_or_default();
            let segundos: u64 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
            let fuente = gestor.create_data_source(&qh, ());
            fuente.offer(TEXTO.to_string());
            // Con «secreto» se ofrece también la marca de los gestores de contraseñas: el historial de SOLH no debe registrarlo.
            if a.get(4).map(String::as_str) == Some("secreto") {
                fuente.offer("x-kde-passwordManagerHint".to_string());
            }
            dispositivo.set_selection(Some(&fuente));
            cola.roundtrip(&mut e).expect("ronda");
            println!("dueño del portapapeles");
            let fin = std::time::Instant::now() + std::time::Duration::from_secs(segundos);
            while std::time::Instant::now() < fin && !e.reemplazada {
                cola.roundtrip(&mut e).expect("ronda");
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            println!(
                "{}",
                if e.reemplazada {
                    "reemplazado por otra app"
                } else {
                    "tiempo cumplido"
                }
            );
        }
        "leer" | "ofertas" => {
            while e.seleccion.is_none() {
                cola.roundtrip(&mut e).expect("ronda");
            }
            let Some(Some(oferta)) = e.seleccion.take() else {
                println!("(portapapeles vacío)");
                return;
            };
            cola.roundtrip(&mut e).expect("ronda");
            let mimes = e
                .mimes
                .get(&oferta.id().protocol_id())
                .cloned()
                .unwrap_or_default();
            if orden == "ofertas" {
                for m in mimes {
                    println!("{m}");
                }
                return;
            }
            if !mimes.iter().any(|m| m == TEXTO) {
                println!("(sin {TEXTO}; ofrece: {mimes:?})");
                return;
            }
            let (lector, escritor) = std::io::pipe().expect("tubería");
            oferta.receive(TEXTO.to_string(), std::os::fd::AsFd::as_fd(&escritor));
            drop(escritor);
            cola.flush().expect("envío");
            let mut s = String::new();
            std::io::BufReader::new(lector)
                .read_to_string(&mut s)
                .expect("lectura");
            println!("{s}");
        }
        _ => {
            eprintln!("Uso: portapapeles copiar TEXTO [SEGUNDOS] | leer | ofertas");
            std::process::exit(64);
        }
    }
}
