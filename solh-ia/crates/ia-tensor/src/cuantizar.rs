//! Cuantización de pesos a 4 bits (M9, formato q4 de `docs/cuantizacion.md`), en el host.
//!
//! Una matriz W [n, k] (los pesos de una capa lineal, `y = x Wᵀ`) se parte en grupos de `grupo` valores seguidos de cada fila. Por
//! grupo se guardan una escala y un mínimo en f16 y cada valor como `q = round((w − mínimo) / escala)` entre 0 y 15, de modo que
//! `w ≈ q · escala + mínimo` (asimétrico, como `q4_1` de llama.cpp, sin datos de calibración). El rango de cada grupo no es
//! siempre [mínimo, máximo]: se prueban recortes de cada punta y se queda el de menor error cuadrático, así unos pocos valores
//! extremos no le quitan resolución al resto. La escala y el mínimo se redondean a f16 antes de elegir `q`: la reconstrucción es
//! exactamente la que hace la GPU.
//!
//! Empaquetado: dos valores por byte, el de índice par en los 4 bits bajos. Leídos como `u32` (little-endian), el valor j de una
//! palabra queda en los bits 4j..4j+3, que es como lo leen `gemv_q4.wgsl` y `matmul_q4.wgsl`.
use crate::dtype::{codificar, decodificar, DType};
use crate::{Error, Resultado};

/// Una matriz cuantizada en el host.
#[derive(Debug, Clone, PartialEq)]
pub struct Q4 {
    pub n: usize,
    pub k: usize,
    pub grupo: usize,
    /// [n, k / 2] bytes.
    pub valores: Vec<u8>,
    /// [n, k / grupo] f16 (bytes little-endian).
    pub escalas: Vec<u8>,
    pub minimos: Vec<u8>,
}

/// Los grupos que acepta el formato: múltiplos de 8 (una palabra de la GPU) que dividen a k.
pub fn grupo_valido(k: usize, grupo: usize) -> bool {
    grupo >= 8 && grupo.is_multiple_of(8) && k.is_multiple_of(grupo)
}

/// Fracciones del rango que se recortan de cada punta al buscar el de menor error.
const RECORTES: [f32; 6] = [0.0, 0.02, 0.05, 0.08, 0.12, 0.16];

/// Escala, mínimo (ya en f16) y error cuadrático de cuantizar `trozo` con el rango [lo, hi].
fn probar(trozo: &[f32], lo: f32, hi: f32) -> (f32, f32, f32) {
    let minimo = a_f16(lo);
    let escala = a_f16((hi - minimo) / 15.0);
    let error = trozo
        .iter()
        .map(|&x| {
            let q = if escala > 0.0 {
                ((x - minimo) / escala).round().clamp(0.0, 15.0)
            } else {
                0.0
            };
            let d = q * escala + minimo - x;
            d * d
        })
        .sum();
    (escala, minimo, error)
}

/// Ida y vuelta por f16 (redondeo al par más cercano, como `codificar`), sin reservar memoria: se llama decenas de veces por grupo.
fn a_f16(x: f32) -> f32 {
    let b = x.to_bits();
    let signo = b & 0x8000_0000;
    let exp = ((b >> 23) & 0xff) as i32 - 127;
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    if exp > 15 {
        // fuera de rango: infinito, como f16
        return f32::from_bits(signo | 0x7f80_0000);
    }
    // bits de mantisa que se descartan: 13 en normales; más en subnormales de f16 (exp < -14)
    let descartar = if exp >= -14 {
        13
    } else {
        (13 - 14 - exp).min(25) as u32
    };
    // con 24 todavía puede redondear hacia arriba al subnormal más chico (2⁻²⁴); con más, es menos de la mitad
    if descartar > 24 {
        return f32::from_bits(signo);
    }
    let m = (b & 0x007f_ffff) | 0x0080_0000; // mantisa con el 1 implícito
    let mitad = 1u32 << (descartar - 1);
    let resto = m & ((1 << descartar) - 1);
    let mut r = m >> descartar;
    if resto > mitad || (resto == mitad && r & 1 == 1) {
        r += 1;
    }
    let mut v = (r as f32) * 2f32.powi(exp - 23 + descartar as i32);
    if v > 65_504.0 {
        // el redondeo pasó del máximo de f16
        v = f32::INFINITY;
    }
    if signo != 0 {
        -v
    } else {
        v
    }
}

/// Cuantiza W [n, k] (f32, por filas).
pub fn cuantizar(w: &[f32], n: usize, k: usize, grupo: usize) -> Resultado<Q4> {
    if w.len() != n * k {
        return Err(Error::Forma(format!(
            "cuantizar: {} valores para [{n}, {k}]",
            w.len()
        )));
    }
    if !grupo_valido(k, grupo) {
        return Err(Error::Forma(format!(
            "cuantizar: grupos de {grupo} con k = {k} (múltiplos de 8 que dividan a k)"
        )));
    }
    let grupos = k / grupo;
    let mut valores = vec![0u8; n * k / 2];
    let mut escalas = Vec::with_capacity(n * grupos);
    let mut minimos = Vec::with_capacity(n * grupos);
    for (f, fila) in w.chunks_exact(k).enumerate() {
        for (g, trozo) in fila.chunks_exact(grupo).enumerate() {
            let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
            for &x in trozo {
                if !x.is_finite() {
                    return Err(Error::Forma(format!(
                        "cuantizar: un peso no finito en la fila {f}"
                    )));
                }
                lo = lo.min(x);
                hi = hi.max(x);
            }
            let rango = hi - lo;
            let mut mejor = probar(trozo, lo, hi);
            for &a in &RECORTES {
                for &b in &RECORTES {
                    if a + b > 0.0 && a + b < 0.5 {
                        let prueba = probar(trozo, lo + a * rango, hi - b * rango);
                        if prueba.2 < mejor.2 {
                            mejor = prueba;
                        }
                    }
                }
            }
            let (escala, minimo, _) = mejor;
            escalas.push(escala);
            minimos.push(minimo);
            for (j, &x) in trozo.iter().enumerate() {
                let q = if escala > 0.0 {
                    ((x - minimo) / escala).round().clamp(0.0, 15.0) as u8
                } else {
                    0
                };
                let i = f * k + g * grupo + j;
                valores[i / 2] |= q << (4 * (i % 2));
            }
        }
    }
    // `codificar` rellena hasta una palabra: acá va el largo exacto.
    let f16_exacto = |v: &[f32]| -> Resultado<Vec<u8>> {
        let mut b = codificar(v, DType::F16)?;
        b.truncate(v.len() * 2);
        Ok(b)
    };
    Ok(Q4 {
        n,
        k,
        grupo,
        valores,
        escalas: f16_exacto(&escalas)?,
        minimos: f16_exacto(&minimos)?,
    })
}

impl Q4 {
    /// W reconstruida, [n, k] f32: lo que usa la GPU.
    pub fn descuantizar(&self) -> Resultado<Vec<f32>> {
        let grupos = self.k / self.grupo;
        let escalas = decodificar(&self.escalas, self.n * grupos, DType::F16)?;
        let minimos = decodificar(&self.minimos, self.n * grupos, DType::F16)?;
        Ok((0..self.n * self.k)
            .map(|i| {
                let q = (self.valores[i / 2] >> (4 * (i % 2))) & 15;
                let g = (i / self.k) * grupos + (i % self.k) / self.grupo;
                f32::from(q) * escalas[g] + minimos[g]
            })
            .collect())
    }
}

