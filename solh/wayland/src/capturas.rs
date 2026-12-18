//! Capturas de pantalla con `wlr-screencopy`. Pantalla completa (todas las salidas compuestas según su posición), un rectángulo,
//! una región que elige el usuario con el ratón y un cuadrado alrededor del puntero. Devuelven `Imagen` (`solh_comun::captura`), que sabe recortarse y pasar a PNG.
//!
//! No hay captura de «la ventana con el foco»: wlroots 0.18 no le dice a los clientes dónde está una ventana (ver `design.md`, decisión 8). La resuelve quien llama
//! con lo que sepa (`solhd`: una ventana que ocupa la salida, o su marco con [`marco_de_ventana`]) y, si no, usa la salida completa.
use crate::capa::Capa;
use crate::monitores::{self, Monitor};
use crate::shm::Cuadro;
use crate::{Conn, MovimientoPuntero, R};
use solh_comun::captura::Imagen;
use solh_comun::pantalla::{cuadro_centrado, normalizar};
use std::time::{Duration, Instant};
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::{Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::{
    self, Flags, ZwlrScreencopyFrameV1,
};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1;

#[derive(Default)]
pub struct Datos {
    shm: Option<WlShm>,
    formato: Option<(Format, u32, u32, u32)>,
    cuadro: Option<Cuadro>,
    listo: bool,
    fallo: bool,
    invertida: bool,
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for crate::Estado {
    fn event(
        _: &mut Self,
        _: &ZwlrScreencopyManagerV1,
        _: <ZwlrScreencopyManagerV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for crate::Estado {
    fn event(
        est: &mut Self,
        marco: &ZwlrScreencopyFrameV1,
        ev: zwlr_screencopy_frame_v1::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        use zwlr_screencopy_frame_v1::Event as E;
        let d = &mut est.captura;
        // Con la versión 3 el compositor avisa con `buffer_done` cuando ya dijo todos los formatos; antes, el único formato llega con `buffer`.
        let mut pedir_copia = false;
        match ev {
            E::Buffer {
                format: WEnum::Value(f),
                width,
                height,
                stride,
            } => {
                d.formato = Some((f, width, height, stride));
                pedir_copia = wayland_client::Proxy::version(marco) < 3;
            }
            E::BufferDone => pedir_copia = true,
            E::Flags {
                flags: WEnum::Value(f),
            } => d.invertida = f.contains(Flags::YInvert),
            E::Ready { .. } => d.listo = true,
            E::Failed => d.fallo = true,
            _ => {}
        }
        if pedir_copia && d.cuadro.is_none() {
            if let (Some((f, w, h, s)), Some(shm)) = (d.formato, d.shm.clone()) {
                match Cuadro::con_paso(&shm, qh, w, h, s, f) {
                    Ok(c) => {
                        marco.copy(&c.buffer);
                        d.cuadro = Some(c);
                    }
                    Err(_) => d.fallo = true,
                }
            }
        }
    }
}

/// Convierte un cuadro de `wl_shm` a RGB de 8 bits. Soporta los formatos que ofrecen los compositores para pantallas comunes (8 y 10 bits por canal).
fn a_rgb(
    formato: Format,
    ancho: u32,
    alto: u32,
    paso: u32,
    datos: &[u8],
    invertida: bool,
) -> R<Imagen> {
    let mut rgb = Vec::with_capacity((ancho * alto * 3) as usize);
    let filas: Box<dyn Iterator<Item = &[u8]>> = if invertida {
        Box::new(datos.chunks(paso as usize).take(alto as usize).rev())
    } else {
        Box::new(datos.chunks(paso as usize).take(alto as usize))
    };
    for fila in filas {
        if fila.len() < (ancho * 4) as usize {
            return Err("Una fila de la captura está incompleta.".into());
        }
        for px in fila[..(ancho * 4) as usize].as_chunks::<4>().0 {
            let v = u32::from_le_bytes([px[0], px[1], px[2], px[3]]);
            let (r, g, b) = match formato {
                Format::Xrgb8888 | Format::Argb8888 => (px[2], px[1], px[0]),
                Format::Xbgr8888 | Format::Abgr8888 => (px[0], px[1], px[2]),
                Format::Xrgb2101010 | Format::Argb2101010 => (
                    ((v >> 20) & 0x3ff) as u16,
                    ((v >> 10) & 0x3ff) as u16,
                    (v & 0x3ff) as u16,
                )
                    .into_8(),
                Format::Xbgr2101010 | Format::Abgr2101010 => (
                    (v & 0x3ff) as u16,
                    ((v >> 10) & 0x3ff) as u16,
                    ((v >> 20) & 0x3ff) as u16,
                )
                    .into_8(),
                otro => return Err(format!("Formato de captura no admitido: {otro:?}.")),
            };
            rgb.extend_from_slice(&[r, g, b]);
        }
    }
    Ok(Imagen { ancho, alto, rgb })
}

/// De 10 a 8 bits por canal.
trait A8 {
    fn into_8(self) -> (u8, u8, u8);
}
impl A8 for (u16, u16, u16) {
    fn into_8(self) -> (u8, u8, u8) {
        (
            (self.0 >> 2) as u8,
            (self.1 >> 2) as u8,
            (self.2 >> 2) as u8,
        )
    }
}

/// Copia una salida (tal como la ve el usuario, sin el puntero).
fn copiar_salida(c: &Conn, salida: &WlOutput) -> R<Imagen> {
    let gestor: ZwlrScreencopyManagerV1 = c
        .lista()
        .bind(&c.qh, 1..=3, ())
        .map_err(|_| "El compositor no ofrece wlr-screencopy.".to_string())?;
    let shm: WlShm = c
        .lista()
        .bind(&c.qh, 1..=1, ())
        .map_err(|_| "El compositor no ofrece wl_shm.".to_string())?;
    c.estado().captura = Datos {
        shm: Some(shm),
        ..Datos::default()
    };
    let marco = gestor.capture_output(0, salida, &c.qh, ());
    c.flush()?;
    let limite = Instant::now() + Duration::from_secs(8);
    loop {
        {
            let est = c.estado();
            if est.captura.listo || est.captura.fallo {
                break;
            }
        }
        if Instant::now() >= limite {
            return Err("El compositor no entregó la captura a tiempo.".into());
        }
        c.esperar_con_plazo(Duration::from_millis(100))?;
    }
    let est = c.estado();
    if est.captura.fallo {
        return Err("El compositor rechazó la captura (¿la pantalla está apagada?).".into());
    }
    let (formato, ancho, alto, paso) = est
        .captura
        .formato
        .ok_or("El compositor no dijo el formato de la captura.")?;
    let cuadro = est
        .captura
        .cuadro
        .as_ref()
        .ok_or("La captura no tiene datos.")?;
    let imagen = a_rgb(
        formato,
        ancho,
        alto,
        paso,
        cuadro.memoria.leer(),
        est.captura.invertida,
    );
    marco.destroy();
    imagen
}

fn salida_de(c: &Conn, nombre: &str) -> Option<WlOutput> {
    c.estado()
        .salidas_wl
        .iter()
        .find(|s| s.nombre == nombre)
        .map(|s| s.obj.clone())
}

/// Una sola salida por su nombre (`HDMI-A-1`…).
pub fn salida(c: &Conn, nombre: &str) -> R<Imagen> {
    copiar_salida(
        c,
        &salida_de(c, nombre).ok_or_else(|| format!("La pantalla {nombre} no está conectada."))?,
    )
}

/// Pega `origen` en `destino` con su esquina en (x, y); lo que se sale se recorta.
fn pegar(destino: &mut Imagen, origen: &Imagen, x: i32, y: i32) {
    for fila in 0..origen.alto as i32 {
        let dy = y + fila;
        if dy < 0 || dy >= destino.alto as i32 {
            continue;
        }
        let (desde_x, hasta_x) = (
            x.max(0),
            (x + origen.ancho as i32).min(destino.ancho as i32),
        );
        if hasta_x <= desde_x {
            continue;
        }
        let n = (hasta_x - desde_x) as usize * 3;
        let src = (fila as usize * origen.ancho as usize + (desde_x - x) as usize) * 3;
        let dst = (dy as usize * destino.ancho as usize + desde_x as usize) * 3;
        destino.rgb[dst..dst + n].copy_from_slice(&origen.rgb[src..src + n]);
    }
}

/// Compone una imagen de `ancho`×`alto` con cada captura en su posición; lo que no cubre ninguna salida queda negro.
fn componer(total: (u32, u32), partes: &[(Imagen, i32, i32)]) -> Imagen {
    let mut escritorio = Imagen {
        ancho: total.0,
        alto: total.1,
        rgb: vec![0; (total.0 * total.1 * 3) as usize],
    };
    for (img, x, y) in partes {
        pegar(&mut escritorio, img, *x, *y);
    }
    escritorio
}

/// Todo el escritorio: cada monitor encendido en su lugar. Devuelve también los monitores (para ubicar coordenadas globales).
fn escritorio_y_monitores(c: &Conn) -> R<(Imagen, Vec<Monitor>)> {
    let mons = monitores::monitores(c)?;
    if mons.is_empty() {
        return Err("No hay monitores encendidos.".into());
    }
    let partes: Vec<(Imagen, i32, i32)> = mons
        .iter()
        .map(|m| Ok((salida(c, &m.nombre)?, m.x, m.y)))
        .collect::<R<_>>()?;
    Ok((componer(monitores::escritorio(&mons), &partes), mons))
}

/// Pantalla completa: todos los monitores en una sola imagen, con la disposición que tienen.
pub fn pantalla_completa(c: &Conn) -> R<Imagen> {
    Ok(escritorio_y_monitores(c)?.0)
}

/// Tamaño del escritorio (el rectángulo que abarca todos los monitores).
pub fn tamano(c: &Conn) -> R<(u32, u32)> {
    Ok(monitores::escritorio(&monitores::monitores(c)?))
}

/// Un rectángulo del escritorio (coordenadas globales); lo que se sale del escritorio se recorta.
pub fn capturar(c: &Conn, x: i32, y: i32, ancho: u32, alto: u32) -> R<Imagen> {
    let e = pantalla_completa(c)?;
    let (x, y) = (x.max(0) as u32, y.max(0) as u32);
    if x >= e.ancho || y >= e.alto {
        return Err("La zona pedida queda fuera de la pantalla.".into());
    }
    Ok(e.recortar(x, y, ancho, alto))
}

// ------------------------------------------------------------------ el marco de una ventana

/// Color de la barra de título activa del tema SOLH (`window.active.title.bg.color: #192332` en `profiles/kiosk/labwc/tema/themerc`).
const BARRA: (u8, u8, u8) = (25, 35, 50);

fn cerca(c: (u8, u8, u8), de: (u8, u8, u8), tolerancia: i32) -> bool {
    (c.0 as i32 - de.0 as i32).abs() <= tolerancia
        && (c.1 as i32 - de.1 as i32).abs() <= tolerancia
        && (c.2 as i32 - de.2 as i32).abs() <= tolerancia
}

/// ¿Es un píxel del borde del marco? El borde del tema SOLH es un azul oscuro (`window.active.border.color: #2c3a4d`) con un degradado leve: poco rojo y verde, y claramente más azul.
fn es_borde(c: (u8, u8, u8)) -> bool {
    // El borde tiene un degradado vertical de #2c3a4d (arriba) a #1b2430 (abajo). Las cotas separan el borde de la barra (que nunca pasa de rojo 25) y de los bordes oscuros de un
    // ícono (por debajo de rojo 20), y de casi cualquier fondo.
    (26..60).contains(&c.0)
        && (34..75).contains(&c.1)
        && (46..100).contains(&c.2)
        && c.2 as i32 - c.0 as i32 >= 18
}

/// Dónde está la ventana con el foco en una captura del escritorio: el rectángulo (x, y, ancho, alto) de su marco, con la barra de título y el borde. wlroots no dice dónde
/// están las ventanas (ver `design.md`, decisión 8), pero labwc dibuja el marco con los colores del tema SOLH, que son fijos: la barra de título **activa** (solo la ventana con
/// el foco la tiene de ese color) y un borde azul oscuro que la rodea. Sirve para cualquier ventana con marco de labwc, sea cual sea el tamaño que decida la aplicación.
/// `None` si no hay una barra activa o el marco no cierra (ventana sin marco, o tapada).
pub fn marco_de_ventana(img: &Imagen) -> Option<(i32, i32, u32, u32)> {
    let (w, h) = (img.ancho as usize, img.alto as usize);
    let px = |x: usize, y: usize| {
        let o = (y * w + x) * 3;
        (img.rgb[o], img.rgb[o + 1], img.rgb[o + 2])
    };
    let mut y = 0;
    while y < h {
        // 1. La tirada más larga del color de la barra en esta fila (con tolerancia: la barra tiene un degradado leve).
        let (mut x, mut tirada) = (0, None::<(usize, usize)>);
        while x < w {
            if cerca(px(x, y), BARRA, 4) {
                let ini = x;
                while x < w && cerca(px(x, y), BARRA, 4) {
                    x += 1;
                }
                if x - ini > tirada.map_or(0, |(a, b)| b - a) {
                    tirada = Some((ini, x));
                }
            } else {
                x += 1;
            }
        }
        let Some((desde, hasta)) = tirada.filter(|(a, b)| b - a >= 150 && *a > 0) else {
            y += 2;
            continue;
        };
        // 2. La primera fila de esa barra, y el borde de arriba un píxel más arriba.
        let mut primera = y;
        while primera > 1 && cerca(px(desde + 2, primera - 1), BARRA, 4) {
            primera -= 1;
        }
        // Solo la barra **activa** arranca exactamente en el color del tema (la inactiva, #172030, es un poco más oscura): si no es, es la barra de otra ventana y se sigue buscando.
        if primera == 0 || !cerca(px(desde + 2, primera), BARRA, 1) {
            y = primera + 40;
            continue;
        }
        let superior = primera - 1;
        // Los costados: el borde más cercano a cada lado del tramo, saltando lo que haya en la barra (el ícono de la página, el título y los botones la interrumpen).
        let izq = (0..desde).rev().take(w).find(|x| es_borde(px(*x, primera)));
        let der = (hasta - 1..w).find(|x| es_borde(px(*x, primera)));
        let (Some(izq), Some(der)) = (izq, der) else {
            y = primera + 40;
            continue;
        };
        // 3. Los bordes izquierdo y derecho, a un píxel de la barra, deben ser del color del borde; abajo llegan hasta donde dura el borde (de las dos columnas, la que se corta antes).
        if der - izq < 100 {
            y = primera + 40;
            continue;
        }
        let largo = |x: usize| {
            let mut f = primera;
            while f + 1 < h && es_borde(px(x, f + 1)) {
                f += 1;
            }
            f
        };
        let mut fondo = largo(izq).min(largo(der));
        // 4. La fila de abajo es un borde en casi todo su ancho: si las columnas se pasaron (fondo azulado debajo de la ventana), se sube hasta esa fila.
        let ancho_marco = der - izq + 1;
        let en_borde = |f: usize| (izq..=der).filter(|x| es_borde(px(*x, f))).count();
        // Una línea de borde: casi toda la fila lo es y la de abajo ya no (debajo de la ventana hay otra cosa). Si el fondo es del mismo azul que el borde no se puede saber: se rechaza.
        let es_linea = |f: usize| {
            en_borde(f) * 10 >= ancho_marco * 9 && (f + 1 >= h || en_borde(f + 1) * 2 < ancho_marco)
        };
        while fondo > primera + 40 && !es_linea(fondo) {
            fondo -= 1;
        }
        if fondo < primera + 40 || !es_linea(fondo) {
            y = primera + 40;
            continue;
        }
        // El borde de abajo mide un píxel (o poco más): si hay muchas filas seguidas del color del borde, lo de abajo es el fondo del escritorio, no el marco.
        let grosor = (primera..=fondo)
            .rev()
            .take_while(|f| en_borde(*f) * 10 >= ancho_marco * 9)
            .count();
        if grosor > 3 {
            y = primera + 40;
            continue;
        }
        // El interior no puede parecerse al borde: si la zona entre la barra y el borde de abajo es toda del color del borde, lo que se encontró es el fondo y no una ventana.
        let medio = primera + (fondo - primera) / 2;
        if (izq + 3..der.saturating_sub(3))
            .filter(|x| es_borde(px(*x, medio)))
            .count()
            * 2
            >= ancho_marco.saturating_sub(6)
        {
            y = primera + 40;
            continue;
        }
        return Some((
            izq as i32,
            superior as i32,
            (der - izq + 1) as u32,
            (fondo - superior + 1) as u32,
        ));
    }
    None
}

/// La ventana con el foco, recortada de una captura del escritorio entero (con su barra de título y su borde). `None` si no se encuentra su marco (ver [`marco_de_ventana`]).
pub fn ventana_con_marco(c: &Conn) -> R<Option<Imagen>> {
    let escritorio = pantalla_completa(c)?;
    Ok(marco_de_ventana(&escritorio)
        .map(|(x, y, w, h)| escritorio.recortar(x.max(0) as u32, y.max(0) as u32, w, h)))
}

/// El monitor que contiene el punto, o el principal si ninguno.
pub fn monitor_en(mons: &[Monitor], x: i32, y: i32) -> Option<&Monitor> {
    mons.iter()
        .find(|m| x >= m.x && y >= m.y && x < m.x + m.ancho as i32 && y < m.y + m.alto as i32)
        .or_else(|| mons.iter().find(|m| m.primario))
}

/// Una sola salida entera (la que contiene (x, y)): lo que se entrega cuando no se conoce el rectángulo de una ventana.
pub fn salida_en(c: &Conn, x: i32, y: i32) -> R<Imagen> {
    let mons = monitores::monitores(c)?;
    let m = monitor_en(&mons, x, y).ok_or("No hay monitores encendidos.")?;
    salida(c, &m.nombre)
}

// ------------------------------------------------------------------ región y puntero

/// Los dos cuadros de una salida durante la selección: oscurecido y con su brillo normal (para la zona elegida). BGRX.
struct Congelada {
    ancho: usize,
    alto: usize,
    oscura: Vec<u8>,
    clara: Vec<u8>,
}

fn congelar(desde: &Imagen, m: &Monitor) -> Congelada {
    let sub = desde.recortar(m.x.max(0) as u32, m.y.max(0) as u32, m.ancho, m.alto);
    let (ancho, alto) = (sub.ancho as usize, sub.alto as usize);
    let (mut oscura, mut clara) = (
        Vec::with_capacity(ancho * alto * 4),
        Vec::with_capacity(ancho * alto * 4),
    );
    for px in sub.rgb.as_chunks::<3>().0 {
        clara.extend_from_slice(&[px[2], px[1], px[0], 0]);
        oscura.extend_from_slice(&[
            (px[2] as u32 * 4 / 10) as u8,
            (px[1] as u32 * 4 / 10) as u8,
            (px[0] as u32 * 4 / 10) as u8,
            0,
        ]);
    }
    Congelada {
        ancho,
        alto,
        oscura,
        clara,
    }
}

/// El cuadro de una salida con la zona elegida (en coordenadas de esa salida) con su brillo normal y un borde blanco de 2 px.
fn con_seleccion(f: &Congelada, zona: Option<(i32, i32, u32, u32)>) -> Vec<u8> {
    let mut cuadro = f.oscura.clone();
    let Some((zx, zy, zw, zh)) = zona else {
        return cuadro;
    };
    let (x0, y0) = (zx.max(0) as usize, zy.max(0) as usize);
    let (x1, y1) = (
        ((zx + zw as i32).max(0) as usize).min(f.ancho),
        ((zy + zh as i32).max(0) as usize).min(f.alto),
    );
    for y in y0..y1 {
        for x in x0..x1 {
            let o = (y * f.ancho + x) * 4;
            let borde = x < x0 + 2 || y < y0 + 2 || x + 2 >= x1 || y + 2 >= y1;
            if borde {
                cuadro[o..o + 4].copy_from_slice(&[255, 255, 255, 0]);
            } else {
                cuadro[o..o + 4].copy_from_slice(&f.clara[o..o + 4]);
            }
        }
    }
    cuadro
}

/// Deja que el usuario marque un rectángulo con el ratón sobre la pantalla congelada. Esc o el vencimiento de `plazo` cancelan (`None`).
pub fn seleccionar_region(c: &Conn, plazo: Duration) -> R<Option<Imagen>> {
    let (escritorio, mons) = escritorio_y_monitores(c)?;
    let capa = Capa::mostrar(c, "solh-captura", true)?;
    let congeladas: Vec<(String, Congelada)> = mons
        .iter()
        .map(|m| (m.nombre.clone(), congelar(&escritorio, m)))
        .collect();
    let limite = Instant::now() + plazo;
    // (x, y) globales del inicio y de la posición actual.
    let (mut inicio, mut actual): (Option<(i32, i32)>, (i32, i32)) = (None, (0, 0));
    let mut resultado: Option<Option<Imagen>> = None;
    c.estado().teclado.cola.clear();
    c.estado().puntero.cola.clear();
    while resultado.is_none() {
        if Instant::now() >= limite {
            resultado = Some(None);
            break;
        }
        let mut repintar = false;
        for s in capa.eventos(c, Duration::from_millis(30))? {
            let _ = s;
            repintar = true;
        }
        let salidas = capa.salidas(c);
        for (i, mov) in capa.punteros(c) {
            let Some(s) = salidas.iter().find(|s| s.indice == i) else {
                continue;
            };
            let Some(m) = mons.iter().find(|m| m.nombre == s.nombre) else {
                continue;
            };
            match mov {
                MovimientoPuntero::En(x, y) => {
                    actual = (m.x + x as i32, m.y + y as i32);
                    repintar = true;
                }
                MovimientoPuntero::Boton(true) if inicio.is_none() => inicio = Some(actual),
                MovimientoPuntero::Boton(false) => {
                    if let Some(i0) = inicio.take() {
                        let (x, y, w, h) = normalizar(i0, actual);
                        // Un clic sin arrastrar no elige nada (Wayland no dice dónde están las ventanas, así que no se puede elegir la de abajo).
                        if w >= 2 && h >= 2 {
                            resultado = Some(Some(escritorio.recortar(
                                x.max(0) as u32,
                                y.max(0) as u32,
                                w,
                                h,
                            )));
                        }
                    }
                }
                _ => {}
            }
        }
        // Esc cancela.
        let teclas: Vec<_> = c.estado().teclado.cola.drain(..).collect();
        if teclas.iter().any(|t| t.apretada && t.simbolo == 0xff1b) {
            resultado = Some(None);
        }
        if resultado.is_some() {
            break;
        }
        if repintar {
            let zona = inicio.map(|i0| normalizar(i0, actual));
            for s in &salidas {
                let Some((_, f)) = congeladas.iter().find(|(n, _)| *n == s.nombre) else {
                    continue;
                };
                let Some(m) = mons.iter().find(|m| m.nombre == s.nombre) else {
                    continue;
                };
                let local = zona.map(|(x, y, w, h)| (x - m.x, y - m.y, w, h));
                if (f.ancho, f.alto) == (s.ancho as usize, s.alto as usize) {
                    capa.pintar(c, s.indice, &con_seleccion(f, local))?;
                }
            }
        }
    }
    capa.cerrar(c)?;
    Ok(resultado.flatten())
}

/// Un cuadrado de `lado` píxeles alrededor del puntero. Un cliente no puede preguntar dónde está el puntero: se pone una superficie transparente sobre cada
/// salida solo el tiempo que el compositor tarda en decir sobre cuál está y en qué punto.
pub fn alrededor_del_puntero(c: &Conn, lado: u32) -> R<Imagen> {
    let mons = monitores::monitores(c)?;
    let capa = Capa::mostrar(c, "solh-puntero", false)?;
    c.estado().puntero.cola.clear();
    let limite = Instant::now() + Duration::from_secs(2);
    let mut posicion: Option<(i32, i32)> = None;
    while posicion.is_none() && Instant::now() < limite {
        for s in capa.eventos(c, Duration::from_millis(30))? {
            capa.pintar_transparente(c, s.indice)?;
        }
        let salidas = capa.salidas(c);
        for (i, mov) in capa.punteros(c) {
            if let (MovimientoPuntero::En(x, y), Some(s)) =
                (mov, salidas.iter().find(|s| s.indice == i))
            {
                if let Some(m) = mons.iter().find(|m| m.nombre == s.nombre) {
                    posicion = Some((m.x + x as i32, m.y + y as i32));
                }
            }
        }
    }
    capa.cerrar(c)?;
    let (px, py) = posicion.ok_or("No se pudo saber dónde está el puntero.")?;
    let (pw, ph) = monitores::escritorio(&mons);
    let (x, y, ancho, alto) = cuadro_centrado(px, py, lado, pw, ph);
    capturar(c, x, y, ancho, alto)
}

