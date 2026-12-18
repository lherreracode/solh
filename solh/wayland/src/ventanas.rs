//! Ventanas de otras aplicaciones (programas sueltos): listarlas, saber cuál tiene el foco, traerla al frente y minimizarla, con `wlr-foreign-toplevel-management`.
//! El identificador de cada ventana (`Ventana::id`) es el del protocolo: vale mientras viva **esta conexión**, así que quien necesite pedir
//! cosas sobre una ventana tiene que usar la misma `Conn` (solhd guarda una compartida).
use crate::{e, Conn, R};
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{
    self, ZwlrForeignToplevelHandleV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{
    self, ZwlrForeignToplevelManagerV1,
};

/// Estados de `zwlr_foreign_toplevel_handle_v1.state`.
const MAXIMIZADA: u32 = 0;
const MINIMIZADA: u32 = 1;
const ACTIVADA: u32 = 2;
const PANTALLA_COMPLETA: u32 = 3;

struct VentanaWl {
    obj: ZwlrForeignToplevelHandleV1,
    app_id: String,
    titulo: String,
    estados: Vec<u32>,
}

#[derive(Default)]
pub struct Datos {
    gestor: Option<ZwlrForeignToplevelManagerV1>,
    ventanas: Vec<VentanaWl>,
}

fn id_de(o: &ZwlrForeignToplevelHandleV1) -> u32 {
    o.id().protocol_id()
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        ev: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = ev {
            est.ventanas.ventanas.push(VentanaWl {
                obj: toplevel,
                app_id: String::new(),
                titulo: String::new(),
                estados: vec![],
            });
        }
    }
    event_created_child!(crate::Estado, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        h: &ZwlrForeignToplevelHandleV1,
        ev: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Event as E;
        let id = id_de(h);
        if let E::Closed = ev {
            est.ventanas.ventanas.retain(|v| id_de(&v.obj) != id);
            return;
        }
        let Some(v) = est
            .ventanas
            .ventanas
            .iter_mut()
            .find(|v| id_de(&v.obj) == id)
        else {
            return;
        };
        match ev {
            E::Title { title } => v.titulo = title,
            E::AppId { app_id } => v.app_id = app_id,
            E::State { state } => {
                v.estados = state
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
                    .collect()
            }
            _ => {}
        }
    }
}

/// Una ventana de otra aplicación.
#[derive(Clone, Debug, PartialEq)]
pub struct Ventana {
    pub id: u32,
    /// El identificador de la aplicación (`app_id`, p. ej. `org.gnome.Calculator`).
    pub app_id: String,
    pub titulo: String,
    pub minimizada: bool,
    pub activa: bool,
    /// Maximizada o a pantalla completa: ocupa toda su salida, así que su rectángulo es el de la salida.
    pub ocupa_la_salida: bool,
}

/// Se suscribe a las ventanas la primera vez y espera a que el compositor describa las que ya existen.
fn preparar(c: &Conn) -> R<()> {
    if c.estado().ventanas.gestor.is_none() {
        let g: ZwlrForeignToplevelManagerV1 = c
            .lista()
            .bind(&c.qh, 1..=3, ())
            .map_err(|_| "El compositor no ofrece wlr-foreign-toplevel-management.".to_string())?;
        c.estado().ventanas.gestor = Some(g);
        c.ronda()?;
    }
    c.ronda()
}

/// Las ventanas abiertas, en el orden en que las anunció el compositor.
pub fn listar(c: &Conn) -> R<Vec<Ventana>> {
    preparar(c)?;
    let est = c.estado();
    Ok(est
        .ventanas
        .ventanas
        .iter()
        .map(|v| Ventana {
            id: id_de(&v.obj),
            app_id: v.app_id.clone(),
            titulo: v.titulo.clone(),
            minimizada: v.estados.contains(&MINIMIZADA),
            activa: v.estados.contains(&ACTIVADA),
            ocupa_la_salida: v.estados.contains(&MAXIMIZADA)
                || v.estados.contains(&PANTALLA_COMPLETA),
        })
        .collect())
}

/// La ventana con el foco, si hay.
pub fn activa(c: &Conn) -> Option<u32> {
    listar(c).ok()?.into_iter().find(|v| v.activa).map(|v| v.id)
}

/// ¿`texto` coincide con `patron`? `*` vale por cualquier cantidad de caracteres y `?` por uno; lo demás, literal y sin distinguir mayúsculas. Es lo que usan las reglas de
/// ventana de labwc, para que la búsqueda de una aplicación use el mismo criterio que su regla (p. ej. `ar.com.solh.*`).
pub fn coincide(patron: &str, texto: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (
        patron.to_lowercase().chars().collect(),
        texto.to_lowercase().chars().collect(),
    );
    let (mut i, mut j, mut estrella, mut desde) = (0, 0, None, 0);
    while j < t.len() {
        if i < p.len() && (p[i] == '?' || p[i] == t[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            estrella = Some(i);
            desde = j;
            i += 1;
        } else if let Some(s) = estrella {
            i = s + 1;
            desde += 1;
            j = desde;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == '*' {
        i += 1;
    }
    i == p.len()
}

/// La primera ventana cuyo `app_id` coincide con `patron` (ver [`coincide`]).
pub fn buscar_por_app_id(c: &Conn, patron: &str) -> Option<Ventana> {
    listar(c)
        .ok()?
        .into_iter()
        .find(|v| coincide(patron, &v.app_id))
}

fn con_ventana<T>(c: &Conn, id: u32, f: impl FnOnce(&ZwlrForeignToplevelHandleV1) -> T) -> R<T> {
    let est = c.estado();
    let v = est
        .ventanas
        .ventanas
        .iter()
        .find(|v| id_de(&v.obj) == id)
        .ok_or("Esa ventana ya no existe.")?;
    Ok(f(&v.obj))
}

/// Trae la ventana al frente con el foco (si estaba minimizada, la restaura).
pub fn activar(c: &Conn, id: u32) -> R<()> {
    preparar(c)?;
    let asiento = c
        .asiento
        .clone()
        .ok_or("No hay asiento (teclado ni ratón).")?;
    con_ventana(c, id, |h| {
        h.unset_minimized();
        h.activate(&asiento);
    })?;
    c.flush()?;
    c.ronda().map_err(e)
}

/// Minimiza la ventana.
pub fn minimizar(c: &Conn, id: u32) -> R<()> {
    preparar(c)?;
    con_ventana(c, id, |h| h.set_minimized())?;
    c.flush()?;
    c.ronda().map_err(e)
}

