//! Cliente mínimo de `ext-session-lock-v1` (etapa 0, tarea 1.8). Pide el bloqueo, cubre cada salida con un color sólido y espera.
//!   bloquear SEGUNDOS desbloquear   a los SEGUNDOS desbloquea bien (`unlock_and_destroy`) y sale
//!   bloquear SEGUNDOS morir         a los SEGUNDOS sale SIN desbloquear: el compositor debe seguir bloqueado
//! Imprime «bloqueado» cuando el compositor confirma el bloqueo y «rechazado» si no lo concede.
use solh_wayland::shm::Cuadro;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_manager_v1::ExtSessionLockManagerV1;
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_surface_v1::{
    self, ExtSessionLockSurfaceV1,
};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_v1::{
    self, ExtSessionLockV1,
};

struct Estado {
    shm: WlShm,
    bloqueado: bool,
    rechazado: bool,
    cuadros: Vec<Cuadro>,
    superficies: Vec<WlSurface>,
}

impl Dispatch<ExtSessionLockV1, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &ExtSessionLockV1,
        ev: ext_session_lock_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            ext_session_lock_v1::Event::Locked => {
                e.bloqueado = true;
                println!("bloqueado");
            }
            ext_session_lock_v1::Event::Finished => {
                e.rechazado = true;
                println!("rechazado");
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, WlSurface> for Estado {
    fn event(
        e: &mut Self,
        s: &ExtSessionLockSurfaceV1,
        ev: ext_session_lock_surface_v1::Event,
        sup: &WlSurface,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = ev
        {
            s.ack_configure(serial);
            let mut c = Cuadro::nuevo(&e.shm, qh, width, height, Format::Xrgb8888).expect("buffer");
            c.pintar(0x00_8b_1a_1a); // rojo oscuro: se ve a simple vista que es el bloqueo
            sup.attach(Some(&c.buffer), 0, 0);
            sup.damage_buffer(0, 0, width as i32, height as i32);
            sup.commit();
            e.cuadros.push(c);
        }
    }
}

macro_rules! sin_eventos {
    ($($t:ty),*) => { $(impl Dispatch<$t, ()> for Estado {
        fn event(_: &mut Self, _: &$t, _: <$t as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    })* };
}
sin_eventos!(
    WlCompositor,
    WlSurface,
    WlShm,
    WlShmPool,
    WlBuffer,
    WlOutput,
    ExtSessionLockManagerV1
);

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
    let segundos: u64 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let desbloquear = a.get(2).map(|s| s.as_str()) != Some("morir");
    let c = Connection::connect_to_env().expect("conexión");
    let (globales, mut cola) = registry_queue_init::<Estado>(&c).expect("registro");
    let qh = cola.handle();
    let compositor: WlCompositor = globales.bind(&qh, 1..=4, ()).expect("wl_compositor");
    let shm: WlShm = globales.bind(&qh, 1..=1, ()).expect("wl_shm");
    let gestor: ExtSessionLockManagerV1 = globales
        .bind(&qh, 1..=1, ())
        .expect("ext_session_lock_manager_v1");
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
    let mut e = Estado {
        shm,
        bloqueado: false,
        rechazado: false,
        cuadros: vec![],
        superficies: vec![],
    };
    let bloqueo = gestor.lock(&qh, ());
    for o in &salidas {
        let sup = compositor.create_surface(&qh, ());
        bloqueo.get_lock_surface(&sup, o, &qh, sup.clone());
        e.superficies.push(sup);
    }
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(segundos);
    while std::time::Instant::now() < fin && !e.rechazado {
        cola.roundtrip(&mut e).expect("ronda");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if desbloquear && e.bloqueado {
        bloqueo.unlock_and_destroy();
        cola.roundtrip(&mut e).expect("ronda");
        println!("desbloqueado");
    } else {
        println!("saliendo sin desbloquear");
        std::process::exit(0); // sin unlock_and_destroy: el compositor debe seguir bloqueado
    }
}
