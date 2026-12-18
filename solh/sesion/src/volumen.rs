//! Indicador de volumen de labwc: no toma el foco ni cambia el nivel de audio.
use solh_wayland::{capa::Capa, Conn, R};
use std::process::Command;
use std::time::{Duration, Instant};

const VISIBLE: Duration = Duration::from_secs(1);

fn nivel(s: &str) -> Option<u8> {
    let mut campos = s.split_whitespace();
    if campos.next()? != "Volume:" {
        return None;
    }
    let valor: f32 = campos.next()?.parse().ok()?;
    if !valor.is_finite() {
        return None;
    }
    if campos.next() == Some("[MUTED]") {
        return Some(0);
    }
    Some((valor * 100.0).round().clamp(0.0, 100.0) as u8)
}

fn dibujar(ancho: usize, alto: usize, porcentaje: u8) -> Vec<u8> {
    let mut pixeles = [0x26, 0x20, 0x1a, 0].repeat(ancho * alto);
    let margen = 14.min(ancho / 2);
    let barra = ancho - 2 * margen;
    let lleno = barra * usize::from(porcentaje) / 100;
    for y in alto / 2 - 5.min(alto / 2)..alto.div_ceil(2) + 5.min(alto / 2) {
        for x in 0..barra {
            let i = (y * ancho + margen + x) * 4;
            let color = if x < lleno {
                [0xff, 0xa4, 0x51, 0]
            } else {
                [0x60, 0x56, 0x4c, 0]
            };
            pixeles[i..i + 4].copy_from_slice(&color);
        }
    }
    pixeles
}

fn mostrar() -> R<()> {
    let c = Conn::abrir()?;
    let capa = Capa::aviso(&c, "solh-volumen", 240, 38)?;
    // Leer después de configurar la capa, para usar el nivel más reciente al dibujar.
    let salida = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .map_err(|e| e.to_string())?;
    let porcentaje = nivel(&String::from_utf8_lossy(&salida.stdout))
        .filter(|_| salida.status.success())
        .ok_or("No se pudo leer el volumen de salida.")?;
    for s in capa.salidas(&c) {
        let cuadro = dibujar(s.ancho as usize, s.alto as usize, porcentaje);
        capa.pintar(&c, s.indice, &cuadro)?;
    }
    let limite = Instant::now() + VISIBLE;
    while let Some(restante) = limite.checked_duration_since(Instant::now()) {
        for s in capa.eventos(&c, restante)? {
            let cuadro = dibujar(s.ancho as usize, s.alto as usize, porcentaje);
            capa.pintar(&c, s.indice, &cuadro)?;
        }
    }
    capa.cerrar(&c)
}

pub fn ejecutar() -> i32 {
    match mostrar() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("volumen-osd: {e}");
            1
        }
    }
}

