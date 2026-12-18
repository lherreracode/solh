//! Bloqueo de sesión con `ext-session-lock-v1`.
//!
//! Por qué cumple «no se puede esquivar»: mientras la sesión está bloqueada el compositor **solo** dibuja las superficies del cliente que pidió el bloqueo y solo a él le
//! da el teclado y el ratón; si ese cliente muere sin desbloquear, el compositor mantiene la sesión bloqueada (pantalla sólida) hasta que otro cliente la retome.
//! Comprobado con labwc 0.8.3 (`openspec/changes/migrar-sesion-a-wayland/medicion-wayland.md`, 1.8).
//!
//! Uso: [`Bloqueo::iniciar`] pide el bloqueo y espera la confirmación; después se alterna [`Bloqueo::eventos`] (teclas y salidas que hay que dibujar) con [`Bloqueo::pintar`]
//! (un cuadro BGRX por salida) hasta [`Bloqueo::desbloquear`]. Qué se dibuja y qué se hace con cada tecla es de quien llama (`solh-sesion`).
use crate::shm::{Lienzo, Zona};
use crate::{Conn, Tecla, R};
use std::time::{Duration, Instant};
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_shm::WlShm;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_manager_v1::ExtSessionLockManagerV1;
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_surface_v1::{
    self, ExtSessionLockSurfaceV1,
};
use wayland_protocols::ext::session_lock::v1::client::ext_session_lock_v1::{
    self, ExtSessionLockV1,
};

struct Superficie {
    sup: WlSurface,
    bloqueo_sup: ExtSessionLockSurfaceV1,
    /// El global de la salida (`SalidaWl::global`), para saber a cuál cubre.
    salida: u32,
    ancho: u32,
    alto: u32,
    configurada: bool,
    lienzo: Option<Lienzo>,
}

#[derive(Default)]
pub struct Datos {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    bloqueo: Option<ExtSessionLockV1>,
    bloqueada: bool,
    terminada: bool,
    superficies: Vec<Superficie>,
    /// Superficies que hay que (re)dibujar: se configuraron o cambiaron de tamaño.
    para_pintar: Vec<usize>,
}

impl Dispatch<ExtSessionLockManagerV1, ()> for crate::Estado {
    fn event(
        _: &mut Self,
        _: &ExtSessionLockManagerV1,
        _: <ExtSessionLockManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ExtSessionLockV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        _: &ExtSessionLockV1,
        ev: ext_session_lock_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            ext_session_lock_v1::Event::Locked => est.bloqueo.bloqueada = true,
            ext_session_lock_v1::Event::Finished => est.bloqueo.terminada = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtSessionLockSurfaceV1, usize> for crate::Estado {
    fn event(
        est: &mut Self,
        s: &ExtSessionLockSurfaceV1,
        ev: ext_session_lock_surface_v1::Event,
        indice: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_session_lock_surface_v1::Event::Configure {
            serial,
            width,
            height,
        } = ev
        {
            s.ack_configure(serial);
            if let Some(sup) = est.bloqueo.superficies.get_mut(*indice) {
                let cambio = !sup.configurada || (sup.ancho, sup.alto) != (width, height);
                (sup.ancho, sup.alto, sup.configurada) = (width, height, true);
                if cambio && !est.bloqueo.para_pintar.contains(indice) {
                    est.bloqueo.para_pintar.push(*indice);
                }
            }
        }
    }
}

/// Una salida cubierta por el bloqueo y su tamaño.
#[derive(Clone, Debug, PartialEq)]
pub struct InfoSalida {
    /// Para `pintar`.
    pub indice: usize,
    /// Nombre de la salida (`HDMI-A-1`…), el mismo que usa `monitores`.
    pub nombre: String,
    pub ancho: u32,
    pub alto: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Evento {
    /// Una tecla apretada (con repeticiones si se mantiene); las soltadas no se informan.
    Tecla(Tecla),
    /// Hay que (re)dibujar esta salida: acaba de configurarse o cambió de tamaño.
    Pintar(InfoSalida),
}

/// Un bloqueo en curso. No guarda nada propio: el estado vive en la conexión.
pub struct Bloqueo(());

impl Bloqueo {
    /// Pide el bloqueo y espera a que el compositor lo conceda. Falla si lo niega (por ejemplo, porque ya hay otro cliente bloqueando) o no ofrece el protocolo.
    pub fn iniciar(c: &Conn) -> R<Bloqueo> {
        let gestor: ExtSessionLockManagerV1 = c.lista().bind(&c.qh, 1..=1, ()).map_err(|_| {
            "El compositor no ofrece ext-session-lock (no puede bloquear la sesión).".to_string()
        })?;
        let compositor: WlCompositor = c
            .lista()
            .bind(&c.qh, 1..=4, ())
            .map_err(|_| "El compositor no ofrece wl_compositor.".to_string())?;
        let shm: WlShm = c
            .lista()
            .bind(&c.qh, 1..=1, ())
            .map_err(|_| "El compositor no ofrece wl_shm.".to_string())?;
        c.ronda()?;
        {
            let mut est = c.estado();
            est.bloqueo = Datos {
                compositor: Some(compositor),
                shm: Some(shm),
                bloqueo: Some(gestor.lock(&c.qh, ())),
                ..Datos::default()
            };
        }
        let b = Bloqueo(());
        b.cubrir_salidas(c)?;
        for _ in 0..50 {
            c.ronda()?;
            let est = c.estado();
            if est.bloqueo.terminada {
                return Err(
                    "El compositor no concedió el bloqueo (¿ya hay otro cliente bloqueando?)."
                        .into(),
                );
            }
            if est.bloqueo.bloqueada {
                return Ok(b);
            }
        }
        Err("El compositor no confirmó el bloqueo.".into())
    }

    /// Crea una superficie de bloqueo para cada salida que todavía no tiene (las nuevas, si se conecta un monitor con la sesión bloqueada).
    fn cubrir_salidas(&self, c: &Conn) -> R<()> {
        let mut est = c.estado();
        let (Some(compositor), Some(bloqueo)) =
            (est.bloqueo.compositor.clone(), est.bloqueo.bloqueo.clone())
        else {
            return Ok(());
        };
        let nuevas: Vec<(u32, wayland_client::protocol::wl_output::WlOutput)> = est
            .salidas_wl
            .iter()
            .filter(|s| !est.bloqueo.superficies.iter().any(|b| b.salida == s.global))
            .map(|s| (s.global, s.obj.clone()))
            .collect();
        for (global, salida) in nuevas {
            let indice = est.bloqueo.superficies.len();
            let sup = compositor.create_surface(&c.qh, ());
            let bloqueo_sup = bloqueo.get_lock_surface(&sup, &salida, &c.qh, indice);
            est.bloqueo.superficies.push(Superficie {
                sup,
                bloqueo_sup,
                salida: global,
                ancho: 0,
                alto: 0,
                configurada: false,
                lienzo: None,
            });
        }
        Ok(())
    }

    fn info(est: &crate::Estado, i: usize) -> Option<InfoSalida> {
        let s = est.bloqueo.superficies.get(i).filter(|s| s.configurada)?;
        let nombre = est
            .salidas_wl
            .iter()
            .find(|o| o.global == s.salida)
            .map(|o| o.nombre.clone())
            .unwrap_or_default();
        Some(InfoSalida {
            indice: i,
            nombre,
            ancho: s.ancho,
            alto: s.alto,
        })
    }

    /// Las salidas ya configuradas (con su tamaño).
    pub fn salidas(&self, c: &Conn) -> Vec<InfoSalida> {
        let est = c.estado();
        (0..est.bloqueo.superficies.len())
            .filter_map(|i| Self::info(&est, i))
            .collect()
    }

    /// Atiende al compositor hasta `plazo` y devuelve lo que hay que hacer: las teclas apretadas y las salidas que hay que dibujar.
    pub fn eventos(&self, c: &Conn, plazo: Duration) -> R<Vec<Evento>> {
        c.esperar_con_plazo(plazo)?;
        self.cubrir_salidas(c)?;
        c.flush()?;
        let mut est = c.estado();
        est.teclado.repeticiones(Instant::now());
        let mut v: Vec<Evento> = est
            .teclado
            .cola
            .drain(..)
            .filter(|t| t.apretada)
            .map(Evento::Tecla)
            .collect();
        let pendientes: Vec<usize> = std::mem::take(&mut est.bloqueo.para_pintar);
        v.extend(
            pendientes
                .into_iter()
                .filter_map(|i| Self::info(&est, i))
                .map(Evento::Pintar),
        );
        if est.bloqueo.terminada {
            return Err("El compositor terminó el bloqueo.".into());
        }
        Ok(v)
    }

    /// Dibuja una salida: `bgrx` son `ancho * alto * 4` bytes (XRGB8888 en memoria: azul, verde, rojo, sin usar), el tamaño que informa `InfoSalida`.
    pub fn pintar(&self, c: &Conn, indice: usize, bgrx: &[u8]) -> R<()> {
        self.con_lienzo(c, indice, |l| {
            if bgrx.len() != l.ancho * l.alto * 4 {
                return Err(format!(
                    "El cuadro mide {} bytes y la salida pide {}.",
                    bgrx.len(),
                    l.ancho * l.alto * 4
                ));
            }
            l.todo(bgrx);
            Ok(())
        })
    }

    /// Cambia solo una zona de una salida (el campo de contraseña): `datos` son `ancho * alto * 4` bytes BGRX de la zona.
    pub fn pintar_zona(&self, c: &Conn, indice: usize, zona: Zona, datos: &[u8]) -> R<()> {
        self.con_lienzo(c, indice, |l| {
            l.zona(zona, datos);
            Ok(())
        })
    }

    fn con_lienzo(&self, c: &Conn, indice: usize, f: impl FnOnce(&mut Lienzo) -> R<()>) -> R<()> {
        let mut est = c.estado();
        let shm = est.bloqueo.shm.clone().ok_or("No hay bloqueo en curso.")?;
        let s = est
            .bloqueo
            .superficies
            .get_mut(indice)
            .filter(|s| s.configurada)
            .ok_or("Esa salida todavía no está configurada.")?;
        let (ancho, alto) = (s.ancho as usize, s.alto as usize);
        if s.lienzo
            .as_ref()
            .is_none_or(|l| (l.ancho, l.alto) != (ancho, alto))
        {
            if let Some(viejo) = s.lienzo.replace(Lienzo::nuevo(ancho, alto)) {
                viejo.destruir();
            }
        }
        let lienzo = s.lienzo.as_mut().expect("recién creado");
        f(lienzo)?;
        lienzo.presentar(&shm, &c.qh, &s.sup)?;
        drop(est);
        c.flush()
    }

    /// Muestra lo que haya quedado sin mostrar porque el compositor tenía los buffers ocupados.
    pub fn presentar_pendientes(&self, c: &Conn) -> R<()> {
        let mut est = c.estado();
        let Some(shm) = est.bloqueo.shm.clone() else {
            return Ok(());
        };
        for s in est.bloqueo.superficies.iter_mut() {
            if let Some(l) = s.lienzo.as_mut() {
                l.presentar(&shm, &c.qh, &s.sup)?;
            }
        }
        drop(est);
        c.flush()
    }

    /// Termina el bloqueo (la contraseña fue correcta). El compositor vuelve a mostrar el escritorio.
    pub fn desbloquear(self, c: &Conn) -> R<()> {
        {
            let mut est = c.estado();
            if let Some(b) = est.bloqueo.bloqueo.take() {
                b.unlock_and_destroy();
            }
            for s in est.bloqueo.superficies.drain(..) {
                s.bloqueo_sup.destroy();
                s.sup.destroy();
                if let Some(l) = s.lienzo {
                    l.destruir();
                }
            }
        }
        c.ronda()
    }
}

