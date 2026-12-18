//! Cambio de frecuencia de muestreo con un filtro sinc de ventana de Kaiser (por fases, para que el costo no dependa del cociente).
//!
//! Sirve para llevar cualquier WAV a 16 kHz (Whisper) y para dejar la salida de Kokoro a la frecuencia pedida. Al bajar la
//! frecuencia se recorta el filtro a la nueva banda para evitar el solapamiento (aliasing).

use std::f64::consts::PI;

use crate::{Error, Resultado};

/// Cruces por cero del filtro a cada lado, medidos a la frecuencia de corte.
const CRUCES: f64 = 16.0;
/// Parámetro de la ventana de Kaiser (≈ −80 dB fuera de la banda).
const BETA: f64 = 8.6;
/// Cuántas fases distintas se aceptan (el cociente reducido `a / de` no puede pedir más).
const MAX_FASES: u64 = 100_000;
/// El largo más grande que se acepta de salida.
pub const MAX_SALIDA: usize = 1 << 31;
/// El tamaño más grande de la tabla del filtro (fases × taps): 4 M de valores, unos 32 MB.
const MAX_TABLA: u64 = 1 << 22;

fn mcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Función de Bessel modificada de orden 0 (serie).
fn bessel_i0(x: f64) -> f64 {
    let c = x * x / 4.0;
    let mut suma = 1.0;
    let mut termino = 1.0;
    for k in 1..100 {
        termino *= c / (k as f64 * k as f64);
        suma += termino;
        if termino < 1e-17 * suma {
            break;
        }
    }
    suma
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// El filtro en la posición `x` (en muestras de entrada, respecto del centro): sinc recortada a `corte` y ventana de Kaiser de
/// semiancho `mitad`.
fn nucleo(x: f64, corte: f64, mitad: f64) -> f64 {
    let t = x / mitad;
    if t.abs() >= 1.0 {
        return 0.0;
    }
    let ventana = bessel_i0(BETA * (1.0 - t * t).sqrt()) / bessel_i0(BETA);
    corte * sinc(corte * x) * ventana
}

/// Pasa `x` de `de` Hz a `a` Hz. Con la misma frecuencia devuelve una copia. La salida tiene `ceil(len · a / de)` muestras.
pub fn remuestrear(x: &[f32], de: u32, a: u32) -> Resultado<Vec<f32>> {
    if de == 0 || a == 0 {
        return Err(Error::Parametro(format!(
            "las frecuencias tienen que ser mayores que cero (llegaron {de} y {a})"
        )));
    }
    if de == a {
        return Ok(x.to_vec());
    }
    let g = mcd(de, a);
    let subir = u64::from(a / g);
    let bajar = u64::from(de / g);
    if subir > MAX_FASES {
        return Err(Error::Parametro(format!(
            "el cociente {a}/{de} pide demasiadas fases ({subir}); usá frecuencias más simples"
        )));
    }
    let salida_len = (x.len() as u64).saturating_mul(subir).div_ceil(bajar);
    if salida_len > MAX_SALIDA as u64 {
        return Err(Error::Parametro(format!(
            "la salida tendría {salida_len} muestras, más que el máximo de {MAX_SALIDA}"
        )));
    }
    let corte = (subir as f64 / bajar as f64).min(1.0);
    let mitad = (CRUCES / corte).ceil() as i64;
    // Con un cociente extremo (por ejemplo, bajar 1000 veces) el filtro necesitaría una tabla enorme: se rechaza antes de pedir memoria.
    if subir.saturating_mul(2 * mitad as u64) > MAX_TABLA {
        return Err(Error::Parametro(format!(
            "el cambio de {de} Hz a {a} Hz necesita un filtro demasiado grande; hacelo en pasos más chicos"
        )));
    }
    let ancho = 2 * mitad as usize;

    // Una fila por fase; cada fila se normaliza para que la ganancia en continua sea exactamente 1.
    let mut tabla: Vec<f64> = Vec::with_capacity(subir as usize * ancho);
    for fase in 0..subir {
        let fraccion = fase as f64 / subir as f64;
        let inicio = tabla.len();
        for t in 0..2 * mitad {
            tabla.push(nucleo(
                (1 - mitad + t) as f64 - fraccion,
                corte,
                mitad as f64,
            ));
        }
        let suma: f64 = tabla[inicio..].iter().sum();
        for v in &mut tabla[inicio..] {
            *v /= suma;
        }
    }

    let mut salida = Vec::with_capacity(salida_len as usize);
    for j in 0..salida_len {
        let posicion = j * bajar;
        let i0 = (posicion / subir) as i64;
        let fase = (posicion % subir) as usize;
        let fila = &tabla[fase * ancho..(fase + 1) * ancho];
        let primera = i0 + 1 - mitad;
        let mut acumulado = 0.0;
        for (t, h) in fila.iter().enumerate() {
            let indice = primera + t as i64;
            if indice >= 0 && (indice as usize) < x.len() {
                acumulado += h * f64::from(x[indice as usize]);
            }
        }
        salida.push(acumulado as f32);
    }
    Ok(salida)
}

