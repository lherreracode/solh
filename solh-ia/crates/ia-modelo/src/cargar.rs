//! Pesos de un [`Modelo`] Safetensors a tensores de la GPU.
//!
//! La carga es **por prefijo** (una capa: `model.layers.N.`): cada tensor se sube desde el mmap con el staging del motor, así el host
//! no tiene el modelo entero en RAM; el page cache trae solo lo que se va leyendo.
use std::collections::BTreeMap;

use ia_safetensors::{Modelo, Pesos, Tipo};
use ia_tensor::{DType, Motor, Tensor};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error(
        "{nombre}: los pesos en {tipo:?} todavía no se cargan (la cuantización es la fase M9)"
    )]
    TipoNoSoportado { nombre: String, tipo: Tipo },
    #[error("El modelo no tiene el tensor {0}")]
    Falta(String),
    #[error("config.json: {0}")]
    Config(String),
    #[error("El modelo usa algo que todavía no está implementado: {0}")]
    NoSoportado(String),
    #[error("{0}")]
    Forma(String),
    #[error("Se necesitan {pedido} posiciones y la cache tiene lugar para {capacidad}")]
    Contexto { pedido: usize, capacidad: usize },
    #[error(transparent)]
    Calculo(#[from] ia_tensor::Error),
    #[error("{nombre}: {origen}")]
    Tensor {
        nombre: String,
        #[source]
        origen: ia_tensor::Error,
    },
}

impl Error {
    pub fn es_fatal(&self) -> bool {
        match self {
            Error::Tensor { origen, .. } | Error::Calculo(origen) => origen.es_fatal(),
            _ => false,
        }
    }
}

/// De dónde salen los pesos: el modelo en disco ([`Modelo`], con mmap) o un Safetensors en memoria ([`Pesos`], para las pruebas).
pub trait Fuente {
    fn tensor(&self, nombre: &str) -> Option<ia_safetensors::Tensor<'_>>;
}

impl Fuente for Modelo {
    fn tensor(&self, nombre: &str) -> Option<ia_safetensors::Tensor<'_>> {
        Modelo::tensor(self, nombre)
    }
}

impl Fuente for Pesos<'_> {
    fn tensor(&self, nombre: &str) -> Option<ia_safetensors::Tensor<'_>> {
        Pesos::tensor(self, nombre)
    }
}

pub fn dtype_de(tipo: Tipo) -> Option<DType> {
    match tipo {
        Tipo::F32 => Some(DType::F32),
        Tipo::F16 => Some(DType::F16),
        Tipo::BF16 => Some(DType::BF16),
        Tipo::I8 | Tipo::U8 => None,
    }
}

/// Sube un tensor del modelo a la GPU, con su tipo de origen (sin convertir).
pub fn cargar_tensor(
    motor: &mut Motor,
    fuente: &impl Fuente,
    nombre: &str,
) -> Result<Tensor, Error> {
    let t = fuente
        .tensor(nombre)
        .ok_or_else(|| Error::Falta(nombre.to_owned()))?;
    let dtype = dtype_de(t.tipo).ok_or_else(|| Error::TipoNoSoportado {
        nombre: nombre.to_owned(),
        tipo: t.tipo,
    })?;
    motor
        .desde_bytes(t.dimensiones, dtype, t.bytes)
        .map_err(|origen| Error::Tensor {
            nombre: nombre.to_owned(),
            origen,
        })
}

/// Sube todos los tensores cuyo nombre empieza con `prefijo` (p. ej. `model.layers.3.`).
pub fn cargar_prefijo(
    motor: &mut Motor,
    modelo: &Modelo,
    prefijo: &str,
) -> Result<BTreeMap<String, Tensor>, Error> {
    let mut tensores = BTreeMap::new();
    for nombre in modelo.con_prefijo(prefijo) {
        tensores.insert(nombre.to_owned(), cargar_tensor(motor, modelo, nombre)?);
    }
    Ok(tensores)
}
