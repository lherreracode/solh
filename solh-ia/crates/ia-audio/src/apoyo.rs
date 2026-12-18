//! Ayudas compartidas por las pruebas del crate.

/// Números repetibles entre -1 y 1 (xorshift), para no depender de un generador externo.
pub(crate) fn ruido(n: usize, semilla: u64) -> Vec<f64> {
    let mut s = semilla | 1;
    (0..n)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 52) as f64 - 1.0
        })
        .collect()
}

/// Lee un archivo de `f32` little-endian (los fixtures de `pruebas/fixtures/audio/`).
pub(crate) fn f32_le(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect()
}
