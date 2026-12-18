//! Transformada de Fourier para cualquier largo.
//!
//! Los largos que son potencia de 2 usan radix 2 (iterativo, con los giros precalculados). Los demás (Whisper usa 400; la iSTFT de
//! Kokoro, 20) usan el algoritmo de Bluestein, que los convierte en una convolución de largo potencia de 2. Se calcula en `f64`.

use std::f64::consts::PI;

use crate::{Error, Resultado};

/// El largo más grande que se acepta (evita pedir memoria sin límite con un valor que viene de afuera).
pub const MAX_N: usize = 1 << 22;

/// Un número complejo en `f64`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Complejo {
    pub re: f64,
    pub im: f64,
}

impl Complejo {
    pub const fn nuevo(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// `e^(i·ángulo)`.
    pub fn polar(angulo: f64) -> Self {
        Self::nuevo(angulo.cos(), angulo.sin())
    }

    pub fn conj(self) -> Self {
        Self::nuevo(self.re, -self.im)
    }

    pub fn mas(self, otro: Self) -> Self {
        Self::nuevo(self.re + otro.re, self.im + otro.im)
    }

    pub fn menos(self, otro: Self) -> Self {
        Self::nuevo(self.re - otro.re, self.im - otro.im)
    }

    pub fn por(self, otro: Self) -> Self {
        Self::nuevo(
            self.re * otro.re - self.im * otro.im,
            self.re * otro.im + self.im * otro.re,
        )
    }

    pub fn escalar(self, k: f64) -> Self {
        Self::nuevo(self.re * k, self.im * k)
    }

    /// `|z|²`.
    pub fn modulo2(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
}

/// Un plan de FFT para un largo fijo. Se arma una vez y se usa para muchas señales.
#[derive(Debug)]
pub struct Fft {
    n: usize,
    plan: Plan,
}

#[derive(Debug)]
enum Plan {
    Potencia2 {
        giros: Vec<Complejo>,
        inversion: Vec<usize>,
    },
    Bluestein {
        m: usize,
        chirp: Vec<Complejo>,
        chirp_fft: Vec<Complejo>,
        base: Box<Fft>,
    },
}

impl Fft {
    /// Arma el plan para `n` puntos (de 1 a [`MAX_N`]).
    pub fn nuevo(n: usize) -> Resultado<Self> {
        if n == 0 || n > MAX_N {
            return Err(Error::Parametro(format!(
                "el largo de la FFT tiene que estar entre 1 y {MAX_N} (llegó {n})"
            )));
        }
        if n.is_power_of_two() {
            return Ok(Self::potencia2(n));
        }
        let m = (2 * n - 1).next_power_of_two();
        let base = Box::new(Self::potencia2(m));
        // w[t] = e^(−iπ·t²/n). Se reduce t² módulo 2n para no perder precisión con ángulos grandes.
        let chirp: Vec<Complejo> = (0..n as u64)
            .map(|t| {
                let r = (t * t) % (2 * n as u64);
                Complejo::polar(-PI * r as f64 / n as f64)
            })
            .collect();
        // b[t] = conj(w[|t|]), repartido en los dos extremos del bloque circular de largo m.
        let mut b = vec![Complejo::default(); m];
        for (t, w) in chirp.iter().enumerate() {
            b[t] = w.conj();
            if t > 0 {
                b[m - t] = w.conj();
            }
        }
        base.directa(&mut b)?;
        Ok(Self {
            n,
            plan: Plan::Bluestein {
                m,
                chirp,
                chirp_fft: b,
                base,
            },
        })
    }

    fn potencia2(n: usize) -> Self {
        let giros = (0..n / 2)
            .map(|k| Complejo::polar(-2.0 * PI * k as f64 / n as f64))
            .collect();
        let bits = n.trailing_zeros();
        let inversion = if bits == 0 {
            vec![0]
        } else {
            (0..n)
                .map(|i| i.reverse_bits() >> (usize::BITS - bits))
                .collect()
        };
        Self {
            n,
            plan: Plan::Potencia2 { giros, inversion },
        }
    }

    /// El largo del plan.
    pub fn puntos(&self) -> usize {
        self.n
    }

    fn comprobar(&self, largo: usize) -> Resultado<()> {
        if largo != self.n {
            return Err(Error::Parametro(format!(
                "la FFT es de {} puntos y llegaron {largo}",
                self.n
            )));
        }
        Ok(())
    }

    /// Transformada directa en el lugar: `X[k] = Σ x[j]·e^(−2πi·jk/n)`.
    pub fn directa(&self, x: &mut [Complejo]) -> Resultado<()> {
        self.comprobar(x.len())?;
        match &self.plan {
            Plan::Potencia2 { giros, inversion } => transformar_potencia2(x, giros, inversion),
            Plan::Bluestein {
                m,
                chirp,
                chirp_fft,
                base,
            } => {
                let mut a = vec![Complejo::default(); *m];
                for (dst, (v, w)) in a.iter_mut().zip(x.iter().zip(chirp)) {
                    *dst = v.por(*w);
                }
                base.directa(&mut a)?;
                for (v, h) in a.iter_mut().zip(chirp_fft) {
                    *v = v.por(*h);
                }
                base.inversa(&mut a)?;
                for (dst, (v, w)) in x.iter_mut().zip(a.iter().zip(chirp)) {
                    *dst = v.por(*w);
                }
            }
        }
        Ok(())
    }

    /// Transformada inversa en el lugar, con el factor `1/n` (como `numpy.fft.ifft`).
    pub fn inversa(&self, x: &mut [Complejo]) -> Resultado<()> {
        self.comprobar(x.len())?;
        for v in x.iter_mut() {
            *v = v.conj();
        }
        self.directa(x)?;
        let k = 1.0 / self.n as f64;
        for v in x.iter_mut() {
            *v = v.conj().escalar(k);
        }
        Ok(())
    }

    /// FFT de una señal real: devuelve los `n/2 + 1` primeros bins (como `numpy.fft.rfft`).
    pub fn real_directa(&self, x: &[f64]) -> Resultado<Vec<Complejo>> {
        self.comprobar(x.len())?;
        let mut buf: Vec<Complejo> = x.iter().map(|&r| Complejo::nuevo(r, 0.0)).collect();
        self.directa(&mut buf)?;
        buf.truncate(self.n / 2 + 1);
        Ok(buf)
    }

    /// Inversa de [`Fft::real_directa`] (como `numpy.fft.irfft`): de `n/2 + 1` bins a `n` muestras reales. La parte imaginaria del bin 0 y
    /// la del bin de Nyquist (si `n` es par) se ignoran.
    pub fn real_inversa(&self, bins: &[Complejo]) -> Resultado<Vec<f64>> {
        let esperados = self.n / 2 + 1;
        if bins.len() != esperados {
            return Err(Error::Parametro(format!(
                "la inversa real de {} puntos necesita {esperados} bins y llegaron {}",
                self.n,
                bins.len()
            )));
        }
        let mut buf = vec![Complejo::default(); self.n];
        for (dst, b) in buf.iter_mut().zip(bins) {
            *dst = *b;
        }
        buf[0].im = 0.0;
        if self.n >= 2 && self.n.is_multiple_of(2) {
            buf[self.n / 2].im = 0.0;
        }
        for (k, b) in bins.iter().enumerate().skip(1).take((self.n - 1) / 2) {
            buf[self.n - k] = b.conj();
        }
        self.inversa(&mut buf)?;
        Ok(buf.into_iter().map(|z| z.re).collect())
    }
}

fn transformar_potencia2(x: &mut [Complejo], giros: &[Complejo], inversion: &[usize]) {
    let n = x.len();
    for (i, &j) in inversion.iter().enumerate() {
        if i < j {
            x.swap(i, j);
        }
    }
    let mut largo = 2;
    while largo <= n {
        let medio = largo / 2;
        let paso = n / largo;
        for inicio in (0..n).step_by(largo) {
            for k in 0..medio {
                let w = giros[k * paso];
                let a = x[inicio + k];
                let b = x[inicio + k + medio].por(w);
                x[inicio + k] = a.mas(b);
                x[inicio + k + medio] = a.menos(b);
            }
        }
        largo *= 2;
    }
}

