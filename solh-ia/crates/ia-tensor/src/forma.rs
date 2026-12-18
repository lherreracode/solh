//! Forma de un tensor: dimensiones, strides (en elementos) y offset. Las vistas (transponer, recortar, expandir, redimensionar) solo
//! cambian la forma, no copian datos. Toda la aritmética es con comprobación de overflow.
use crate::error::{Error, Resultado};

/// Rango máximo que aceptan los kernels con strides.
pub const MAX_RANGO_GPU: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forma {
    dims: Vec<usize>,
    pasos: Vec<usize>,
    offset: usize,
    numel: usize,
}

fn producto(dims: &[usize]) -> Resultado<usize> {
    dims.iter()
        .try_fold(1usize, |a, &d| a.checked_mul(d))
        .ok_or_else(|| {
            Error::Forma(format!(
                "{dims:?}: la cantidad de elementos no entra en usize"
            ))
        })
}

fn pasos_contiguos(dims: &[usize]) -> Vec<usize> {
    let mut pasos = vec![0; dims.len()];
    let mut p = 1usize;
    for i in (0..dims.len()).rev() {
        pasos[i] = p;
        p = p.saturating_mul(dims[i]);
    }
    pasos
}

impl Forma {
    pub fn contigua(dims: &[usize]) -> Resultado<Self> {
        let numel = producto(dims)?;
        Ok(Self {
            dims: dims.to_vec(),
            pasos: pasos_contiguos(dims),
            offset: 0,
            numel,
        })
    }

    pub fn dims(&self) -> &[usize] {
        &self.dims
    }

    pub fn pasos(&self) -> &[usize] {
        &self.pasos
    }

    pub fn offset(&self) -> usize {
        self.offset
    }

    pub fn rango(&self) -> usize {
        self.dims.len()
    }

    pub fn numel(&self) -> usize {
        self.numel
    }

    /// Los elementos están seguidos en memoria y en orden (el offset puede no ser 0). Las dimensiones de tamaño 1 no importan.
    pub fn es_contigua(&self) -> bool {
        let esperados = pasos_contiguos(&self.dims);
        self.numel == 0
            || self
                .dims
                .iter()
                .zip(self.pasos.iter().zip(&esperados))
                .all(|(&d, (p, e))| d == 1 || p == e)
    }

    /// Último elemento que toca la vista, más uno (lo que tiene que tener el almacenamiento).
    pub fn alcance(&self) -> usize {
        if self.numel == 0 {
            return self.offset;
        }
        // no hay overflow: la vista sale de una forma válida, y cada operación lo comprueba
        self.offset
            + self
                .dims
                .iter()
                .zip(&self.pasos)
                .map(|(&d, &p)| (d - 1) * p)
                .sum::<usize>()
            + 1
    }

    /// Posición en memoria del elemento `indices`, con comprobación de límites.
    pub fn indice(&self, indices: &[usize]) -> Resultado<usize> {
        if indices.len() != self.dims.len() {
            return Err(Error::Forma(format!(
                "{} índices para un tensor de rango {}",
                indices.len(),
                self.dims.len()
            )));
        }
        let mut pos = self.offset;
        for (k, (&i, (&d, &p))) in indices
            .iter()
            .zip(self.dims.iter().zip(&self.pasos))
            .enumerate()
        {
            if i >= d {
                return Err(Error::Forma(format!(
                    "índice {i} fuera de la dimensión {k} (tamaño {d})"
                )));
            }
            pos += i * p;
        }
        Ok(pos)
    }

    /// Mismos datos con otras dimensiones. Solo para formas contiguas.
    pub fn redimensionar(&self, dims: &[usize]) -> Resultado<Self> {
        let numel = producto(dims)?;
        if numel != self.numel {
            return Err(Error::Forma(format!(
                "no se puede pasar de {:?} ({} elementos) a {dims:?} ({numel})",
                self.dims, self.numel
            )));
        }
        if !self.es_contigua() {
            return Err(Error::Forma(format!(
                "{:?} no es contigua: hace falta contiguo() antes de redimensionar",
                self.dims
            )));
        }
        Ok(Self {
            dims: dims.to_vec(),
            pasos: pasos_contiguos(dims),
            offset: self.offset,
            numel,
        })
    }

    pub fn transponer(&self, a: usize, b: usize) -> Resultado<Self> {
        if a >= self.rango() || b >= self.rango() {
            return Err(Error::Forma(format!(
                "transponer {a} y {b} en un tensor de rango {}",
                self.rango()
            )));
        }
        let mut f = self.clone();
        f.dims.swap(a, b);
        f.pasos.swap(a, b);
        Ok(f)
    }

    /// La parte `desde..hasta` de la dimensión `dim`.
    pub fn recortar(&self, dim: usize, desde: usize, hasta: usize) -> Resultado<Self> {
        let d = *self.dims.get(dim).ok_or_else(|| {
            Error::Forma(format!("no hay dimensión {dim} (rango {})", self.rango()))
        })?;
        if desde > hasta || hasta > d {
            return Err(Error::Forma(format!(
                "recorte {desde}..{hasta} fuera de la dimensión {dim} (tamaño {d})"
            )));
        }
        let mut f = self.clone();
        f.offset = self.offset + desde * self.pasos[dim];
        f.dims[dim] = hasta - desde;
        f.numel = producto(&f.dims)?;
        Ok(f)
    }

    /// Broadcast explícito a `dims` (alineado a la derecha): una dimensión de tamaño 1 o una nueva a la izquierda se repite con stride 0.
    pub fn expandir(&self, dims: &[usize]) -> Resultado<Self> {
        if dims.len() < self.rango() {
            return Err(Error::Forma(format!(
                "no se puede expandir {:?} a {dims:?}: tiene menos dimensiones",
                self.dims
            )));
        }
        let extra = dims.len() - self.rango();
        let mut pasos = vec![0; dims.len()];
        for (i, &d) in dims.iter().enumerate().skip(extra) {
            let (propia, paso) = (self.dims[i - extra], self.pasos[i - extra]);
            pasos[i] = match propia {
                _ if propia == d => paso,
                1 => 0,
                _ => {
                    return Err(Error::Forma(format!(
                        "no se puede expandir {:?} a {dims:?}: la dimensión {i} es {propia}",
                        self.dims
                    )))
                }
            };
        }
        Ok(Self {
            dims: dims.to_vec(),
            pasos,
            offset: self.offset,
            numel: producto(dims)?,
        })
    }
}

