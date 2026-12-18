//! Banco de filtros mel (escala y normalización de Slaney, como `librosa.filters.mel`) y el espectrograma log-mel que espera Whisper
//! (`WhisperFeatureExtractor`).

use crate::stft::Stft;
use crate::ventana::hann_periodica;
use crate::{Error, Resultado};

/// Whisper trabaja con audio a 16 kHz.
pub const WHISPER_FRECUENCIA: u32 = 16_000;
/// Tamaño de la FFT de Whisper.
pub const WHISPER_N_FFT: usize = 400;
/// Salto entre cuadros de Whisper (10 ms).
pub const WHISPER_HOP: usize = 160;
/// Bins de cada cuadro: `n_fft / 2 + 1`.
pub const WHISPER_BINS: usize = WHISPER_N_FFT / 2 + 1;
/// Whisper mira el audio en tramos de 30 s.
pub const WHISPER_MUESTRAS: usize = 30 * WHISPER_FRECUENCIA as usize;
/// Cuántas bandas mel se aceptan como máximo (Whisper usa 80, y 128 en `large-v3`).
pub const MAX_BANDAS: usize = 512;

/// Hertz por mel en la zona lineal de la escala de Slaney.
const HZ_POR_MEL: f64 = 200.0 / 3.0;
/// Desde acá la escala de Slaney es logarítmica.
const MIN_LOG_HZ: f64 = 1000.0;

fn paso_log() -> f64 {
    6.4_f64.ln() / 27.0
}

/// De hertz a mel (Slaney).
pub fn hz_a_mel(hz: f64) -> f64 {
    if hz >= MIN_LOG_HZ {
        MIN_LOG_HZ / HZ_POR_MEL + (hz / MIN_LOG_HZ).ln() / paso_log()
    } else {
        hz / HZ_POR_MEL
    }
}

/// De mel a hertz (Slaney).
pub fn mel_a_hz(mel: f64) -> f64 {
    let min_log_mel = MIN_LOG_HZ / HZ_POR_MEL;
    if mel >= min_log_mel {
        MIN_LOG_HZ * (paso_log() * (mel - min_log_mel)).exp()
    } else {
        HZ_POR_MEL * mel
    }
}

/// El banco de `n_mels` filtros triangulares entre 0 Hz y la frecuencia de Nyquist, normalizados por área (Slaney). Devuelve
/// `n_mels` filas de `n_fft / 2 + 1` pesos, una fila detrás de la otra. Con `(16000, 400, 80)` coincide con los filtros de
/// `openai/whisper-tiny`.
pub fn banco_mel(frecuencia: u32, n_fft: usize, n_mels: usize) -> Resultado<Vec<f32>> {
    if frecuencia == 0 || n_fft < 2 || n_mels == 0 || n_mels > MAX_BANDAS {
        return Err(Error::Parametro(format!(
            "banco mel inválido: frecuencia {frecuencia}, FFT de {n_fft} puntos y {n_mels} bandas (de 1 a {MAX_BANDAS})"
        )));
    }
    let bins = n_fft / 2 + 1;
    let nyquist = f64::from(frecuencia) / 2.0;
    let mel_max = hz_a_mel(nyquist);
    let puntos: Vec<f64> = (0..n_mels + 2)
        .map(|i| mel_a_hz(mel_max * i as f64 / (n_mels + 1) as f64))
        .collect();
    let frecuencias: Vec<f64> = (0..bins)
        .map(|i| nyquist * i as f64 / (bins - 1) as f64)
        .collect();
    let mut banco = Vec::with_capacity(n_mels * bins);
    for tres in puntos.windows(3) {
        let (a, b, c) = (tres[0], tres[1], tres[2]);
        let norma = 2.0 / (c - a);
        for f in &frecuencias {
            let bajada = (f - a) / (b - a);
            let subida = (c - f) / (c - b);
            banco.push((bajada.min(subida).max(0.0) * norma) as f32);
        }
    }
    Ok(banco)
}

/// El espectrograma log-mel de Whisper, igual que `WhisperFeatureExtractor`:
/// el audio (a 16 kHz, mono) se corta o se completa con ceros hasta `longitud` muestras (`WHISPER_MUESTRAS` para un tramo entero);
/// STFT de 400 puntos con salto 160 y ventana de Hann periódica, reflejando los bordes; potencia `|X|²`; se descarta el último cuadro;
/// `filtros` (de [`banco_mel`] o los de `preprocessor_config.json`); `log10` con piso en 1e-10; piso en `máximo − 8`; y `(x + 4) / 4`.
/// Devuelve `n_mels` filas de `longitud / 160` cuadros, una fila detrás de la otra.
pub fn log_mel_whisper(
    audio: &[f32],
    filtros: &[f32],
    n_mels: usize,
    longitud: usize,
) -> Resultado<Vec<f32>> {
    if n_mels == 0 || filtros.len() != n_mels * WHISPER_BINS {
        return Err(Error::Parametro(format!(
            "los filtros mel tienen que ser {n_mels} × {WHISPER_BINS} = {} valores (llegaron {})",
            n_mels * WHISPER_BINS,
            filtros.len()
        )));
    }
    if longitud < WHISPER_HOP * 2 {
        return Err(Error::Parametro(format!(
            "la longitud pedida ({longitud}) es demasiado corta: hacen falta al menos {} muestras",
            WHISPER_HOP * 2
        )));
    }
    let mut x: Vec<f64> = audio.iter().take(longitud).map(|&v| f64::from(v)).collect();
    x.resize(longitud, 0.0);
    let stft = Stft::nuevo(WHISPER_N_FFT, WHISPER_HOP, hann_periodica(WHISPER_N_FFT))?;
    let espectro = stft.directa(&x, true)?;
    // El último cuadro sobra (Whisper lo descarta): quedan `longitud / 160`.
    let cuadros = espectro.cuadros - 1;
    let mut log = vec![0.0f64; n_mels * cuadros];
    // `as_chunks` con el tamaño como constante: los datos tienen siempre un número entero de cuadros (lo comprobó `directa`).
    let (cuadros_de_datos, _) = espectro.datos.as_chunks::<WHISPER_BINS>();
    let (filas_de_filtros, _) = filtros.as_chunks::<WHISPER_BINS>();
    for (c, cuadro) in cuadros_de_datos.iter().take(cuadros).enumerate() {
        let potencia: Vec<f64> = cuadro.iter().map(|z| z.modulo2()).collect();
        for (m, fila) in filas_de_filtros.iter().enumerate() {
            let mel: f64 = fila
                .iter()
                .zip(&potencia)
                .map(|(&f, p)| f64::from(f) * p)
                .sum();
            log[m * cuadros + c] = mel.max(1e-10).log10();
        }
    }
    let maximo = log.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Ok(log
        .iter()
        .map(|&v| ((v.max(maximo - 8.0) + 4.0) / 4.0) as f32)
        .collect())
}

