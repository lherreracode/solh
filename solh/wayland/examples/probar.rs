//! Prueba a mano contra un compositor Wayland (labwc anidado o la sesión real).
//!   cargo run --release --example probar -- globals    lista los globales y cuáles de los que SOLH necesita faltan
//!   probar pantallas                                    las salidas como las devuelve la biblioteca (id estable de cada modo incluido)
//!   probar monitores                                    los monitores encendidos con posición, tamaño y cuál es el principal
//!   probar organizar [PRINCIPAL]                        los acomoda en una fila (la principal primero)
//!   probar organizar-en 'NOMBRE X Y;NOMBRE X Y' [PRINCIPAL]   aplica posiciones manuales (`;` separa las líneas)
//!   probar bloqueo SEGUNDOS                             bloquea con la biblioteca (`solh_wayland::bloqueo`), pinta cada salida y escribe las teclas que lleguen; desbloquea al final
//!   probar energia apagar|encender                     apaga o enciende todos los monitores (`wlr-output-power-management`) e informa cuántos lo aceptaron
//!   probar captura pantalla|rect X Y ANCHO ALTO|region|puntero ARCHIVO.png   capturas con la biblioteca (`solh_wayland::capturas`)
//!   probar marco ARCHIVO.png                           busca el marco de la ventana con el foco en una captura (`capturas::marco_de_ventana`)
//!   probar fijar SALIDA ID_DE_MODO [rotación]           cambia el modo (y la rotación) de una salida
//!   cargo run --release --example probar -- toplevels   lista las ventanas (app_id, título, estado) por los dos protocolos de ventanas
use solh_wayland::{faltantes, Conn, NECESARIOS};
use std::collections::HashMap;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{event_created_child, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_handle_v1::{
    self, ExtForeignToplevelHandleV1,
};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::ext_foreign_toplevel_list_v1::{
    self, ExtForeignToplevelListV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_handle_v1::{
    self, ZwlrForeignToplevelHandleV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::zwlr_foreign_toplevel_manager_v1::{
    self, ZwlrForeignToplevelManagerV1,
};

#[derive(Default, Debug)]
struct Ventana {
    app_id: String,
    titulo: String,
    estados: Vec<u32>,
    identificador: String,
    eventos: Vec<&'static str>,
}

#[derive(Default)]
struct Ventanas {
    wlr: HashMap<u32, Ventana>,
    ext: HashMap<u32, Ventana>,
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for Ventanas {
    fn event(
        e: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        ev: zwlr_foreign_toplevel_manager_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = ev {
            e.wlr.entry(toplevel.id().protocol_id()).or_default();
        }
    }
    event_created_child!(Ventanas, ZwlrForeignToplevelManagerV1, [
        zwlr_foreign_toplevel_manager_v1::EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for Ventanas {
    fn event(
        e: &mut Self,
        h: &ZwlrForeignToplevelHandleV1,
        ev: zwlr_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwlr_foreign_toplevel_handle_v1::Event as E;
        let v = e.wlr.entry(h.id().protocol_id()).or_default();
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
            E::OutputEnter { .. } => v.eventos.push("output_enter"),
            E::Parent { .. } => v.eventos.push("parent"),
            E::Done => v.eventos.push("done"),
            E::Closed => v.eventos.push("closed"),
            _ => v.eventos.push("otro"),
        }
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Ventanas {
    fn event(
        e: &mut Self,
        _: &ExtForeignToplevelListV1,
        ev: ext_foreign_toplevel_list_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = ev {
            e.ext.entry(toplevel.id().protocol_id()).or_default();
        }
    }
    event_created_child!(Ventanas, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Ventanas {
    fn event(
        e: &mut Self,
        h: &ExtForeignToplevelHandleV1,
        ev: ext_foreign_toplevel_handle_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_foreign_toplevel_handle_v1::Event as E;
        let v = e.ext.entry(h.id().protocol_id()).or_default();
        match ev {
            E::Title { title } => v.titulo = title,
            E::AppId { app_id } => v.app_id = app_id,
            E::Identifier { identifier } => v.identificador = identifier,
            E::Done => v.eventos.push("done"),
            E::Closed => v.eventos.push("closed"),
            _ => v.eventos.push("otro"),
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Ventanas {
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

fn bloqueo() {
    use solh_wayland::bloqueo::{Bloqueo, Evento};
    let segundos: u64 = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    let c = Conn::abrir().unwrap_or_else(|m| {
        eprintln!("{m}");
        std::process::exit(1)
    });
    let b = match Bloqueo::iniciar(&c) {
        Ok(b) => b,
        Err(m) => {
            println!("ERROR: {m}");
            std::process::exit(3)
        }
    };
    println!("bloqueado");
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(segundos);
    while std::time::Instant::now() < fin {
        for ev in b.eventos(&c, std::time::Duration::from_millis(50)).unwrap() {
            match ev {
                Evento::Pintar(s) => {
                    println!("pintar {} {}×{}", s.nombre, s.ancho, s.alto);
                    // Rojo oscuro (B, G, R, sin usar) en cada salida.
                    let cuadro: Vec<u8> =
                        [0x1a, 0x1a, 0x8b, 0].repeat(s.ancho as usize * s.alto as usize);
                    b.pintar(&c, s.indice, &cuadro).unwrap();
                }
                Evento::Tecla(t) => println!(
                    "tecla simbolo={:#x} texto={:?} repeticion={}",
                    t.simbolo, t.texto, t.repeticion
                ),
            }
        }
    }
    b.desbloquear(&c).unwrap();
    println!("desbloqueado");
}

fn pantallas_y_monitores(orden: &str) {
    use solh_wayland::{monitores, pantallas};
    let a: Vec<String> = std::env::args().collect();
    let c = Conn::abrir().unwrap_or_else(|m| {
        eprintln!("{m}");
        std::process::exit(1)
    });
    let informar = |r: Result<bool, String>| match r {
        Ok(cambio) => println!(
            "{}",
            if cambio {
                "acomodado"
            } else {
                "sin cambios (ya estaba así)"
            }
        ),
        Err(m) => {
            println!("ERROR: {m}");
            std::process::exit(3)
        }
    };
    match orden {
        "pantallas" => {
            for s in pantallas::salidas(&c).unwrap() {
                println!(
                    "{} encendida={} rotación={} mm={:?} edid={:?}",
                    s.nombre,
                    s.crtc != 0,
                    s.rotacion,
                    s.mm,
                    s.edid
                        .as_ref()
                        .map(|e| format!("{} {} {}", e.fabricante, e.modelo, e.serie))
                );
                for m in &s.modos {
                    println!(
                        "   modo id={} {}×{}@{} {}",
                        m.id,
                        m.ancho,
                        m.alto,
                        m.frecuencia_texto(),
                        if Some(m) == s.actual.as_ref() {
                            "(actual)"
                        } else {
                            ""
                        }
                    );
                }
            }
        }
        "monitores" => {
            let v = monitores::monitores(&c).unwrap();
            for m in &v {
                println!(
                    "{} x={} y={} {}×{}{}",
                    m.nombre,
                    m.x,
                    m.y,
                    m.ancho,
                    m.alto,
                    if m.primario { " PRINCIPAL" } else { "" }
                );
            }
            println!("escritorio: {:?}", monitores::escritorio(&v));
        }
        "organizar" => informar(monitores::organizar(&c, a.get(2).map(String::as_str))),
        "organizar-en" => informar(monitores::organizar_en(
            &c,
            a.get(3).map(String::as_str),
            Some(&a.get(2).cloned().unwrap_or_default().replace(';', "\n")),
        )),
        _ => {
            let id: u32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            match pantallas::fijar(
                &c,
                a.get(2).map(String::as_str).unwrap_or(""),
                id,
                a.get(4).map(String::as_str),
            ) {
                Ok(()) => println!("modo aplicado"),
                Err(m) => {
                    println!("ERROR: {m}");
                    std::process::exit(3)
                }
            }
        }
    }
}

fn toplevels() {
    let c = Connection::connect_to_env().expect("conexión");
    let (g, mut cola) = registry_queue_init::<Ventanas>(&c).expect("registro");
    let qh = cola.handle();
    let _wlr: ZwlrForeignToplevelManagerV1 = g
        .bind(&qh, 1..=3, ())
        .expect("zwlr_foreign_toplevel_manager_v1");
    let _ext: ExtForeignToplevelListV1 = g
        .bind(&qh, 1..=1, ())
        .expect("ext_foreign_toplevel_list_v1");
    let mut e = Ventanas::default();
    for _ in 0..4 {
        cola.roundtrip(&mut e).expect("ronda");
    }
    println!("== wlr-foreign-toplevel-management (estado 2 = activada; 0 = maximizada; 1 = minimizada; 3 = pantalla completa)");
    for v in e.wlr.values() {
        println!(
            "  app_id={:?} título={:?} estados={:?} eventos={:?}",
            v.app_id, v.titulo, v.estados, v.eventos
        );
    }
    println!("== ext-foreign-toplevel-list");
    for v in e.ext.values() {
        println!(
            "  app_id={:?} título={:?} identificador={:?}",
            v.app_id, v.titulo, v.identificador
        );
    }
    println!("(ninguno de los dos protocolos informa posición ni tamaño de la ventana)");
}

fn main() {
    let orden = std::env::args().nth(1).unwrap_or_default();
    match orden.as_str() {
        "globals" => {
            let c = match Conn::abrir() {
                Ok(c) => c,
                Err(m) => {
                    eprintln!("{m}");
                    std::process::exit(1)
                }
            };
            for g in &c.globales {
                println!("{:<45} v{}", g.interfaz, g.version);
            }
            println!("\nNecesarios para SOLH:");
            for (i, para) in NECESARIOS {
                match c.version(i) {
                    Some(v) => println!("  ok      {i} v{v}  ({para})"),
                    None => println!("  FALTA   {i}  ({para})"),
                }
            }
            let f = faltantes(&c.globales);
            if !f.is_empty() {
                eprintln!("\nFaltan {} globales.", f.len());
                std::process::exit(2);
            }
        }
        "toplevels" => toplevels(),
        "bloqueo" => bloqueo(),
        "marco" => {
            let ruta = std::env::args().nth(2).unwrap_or_default();
            let dec = png::Decoder::new(std::io::BufReader::new(
                std::fs::File::open(&ruta).expect("archivo"),
            ));
            let mut lector = dec.read_info().expect("png");
            let mut buf = vec![0; lector.output_buffer_size().expect("tamaño")];
            let info = lector.next_frame(&mut buf).expect("cuadro");
            let n = info.color_type.samples();
            let rgb: Vec<u8> = buf[..info.buffer_size()]
                .chunks_exact(n)
                .flat_map(|p| [p[0], p[1], p[2]])
                .collect();
            let img = solh_wayland::Imagen {
                ancho: info.width,
                alto: info.height,
                rgb,
            };
            match solh_wayland::capturas::marco_de_ventana(&img) {
                Some((x, y, w, h)) => println!("marco: x={x} y={y} {w}×{h}"),
                None => println!("no se encontró el marco de ninguna ventana activa"),
            }
        }
        "captura" => {
            use solh_wayland::capturas;
            let a: Vec<String> = std::env::args().collect();
            let c = Conn::abrir().unwrap_or_else(|m| {
                eprintln!("{m}");
                std::process::exit(1)
            });
            let n = |i: usize| a.get(i).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
            let (imagen, destino) = match a.get(2).map(String::as_str) {
                Some("pantalla") => (capturas::pantalla_completa(&c), a.get(3).cloned()),
                Some("rect") => (
                    capturas::capturar(&c, n(3) as i32, n(4) as i32, n(5) as u32, n(6) as u32),
                    a.get(7).cloned(),
                ),
                Some("region") => {
                    match capturas::seleccionar_region(&c, std::time::Duration::from_secs(20)) {
                        Ok(Some(i)) => (Ok(i), a.get(3).cloned()),
                        Ok(None) => {
                            println!("cancelada");
                            return;
                        }
                        Err(m) => (Err(m), None),
                    }
                }
                Some("puntero") => (capturas::alrededor_del_puntero(&c, 400), a.get(3).cloned()),
                _ => {
                    eprintln!(
                        "Uso: probar captura pantalla|rect X Y W H|region|puntero ARCHIVO.png"
                    );
                    std::process::exit(64)
                }
            };
            match (imagen, destino) {
                (Ok(i), Some(d)) => {
                    std::fs::write(&d, i.a_png().unwrap()).unwrap();
                    println!("{d}: {}×{}", i.ancho, i.alto);
                }
                (Err(m), _) => {
                    println!("ERROR: {m}");
                    std::process::exit(3)
                }
                _ => {
                    eprintln!("Falta el archivo de salida.");
                    std::process::exit(64)
                }
            }
        }
        "energia" => {
            let c = Conn::abrir().unwrap_or_else(|m| {
                eprintln!("{m}");
                std::process::exit(1)
            });
            let encender = std::env::args().nth(2).as_deref() == Some("encender");
            match solh_wayland::energia::pantallas(&c, encender) {
                Ok(n) => println!(
                    "{} monitores {}",
                    n,
                    if encender { "encendidos" } else { "apagados" }
                ),
                Err(m) => {
                    println!("ERROR: {m}");
                    std::process::exit(3)
                }
            }
        }
        "pantallas" | "monitores" | "organizar" | "organizar-en" | "fijar" => {
            pantallas_y_monitores(&orden)
        }
        _ => {
            eprintln!("Uso: probar globals | toplevels | bloqueo | energia | captura | marco | pantallas | monitores | organizar | organizar-en | fijar");
            std::process::exit(64);
        }
    }
}
