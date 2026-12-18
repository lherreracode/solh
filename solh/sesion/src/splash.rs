//! Muestra el fondo de Plymouth (a pantalla completa, sobre todo) hasta que el shell dibuja su primer cuadro, para que la
//! transición del arranque al escritorio no parpadee. Es una superficie de `wlr-layer-shell` por salida, en la capa superior (`solh_wayland::capa`).
//!
//! Plymouth se va antes de que el escritorio esté listo y con él su barra de progreso. Para que ese tramo no parezca un cuelgue, aquí se dibuja
//! en el mismo lugar y con el mismo tamaño y aspecto una barra «indeterminada» (un tramo que va y viene), como si la barra siguiera.
use crate::util::*;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const FONDO: &str = "/usr/share/plymouth/themes/solh/fondo.png";
const LIMITE: Duration = Duration::from_secs(18);

type R<T> = Result<T, String>;
fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

/// Imagen RGB de 8 bits por canal.
pub struct Imagen {
    pub ancho: usize,
    pub alto: usize,
    pub rgb: Vec<u8>,
}

pub fn decodificar(ruta: &Path) -> R<Imagen> {
    let mut dec = png::Decoder::new(std::io::BufReader::new(
        std::fs::File::open(ruta).map_err(e)?,
    ));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut lector = dec.read_info().map_err(e)?;
    let mut buf = vec![
        0u8;
        lector
            .output_buffer_size()
            .ok_or("Imagen demasiado grande.")?
    ];
    let info = lector.next_frame(&mut buf).map_err(e)?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err("Solo se admiten PNG de 8 bits por canal.".into());
    }
    let (ancho, alto) = (info.width as usize, info.height as usize);
    let paso = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Indexed => return Err("PNG indexado sin expandir.".into()),
    };
    let mut rgb = Vec::with_capacity(ancho * alto * 3);
    for p in buf[..ancho * alto * paso].chunks_exact(paso) {
        match paso {
            1 | 2 => rgb.extend_from_slice(&[p[0], p[0], p[0]]),
            _ => rgb.extend_from_slice(&p[..3]),
        }
    }
    Ok(Imagen { ancho, alto, rgb })
}

/// Precisión de la interpolación: 1/256 de píxel. Con 8 bits por canal es más que suficiente y permite
/// hacer toda la bilinear con enteros (antes había ~8 operaciones en coma flotante por píxel y canal).
const PREC: u32 = 256;
const MEDIO: u32 = PREC * PREC / 2;

/// Tabla de origen de un eje: `(píxel anterior, píxel siguiente, fracción en 0..256)`. Se calcula una vez por fila/columna,
/// no dentro del bucle de píxeles.
fn eje(dst: usize, src: usize, despl: f64, esc: f64) -> Vec<(usize, usize, u32)> {
    (0..dst)
        .map(|i| {
            let s = ((i as f64 + despl + 0.5) / esc - 0.5).clamp(0.0, (src - 1) as f64);
            let i0 = s.floor() as usize;
            let fr = ((s - i0 as f64) * PREC as f64).round() as u32;
            let (i0, fr) = if i0 + 1 >= src {
                (src - 1, 0)
            } else if fr >= PREC {
                (i0 + 1, 0)
            } else {
                (i0, fr)
            };
            (i0, (i0 + 1).min(src - 1), fr)
        })
        .collect()
}

/// Escala la imagen para cubrir `sw`×`sh` (recortando el centro, como `ImageOps.fit`) con interpolación bilineal. Devuelve píxeles
/// BGRX de 32 bits (`XRGB8888` en memoria compartida de Wayland).
pub fn cubrir(img: &Imagen, sw: usize, sh: usize) -> Vec<u8> {
    let mut salida = vec![0u8; sw * sh * 4];
    if sw == 0 || sh == 0 || img.ancho == 0 || img.alto == 0 {
        return salida;
    }
    // El splash se dibuja a resolución nativa en muchas pantallas: copiar sin remuestrear es mucho más barato.
    if (sw, sh) == (img.ancho, img.alto) {
        for (px, o) in img
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .zip(salida.as_chunks_mut::<4>().0.iter_mut())
        {
            o[..3].copy_from_slice(&[px[2], px[1], px[0]]); // B, G, R
        }
        return salida;
    }
    let esc = f64::max(sw as f64 / img.ancho as f64, sh as f64 / img.alto as f64);
    let (dx, dy) = (
        ((img.ancho as f64 * esc - sw as f64) / 2.0),
        ((img.alto as f64 * esc - sh as f64) / 2.0),
    );
    let xs = eje(sw, img.ancho, dx, esc);
    let ys = eje(sh, img.alto, dy, esc);
    let ancho = img.ancho * 3;
    let mut o = 0;
    for &(y0, y1, fy) in &ys {
        let invy = PREC - fy;
        let fila0 = &img.rgb[y0 * ancho..];
        let fila1 = &img.rgb[y1 * ancho..];
        for &(x0, x1, fx) in &xs {
            let invx = PREC - fx;
            let p00 = &fila0[x0 * 3..];
            let p10 = &fila0[x1 * 3..];
            let p01 = &fila1[x0 * 3..];
            let p11 = &fila1[x1 * 3..];
            for c in 0..3 {
                let arriba = p00[c] as u32 * invx + p10[c] as u32 * fx;
                let abajo = p01[c] as u32 * invx + p11[c] as u32 * fx;
                salida[o + 2 - c] = ((arriba * invy + abajo * fy + MEDIO) >> 16) as u8;
                // BGR
            }
            o += 4;
        }
    }
    salida
}

/// Posición y tamaño de la barra de Plymouth (`profiles/kiosk/plymouth/solh.script`): 22 % del ancho, 3 px de alto, centrada, al 80 % de la altura.
pub fn geometria_barra(sw: usize, sh: usize) -> (usize, usize, usize, usize) {
    let ancho = sw * 22 / 100;
    ((sw - ancho) / 2, sh * 80 / 100, ancho, 3)
}

/// Fotograma de la barra en el instante `t_ms`: el riel (blanco al 20 % sobre el fondo, como en Plymouth) y un tramo blanco que va y viene con
/// aceleración suave. `fondo` son los píxeles BGRX de toda la pantalla (ancho `sw`). Devuelve BGRX de `ancho`×`alto`.
pub fn fotograma_barra(
    fondo: &[u8],
    sw: usize,
    geo: (usize, usize, usize, usize),
    t_ms: u64,
) -> Vec<u8> {
    let (x0, y0, ancho, alto) = geo;
    const PERIODO_MS: f64 = 1600.0;
    let fase = (t_ms as f64 % PERIODO_MS) / PERIODO_MS;
    let tramo = (ancho as f64 * 0.30).max(1.0);
    let izq = (0.5 - 0.5 * (std::f64::consts::TAU * fase).cos()) * (ancho as f64 - tramo);
    let mut salida = Vec::with_capacity(ancho * alto * 4);
    for y in 0..alto {
        for x in 0..ancho {
            let o = ((y0 + y) * sw + x0 + x) * 4;
            let dentro = (x as f64) >= izq && (x as f64) < izq + tramo;
            // Riel: 80 % del fondo + 20 % blanco, con enteros (204/255 y 51/255).
            for c in 0..3 {
                salida.push(if dentro {
                    255
                } else {
                    ((fondo[o + c] as u32 * 204 + 13005 + 127) / 255) as u8
                });
            }
            salida.push(0);
        }
    }
    salida
}

/// Despide a Plymouth dejando su última imagen en pantalla. Plymouth no se cierra al terminar el arranque del sistema (se «desactiva» y suelta la
/// pantalla, pero sigue ahí con la imagen puesta): si se cerrara antes, la consola lo pintaría de negro hasta que la sesión dibujara algo. Se llama cuando
/// ya hay otra imagen lista para ocupar su lugar. Sin Plymouth en marcha no hace nada.
pub fn soltar_plymouth() {
    let _ = Command::new("plymouth")
        .args(["quit", "--retain-splash"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// El cuadro de una salida: el fondo y, encima, la barra de progreso en su zona.
fn cuadro_con_barra(fondo: &[u8], sw: usize, sh: usize, t_ms: u64) -> Vec<u8> {
    let geo = geometria_barra(sw, sh);
    let barra = fotograma_barra(fondo, sw, geo, t_ms);
    let mut cuadro = fondo.to_vec();
    for fila in 0..geo.3 {
        let destino = ((geo.1 + fila) * sw + geo.0) * 4;
        cuadro[destino..destino + geo.2 * 4]
            .copy_from_slice(&barra[fila * geo.2 * 4..(fila + 1) * geo.2 * 4]);
    }
    cuadro
}

/// El splash: una superficie de `wlr-layer-shell` por salida, en la capa superior. Sale al instante con el azul de Plymouth (un cuadro negro se nota más que uno
/// azul) y, cuando la imagen está lista, la dibuja con la barra animada hasta que el shell avisa (la marca) o vence el límite.
fn mostrar(marca: &Path, ruta_fondo: &Path) -> R<()> {
    use solh_wayland::capa::Capa;
    let c = solh_wayland::Conn::abrir()?;
    let capa = Capa::mostrar(&c, "solh-splash", false)?;
    // Ya hay una superficie propia: Plymouth puede irse (en un hilo: no debe retrasar el dibujo).
    std::thread::spawn(soltar_plymouth);
    let inicio = Instant::now();
    let limite = inicio + LIMITE;
    let mut imagen: Option<Imagen> = None;
    let mut decodificada = false;
    // Por salida: su tamaño y el fondo ya escalado (vacío hasta que la imagen está lista).
    let mut fondos: std::collections::HashMap<usize, (usize, usize, Vec<u8>)> =
        std::collections::HashMap::new();
    // Ritmo fijo de unos 30 cuadros por segundo. Cada cuadro hace que el compositor devuelva un buffer (un evento), así que sin este ritmo el bucle dibujaría tan rápido
    // como pudiera y le quitaría CPU al arranque del escritorio, que es justo lo que corre en paralelo.
    const CUADRO: Duration = Duration::from_millis(33);
    let mut proximo = Instant::now();
    loop {
        if marca.exists() || Instant::now() >= limite {
            break;
        }
        for s in capa.eventos(&c, proximo.saturating_duration_since(Instant::now()))? {
            let (w, h) = (s.ancho as usize, s.alto as usize);
            // Primero el azul sólido (sin esperar a decodificar nada: un cuadro negro se nota más que uno azul).
            capa.pintar(&c, s.indice, &[0x7a, 0x35, 0x0e, 0].repeat(w * h))?;
            fondos.insert(s.indice, (w, h, Vec::new()));
        }
        if !decodificada {
            decodificada = true;
            imagen = match decodificar(ruta_fondo) {
                Ok(i) => Some(i),
                Err(m) => {
                    eprintln!("splash: {m}");
                    None
                }
            };
        }
        if Instant::now() < proximo {
            continue;
        }
        proximo = Instant::now() + CUADRO;
        if let Some(img) = &imagen {
            let t_ms = inicio.elapsed().as_millis() as u64;
            for (i, (w, h, fondo)) in fondos.iter_mut() {
                if fondo.is_empty() {
                    // La primera vez, el fondo entero con la barra; después solo la barra (unos KB por cuadro en vez de la pantalla entera).
                    *fondo = cubrir(img, *w, *h);
                    capa.pintar(&c, *i, &cuadro_con_barra(fondo, *w, *h, t_ms))?;
                } else {
                    let geo = geometria_barra(*w, *h);
                    capa.pintar_zona(&c, *i, geo, &fotograma_barra(fondo, *w, geo, t_ms))?;
                }
            }
        }
    }
    capa.cerrar(&c)
}

pub fn ejecutar() -> i32 {
    let Some(marca) = std::env::var_os("SOLH_ARRANQUE_LISTO") else {
        return 0;
    };
    let marca = std::path::PathBuf::from(marca);
    if !Path::new(FONDO).is_file() || marca.exists() {
        soltar_plymouth();
        return 0;
    }
    let _ = ejecucion_dir();
    match mostrar(&marca, Path::new(FONDO)) {
        Ok(()) => 0,
        Err(m) => {
            eprintln!("splash: {m}");
            1
        }
    }
}

