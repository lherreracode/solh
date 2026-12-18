//! Ventanas para el análisis espectral.

use std::f64::consts::PI;

/// Ventana de Hann periódica: `0,5 − 0,5·cos(2π·i/n)`. Es la que usan `torch.hann_window` y Whisper (`np.hanning(n + 1)[:-1]`).
pub fn hann_periodica(n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / n as f64).cos())
        .collect()
}

/// Ventana de Hann simétrica: `0,5 − 0,5·cos(2π·i/(n−1))`. Con `n = 1` vale 1.
pub fn hann_simetrica(n: usize) -> Vec<f64> {
    if n == 1 {
        return vec![1.0];
    }
    (0..n)
        .map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / (n - 1) as f64).cos())
        .collect()
}

