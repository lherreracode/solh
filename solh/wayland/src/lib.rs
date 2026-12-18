//! Acceso directo a Wayland para SOLH, sin programas externos (ni `grim`, `wlr-randr` ni `swaylock`): `solhd` y `solh-sesion` lo usan para pantallas, monitores,
//! ventanas, capturas, portapapeles, energía, bloqueo y las superficies propias (`pantallas::salidas/fijar`, `monitores::monitores/organizar/organizar_en/fijar_principal`, …).
//! La conexión sale de `WAYLAND_DISPLAY` y `XDG_RUNTIME_DIR`.
pub mod bloqueo;
pub mod capa;
pub mod capturas;
pub mod energia;
pub mod monitores;
pub mod pantallas;
pub mod portapapeles;
pub mod shm;
pub mod teclado;
pub mod ventanas;

use std::cell::{RefCell, RefMut};
use std::collections::VecDeque;
use std::time::{Duration, Instant};
use wayland_client::globals::{registry_queue_init, GlobalList, GlobalListContents};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_keyboard::{self, KeyState, WlKeyboard};
use wayland_client::protocol::wl_output::{self, WlOutput};
use wayland_client::protocol::wl_pointer::{self, ButtonState, WlPointer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};

pub type R<T> = Result<T, String>;

/// La imagen de una captura (de `solh-comun`), para quien no depende de ese crate.
pub use solh_comun::captura::Imagen;

pub(crate) fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

/// El socket del compositor es no bloqueante: si está lleno (el compositor tarda en leer) el envío devuelve «reintentar luego» (`EAGAIN`). No es un error: lo que falta
/// por enviar queda en cola y sale en el próximo `flush`. Cualquier otro fallo sí lo es.
pub(crate) fn sin_bloqueo(r: Result<(), wayland_client::backend::WaylandError>) -> R<()> {
    match r {
        Err(wayland_client::backend::WaylandError::Io(x))
            if x.kind() == std::io::ErrorKind::WouldBlock =>
        {
            Ok(())
        }
        otro => otro.map_err(e),
    }
}

/// Un global anunciado por el compositor (`wl_registry`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Global {
    pub interfaz: String,
    pub version: u32,
}

/// Una salida de video (`wl_output`) y su nombre (`HDMI-A-1`…), que llega en un evento aparte.
pub(crate) struct SalidaWl {
    pub(crate) obj: WlOutput,
    pub(crate) nombre: String,
    /// El nombre del global en el registro: para saber cuál se quitó.
    pub(crate) global: u32,
}

/// Una tecla apretada o soltada, ya traducida.
#[derive(Clone, Debug, PartialEq)]
pub struct Tecla {
    /// Código de evdev.
    pub codigo: u32,
    pub apretada: bool,
    /// Símbolo de xkb (0xff0d = Enter, 0xff08 = Retroceso, 0xff1b = Esc…).
    pub simbolo: u32,
    pub texto: Option<char>,
    /// `true` si es una repetición por mantenerla apretada.
    pub repeticion: bool,
}

/// Algo que hizo el puntero sobre una superficie propia.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MovimientoPuntero {
    /// Entró o se movió a (x, y), en coordenadas de la superficie.
    En(f64, f64),
    /// Se apretó (`true`) o soltó (`false`) un botón.
    Boton(bool),
}

#[derive(Default)]
pub(crate) struct DatosPuntero {
    obj: Option<WlPointer>,
    /// (id de la superficie, x, y) donde está ahora.
    pub(crate) actual: Option<(u32, f64, f64)>,
    /// (id de la superficie, qué pasó) pendientes de atender.
    pub(crate) cola: VecDeque<(u32, MovimientoPuntero)>,
}

#[derive(Default)]
pub(crate) struct DatosTeclado {
    obj: Option<WlKeyboard>,
    mapa: Option<teclado::Teclado>,
    pub(crate) cola: VecDeque<Tecla>,
    /// (códigos a repetir, desde cuándo está apretada, cuándo fue la última repetición).
    retenida: Option<(u32, Instant, Instant)>,
    /// Repeticiones por segundo y espera inicial en milisegundos (`wl_keyboard.repeat_info`; por omisión 25 y 600).
    ritmo: Option<(i32, i32)>,
}

impl DatosTeclado {
    /// Repeticiones que tocan generar ahora por mantener una tecla apretada.
    pub(crate) fn repeticiones(&mut self, ahora: Instant) {
        let Some((codigo, desde, ultima)) = self.retenida else {
            return;
        };
        let (ritmo, espera) = self.ritmo.unwrap_or((25, 600));
        if ritmo <= 0 {
            return;
        }
        let cada = Duration::from_micros(1_000_000 / ritmo as u64);
        let mut siguiente = if ultima == desde {
            desde + Duration::from_millis(espera.max(0) as u64)
        } else {
            ultima + cada
        };
        let mut ult = ultima;
        while siguiente <= ahora {
            let (simbolo, texto) = self.mapa.as_ref().map_or((0, None), |m| {
                let s = m.simbolo(codigo);
                (s, teclado::Teclado::a_caracter(s))
            });
            self.cola.push_back(Tecla {
                codigo,
                apretada: true,
                simbolo,
                texto,
                repeticion: true,
            });
            ult = siguiente;
            siguiente += cada;
        }
        self.retenida = Some((codigo, desde, ult));
    }
}

/// Todo lo que los módulos van leyendo de los eventos del compositor (cada módulo agrega aquí su parte).
#[derive(Default)]
pub struct Estado {
    pub(crate) salidas: pantallas::Datos,
    pub(crate) salidas_wl: Vec<SalidaWl>,
    pub(crate) teclado: DatosTeclado,
    pub(crate) puntero: DatosPuntero,
    pub(crate) captura: capturas::Datos,
    pub(crate) portapapeles: portapapeles::Datos,
    pub(crate) bloqueo: bloqueo::Datos,
    pub(crate) energia: energia::Datos,
    pub(crate) capa: capa::Datos,
    pub(crate) ventanas: ventanas::Datos,
}

impl Estado {
    pub(crate) fn salidas_posiciones(&self) -> Vec<(String, i32, i32)> {
        self.salidas.posiciones()
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Estado {
    fn event(
        est: &mut Self,
        registro: &WlRegistry,
        ev: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match ev {
            // Un monitor conectado con la conexión abierta: se lo sigue (el bloqueo necesita cubrirlo también).
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "wl_output" => {
                let obj = registro.bind::<WlOutput, _, _>(name, version.min(4), qh, ());
                est.salidas_wl.push(SalidaWl {
                    obj,
                    nombre: String::new(),
                    global: name,
                });
            }
            wl_registry::Event::GlobalRemove { name } => {
                est.salidas_wl.retain(|s| s.global != name)
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, ()> for Estado {
    fn event(
        est: &mut Self,
        o: &WlOutput,
        ev: wl_output::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = ev {
            if let Some(s) = est.salidas_wl.iter_mut().find(|s| s.obj == *o) {
                s.nombre = name;
            }
        }
    }
}

impl Dispatch<WlSeat, ()> for Estado {
    fn event(
        est: &mut Self,
        seat: &WlSeat,
        ev: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(c),
        } = ev
        {
            if c.contains(Capability::Keyboard) && est.teclado.obj.is_none() {
                est.teclado.obj = Some(seat.get_keyboard(qh, ()));
            }
            if c.contains(Capability::Pointer) && est.puntero.obj.is_none() {
                est.puntero.obj = Some(seat.get_pointer(qh, ()));
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for Estado {
    fn event(
        est: &mut Self,
        _: &WlPointer,
        ev: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let p = &mut est.puntero;
        match ev {
            wl_pointer::Event::Enter {
                surface,
                surface_x,
                surface_y,
                ..
            } => {
                let id = wayland_client::Proxy::id(&surface).protocol_id();
                p.actual = Some((id, surface_x, surface_y));
                p.cola
                    .push_back((id, MovimientoPuntero::En(surface_x, surface_y)));
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                if let Some((id, x, y)) = p.actual.as_mut() {
                    (*x, *y) = (surface_x, surface_y);
                    p.cola
                        .push_back((*id, MovimientoPuntero::En(surface_x, surface_y)));
                }
            }
            wl_pointer::Event::Button {
                state: WEnum::Value(estado),
                ..
            } => {
                if let Some((id, _, _)) = p.actual {
                    p.cola
                        .push_back((id, MovimientoPuntero::Boton(estado == ButtonState::Pressed)));
                }
            }
            wl_pointer::Event::Leave { .. } => p.actual = None,
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for Estado {
    fn event(
        est: &mut Self,
        _: &WlKeyboard,
        ev: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let t = &mut est.teclado;
        match ev {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                t.mapa = teclado::Teclado::desde_fd(fd, size as usize).ok();
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                if let Some(m) = t.mapa.as_mut() {
                    m.modificadores(mods_depressed, mods_latched, mods_locked, group);
                }
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => t.ritmo = Some((rate, delay)),
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(estado),
                ..
            } => {
                let Some(m) = t.mapa.as_ref() else { return };
                let apretada = estado == KeyState::Pressed;
                let simbolo = m.simbolo(key);
                let texto = teclado::Teclado::a_caracter(simbolo);
                if apretada {
                    let ahora = Instant::now();
                    t.retenida = m.repite(key).then_some((key, ahora, ahora));
                } else if t.retenida.is_some_and(|(k, _, _)| k == key) {
                    t.retenida = None;
                }
                t.cola.push_back(Tecla {
                    codigo: key,
                    apretada,
                    simbolo,
                    texto,
                    repeticion: false,
                });
            }
            // Si el foco pasa a otra ventana, no se queda una tecla trabada.
            wl_keyboard::Event::Leave { .. } => t.retenida = None,
            _ => {}
        }
    }
}

macro_rules! sin_eventos {
    ($($t:ty),*) => { $(impl Dispatch<$t, ()> for Estado {
        fn event(_: &mut Self, _: &$t, _: <$t as wayland_client::Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
    })* };
}
sin_eventos!(
    wayland_client::protocol::wl_region::WlRegion,
    WlCompositor,
    WlSurface,
    WlShm,
    WlShmPool,
    WlBuffer
);

/// Una conexión con el compositor y los globales que anunció. Se usa por referencia compartida (`&Conn`): el estado interno se protege con `RefCell`.
pub struct Conn {
    pub c: Connection,
    pub globales: Vec<Global>,
    pub(crate) qh: QueueHandle<Estado>,
    lista: GlobalList,
    pub(crate) asiento: Option<WlSeat>,
    cola: RefCell<EventQueue<Estado>>,
    estado: RefCell<Estado>,
    pub(crate) gestor_salidas: Option<pantallas::Gestor>,
}

impl Conn {
    pub fn abrir() -> R<Conn> {
        let c = Connection::connect_to_env()
            .map_err(|x| format!("No se pudo conectar con el compositor (Wayland): {x}"))?;
        let (lista, cola) = registry_queue_init::<Estado>(&c)
            .map_err(|x| format!("No se pudo leer el registro de Wayland: {x}"))?;
        let qh = cola.handle();
        let mut globales: Vec<Global> = lista.contents().with_list(|l| {
            l.iter()
                .map(|g| Global {
                    interfaz: g.interface.clone(),
                    version: g.version,
                })
                .collect()
        });
        globales.sort_by(|a, b| a.interfaz.cmp(&b.interfaz));
        let gestor_salidas = lista.bind::<pantallas::Gestor, _, _>(&qh, 1..=4, ()).ok();
        // Las salidas y el asiento (teclado) que ya existen; los monitores que aparezcan después los toma el registro.
        let mut estado = Estado::default();
        lista.contents().with_list(|l| {
            for g in l.iter().filter(|g| g.interface == "wl_output") {
                let obj =
                    lista
                        .registry()
                        .bind::<WlOutput, _, _>(g.name, g.version.min(4), &qh, ());
                estado.salidas_wl.push(SalidaWl {
                    obj,
                    nombre: String::new(),
                    global: g.name,
                });
            }
        });
        let asiento = lista.bind::<WlSeat, _, _>(&qh, 1..=7, ()).ok();
        let conn = Conn {
            c,
            globales,
            qh,
            lista,
            asiento,
            cola: RefCell::new(cola),
            estado: RefCell::new(estado),
            gestor_salidas,
        };
        conn.ronda()?;
        if conn.gestor_salidas.is_some() {
            pantallas::esperar_estado(&conn)?;
        }
        Ok(conn)
    }

    /// Versión del global `interfaz`, si el compositor lo ofrece.
    pub fn version(&self, interfaz: &str) -> Option<u32> {
        version_de(&self.globales, interfaz)
    }

    /// Atiende los eventos pendientes y espera a que el compositor responda a todo lo enviado.
    pub(crate) fn ronda(&self) -> R<()> {
        let mut cola = self.cola.borrow_mut();
        let mut estado = self.estado.borrow_mut();
        cola.roundtrip(&mut estado).map(|_| ()).map_err(e)
    }

    pub(crate) fn lista(&self) -> &GlobalList {
        &self.lista
    }

    /// Espera hasta `plazo` a que llegue algo del compositor y atiende lo que haya. Devuelve cuántos eventos se atendieron.
    pub(crate) fn esperar_con_plazo(&self, plazo: Duration) -> R<usize> {
        let mut cola = self.cola.borrow_mut();
        let mut estado = self.estado.borrow_mut();
        let mut atendidos = cola.dispatch_pending(&mut estado).map_err(e)?;
        sin_bloqueo(cola.flush())?;
        if atendidos == 0 {
            if let Some(guardia) = self.c.prepare_read() {
                let mut pf = libc::pollfd {
                    fd: std::os::fd::AsRawFd::as_raw_fd(&guardia.connection_fd()),
                    events: libc::POLLIN,
                    revents: 0,
                };
                // SAFETY: `pf` es un `pollfd` válido que vive durante la llamada y se pasa 1 como cantidad; el descriptor es de la conexión abierta.
                let listo = unsafe {
                    libc::poll(&mut pf, 1, plazo.as_millis().min(i32::MAX as u128) as i32)
                } > 0;
                if listo {
                    sin_bloqueo(guardia.read().map(|_| ()))?;
                } else {
                    drop(guardia);
                }
            }
            atendidos = cola.dispatch_pending(&mut estado).map_err(e)?;
        }
        Ok(atendidos)
    }

    /// Envía al compositor lo que está en cola.
    pub(crate) fn flush(&self) -> R<()> {
        sin_bloqueo(self.cola.borrow_mut().flush())
    }

    /// Espera al menos un evento nuevo (y atiende lo que llegue).
    pub(crate) fn esperar_evento(&self) -> R<()> {
        let mut cola = self.cola.borrow_mut();
        let mut estado = self.estado.borrow_mut();
        cola.blocking_dispatch(&mut estado).map(|_| ()).map_err(e)
    }

    pub(crate) fn estado(&self) -> RefMut<'_, Estado> {
        self.estado.borrow_mut()
    }
}

pub fn version_de(globales: &[Global], interfaz: &str) -> Option<u32> {
    globales
        .iter()
        .find(|g| g.interfaz == interfaz)
        .map(|g| g.version)
}

/// Globales que SOLH necesita del compositor (decisión 1 del diseño) y para qué sirve cada uno.
pub const NECESARIOS: &[(&str, &str)] = &[
    ("zwlr_output_manager_v1", "pantallas y monitores"),
    ("zwlr_output_power_manager_v1", "apagado de pantalla"),
    ("zwlr_screencopy_manager_v1", "capturas"),
    ("ext_idle_notifier_v1", "bloqueo por inactividad"),
    (
        "zwlr_foreign_toplevel_manager_v1",
        "activar y minimizar ventanas",
    ),
    ("ext_foreign_toplevel_list_v1", "listar ventanas"),
    ("zwlr_data_control_manager_v1", "portapapeles"),
    ("zwlr_layer_shell_v1", "splash y selección de región"),
    ("ext_session_lock_manager_v1", "acceso y bloqueo"),
    ("wl_shm", "dibujar en superficies"),
    ("wl_seat", "teclado y ratón"),
];

/// Los de `NECESARIOS` que faltan en `globales`.
pub fn faltantes(globales: &[Global]) -> Vec<&'static str> {
    NECESARIOS
        .iter()
        .filter(|(i, _)| version_de(globales, i).is_none())
        .map(|(i, _)| *i)
        .collect()
}

