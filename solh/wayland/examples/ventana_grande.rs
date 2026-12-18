//! Cliente mínimo de `xdg_toplevel` (etapa 0, tarea 1.5): una ventana sin contenido real que mide lo que el compositor le da.
//!   ventana_grande APP_ID ANCHO ALTO [SEGUNDOS NUEVO_ANCHO NUEVO_ALTO]
//! Dibuja barras de 160 px de ancho que alternan color y una marca roja en la columna 0 y la fila 0, así que cualquier recorte o
//! desplazamiento se ve en una captura de cada salida. Cada `configure` que recibe se imprime. A los SEGUNDOS cambia su tamaño
//! (como haría el visor al conectarse un monitor).
use solh_wayland::shm::Cuadro;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::xdg::shell::client::xdg_surface::{self, XdgSurface};
use wayland_protocols::xdg::shell::client::xdg_toplevel::{self, XdgToplevel};
use wayland_protocols::xdg::shell::client::xdg_wm_base::{self, XdgWmBase};

struct Estado {
    shm: WlShm,
    superficie: WlSurface,
    ancho: u32,
    alto: u32,
    pedido: Option<(u32, u32)>,
    cuadro: Option<Cuadro>,
    configurado: bool,
}

impl Estado {
    fn dibujar(&mut self, qh: &QueueHandle<Self>) {
        let (w, h) = (self.ancho, self.alto);
        let mut c = Cuadro::nuevo(&self.shm, qh, w, h, Format::Xrgb8888).expect("buffer");
        let paso = c.paso as usize;
        let mem = c.memoria.bytes();
        for y in 0..h as usize {
            for x in 0..w as usize {
                let barra = (x / 160) % 2 == 0;
                let (r, g, b) = if x == 0 || y == 0 || x == w as usize - 1 || y == h as usize - 1 {
                    (255, 0, 0)
                } else if barra {
                    (30, 90, 200)
                } else {
                    (230, 230, 230)
                };
                let o = y * paso + x * 4;
                mem[o..o + 4].copy_from_slice(&[b, g, r, 0]);
            }
        }
        self.superficie.attach(Some(&c.buffer), 0, 0);
        self.superficie.damage_buffer(0, 0, w as i32, h as i32);
        self.superficie.commit();
        self.cuadro = Some(c);
    }
}

impl Dispatch<XdgWmBase, ()> for Estado {
    fn event(
        _: &mut Self,
        b: &XdgWmBase,
        ev: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = ev {
            b.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for Estado {
    fn event(
        e: &mut Self,
        s: &XdgSurface,
        ev: xdg_surface::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = ev {
            s.ack_configure(serial);
            if let Some((w, h)) = e.pedido.take() {
                e.ancho = w;
                e.alto = h;
            }
            e.dibujar(qh);
            e.configurado = true;
        }
    }
}

impl Dispatch<XdgToplevel, ()> for Estado {
    fn event(
        e: &mut Self,
        _: &XdgToplevel,
        ev: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_toplevel::Event::Configure {
            width,
            height,
            states,
        } = ev
        {
            println!(
                "configure del compositor: {width}×{height} (0 = lo decido yo) estados {states:?}"
            );
            // Si el compositor impone un tamaño (por ejemplo con ResizeTo), se obedece.
            if width > 0 && height > 0 {
                e.pedido = Some((width as u32, height as u32));
            }
        }
    }
}

macro_rules! sin_eventos {
    ($($t:ty),*) => { $(impl Dispatch<$t, ()> for Estado {
        fn event(_: &mut Self, _: &$t, _: <$t as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    })* };
}
sin_eventos!(WlCompositor, WlSurface, WlShm, WlShmPool, WlBuffer);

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
    let n = |i: usize, d: u32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let app_id = a
        .get(1)
        .cloned()
        .unwrap_or_else(|| "solh-visor-prueba".into());
    let (ancho, alto) = (n(2, 800), n(3, 600));
    let c = Connection::connect_to_env().expect("conexión");
    let (g, mut cola) = registry_queue_init::<Estado>(&c).expect("registro");
    let qh = cola.handle();
    let compositor: WlCompositor = g.bind(&qh, 1..=4, ()).expect("wl_compositor");
    let shm: WlShm = g.bind(&qh, 1..=1, ()).expect("wl_shm");
    let base: XdgWmBase = g.bind(&qh, 1..=3, ()).expect("xdg_wm_base");
    let superficie = compositor.create_surface(&qh, ());
    let xs = base.get_xdg_surface(&superficie, &qh, ());
    let tl = xs.get_toplevel(&qh, ());
    tl.set_app_id(app_id);
    tl.set_title("prueba de ventana grande".into());
    superficie.commit();
    let mut e = Estado {
        shm,
        superficie,
        ancho,
        alto,
        pedido: None,
        cuadro: None,
        configurado: false,
    };
    let inicio = std::time::Instant::now();
    let mut cambiado = a.get(4).is_none();
    loop {
        cola.roundtrip(&mut e).expect("ronda");
        if !cambiado && e.configurado && inicio.elapsed().as_secs() >= n(4, 0) as u64 {
            cambiado = true;
            e.ancho = n(5, ancho);
            e.alto = n(6, alto);
            println!("la ventana pide {}×{}", e.ancho, e.alto);
            e.dibujar(&qh);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
