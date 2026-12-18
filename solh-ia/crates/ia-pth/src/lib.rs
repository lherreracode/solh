//! Lector seguro de pesos de PyTorch (`.pth` y `.pt`) para IA LH.
//!
//! Un `.pth` moderno es un ZIP sin comprimir con un `data.pkl` (el esqueleto del `state_dict`, en formato pickle) y un archivo por
//! almacenamiento en `data/<clave>`. Un pickle común puede ejecutar código de quien lo escribió, así que **no** se usa un
//! intérprete de pickle general: [`pickle`] solo entiende lo que `torch.save` produce y rechaza el resto, y [`zip`] valida cada
//! tamaño y cada nombre contra el archivo real. Nada de lo que trae el archivo se ejecuta ni se descomprime.
//!
//! Se usa para pasar a Safetensors modelos que solo se publican en `.pth` (Kokoro y sus voces): `solh-ia convertir`.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

pub mod convertir;
mod error;
pub mod pickle;
pub mod zip;

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::Path;

pub use error::{Error, Resultado};
pub use pickle::Dtipo;

use pickle::{TensorPickle, Valor, MAX_PICKLE};
use zip::{Entrada, Zip};

pub const MAX_TENSORES: usize = 100_000;
const MAX_ANIDADO: usize = 8;
/// El nombre de un tensor que viene solo en el archivo (las voces `.pt` de Kokoro).
pub const TENSOR_SUELTO: &str = "tensor";

/// Un tensor del archivo, ya validado contra el ZIP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TensorPth {
    /// Nombre plano: los diccionarios anidados se unen con `.` (`bert.encoder.weight`).
    pub nombre: String,
    pub tipo: Dtipo,
    pub forma: Vec<usize>,
    entrada: Entrada,
    /// Desde qué elemento del almacenamiento empieza.
    offset: usize,
}

impl TensorPth {
    pub fn elementos(&self) -> usize {
        self.forma.iter().product()
    }

    pub fn bytes(&self) -> usize {
        self.elementos() * self.tipo.bytes()
    }
}

#[derive(Debug)]
pub struct Pth<R> {
    zip: Zip<R>,
    tensores: Vec<TensorPth>,
}

impl Pth<File> {
    pub fn abrir_ruta(ruta: &Path) -> Resultado<Self> {
        Self::abrir(File::open(ruta)?)
    }
}

/// Aplana los diccionarios anidados a nombres con puntos. Lo que no es tensor ni diccionario se ignora.
fn aplanar(
    v: &Valor,
    prefijo: &str,
    nivel: usize,
    salida: &mut Vec<(String, TensorPickle)>,
) -> Resultado<()> {
    match v {
        Valor::Tensor(t) => {
            let nombre = if prefijo.is_empty() {
                TENSOR_SUELTO
            } else {
                prefijo
            };
            salida.push((nombre.to_owned(), t.clone()));
        }
        Valor::Dicc(d) => {
            if nivel >= MAX_ANIDADO {
                return Err(error::pickle("diccionarios anidados demasiado hondo"));
            }
            for (k, x) in d {
                let nombre = if prefijo.is_empty() {
                    k.clone()
                } else {
                    format!("{prefijo}.{k}")
                };
                aplanar(x, &nombre, nivel + 1, salida)?;
            }
        }
        _ => {}
    }
    if salida.len() > MAX_TENSORES {
        return Err(error::pickle("demasiados tensores"));
    }
    Ok(())
}

impl<R: Read + Seek> Pth<R> {
    pub fn abrir(lector: R) -> Resultado<Self> {
        let mut zip = Zip::abrir(lector)?;
        let pkls: Vec<Entrada> = zip
            .entradas()
            .iter()
            .filter(|e| e.nombre == "data.pkl" || e.nombre.ends_with("/data.pkl"))
            .cloned()
            .collect();
        let [pkl] = pkls.as_slice() else {
            return Err(error::zip("falta data.pkl o hay más de uno"));
        };
        let prefijo = pkl.nombre.trim_end_matches("data.pkl").to_owned();
        if let Some(orden) = zip.entrada(&format!("{prefijo}byteorder")).cloned() {
            if zip.leer(&orden, 16)? != b"little" {
                return Err(error::zip(
                    "solo se leen pesos en orden de bytes little-endian",
                ));
            }
        }
        let datos = zip.leer(pkl, MAX_PICKLE as u64)?;
        let raiz = pickle::leer(&datos)?;
        let mut planos = Vec::new();
        aplanar(&raiz, "", 0, &mut planos)?;
        if planos.is_empty() {
            return Err(error::pickle("el archivo no contiene tensores"));
        }

        let mut vistos = HashSet::new();
        let mut tensores = Vec::with_capacity(planos.len());
        for (nombre, t) in planos {
            let falla = |motivo: &str| Error::Tensor {
                nombre: nombre.clone(),
                motivo: motivo.to_owned(),
            };
            if !vistos.insert(nombre.clone()) {
                return Err(falla("nombre repetido"));
            }
            let entrada = zip
                .entrada(&format!("{prefijo}data/{}", t.clave))
                .cloned()
                .ok_or_else(|| falla("sus datos no están en el archivo"))?;
            // El tamaño declarado en el pickle tiene que caber en la entrada real del ZIP.
            let declarado = t.numel_almacen.checked_mul(t.dtype.bytes());
            if declarado.is_none_or(|d| d as u64 > entrada.largo) {
                return Err(falla("el archivo trae menos bytes de los que declara"));
            }
            tensores.push(TensorPth {
                nombre,
                tipo: t.dtype,
                forma: t.forma.clone(),
                entrada,
                offset: t.offset,
            });
        }
        Ok(Self { zip, tensores })
    }

    pub fn tensores(&self) -> &[TensorPth] {
        &self.tensores
    }

    /// Los bytes del tensor número `i` de [`Pth::tensores`], tal cual (little-endian, contiguos).
    pub fn leer(&mut self, i: usize) -> Resultado<Vec<u8>> {
        let t = self
            .tensores
            .get(i)
            .ok_or_else(|| error::pickle("tensor inexistente"))?;
        let desde = (t.offset as u64)
            .checked_mul(t.tipo.bytes() as u64)
            .ok_or_else(|| error::pickle("offset fuera de rango"))?;
        let (entrada, largo) = (t.entrada.clone(), t.bytes());
        self.zip.leer_tramo(&entrada, desde, largo)
    }
}

