//! STFT e iSTFT con la misma convención que `torch.stft` y `torch.istft` (`onesided`, reflejo en los bordes con `center`).

use crate::fft::{Complejo, Fft};
use crate::{Error, Resultado};

/// El largo más grande que se acepta como salida de la iSTFT.
pub const MAX_LONGITUD: usize = 1 << 28;

/// El resultado de una STFT: `cuadros` filas de `bins` valores complejos, una fila detrás de la otra.
#[derive(Debug, Clone, PartialEq)]
pub struct Espectro {
    pub bins: usize,
    pub cuadros: usize,
    pub datos: Vec<Complejo>,
}

impl Espectro {
    /// Los bins del cuadro `i` (entra en pánico si `i >= cuadros`).
    pub fn cuadro(&self, i: usize) -> &[Complejo] {
        &self.datos[i * self.bins..(i + 1) * self.bins]
    }
}

/// Una STFT con ventana, tamaño de FFT y salto fijos.
#[derive(Debug)]
pub struct Stft {
    n_fft: usize,
    hop: usize,
    ventana: Vec<f64>,
    fft: Fft,
}

impl Stft {
    /// `ventana` tiene que medir `n_fft`; `hop` va de 1 a `n_fft`.
    pub fn nuevo(n_fft: usize, hop: usize, ventana: Vec<f64>) -> Resultado<Self> {
        if hop == 0 || hop > n_fft {
            return Err(Error::Parametro(format!(
                "el salto tiene que ir de 1 a {n_fft} (llegó {hop})"
            )));
        }
        if ventana.len() != n_fft {
            return Err(Error::Parametro(format!(
                "la ventana mide {} y la FFT {n_fft}",
                ventana.len()
            )));
        }
        Ok(Self {
            n_fft,
            hop,
            ventana,
            fft: Fft::nuevo(n_fft)?,
        })
    }

    /// Los bins de cada cuadro: `n_fft / 2 + 1`.
    pub fn bins(&self) -> usize {
        self.n_fft / 2 + 1
    }

    /// STFT de `x`. Con `centrar` la señal se refleja `n_fft / 2` muestras en cada borde (sin repetir la muestra del borde), como
    /// `torch.stft(center=True, pad_mode="reflect")`; sin `centrar` no se rellena.
    pub fn directa(&self, x: &[f64], centrar: bool) -> Resultado<Espectro> {
        if x.is_empty() {
            return Err(Error::Parametro("la señal está vacía".into()));
        }
        let relleno = if centrar { self.n_fft / 2 } else { 0 };
        if relleno > 0 && x.len() <= relleno {
            return Err(Error::Parametro(format!(
                "la señal ({} muestras) es demasiado corta para reflejar {relleno} en cada borde",
                x.len()
            )));
        }
        let mut s: Vec<f64> = Vec::with_capacity(x.len() + 2 * relleno);
        if relleno > 0 {
            s.extend(x[1..=relleno].iter().rev());
        }
        s.extend_from_slice(x);
        if relleno > 0 {
            s.extend(x[x.len() - 1 - relleno..x.len() - 1].iter().rev());
        }
        if s.len() < self.n_fft {
            return Err(Error::Parametro(format!(
                "la señal ({} muestras) es más corta que la FFT ({})",
                s.len(),
                self.n_fft
            )));
        }
        let cuadros = 1 + (s.len() - self.n_fft) / self.hop;
        let bins = self.bins();
        let mut datos = Vec::with_capacity(cuadros * bins);
        let mut buf = vec![Complejo::default(); self.n_fft];
        for c in 0..cuadros {
            let ini = c * self.hop;
            let tramo = s[ini..ini + self.n_fft].iter().zip(&self.ventana);
            for (dst, (v, w)) in buf.iter_mut().zip(tramo) {
                *dst = Complejo::nuevo(v * w, 0.0);
            }
            self.fft.directa(&mut buf)?;
            datos.extend_from_slice(&buf[..bins]);
        }
        Ok(Espectro {
            bins,
            cuadros,
            datos,
        })
    }

    /// iSTFT por superposición y suma, dividiendo por la suma de ventanas al cuadrado (como `torch.istft`). Con `centrar` se
    /// descartan `n_fft / 2` muestras de cada borde. `longitud` fija el largo de la salida (si pide más de lo que hay, se completa con
    /// ceros). Falla si la ventana deja muestras sin cubrir (por ejemplo, Hann sin `centrar`).
    pub fn inversa(
        &self,
        e: &Espectro,
        centrar: bool,
        longitud: Option<usize>,
    ) -> Resultado<Vec<f64>> {
        let bins = self.bins();
        if e.cuadros == 0 || e.bins != bins || e.datos.len() != e.bins * e.cuadros {
            return Err(Error::Parametro(format!(
                "el espectro no tiene la forma esperada ({bins} bins por cuadro y al menos un cuadro)"
            )));
        }
        let total = self.n_fft + self.hop * (e.cuadros - 1);
        let mut y = vec![0.0; total];
        let mut envolvente = vec![0.0; total];
        for (i, cuadro) in e.datos.chunks_exact(bins).enumerate() {
            let r = self.fft.real_inversa(cuadro)?;
            let ini = i * self.hop;
            let destino = y[ini..ini + self.n_fft]
                .iter_mut()
                .zip(envolvente[ini..ini + self.n_fft].iter_mut());
            for ((dy, de), (v, w)) in destino.zip(r.iter().zip(&self.ventana)) {
                *dy += v * w;
                *de += w * w;
            }
        }
        if longitud.is_some_and(|l| l > MAX_LONGITUD) {
            return Err(Error::Parametro(format!(
                "la longitud pedida supera el máximo de {MAX_LONGITUD} muestras"
            )));
        }
        let ini = if centrar { self.n_fft / 2 } else { 0 };
        let fin = match longitud {
            Some(l) => ini + l,
            None if centrar => total - self.n_fft / 2,
            None => total,
        };
        let util = fin.min(total);
        let mut salida = Vec::with_capacity(fin - ini);
        for (v, env) in y[ini..util].iter().zip(&envolvente[ini..util]) {
            if env.abs() < 1e-11 {
                return Err(Error::Parametro(
                    "la ventana no cubre todas las muestras: usá `centrar` o una ventana que se superponga".into(),
                ));
            }
            salida.push(v / env);
        }
        salida.resize(fin - ini, 0.0);
        Ok(salida)
    }
}

