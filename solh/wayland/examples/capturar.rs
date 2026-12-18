//! Cliente mínimo de `wlr-screencopy` (etapa 0, tarea 1.8): copia la primera salida a un PNG.
//!   capturar ARCHIVO.png [NOMBRE_DE_SALIDA]
//! Sirve para comprobar que, con la sesión bloqueada, la captura no muestra el escritorio.
use solh_wayland::shm::Cuadro;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::{
    self, ZwlrScreencopyFrameV1,
};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1;

#[derive(Default)]
struct Estado {
    nombres: Vec<(WlOutput, String)>,
    shm: Option<WlShm>,
    formato: Option<(Format, u32, u32, u32)>,
    cuadro: Option<Cuadro>,
    listo: bool,
    fallo: bool,
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for Estado {
    fn event(
        e: &mut Self,
        f: &ZwlrScreencopyFrameV1,
        ev: zwlr_screencopy_frame_v1::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match ev {
            zwlr_screencopy_frame_v1::Event::Buffer {
                format: WEnum::Value(fm),
                width,
                height,
                stride,
            } => e.formato = Some((fm, width, height, stride)),
            zwlr_screencopy_frame_v1::Event::BufferDone => {
                let (fm, w, h, s) = e.formato.expect("formato");
                let c = Cuadro::con_paso(e.shm.as_ref().unwrap(), qh, w, h, s, fm).expect("buffer");
                f.copy(&c.buffer);
                e.cuadro = Some(c);
            }
            zwlr_screencopy_frame_v1::Event::Ready { .. } => e.listo = true,
            zwlr_screencopy_frame_v1::Event::Failed => e.fallo = true,
            _ => {}
        }
    }
}

macro_rules! sin_eventos {
    ($($t:ty),*) => { $(impl Dispatch<$t, ()> for Estado {
        fn event(_: &mut Self, _: &$t, _: <$t as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    })* };
}
sin_eventos!(WlShm, WlShmPool, WlBuffer, ZwlrScreencopyManagerV1);

impl Dispatch<WlOutput, ()> for Estado {
    fn event(
        e: &mut Self,
        o: &WlOutput,
        ev: wayland_client::protocol::wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wayland_client::protocol::wl_output::Event::Name { name } = ev {
            e.nombres.push((o.clone(), name));
        }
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
    let salida = std::env::args().nth(1).unwrap_or_else(|| {
        eprintln!("Uso: capturar ARCHIVO.png [NOMBRE_DE_SALIDA]");
        std::process::exit(64)
    });
    let pedida = std::env::args().nth(2);
    let c = Connection::connect_to_env().expect("conexión");
    let (globales, mut cola) = registry_queue_init::<Estado>(&c).expect("registro");
    let qh = cola.handle();
    let gestor: ZwlrScreencopyManagerV1 = globales
        .bind(&qh, 1..=3, ())
        .expect("zwlr_screencopy_manager_v1");
    let mut e = Estado {
        shm: Some(globales.bind(&qh, 1..=1, ()).expect("wl_shm")),
        ..Default::default()
    };
    let salidas: Vec<WlOutput> = globales.contents().with_list(|l| {
        l.iter()
            .filter(|g| g.interface == "wl_output")
            .map(|g| {
                globales
                    .registry()
                    .bind::<WlOutput, _, _>(g.name, g.version.min(4), &qh, ())
            })
            .collect()
    });
    cola.roundtrip(&mut e).expect("ronda");
    let o = match &pedida {
        Some(n) => e
            .nombres
            .iter()
            .find(|(_, nom)| nom == n)
            .map(|(o, _)| o.clone())
            .unwrap_or_else(|| {
                eprintln!(
                    "No hay salida {n}; hay: {:?}",
                    e.nombres.iter().map(|(_, n)| n).collect::<Vec<_>>()
                );
                std::process::exit(65)
            }),
        None => salidas[0].clone(),
    };
    let _marco = gestor.capture_output(0, &o, &qh, ());
    while !e.listo && !e.fallo {
        cola.blocking_dispatch(&mut e).expect("ronda");
    }
    if e.fallo {
        eprintln!("captura rechazada por el compositor");
        std::process::exit(3);
    }
    let cu = e.cuadro.as_ref().unwrap();
    let (fm, w, h, s) = e.formato.unwrap();
    // XRGB/ARGB8888 (little-endian) guardan B,G,R,A; XBGR/ABGR8888 guardan R,G,B,A. El compositor dice cuál usa.
    let invertido = matches!(fm, Format::Xbgr8888 | Format::Abgr8888);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for fila in cu.memoria.leer().chunks(s as usize).take(h as usize) {
        for px in fila[..(w * 4) as usize].as_chunks::<4>().0 {
            if invertido {
                rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
            } else {
                rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
            }
        }
    }
    let f = std::fs::File::create(&salida).expect("archivo");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("png")
        .write_image_data(&rgba)
        .expect("png");
    println!("{salida}: {w}×{h} formato {fm:?}");
}
