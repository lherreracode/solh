//! Portapapeles con `wlr-data-control`: leer lo que hay copiado, enterarse de los cambios y volverse dueño de la selección para pegar un texto. Es el gemelo de lo que `solhd`
//! hacía con XFixes. Solo texto. Un cliente de Wayland normal no puede mirar el portapapeles sin tener el foco; `data-control` es el protocolo pensado para gestores de portapapeles.
//!
//! Una selección propia (`servir`) vive mientras viva su `Conn`: quien la pone tiene que usar una conexión que siga abierta (`solhd` le da un hilo).
use crate::{e, Conn, R};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::time::{Duration, Instant};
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

/// La marca con la que los gestores de contraseñas avisan que lo copiado no debe guardarse en ningún historial.
pub const MARCA_DE_CONTRASENA: &str = "x-kde-passwordManagerHint";
/// Tipos de texto que se piden y se ofrecen, de más a menos preferido.
const TIPOS_DE_TEXTO: [&str; 5] = [
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "STRING",
    "TEXT",
];

#[derive(Default)]
pub struct Datos {
    gestor: Option<ZwlrDataControlManagerV1>,
    dispositivo: Option<ZwlrDataControlDeviceV1>,
    /// Tipos que ofrece cada oferta (por id de objeto).
    tipos: HashMap<u32, Vec<String>>,
    ofertas: HashMap<u32, ZwlrDataControlOfferV1>,
    /// Cambios de la selección del portapapeles todavía sin atender: el id de la oferta nueva, o `None` si quedó vacía.
    cambios: VecDeque<Option<u32>>,
    /// Lo que se está sirviendo y si ya lo reemplazó otra aplicación.
    texto: Vec<u8>,
    cancelada: bool,
}

impl Dispatch<ZwlrDataControlManagerV1, ()> for crate::Estado {
    fn event(
        _: &mut Self,
        _: &ZwlrDataControlManagerV1,
        _: <ZwlrDataControlManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrDataControlDeviceV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        _: &ZwlrDataControlDeviceV1,
        ev: zwlr_data_control_device_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let d = &mut est.portapapeles;
        match ev {
            zwlr_data_control_device_v1::Event::DataOffer { id } => {
                let n = id.id().protocol_id();
                d.tipos.insert(n, Vec::new());
                d.ofertas.insert(n, id);
            }
            zwlr_data_control_device_v1::Event::Selection { id } => {
                d.cambios.push_back(id.map(|o| o.id().protocol_id()))
            }
            _ => {}
        }
    }
    event_created_child!(crate::Estado, ZwlrDataControlDeviceV1, [
        zwlr_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ZwlrDataControlOfferV1, ()),
    ]);
}

impl Dispatch<ZwlrDataControlOfferV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        o: &ZwlrDataControlOfferV1,
        ev: zwlr_data_control_offer_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_data_control_offer_v1::Event::Offer { mime_type } = ev {
            est.portapapeles
                .tipos
                .entry(o.id().protocol_id())
                .or_default()
                .push(mime_type);
        }
    }
}

impl Dispatch<ZwlrDataControlSourceV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        _: &ZwlrDataControlSourceV1,
        ev: zwlr_data_control_source_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match ev {
            zwlr_data_control_source_v1::Event::Send { mime_type, fd }
                if TIPOS_DE_TEXTO.contains(&mime_type.as_str()) =>
            {
                // El que pega espera la lectura: se escribe en este mismo momento (un texto de hasta 100 000 bytes cabe en el tubo o se corta si el lector se va).
                let _ = std::fs::File::from(fd).write_all(&est.portapapeles.texto);
            }
            zwlr_data_control_source_v1::Event::Cancelled => est.portapapeles.cancelada = true,
            _ => {}
        }
    }
}

/// Lo que hay en el portapapeles.
#[derive(Clone, Debug, PartialEq)]
pub enum Lectura {
    /// Un texto.
    Texto(String),
    /// Nada: la aplicación que lo copiaba se cerró.
    Vacio,
    /// Algo que no se debe registrar: no es texto o es de un gestor de contraseñas.
    Ignorar,
}

/// Se suscribe al portapapeles la primera vez.
fn preparar(c: &Conn) -> R<()> {
    if c.estado().portapapeles.gestor.is_none() {
        let g: ZwlrDataControlManagerV1 = c.lista().bind(&c.qh, 1..=2, ()).map_err(|_| {
            "El compositor no ofrece wlr-data-control (no hay portapapeles que vigilar)."
                .to_string()
        })?;
        let asiento = c
            .asiento
            .clone()
            .ok_or("No hay asiento (teclado ni ratón).")?;
        let d = g.get_data_device(&asiento, &c.qh, ());
        let mut est = c.estado();
        est.portapapeles.gestor = Some(g);
        est.portapapeles.dispositivo = Some(d);
        drop(est);
        c.ronda()?;
    }
    c.ronda()
}

/// El primer tipo de texto de `tipos`, por orden de preferencia.
pub fn tipo_de_texto(tipos: &[String]) -> Option<&'static str> {
    TIPOS_DE_TEXTO
        .into_iter()
        .find(|t| tipos.iter().any(|x| x == t))
}

/// Qué hacer con una oferta según los tipos que anuncia, sin leerla.
pub fn clasificar(tipos: &[String]) -> Option<&'static str> {
    if tipos.iter().any(|t| t == MARCA_DE_CONTRASENA) {
        None
    } else {
        tipo_de_texto(tipos)
    }
}

/// Lee `oferta` como texto (como mucho `maximo + 1` bytes: quien llama descarta lo que pasa del tope) esperando hasta `plazo`.
fn leer_oferta(
    c: &Conn,
    oferta: &ZwlrDataControlOfferV1,
    tipo: &str,
    maximo: usize,
    plazo: Duration,
) -> R<String> {
    let (lector, escritor) = std::io::pipe().map_err(e)?;
    oferta.receive(tipo.to_string(), escritor.as_fd());
    drop(escritor);
    c.flush()?;
    let limite = Instant::now() + plazo;
    let mut datos = Vec::new();
    let mut lector = lector;
    let fd = std::os::fd::AsRawFd::as_raw_fd(&lector);
    let mut buf = [0u8; 8192];
    loop {
        let falta = limite.saturating_duration_since(Instant::now());
        if falta.is_zero() {
            return Err("La aplicación no entregó el texto a tiempo.".into());
        }
        let mut pf = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `pf` es un `pollfd` válido que vive durante la llamada y se pasa 1 como cantidad; `fd` es de `lector`, que sigue abierto.
        if unsafe { libc::poll(&mut pf, 1, falta.as_millis().min(i32::MAX as u128) as i32) } <= 0 {
            continue;
        }
        match lector.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                datos.extend_from_slice(&buf[..n]);
                if datos.len() > maximo {
                    break;
                }
            }
            Err(x) if x.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(x) => return Err(x.to_string()),
        }
    }
    String::from_utf8(datos).map_err(|_| "El portapapeles no tiene texto UTF-8.".to_string())
}

fn leer_cambio(c: &Conn, id: Option<u32>, maximo: usize) -> R<Lectura> {
    let Some(id) = id else {
        return Ok(Lectura::Vacio);
    };
    let (oferta, tipos) = {
        let est = c.estado();
        let Some(o) = est.portapapeles.ofertas.get(&id).cloned() else {
            return Ok(Lectura::Ignorar);
        };
        (
            o,
            est.portapapeles.tipos.get(&id).cloned().unwrap_or_default(),
        )
    };
    let Some(tipo) = clasificar(&tipos) else {
        return Ok(Lectura::Ignorar);
    };
    Ok(Lectura::Texto(leer_oferta(
        c,
        &oferta,
        tipo,
        maximo,
        Duration::from_secs(2),
    )?))
}

/// Lo que hay copiado ahora (texto de hasta `maximo` bytes más uno).
pub fn leer_actual(c: &Conn, maximo: usize) -> R<Lectura> {
    preparar(c)?;
    // El compositor manda la selección vigente al crear el dispositivo: es el último cambio pendiente.
    let ultimo = {
        let mut est = c.estado();
        let u = est.portapapeles.cambios.back().copied();
        est.portapapeles.cambios.clear();
        u
    };
    match ultimo {
        Some(id) => leer_cambio(c, id, maximo),
        None => Ok(Lectura::Vacio),
    }
}

/// Avisa de cada cambio del portapapeles (con el texto ya leído) hasta que falle la conexión. `f` decide qué hacer con cada uno.
pub fn vigilar(c: &Conn, maximo: usize, mut f: impl FnMut(Lectura)) -> R<()> {
    preparar(c)?;
    c.estado().portapapeles.cambios.clear();
    // Lo que ya estaba copiado al empezar también cuenta.
    c.ronda()?;
    loop {
        let cambios: Vec<Option<u32>> = c.estado().portapapeles.cambios.drain(..).collect();
        // Una copia suele emitir varios avisos seguidos: se atiende solo el último.
        if let Some(id) = cambios.last().copied() {
            match leer_cambio(c, id, maximo) {
                Ok(l) => f(l),
                Err(_) => f(Lectura::Ignorar),
            }
        }
        c.esperar_con_plazo(Duration::from_secs(1))?;
    }
}

/// Se vuelve dueño del portapapeles con `texto` y lo sirve hasta que otra aplicación tome la selección. `listo` se llama cuando la selección ya es nuestra, para que pegar funcione
/// enseguida. Con `como_gestor_de_contrasenas` el texto lleva la marca que lo excluye de los historiales.
pub fn servir(
    c: &Conn,
    texto: &str,
    como_gestor_de_contrasenas: bool,
    listo: impl FnOnce(),
) -> R<()> {
    preparar(c)?;
    let (gestor, dispositivo) = {
        let mut est = c.estado();
        est.portapapeles.texto = texto.as_bytes().to_vec();
        est.portapapeles.cancelada = false;
        (
            est.portapapeles.gestor.clone().ok_or("Sin portapapeles.")?,
            est.portapapeles
                .dispositivo
                .clone()
                .ok_or("Sin portapapeles.")?,
        )
    };
    let fuente = gestor.create_data_source(&c.qh, ());
    for t in TIPOS_DE_TEXTO {
        fuente.offer(t.to_string());
    }
    if como_gestor_de_contrasenas {
        fuente.offer(MARCA_DE_CONTRASENA.to_string());
    }
    dispositivo.set_selection(Some(&fuente));
    c.flush()?;
    c.ronda()?;
    listo();
    while !c.estado().portapapeles.cancelada {
        c.esperar_con_plazo(Duration::from_secs(1))?;
    }
    fuente.destroy();
    c.flush()
}

