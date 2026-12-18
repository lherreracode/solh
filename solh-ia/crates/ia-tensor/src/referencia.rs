//! Implementaciones de referencia en el host, en f64, sobre datos contiguos. Son la «verdad» contra la que se comparan los kernels
//! (`docs/tolerancias.md`). Las operaciones que acumulan devuelven además la **escala** de cada resultado (Σ|términos|): el error de
//! redondeo de una suma en f32 es proporcional a esa escala, no al resultado, que puede ser casi 0 por cancelación.

/// C = A·B por lotes. A: [lotes, m, k]. B: [lotes, k, n], o [lotes, n, k] con `b_transpuesta`; con `b_compartida`, un solo B para todos.
#[allow(clippy::too_many_arguments)]
pub fn matmul(
    a: &[f64],
    b: &[f64],
    lotes: usize,
    m: usize,
    k: usize,
    n: usize,
    b_transpuesta: bool,
    b_compartida: bool,
) -> (Vec<f64>, Vec<f64>) {
    let mut c = vec![0.0; lotes * m * n];
    let mut escala = vec![0.0; lotes * m * n];
    for l in 0..lotes {
        let bl = if b_compartida { 0 } else { l * k * n };
        for i in 0..m {
            for j in 0..n {
                let (mut s, mut e) = (0.0, 0.0);
                for t in 0..k {
                    let vb = if b_transpuesta {
                        b[bl + j * k + t]
                    } else {
                        b[bl + t * n + j]
                    };
                    let p = a[(l * m + i) * k + t] * vb;
                    s += p;
                    e += p.abs();
                }
                c[(l * m + i) * n + j] = s;
                escala[(l * m + i) * n + j] = e;
            }
        }
    }
    (c, escala)
}

pub fn rmsnorm(x: &[f64], columnas: usize, w: &[f64], eps: f64) -> Vec<f64> {
    x.chunks(columnas)
        .flat_map(|fila| {
            let r = 1.0 / (fila.iter().map(|v| v * v).sum::<f64>() / columnas as f64 + eps).sqrt();
            fila.iter()
                .zip(w)
                .map(move |(v, p)| v * r * p)
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn softmax(x: &[f64], columnas: usize) -> Vec<f64> {
    x.chunks(columnas)
        .flat_map(|fila| {
            let m = fila.iter().copied().fold(f64::NEG_INFINITY, |a, b| {
                if a.is_nan() || b.is_nan() {
                    f64::NAN
                } else {
                    a.max(b)
                }
            });
            let s: f64 = fila.iter().map(|v| (v - m).exp()).sum();
            fila.iter()
                .map(move |v| (v - m).exp() / s)
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn silu(x: f64) -> f64 {
    x / (1.0 + (-x).exp())
}

/// `gelu_pytorch_tanh`: 0.5 · x · (1 + tanh(√(2/π) · (x + 0.044715 · x³))).
pub fn gelu_tanh(x: f64) -> f64 {
    0.5 * x * (1.0 + ((2.0 / std::f64::consts::PI).sqrt() * (x + 0.044715 * x * x * x)).tanh())
}

/// (sumas, escalas) por fila.
pub fn suma(x: &[f64], columnas: usize) -> (Vec<f64>, Vec<f64>) {
    x.chunks(columnas)
        .map(|f| {
            (
                f.iter().sum::<f64>(),
                f.iter().map(|v| v.abs()).sum::<f64>(),
            )
        })
        .unzip()
}

/// (máximo, argmax) por fila: el primero, y un NaN gana (como PyTorch).
pub fn maximo(x: &[f64], columnas: usize) -> Vec<(f64, usize)> {
    x.chunks(columnas)
        .map(|f| {
            let mut mejor = (f[0], 0);
            for (j, &v) in f.iter().enumerate().skip(1) {
                if !mejor.0.is_nan() && (v.is_nan() || v > mejor.0) {
                    mejor = (v, j);
                }
            }
            mejor
        })
        .collect()
}

/// RoPE de mitades rotadas. x: [tokens, cabezas, d]; cos, sen: [max_pos, d/2].
pub fn rope(
    x: &[f64],
    cabezas: usize,
    d: usize,
    cos: &[f32],
    sen: &[f32],
    posiciones: &[u32],
) -> Vec<f64> {
    let h = d / 2;
    let mut y = x.to_vec();
    for (t, &pos) in posiciones.iter().enumerate() {
        for c in 0..cabezas {
            let base = (t * cabezas + c) * d;
            for i in 0..h {
                let (co, se) = (
                    f64::from(cos[pos as usize * h + i]),
                    f64::from(sen[pos as usize * h + i]),
                );
                let (x1, x2) = (x[base + i], x[base + i + h]);
                y[base + i] = x1 * co - x2 * se;
                y[base + i + h] = x2 * co + x1 * se;
            }
        }
    }
    y
}

/// Atención con GQA y máscara causal. q: [tq, hq, d]; k, v: [tk, hkv, d]. Devuelve (salida, escala) con escala = Σ p_j·|v_j|.
#[allow(clippy::too_many_arguments)]
pub fn atencion(
    q: &[f64],
    k: &[f64],
    v: &[f64],
    tq: usize,
    tk: usize,
    hq: usize,
    hkv: usize,
    d: usize,
    pos0: usize,
    causal: bool,
) -> (Vec<f64>, Vec<f64>) {
    atencion_con(q, k, v, [tq, tk, hq, hkv, d, pos0], causal, None, None)
}

/// Como [`atencion`], con ventana deslizante y escala propia. `dims`: `[tq, tk, hq, hkv, d, pos0]`.
pub fn atencion_con(
    q: &[f64],
    k: &[f64],
    v: &[f64],
    dims: [usize; 6],
    causal: bool,
    ventana: Option<usize>,
    escala: Option<f64>,
) -> (Vec<f64>, Vec<f64>) {
    let [tq, tk, hq, hkv, d, pos0] = dims;
    let escala_qk = escala.unwrap_or(1.0 / (d as f64).sqrt());
    let mut salida = vec![0.0; tq * hq * d];
    let mut escala = vec![0.0; tq * hq * d];
    for t in 0..tq {
        let limite = if causal { tk.min(pos0 + t + 1) } else { tk };
        let primera = ventana.map_or(0, |w| (pos0 + t + 1).saturating_sub(w));
        for h in 0..hq {
            let hk = h / (hq / hkv);
            let qb = (t * hq + h) * d;
            let puntajes: Vec<f64> = (0..limite)
                .map(|j| {
                    if j < primera {
                        return f64::NEG_INFINITY;
                    }
                    (0..d)
                        .map(|i| q[qb + i] * k[(j * hkv + hk) * d + i])
                        .sum::<f64>()
                        * escala_qk
                })
                .collect();
            let p = softmax(&puntajes, limite);
            for i in 0..d {
                salida[qb + i] = (0..limite).map(|j| p[j] * v[(j * hkv + hk) * d + i]).sum();
                escala[qb + i] = (0..limite)
                    .map(|j| p[j] * v[(j * hkv + hk) * d + i].abs())
                    .sum();
            }
        }
    }
    (salida, escala)
}

/// Tablas de coseno y seno de RoPE, [max_pos, d/2], calculadas como `transformers` (Qwen2/Llama): `inv_freq` y el ángulo en f32,
/// y el coseno y el seno de ese ángulo. Así los logits de M5 se pueden comparar con los de referencia.
pub fn tablas_rope(max_pos: usize, d: usize, theta: f32) -> (Vec<f32>, Vec<f32>) {
    let inv: Vec<f32> = (0..d / 2)
        .map(|i| 1.0 / theta.powf((2 * i) as f32 / d as f32))
        .collect();
    tablas_rope_frecuencias(max_pos, &inv)
}

/// Tablas de RoPE [max_pos, d/2] a partir de las frecuencias (`inv_freq`), por ejemplo ya escaladas.
pub fn tablas_rope_frecuencias(max_pos: usize, inv: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let h = inv.len();
    let mut cos = Vec::with_capacity(max_pos * h);
    let mut sen = Vec::with_capacity(max_pos * h);
    for p in 0..max_pos {
        for &f in inv {
            let angulo = p as f32 * f;
            cos.push(f64::from(angulo).cos() as f32);
            sen.push(f64::from(angulo).sin() as f32);
        }
    }
    (cos, sen)
}

