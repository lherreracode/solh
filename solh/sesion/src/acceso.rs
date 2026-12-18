//! Pantalla de acceso: al iniciar la sesión, antes de que arranque el escritorio, se pide la contraseña del usuario sobre el fondo
//! de SOLH, con el avatar de la mascota. Solo con la contraseña correcta (validada por PAM) se continúa; no hay forma de saltarla
//! desde el shell porque todavía no existe: es un cliente de `ext-session-lock-v1`, así que el compositor solo dibuja sus superficies y solo a él le da el
//! teclado y el ratón.
//!
//! PAM se carga en tiempo de ejecución (`dlopen`), así que compilar no necesita los encabezados de PAM. Todo se dibuja en la CPU
//! (mismo camino que el splash): fondo + avatar + campo de contraseña con puntos; sin tipografías.
use crate::splash::{cubrir, decodificar, soltar_plymouth, Imagen};
use crate::util::*;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const DIR: &str = "/usr/share/solh/acceso";

fn ruta_avatar(dir: &Path) -> PathBuf {
    let limpio = dir.join("avatar-limpio.png");
    if limpio.is_file() {
        limpio
    } else {
        dir.join("avatar.png")
    }
}
/// El avatar que eligió el usuario en Ajustes (`~/.config/solh/avatar.png`), si existe y se puede leer; si no, el de la mascota.
fn avatar_en_uso(dir: &Path) -> R<Rgba> {
    if let Some(propio) =
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config/solh/avatar.png"))
    {
        if propio.is_file() {
            match decodificar_rgba(&propio) {
                Ok(a) if a.ancho > 0 && a.alto > 0 => return Ok(a),
                Ok(_) => eprintln!("acceso: el avatar del usuario está vacío; se usa el de SOLH."),
                Err(m) => eprintln!(
                    "acceso: no se pudo leer el avatar del usuario ({m}); se usa el de SOLH."
                ),
            }
        }
    }
    decodificar_rgba(&ruta_avatar(dir))
}
const MAX_CLAVE: usize = 128;

type R<T> = Result<T, String>;
fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

// ------------------------------------------------------------------ PAM (dlopen)

#[repr(C)]
struct PamMensaje {
    estilo: c_int,
    msg: *const c_char,
}
#[repr(C)]
struct PamRespuesta {
    resp: *mut c_char,
    codigo: c_int,
}
type Conversacion =
    extern "C" fn(c_int, *mut *const PamMensaje, *mut *mut PamRespuesta, *mut c_void) -> c_int;
#[repr(C)]
struct PamConv {
    conv: Conversacion,
    datos: *mut c_void,
}
type PamStart =
    unsafe extern "C" fn(*const c_char, *const c_char, *const PamConv, *mut *mut c_void) -> c_int;
type PamPaso = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;

const PAM_EXITO: c_int = 0;
const PAM_PIDE_SIN_ECO: c_int = 1;
const PAM_PIDE_CON_ECO: c_int = 2;

extern "C" fn conversar(
    n: c_int,
    msgs: *mut *const PamMensaje,
    resp: *mut *mut PamRespuesta,
    datos: *mut c_void,
) -> c_int {
    if n <= 0 || msgs.is_null() || resp.is_null() || datos.is_null() {
        return 19; // PAM_CONV_ERR
    }
    // SAFETY: PAM llama con `n` > 0 mensajes en `msgs`, y `datos` apunta al `CString` de la clave que `validar` mantiene vivo mientras dura la autenticación (se comprobó que ninguno es nulo).
    // Las respuestas se reservan con calloc y strdup porque PAM las libera con free.
    unsafe {
        let clave = &*(datos as *const CString);
        let r = libc::calloc(n as usize, std::mem::size_of::<PamRespuesta>()) as *mut PamRespuesta;
        if r.is_null() {
            return 19;
        }
        for i in 0..n as usize {
            let estilo = (**msgs.add(i)).estilo;
            if estilo == PAM_PIDE_SIN_ECO || estilo == PAM_PIDE_CON_ECO {
                (*r.add(i)).resp = libc::strdup(clave.as_ptr());
            }
        }
        *resp = r;
    }
    PAM_EXITO
}

/// Biblioteca PAM cargada. `None` si el sistema no la tiene.
pub struct Pam {
    inicio: PamStart,
    autenticar: PamPaso,
    cuenta: PamPaso,
    fin: PamPaso,
}

impl Pam {
    pub fn cargar() -> Option<Pam> {
        // SAFETY: dlopen y dlsym reciben cadenas C literales. Los símbolos de PAM tienen las firmas de PamStart y PamPaso, y la biblioteca no se descarga, así que los punteros siguen siendo válidos.
        unsafe {
            let mut lib = std::ptr::null_mut();
            for nombre in [c"libpam.so.0", c"libpam.so"] {
                lib = libc::dlopen(nombre.as_ptr(), libc::RTLD_NOW);
                if !lib.is_null() {
                    break;
                }
            }
            if lib.is_null() {
                return None;
            }
            let f = |nombre: &CStr| {
                let p = libc::dlsym(lib, nombre.as_ptr());
                if p.is_null() {
                    None
                } else {
                    Some(p)
                }
            };
            Some(Pam {
                inicio: std::mem::transmute::<*mut c_void, PamStart>(f(c"pam_start")?),
                autenticar: std::mem::transmute::<*mut c_void, PamPaso>(f(c"pam_authenticate")?),
                cuenta: std::mem::transmute::<*mut c_void, PamPaso>(f(c"pam_acct_mgmt")?),
                fin: std::mem::transmute::<*mut c_void, PamPaso>(f(c"pam_end")?),
            })
        }
    }

    /// ¿Es correcta la contraseña de `usuario` según el servicio PAM `servicio`? Una contraseña vacía o con un nulo nunca lo es.
    pub fn validar(&self, servicio: &str, usuario: &str, clave: &str) -> bool {
        let (Ok(servicio), Ok(usuario), Ok(clave)) = (
            CString::new(servicio),
            CString::new(usuario),
            CString::new(clave),
        ) else {
            return false;
        };
        if clave.as_bytes().is_empty() {
            return false;
        }
        let conv = PamConv {
            conv: conversar,
            datos: &clave as *const CString as *mut c_void,
        };
        let mut pamh: *mut c_void = std::ptr::null_mut();
        // SAFETY: `servicio`, `usuario` y `conv` viven durante las llamadas, y `conv.datos` apunta a `clave`, viva hasta el final. `pamh` lo crea pam_start y lo libera pam_end.
        unsafe {
            if (self.inicio)(servicio.as_ptr(), usuario.as_ptr(), &conv, &mut pamh) != PAM_EXITO {
                return false;
            }
            let ok = (self.autenticar)(pamh, 0) == PAM_EXITO && (self.cuenta)(pamh, 0) == PAM_EXITO;
            (self.fin)(pamh, 0);
            ok
        }
    }
}

/// Servicio PAM con el que se valida la contraseña: el propio de SOLH (`/etc/pam.d/solh`, que trae `solh-base`; ver `profiles/kiosk/pam/solh`) y, si falta, `login`.
fn servicio_pam() -> &'static str {
    servicio_pam_en(Path::new("/etc/pam.d"))
}

fn servicio_pam_en(pam_d: &Path) -> &'static str {
    if pam_d.join("solh").is_file() {
        "solh"
    } else {
        "login"
    }
}

fn usuario_actual() -> String {
    // SAFETY: getpwuid devuelve nulo o un registro estático, que se copia aquí mismo antes de otra llamada.
    std::env::var("USER")
        .ok()
        .filter(|u| !u.is_empty())
        .or_else(|| unsafe {
            let p = libc::getpwuid(libc::getuid());
            if p.is_null() {
                None
            } else {
                Some(CStr::from_ptr((*p).pw_name).to_string_lossy().into_owned())
            }
        })
        .unwrap_or_else(|| "solh".into())
}

/// ¿Debe pedirse la contraseña al iniciar? Siempre, salvo con `SOLH_ACCESO=0` en /etc/solh/kiosk.conf, que solo afecta al arranque: el bloqueo de
/// sesión sigue pidiendo la contraseña. Que falte algo para mostrar la pantalla no la apaga: falla [`ejecutar`] y la sesión se cierra.
pub fn necesario() -> bool {
    se_pide(&kiosk_conf())
}

fn se_pide(conf: &std::collections::HashMap<String, String>) -> bool {
    conf.get("SOLH_ACCESO").is_none_or(|v| v != "0")
}

/// ¿Están el fondo, el avatar y PAM? Sin ellos no hay pantalla de bloqueo; se registra el motivo.
fn se_puede_mostrar() -> bool {
    let (fondo, avatar) = (
        Path::new(DIR).join("fondo.png"),
        ruta_avatar(Path::new(DIR)),
    );
    if !fondo.is_file() || !avatar.is_file() {
        eprintln!(
            "acceso: faltan {} o {}; no se puede mostrar la pantalla de contraseña.",
            fondo.display(),
            avatar.display()
        );
        return false;
    }
    if Pam::cargar().is_none() {
        eprintln!(
            "acceso: no se pudo cargar libpam; no se puede mostrar la pantalla de contraseña."
        );
        return false;
    }
    true
}

// ------------------------------------------------------------------ dibujo

/// Imagen RGBA de 8 bits (el avatar tiene fondo transparente).
pub struct Rgba {
    pub ancho: usize,
    pub alto: usize,
    pub datos: Vec<u8>,
}

pub fn decodificar_rgba(ruta: &Path) -> R<Rgba> {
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
        png::ColorType::Indexed => return Err("PNG indexado no admitido.".into()),
    };
    let mut datos = Vec::with_capacity(ancho * alto * 4);
    for p in buf[..ancho * alto * paso].chunks_exact(paso) {
        match paso {
            1 => datos.extend_from_slice(&[p[0], p[0], p[0], 255]),
            2 => datos.extend_from_slice(&[p[0], p[0], p[0], p[1]]),
            3 => datos.extend_from_slice(&[p[0], p[1], p[2], 255]),
            _ => datos.extend_from_slice(p),
        }
    }
    Ok(Rgba { ancho, alto, datos })
}

/// Mezcla un color (R, G, B) con opacidad `a` (0..=255) sobre un píxel BGRX.
#[inline]
fn mezclar(px: &mut [u8], rgb: [u8; 3], a: u32) {
    if a == 0 {
        return;
    }
    for (i, c) in [rgb[2], rgb[1], rgb[0]].into_iter().enumerate() {
        px[i] = ((c as u32 * a + px[i] as u32 * (255 - a) + 127) / 255) as u8;
    }
}

/// Cobertura (0..=255) de un círculo de radio `r` en el píxel (x, y) respecto de (cx, cy), con borde suavizado de un píxel.
#[inline]
fn cobertura_circulo(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> u32 {
    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
    ((r + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u32
}

/// Cobertura de un rectángulo redondeado (radio `r`) centrado en (cx, cy) de `ancho`×`alto`.
#[inline]
fn cobertura_redondeado(x: f32, y: f32, cx: f32, cy: f32, ancho: f32, alto: f32, r: f32) -> u32 {
    let (qx, qy) = (
        (x - cx).abs() - (ancho / 2.0 - r),
        (y - cy).abs() - (alto / 2.0 - r),
    );
    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
    ((0.5 - d).clamp(0.0, 1.0) * 255.0) as u32
}

/// Medidas de la pantalla de acceso, todas derivadas del tamaño de la pantalla.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometria {
    pub avatar_cx: f32,
    pub avatar_cy: f32,
    pub avatar_d: f32,
    pub campo_cx: f32,
    pub campo_cy: f32,
    pub campo_ancho: f32,
    pub campo_alto: f32,
}

/// El monograma LH del fondo ocupa el centro (hasta cerca del 64 % de la altura), así que el avatar y el campo van debajo de él.
pub fn geometria(sw: usize, sh: usize) -> Geometria {
    let (w, h) = (sw as f32, sh as f32);
    let avatar_d = (h * 0.19).clamp(48.0, 260.0);
    let avatar_cy = h * 0.655 + avatar_d / 2.0 + 6.0;
    let campo_alto = (h * 0.048).clamp(32.0, 52.0);
    let campo_ancho = (w * 0.2).clamp(260.0, 380.0);
    Geometria {
        avatar_cx: w / 2.0,
        avatar_cy,
        avatar_d,
        campo_cx: w / 2.0,
        campo_cy: avatar_cy + avatar_d / 2.0 + 20.0 + campo_alto / 2.0,
        campo_ancho,
        campo_alto,
    }
}

/// Fondo + disco suave + avatar escalado (con su transparencia). BGRX de `sw`×`sh`.
pub fn base(fondo: &Imagen, avatar: &Rgba, sw: usize, sh: usize) -> Vec<u8> {
    let mut px = cubrir(fondo, sw, sh);
    let g = geometria(sw, sh);
    let r_disco = g.avatar_d / 2.0 + 10.0;
    let (x0, x1) = (
        ((g.avatar_cx - r_disco - 2.0).max(0.0)) as usize,
        ((g.avatar_cx + r_disco + 2.0) as usize).min(sw),
    );
    let (y0, y1) = (
        ((g.avatar_cy - r_disco - 2.0).max(0.0)) as usize,
        ((g.avatar_cy + r_disco + 2.0) as usize).min(sh),
    );
    let lado = g.avatar_d.round() as usize;
    let (ax, ay) = (
        (g.avatar_cx - lado as f32 / 2.0).round() as isize,
        (g.avatar_cy - lado as f32 / 2.0).round() as isize,
    );
    for y in y0..y1 {
        for x in x0..x1 {
            let o = (y * sw + x) * 4;
            let disco = cobertura_circulo(
                x as f32 + 0.5,
                y as f32 + 0.5,
                g.avatar_cx,
                g.avatar_cy,
                r_disco,
            );
            mezclar(&mut px[o..o + 4], [8, 20, 52], disco * 115 / 255);
            let (u, v) = (x as isize - ax, y as isize - ay);
            if u < 0 || v < 0 || u >= lado as isize || v >= lado as isize {
                continue;
            }
            // Muestreo bilineal del avatar con alfa premultiplicado (evita halos oscuros en los bordes).
            let sx = ((u as f32 + 0.5) * avatar.ancho as f32 / lado as f32 - 0.5)
                .clamp(0.0, (avatar.ancho - 1) as f32);
            let sy = ((v as f32 + 0.5) * avatar.alto as f32 / lado as f32 - 0.5)
                .clamp(0.0, (avatar.alto - 1) as f32);
            let (ix, iy) = (sx.floor() as usize, sy.floor() as usize);
            let (fx, fy) = (sx - ix as f32, sy - iy as f32);
            let (jx, jy) = (
                (ix + 1).min(avatar.ancho - 1),
                (iy + 1).min(avatar.alto - 1),
            );
            let mut acum = [0f32; 4];
            for (px_, py_, peso) in [
                (ix, iy, (1.0 - fx) * (1.0 - fy)),
                (jx, iy, fx * (1.0 - fy)),
                (ix, jy, (1.0 - fx) * fy),
                (jx, jy, fx * fy),
            ] {
                let p = &avatar.datos[(py_ * avatar.ancho + px_) * 4..][..4];
                let a = p[3] as f32 / 255.0;
                acum[0] += p[0] as f32 * a * peso;
                acum[1] += p[1] as f32 * a * peso;
                acum[2] += p[2] as f32 * a * peso;
                acum[3] += a * peso;
            }
            if acum[3] > 0.003 {
                let rgb = [
                    (acum[0] / acum[3]).round().min(255.0) as u8,
                    (acum[1] / acum[3]).round().min(255.0) as u8,
                    (acum[2] / acum[3]).round().min(255.0) as u8,
                ];
                mezclar(&mut px[o..o + 4], rgb, (acum[3] * 255.0).round() as u32);
            }
        }
    }
    px
}

/// Rectángulo (x, y, ancho, alto) que ocupa el campo de contraseña, con un margen para el borde.
pub fn rect_campo(sw: usize, sh: usize) -> (usize, usize, usize, usize) {
    let g = geometria(sw, sh);
    let x = ((g.campo_cx - g.campo_ancho / 2.0 - 4.0).max(0.0)) as usize;
    let y = ((g.campo_cy - g.campo_alto / 2.0 - 4.0).max(0.0)) as usize;
    let ancho = ((g.campo_ancho + 8.0) as usize).min(sw.saturating_sub(x));
    let alto = ((g.campo_alto + 8.0) as usize).min(sh.saturating_sub(y));
    (x, y, ancho, alto)
}

/// Dibuja el campo (vidrio, borde, un candado a la izquierda y un punto por carácter) sobre una copia de la zona de `base`. Con `error` se tiñe de
/// rojo. Con `cursor` y sin error se ve una raya vertical tras el último punto (o en el centro, si está vacío): indica que ahí se escribe.
pub fn pintar_campo(
    base: &[u8],
    sw: usize,
    sh: usize,
    puntos: usize,
    error: bool,
    cursor: bool,
) -> Vec<u8> {
    let g = geometria(sw, sh);
    let (rx, ry, rw, rh) = rect_campo(sw, sh);
    let mut region = Vec::with_capacity(rw * rh * 4);
    for y in 0..rh {
        region.extend_from_slice(&base[((ry + y) * sw + rx) * 4..((ry + y) * sw + rx + rw) * 4]);
    }
    let (borde, relleno): ([u8; 3], [u8; 3]) = if error {
        ([255, 96, 96], [120, 20, 24])
    } else {
        ([190, 215, 255], [255, 255, 255])
    };
    let radio = g.campo_alto / 2.0;
    // Los puntos que caben: si la contraseña es más larga, se ven los últimos.
    let paso = (g.campo_alto * 0.42).max(14.0);
    let caben = (((g.campo_ancho - 2.0 * radio) / paso).floor() as usize).max(1);
    let visibles = puntos.min(caben);
    let ancho_puntos = visibles as f32 * paso;
    let inicio_x = g.campo_cx - ancho_puntos / 2.0 + paso / 2.0;
    // Candado: cuerpo redondeado y un arco encima, en el extremo izquierdo (los puntos nunca llegan hasta ahí).
    let (lx, ly) = (g.campo_cx - g.campo_ancho / 2.0 + radio * 1.0, g.campo_cy);
    let a = g.campo_alto;
    let (cuerpo_cy, cuerpo_w, cuerpo_h) = (ly + a * 0.07, a * 0.32, a * 0.24);
    let (arco_cy, arco_r, grosor) = (cuerpo_cy - cuerpo_h / 2.0, a * 0.085, (a * 0.05).max(1.6));
    let candado = if error {
        [255, 190, 190]
    } else {
        [215, 230, 255]
    };
    let caret_x = g.campo_cx + ancho_puntos / 2.0 + 1.0;
    let caret_h = a * 0.52;
    for y in 0..rh {
        for x in 0..rw {
            let (fx, fy) = ((rx + x) as f32 + 0.5, (ry + y) as f32 + 0.5);
            let o = (y * rw + x) * 4;
            let dentro = cobertura_redondeado(
                fx,
                fy,
                g.campo_cx,
                g.campo_cy,
                g.campo_ancho,
                g.campo_alto,
                radio,
            );
            let fuera = cobertura_redondeado(
                fx,
                fy,
                g.campo_cx,
                g.campo_cy,
                g.campo_ancho - 3.0,
                g.campo_alto - 3.0,
                radio - 1.5,
            );
            // Oscurece el fondo bajo el campo para que los puntos blancos se lean sobre cualquier parte de la imagen.
            mezclar(&mut region[o..o + 4], [6, 16, 44], dentro * 90 / 255);
            mezclar(
                &mut region[o..o + 4],
                relleno,
                dentro * if error { 60 } else { 26 } / 255,
            );
            let linea = dentro.saturating_sub(fuera);
            mezclar(&mut region[o..o + 4], borde, linea * 210 / 255);
            let cuerpo = cobertura_redondeado(fx, fy, lx, cuerpo_cy, cuerpo_w, cuerpo_h, 2.0);
            let d_arco = ((fx - lx).powi(2) + (fy - arco_cy).powi(2)).sqrt();
            let arco = if fy <= arco_cy + 0.5 {
                ((grosor / 2.0 + 0.5 - (d_arco - arco_r).abs()).clamp(0.0, 1.0) * 255.0) as u32
            } else {
                0
            };
            mezclar(&mut region[o..o + 4], candado, cuerpo.max(arco) * 215 / 255);
            if cursor && !error {
                let c = ((1.5 + 0.5 - (fx - caret_x).abs()).clamp(0.0, 1.0)
                    * if (fy - g.campo_cy).abs() <= caret_h / 2.0 {
                        255.0
                    } else {
                        0.0
                    }) as u32;
                mezclar(&mut region[o..o + 4], [255, 255, 255], c);
            }
            for i in 0..visibles {
                let cx = inicio_x + i as f32 * paso;
                let c = cobertura_circulo(fx, fy, cx, g.campo_cy, g.campo_alto * 0.12);
                mezclar(&mut region[o..o + 4], [255, 255, 255], c);
            }
        }
    }
    region
}

// ------------------------------------------------------------------ Wayland

/// Lo que hace falta para redibujar una salida: su tamaño, el fondo ya compuesto y si lleva el avatar y el campo (la principal).
struct SalidaDibujada {
    ancho: usize,
    alto: usize,
    principal: bool,
    base: Vec<u8>,
}

/// El monitor principal según `monitores` (la elegida en Ajustes o, si no, la interna o la primera). `None` si no se puede saber.
fn principal_wayland(c: &solh_wayland::Conn) -> Option<String> {
    solh_wayland::monitores::monitores(c)
        .ok()?
        .into_iter()
        .find(|m| m.primario)
        .map(|m| m.nombre)
}

/// El cuadro completo de una salida: el fondo y, en la principal, el campo con el estado actual (puntos, error, cursor).
fn cuadro_wayland(s: &SalidaDibujada, puntos: usize, error: bool, cursor: bool) -> Vec<u8> {
    let mut cuadro = s.base.clone();
    if s.principal {
        let region = pintar_campo(&s.base, s.ancho, s.alto, puntos, error, cursor);
        let (rx, ry, rw, rh) = rect_campo(s.ancho, s.alto);
        for fila in 0..rh {
            let destino = ((ry + fila) * s.ancho + rx) * 4;
            cuadro[destino..destino + rw * 4]
                .copy_from_slice(&region[fila * rw * 4..(fila + 1) * rw * 4]);
        }
    }
    cuadro
}

/// Qué hace una tecla en el campo de contraseña.
#[derive(Debug, PartialEq)]
enum Accion {
    Validar,
    Borrar,
    Limpiar,
    Escribir(char),
    Nada,
}

fn accion_de(simbolo: u32, texto: Option<char>) -> Accion {
    match simbolo {
        0xff0d | 0xff8d => Accion::Validar,
        0xff08 => Accion::Borrar,
        0xff1b => Accion::Limpiar,
        _ => texto.map_or(Accion::Nada, Accion::Escribir),
    }
}

fn pedir_clave(pam: &Pam, usuario: &str, servicio: &str, bloqueo: bool) -> R<()> {
    use solh_wayland::bloqueo::{Bloqueo, Evento};
    let c = solh_wayland::Conn::abrir()?;
    let fondo = decodificar(&Path::new(DIR).join("fondo.png"))?;
    let avatar = avatar_en_uso(Path::new(DIR))?;
    let b = Bloqueo::iniciar(&c)?;
    // Ya hay un bloqueo propio: Plymouth puede irse (en un hilo para no retrasar el dibujo).
    if !bloqueo {
        std::thread::spawn(soltar_plymouth);
    }
    let mut salidas: std::collections::HashMap<usize, SalidaDibujada> =
        std::collections::HashMap::new();
    let mut clave = String::new();
    let mut error_hasta: Option<Instant> = None;
    let mut cursor = true;
    let mut parpadeo = Instant::now();
    loop {
        let mut cambio = false;
        for ev in b.eventos(&c, Duration::from_millis(30))? {
            match ev {
                Evento::Pintar(s) => {
                    // Fondo en todas las salidas; el avatar y el campo, solo en la principal (con una sola salida, esa).
                    let principal = principal_wayland(&c);
                    let es_principal = principal
                        .as_deref()
                        .is_none_or(|p| p.is_empty() || p == s.nombre)
                        || b.salidas(&c).len() < 2;
                    let (ancho, alto) = (s.ancho as usize, s.alto as usize);
                    let base = if es_principal {
                        base(&fondo, &avatar, ancho, alto)
                    } else {
                        cubrir(&fondo, ancho, alto)
                    };
                    let sal = SalidaDibujada {
                        ancho,
                        alto,
                        principal: es_principal,
                        base,
                    };
                    b.pintar(
                        &c,
                        s.indice,
                        &cuadro_wayland(&sal, clave.chars().count(), error_hasta.is_some(), cursor),
                    )?;
                    salidas.insert(s.indice, sal);
                }
                Evento::Tecla(t) => {
                    cursor = true;
                    parpadeo = Instant::now();
                    if error_hasta.is_some() {
                        error_hasta = None;
                        clave.clear();
                    }
                    match accion_de(t.simbolo, t.texto) {
                        Accion::Validar => {
                            if pam.validar(servicio, usuario, &clave) {
                                clave.clear();
                                return b.desbloquear(&c);
                            }
                            clave.clear();
                            error_hasta = Some(Instant::now() + Duration::from_millis(900));
                        }
                        Accion::Borrar => {
                            clave.pop();
                        }
                        Accion::Limpiar => clave.clear(),
                        Accion::Escribir(ch) => {
                            if clave.chars().count() < MAX_CLAVE {
                                clave.push(ch);
                            }
                        }
                        Accion::Nada => continue,
                    }
                    cambio = true;
                }
            }
        }
        // El cursor del campo parpadea (más o menos medio segundo); no se redibuja mientras se muestra el error.
        if parpadeo.elapsed() >= Duration::from_millis(530) {
            parpadeo = Instant::now();
            cursor = !cursor;
            cambio |= error_hasta.is_none();
        }
        if error_hasta.is_some_and(|t| Instant::now() >= t) {
            error_hasta = None;
            cambio = true;
        }
        if cambio {
            // Solo cambia el campo: se manda esa zona, no la pantalla entera.
            for (i, s) in salidas.iter().filter(|(_, s)| s.principal) {
                let zona = rect_campo(s.ancho, s.alto);
                b.pintar_zona(
                    &c,
                    *i,
                    zona,
                    &pintar_campo(
                        &s.base,
                        s.ancho,
                        s.alto,
                        clave.chars().count(),
                        error_hasta.is_some(),
                        cursor,
                    ),
                )?;
            }
        }
        // Lo que no salió porque el compositor tenía los buffers ocupados, sale ahora.
        b.presentar_pendientes(&c)?;
    }
}

/// `solh-sesion acceso`: 0 si se escribió la contraseña correcta; distinto de 0 si no se pudo mostrar la pantalla.
pub fn ejecutar() -> i32 {
    let Some(pam) = Pam::cargar() else {
        eprintln!("acceso: no se pudo cargar libpam.");
        return 1;
    };
    match pedir_clave(&pam, &usuario_actual(), servicio_pam(), false) {
        Ok(()) => 0,
        Err(m) => {
            eprintln!("acceso: {m}");
            1
        }
    }
}

/// Bloqueo de una sesión abierta con esta misma pantalla. `None` si no se puede (faltan los recursos o PAM). No depende de `SOLH_ACCESO`.
/// `Some(0)` al desbloquear o si ya había otro bloqueo en marcha. El proceso vive mientras dura el bloqueo (el vigía lo necesita).
pub fn bloquear() -> Option<i32> {
    if !se_puede_mostrar() {
        return None;
    }
    // Un solo bloqueo a la vez: un cerrojo que se libera solo cuando el proceso termina, aunque muera de golpe.
    let ruta = ejecucion_dir().join("acceso.lock");
    let cerrojo = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&ruta)
        .ok()?;
    use std::os::fd::AsRawFd;
    // SAFETY: `cerrojo` es dueño de un descriptor abierto durante la llamada; flock no accede a la memoria.
    if unsafe { libc::flock(cerrojo.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return Some(0);
    }
    let pam = Pam::cargar()?;
    let r = match pedir_clave(&pam, &usuario_actual(), servicio_pam(), true) {
        Ok(()) => Some(0),
        // Sin respaldo: ext-session-lock ya mantiene la sesión bloqueada aunque este proceso falle, y `vigia-bloqueo` lanza otro.
        Err(m) => {
            eprintln!("acceso: {m}");
            Some(1)
        }
    };
    drop(cerrojo);
    r
}


