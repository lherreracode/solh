//! Superficies de `wlr-layer-shell`: una por salida, a pantalla completa y encima de todo. Las usan el splash de transición y la selección de región de las capturas.
//! Es la parte común: crear las superficies, atender su tamaño y pintarlas con un cuadro BGRX. Qué se dibuja lo decide quien llama.
use crate::shm::{Cuadro, Lienzo, Zona};
use crate::{Conn, R};
use std::time::Duration;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

struct Superficie {
    sup: WlSurface,
    capa: ZwlrLayerSurfaceV1,
    salida: u32,
    ancho: u32,
    alto: u32,
    configurada: bool,
    /// Lo que se ve (opaco), con buffers reutilizables; se rehace si cambia el tamaño.
    lienzo: Option<Lienzo>,
    /// Un cuadro transparente (para las superficies que solo reciben el ratón).
    transparente: Option<Cuadro>,
}

#[derive(Default)]
pub struct Datos {
    compositor: Option<WlCompositor>,
    shm: Option<WlShm>,
    gestor: Option<ZwlrLayerShellV1>,
    espacio: String,
    teclado: bool,
    aviso: Option<(u32, u32)>,
    superficies: Vec<Superficie>,
    para_pintar: Vec<usize>,
    cerradas: usize,
}

impl Dispatch<ZwlrLayerShellV1, ()> for crate::Estado {
    fn event(
        _: &mut Self,
        _: &ZwlrLayerShellV1,
        _: <ZwlrLayerShellV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, usize> for crate::Estado {
    fn event(
        est: &mut Self,
        s: &ZwlrLayerSurfaceV1,
        ev: zwlr_layer_surface_v1::Event,
        indice: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                s.ack_configure(serial);
                if let Some(sup) = est.capa.superficies.get_mut(*indice) {
                    let cambio = !sup.configurada || (sup.ancho, sup.alto) != (width, height);
                    (sup.ancho, sup.alto, sup.configurada) = (width, height, true);
                    if cambio && !est.capa.para_pintar.contains(indice) {
                        est.capa.para_pintar.push(*indice);
                    }
                }
            }
            zwlr_layer_surface_v1::Event::Closed => est.capa.cerradas += 1,
            _ => {}
        }
    }
}

/// Una salida cubierta y su tamaño.
#[derive(Clone, Debug, PartialEq)]
pub struct InfoSalida {
    pub indice: usize,
    pub nombre: String,
    pub ancho: u32,
    pub alto: u32,
}

/// Las superficies de capa de una conexión. No guarda nada propio: el estado vive en la conexión.
pub struct Capa(());

impl Capa {
    /// Cubre todas las salidas con una superficie encima de todo. `espacio` es el nombre del uso (`solh-splash`…); con `teclado` la superficie recibe el teclado en exclusiva.
    pub fn mostrar(c: &Conn, espacio: &str, teclado: bool) -> R<Capa> {
        Self::crear(c, espacio, teclado, None)
    }

    /// Muestra un aviso centrado abajo, sin reservar espacio ni recibir entrada.
    pub fn aviso(c: &Conn, espacio: &str, ancho: u32, alto: u32) -> R<Capa> {
        Self::crear(c, espacio, false, Some((ancho, alto)))
    }

    fn crear(c: &Conn, espacio: &str, teclado: bool, aviso: Option<(u32, u32)>) -> R<Capa> {
        let gestor: ZwlrLayerShellV1 = c
            .lista()
            .bind(&c.qh, 1..=4, ())
            .map_err(|_| "El compositor no ofrece wlr-layer-shell.".to_string())?;
        let compositor: WlCompositor = c
            .lista()
            .bind(&c.qh, 1..=4, ())
            .map_err(|_| "El compositor no ofrece wl_compositor.".to_string())?;
        let shm: WlShm = c
            .lista()
            .bind(&c.qh, 1..=1, ())
            .map_err(|_| "El compositor no ofrece wl_shm.".to_string())?;
        c.ronda()?;
        c.estado().capa = Datos {
            compositor: Some(compositor),
            shm: Some(shm),
            gestor: Some(gestor),
            espacio: espacio.to_string(),
            teclado,
            aviso,
            ..Datos::default()
        };
        let capa = Capa(());
        capa.cubrir_salidas(c)?;
        c.ronda()?;
        Ok(capa)
    }

    fn cubrir_salidas(&self, c: &Conn) -> R<()> {
        let mut est = c.estado();
        let (Some(compositor), Some(gestor)) =
            (est.capa.compositor.clone(), est.capa.gestor.clone())
        else {
            return Ok(());
        };
        let nuevas: Vec<(u32, WlOutput)> = est
            .salidas_wl
            .iter()
            .filter(|s| !est.capa.superficies.iter().any(|b| b.salida == s.global))
            .map(|s| (s.global, s.obj.clone()))
            .collect();
        for (global, salida) in nuevas {
            let indice = est.capa.superficies.len();
            let sup = compositor.create_surface(&c.qh, ());
            let capa = gestor.get_layer_surface(
                &sup,
                Some(&salida),
                Layer::Overlay,
                est.capa.espacio.clone(),
                &c.qh,
                indice,
            );
            if let Some((ancho, alto)) = est.capa.aviso {
                capa.set_anchor(Anchor::Bottom);
                capa.set_size(ancho, alto);
                capa.set_margin(0, 0, 48, 0);
                let sin_entrada = compositor.create_region(&c.qh, ());
                sup.set_input_region(Some(&sin_entrada));
                sin_entrada.destroy();
            } else {
                capa.set_anchor(Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right);
                capa.set_size(0, 0);
                capa.set_exclusive_zone(-1);
            }
            capa.set_keyboard_interactivity(if est.capa.teclado {
                KeyboardInteractivity::Exclusive
            } else {
                KeyboardInteractivity::None
            });
            sup.commit();
            est.capa.superficies.push(Superficie {
                sup,
                capa,
                salida: global,
                ancho: 0,
                alto: 0,
                configurada: false,
                lienzo: None,
                transparente: None,
            });
        }
        Ok(())
    }

    fn info(est: &crate::Estado, i: usize) -> Option<InfoSalida> {
        let s = est.capa.superficies.get(i).filter(|s| s.configurada)?;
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

    /// Las salidas ya configuradas.
    pub fn salidas(&self, c: &Conn) -> Vec<InfoSalida> {
        let est = c.estado();
        (0..est.capa.superficies.len())
            .filter_map(|i| Self::info(&est, i))
            .collect()
    }

    /// Atiende al compositor hasta `plazo` y devuelve las salidas que hay que (re)dibujar: las recién configuradas y las que cambiaron de tamaño.
    pub fn eventos(&self, c: &Conn, plazo: Duration) -> R<Vec<InfoSalida>> {
        c.esperar_con_plazo(plazo)?;
        self.cubrir_salidas(c)?;
        c.flush()?;
        let mut est = c.estado();
        let pendientes: Vec<usize> = std::mem::take(&mut est.capa.para_pintar);
        Ok(pendientes
            .into_iter()
            .filter_map(|i| Self::info(&est, i))
            .collect())
    }

    /// ¿El compositor cerró alguna superficie (por ejemplo, porque se quitó el monitor)?
    pub fn hubo_cierres(&self, c: &Conn) -> bool {
        c.estado().capa.cerradas > 0
    }

    /// Lo que hizo el puntero desde la última vez sobre las superficies de esta capa: (índice de la salida, qué pasó).
    pub(crate) fn punteros(&self, c: &Conn) -> Vec<(usize, crate::MovimientoPuntero)> {
        let mut est = c.estado();
        let cola: Vec<(u32, crate::MovimientoPuntero)> = est.puntero.cola.drain(..).collect();
        cola.into_iter()
            .filter_map(|(id, m)| {
                let i = est
                    .capa
                    .superficies
                    .iter()
                    .position(|s| wayland_client::Proxy::id(&s.sup).protocol_id() == id)?;
                Some((i, m))
            })
            .collect()
    }

    /// Dibuja una salida con un cuadro BGRX de `ancho * alto * 4` bytes (opaco).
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

    /// Cambia solo una zona de lo que se ve (`datos`: `ancho * alto * 4` bytes BGRX de la zona). Es lo que conviene para una animación chica (la barra del splash).
    pub fn pintar_zona(&self, c: &Conn, indice: usize, zona: Zona, datos: &[u8]) -> R<()> {
        self.con_lienzo(c, indice, |l| {
            l.zona(zona, datos);
            Ok(())
        })
    }

    /// Cambia el lienzo de una salida y lo muestra (si el compositor tiene ocupados todos los buffers, sale en la próxima llamada).
    fn con_lienzo(&self, c: &Conn, indice: usize, f: impl FnOnce(&mut Lienzo) -> R<()>) -> R<()> {
        let mut est = c.estado();
        let shm = est.capa.shm.clone().ok_or("No hay superficies de capa.")?;
        let s = est
            .capa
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
        let Some(shm) = est.capa.shm.clone() else {
            return Ok(());
        };
        for s in est.capa.superficies.iter_mut() {
            if let Some(l) = s.lienzo.as_mut() {
                l.presentar(&shm, &c.qh, &s.sup)?;
            }
        }
        drop(est);
        c.flush()
    }

    /// Un cuadro completamente transparente (para una superficie que solo sirve para recibir el ratón).
    pub fn pintar_transparente(&self, c: &Conn, indice: usize) -> R<()> {
        let mut est = c.estado();
        let shm = est.capa.shm.clone().ok_or("No hay superficies de capa.")?;
        let s = est
            .capa
            .superficies
            .get_mut(indice)
            .filter(|s| s.configurada)
            .ok_or("Esa salida todavía no está configurada.")?;
        let cuadro = Cuadro::nuevo(&shm, &c.qh, s.ancho, s.alto, Format::Argb8888)?;
        s.sup.attach(Some(&cuadro.buffer), 0, 0);
        s.sup.damage_buffer(0, 0, s.ancho as i32, s.alto as i32);
        s.sup.commit();
        if let Some(viejo) = s.transparente.replace(cuadro) {
            viejo.buffer.destroy();
        }
        drop(est);
        c.flush()
    }

    /// Quita las superficies.
    pub fn cerrar(self, c: &Conn) -> R<()> {
        {
            let mut est = c.estado();
            for s in est.capa.superficies.drain(..) {
                s.capa.destroy();
                s.sup.destroy();
                if let Some(l) = s.lienzo {
                    l.destruir();
                }
                if let Some(t) = s.transparente {
                    t.buffer.destroy();
                }
            }
        }
        c.ronda()
    }
}
