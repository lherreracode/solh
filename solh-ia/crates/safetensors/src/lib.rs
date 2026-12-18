//! Lector de Safetensors (fase M3 de `PLAN-IA.md`).
//!
//! El formato: `u64` little-endian con el largo del encabezado, el encabezado (JSON) y los datos. El encabezado se valida entero antes
//! de exponer un solo byte de pesos:
//! - largo entre 1 byte y 100 MB, y que entre en el archivo;
//! - JSON objeto: `__metadata__` (una vez, solo textos) y por cada tensor `dtype` (F32, F16, BF16, I8, U8), `shape` y `data_offsets`;
//! - nombres válidos (1 a 1024 caracteres ASCII visibles) y sin repetir;
//! - `prod(shape) × tamaño(dtype) == fin − inicio`, sin overflow;
//! - los rangos, ordenados por offset, cubren los datos de punta a punta: sin pisarse, sin huecos y sin pasarse del archivo.
//!
//! [`Archivo`] lee un `.safetensors` con mmap (los pesos no se copian a RAM: los trae el page cache al usarlos) y [`Modelo`] junta los
//! shards de un `model.safetensors.index.json`.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod escribir;
pub use escribir::{Escritor, Plan};

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use thiserror::Error;

pub const MAX_ENCABEZADO: usize = 100_000_000;
pub const MAX_NOMBRE: usize = 1024;
pub const INDICE: &str = "model.safetensors.index.json";
pub const UNICO: &str = "model.safetensors";

#[derive(Debug, Error)]
pub enum Error {
    #[error("No se pudo leer {ruta}: {origen}")]
    Lectura {
        ruta: PathBuf,
        #[source]
        origen: io::Error,
    },
    #[error("Largo de encabezado Safetensors inválido.")]
    LongitudEncabezado,
    #[error("Encabezado Safetensors inválido: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Nombre de tensor inválido: {0:?}")]
    NombreInvalido(String),
    #[error("Dimensiones u offsets inválidos para {0:?}.")]
    TensorInvalido(String),
    #[error("El archivo contiene bytes de pesos sin asignar.")]
    DatosSinAsignar,
    #[error("Índice de shards inválido: {0}")]
    Indice(String),
}

pub type Resultado<T> = Result<T, Error>;

fn leer_err(ruta: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
    move |origen| Error::Lectura {
        ruta: ruta.to_path_buf(),
        origen,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Tipo {
    F32,
    F16,
    BF16,
    I8,
    U8,
}

impl Tipo {
    pub fn bytes(self) -> usize {
        match self {
            Self::F32 => 4,
            Self::F16 | Self::BF16 => 2,
            Self::I8 | Self::U8 => 1,
        }
    }
}

/// Lo que el encabezado dice de un tensor (ya validado).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Info {
    pub dtype: Tipo,
    pub shape: Vec<usize>,
    pub data_offsets: [usize; 2],
}

/// Los bytes de un tensor y cómo leerlos.
#[derive(Debug, Clone, Copy)]
pub struct Tensor<'a> {
    pub tipo: Tipo,
    pub dimensiones: &'a [usize],
    pub bytes: &'a [u8],
}

pub fn nombre_valido(nombre: &str) -> bool {
    (1..=MAX_NOMBRE).contains(&nombre.len()) && nombre.bytes().all(|b| b.is_ascii_graphic())
}

/// Encabezado validado: tensores por nombre y metadatos.
#[derive(Debug, Clone, Default)]
pub struct Encabezado {
    pub tensores: BTreeMap<String, Info>,
    pub metadatos: BTreeMap<String, String>,
}

struct Crudo(Encabezado);

impl<'de> Deserialize<'de> for Crudo {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Lector;

        impl<'de> Visitor<'de> for Lector {
            type Value = Crudo;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("un objeto Safetensors")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut mapa: M) -> Result<Crudo, M::Error> {
                let mut e = Encabezado::default();
                let mut metadatos = false;
                while let Some(nombre) = mapa.next_key::<String>()? {
                    if nombre == "__metadata__" {
                        if metadatos {
                            return Err(de::Error::duplicate_field("__metadata__"));
                        }
                        e.metadatos = mapa.next_value()?;
                        metadatos = true;
                        continue;
                    }
                    let std::collections::btree_map::Entry::Vacant(lugar) =
                        e.tensores.entry(nombre)
                    else {
                        return Err(de::Error::custom("nombre de tensor duplicado"));
                    };
                    lugar.insert(mapa.next_value()?);
                }
                Ok(Crudo(e))
            }
        }

        d.deserialize_map(Lector)
    }
}

/// Valida un encabezado JSON para `longitud_datos` bytes de datos.
pub fn analizar_encabezado(json: &[u8], longitud_datos: usize) -> Resultado<Encabezado> {
    if json.first() != Some(&b'{') {
        return Err(Error::LongitudEncabezado);
    }
    let Crudo(e) = serde_json::from_slice(json)?;
    if let Some(malo) = e.tensores.keys().find(|n| !nombre_valido(n)) {
        return Err(Error::NombreInvalido(malo.clone()));
    }
    let mut por_offset: Vec<_> = e.tensores.iter().collect();
    por_offset.sort_unstable_by_key(|(_, i)| i.data_offsets);
    let mut siguiente = 0;
    for (nombre, info) in por_offset {
        let [inicio, fin] = info.data_offsets;
        let bytes = info
            .shape
            .iter()
            .try_fold(info.dtype.bytes(), |total, &d| total.checked_mul(d));
        if bytes.is_none()
            || inicio != siguiente
            || fin > longitud_datos
            || fin.checked_sub(inicio) != bytes
        {
            return Err(Error::TensorInvalido(nombre.clone()));
        }
        siguiente = fin;
    }
    if siguiente != longitud_datos {
        return Err(Error::DatosSinAsignar);
    }
    Ok(e)
}

fn longitud_encabezado(prefijo: [u8; 8]) -> Resultado<usize> {
    let longitud =
        usize::try_from(u64::from_le_bytes(prefijo)).map_err(|_| Error::LongitudEncabezado)?;
    if !(1..=MAX_ENCABEZADO).contains(&longitud) {
        return Err(Error::LongitudEncabezado);
    }
    Ok(longitud)
}

/// Separa y valida un archivo completo en memoria: (encabezado, offset de los datos).
pub fn analizar(archivo: &[u8]) -> Resultado<(Encabezado, usize)> {
    let (prefijo, resto) = archivo
        .split_first_chunk::<8>()
        .ok_or(Error::LongitudEncabezado)?;
    let longitud = longitud_encabezado(*prefijo)?;
    let (json, datos) = resto
        .split_at_checked(longitud)
        .ok_or(Error::LongitudEncabezado)?;
    Ok((analizar_encabezado(json, datos.len())?, 8 + longitud))
}

/// Pesos sobre un slice ya en memoria (pruebas y archivos chicos).
pub struct Pesos<'a> {
    datos: &'a [u8],
    encabezado: Encabezado,
}

impl<'a> Pesos<'a> {
    pub fn leer(archivo: &'a [u8]) -> Resultado<Self> {
        let (encabezado, inicio) = analizar(archivo)?;
        Ok(Self {
            datos: &archivo[inicio..],
            encabezado,
        })
    }

    pub fn tensor(&self, nombre: &str) -> Option<Tensor<'_>> {
        tensor_en(&self.encabezado, self.datos, nombre)
    }

    pub fn nombres(&self) -> impl ExactSizeIterator<Item = &str> {
        self.encabezado.tensores.keys().map(String::as_str)
    }
}

fn tensor_en<'a>(e: &'a Encabezado, datos: &'a [u8], nombre: &str) -> Option<Tensor<'a>> {
    let info = e.tensores.get(nombre)?;
    let [inicio, fin] = info.data_offsets;
    // los offsets ya se validaron contra el largo de los datos
    Some(Tensor {
        tipo: info.dtype,
        dimensiones: &info.shape,
        bytes: datos.get(inicio..fin)?,
    })
}

/// Cuenta los tensores leyendo solo el encabezado. `longitud_archivo` es el tamaño del archivo entero.
pub fn contar_tensores(mut archivo: impl Read, longitud_archivo: u64) -> Resultado<usize> {
    let ruta = Path::new("(entrada)");
    let mut prefijo = [0; 8];
    archivo.read_exact(&mut prefijo).map_err(leer_err(ruta))?;
    let longitud = longitud_encabezado(prefijo)?;
    let longitud_datos = longitud_archivo
        .checked_sub(8 + longitud as u64)
        .and_then(|b| usize::try_from(b).ok())
        .ok_or(Error::LongitudEncabezado)?;
    let mut json = vec![0; longitud];
    archivo.read_exact(&mut json).map_err(leer_err(ruta))?;
    Ok(analizar_encabezado(&json, longitud_datos)?.tensores.len())
}

/// Abre un archivo regular (no un enlace simbólico).
fn abrir_regular(ruta: &Path) -> Resultado<File> {
    let meta = std::fs::symlink_metadata(ruta).map_err(leer_err(ruta))?;
    if !meta.file_type().is_file() {
        return Err(Error::Lectura {
            ruta: ruta.to_path_buf(),
            origen: io::Error::new(io::ErrorKind::InvalidInput, "no es un archivo regular"),
        });
    }
    File::open(ruta).map_err(leer_err(ruta))
}

/// Un `.safetensors` abierto con mmap.
///
/// El mapeo es de solo lectura. Si otro proceso trunca el archivo mientras está abierto, leerlo da SIGBUS: los modelos se escriben
/// enteros en un `.parcial` y se renombran al final (PLAN-IA I1), así que un archivo abierto no cambia.
pub struct Archivo {
    ruta: PathBuf,
    mapa: memmap2::Mmap,
    inicio_datos: usize,
    encabezado: Encabezado,
}

impl Archivo {
    pub fn abrir(ruta: &Path) -> Resultado<Self> {
        let archivo = abrir_regular(ruta)?;
        // SAFETY: mapeo de solo lectura de un archivo regular; ver la nota del tipo sobre truncamientos.
        let mapa = unsafe { memmap2::Mmap::map(&archivo) }.map_err(leer_err(ruta))?;
        let (encabezado, inicio_datos) = analizar(&mapa)?;
        Ok(Self {
            ruta: ruta.to_path_buf(),
            mapa,
            inicio_datos,
            encabezado,
        })
    }

    pub fn ruta(&self) -> &Path {
        &self.ruta
    }

    pub fn encabezado(&self) -> &Encabezado {
        &self.encabezado
    }

    pub fn tensor(&self, nombre: &str) -> Option<Tensor<'_>> {
        tensor_en(&self.encabezado, &self.mapa[self.inicio_datos..], nombre)
    }
}

#[derive(Deserialize)]
struct IndiceJson {
    weight_map: BTreeMap<String, String>,
}

/// Un nombre de shard: un archivo `.safetensors` en la misma carpeta (sin `/`, sin `..`, sin empezar con punto).
fn shard_valido(nombre: &str) -> bool {
    nombre.ends_with(".safetensors")
        && !nombre.starts_with('.')
        && nombre.len() <= 255
        && nombre
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'/' && b != b'\\')
}

/// Un modelo: `model.safetensors` o los shards de `model.safetensors.index.json`.
pub struct Modelo {
    archivos: Vec<Archivo>,
    /// Nombre del tensor → archivo.
    ubicacion: BTreeMap<String, usize>,
}

impl Modelo {
    /// Abre el modelo de `carpeta`. Con índice, comprueba que cada tensor del índice esté en su shard y que cada tensor de los shards
    /// figure en el índice (en ese shard).
    pub fn abrir(carpeta: &Path) -> Resultado<Self> {
        let ruta_indice = carpeta.join(INDICE);
        if !ruta_indice.exists() {
            let archivo = Archivo::abrir(&carpeta.join(UNICO))?;
            let ubicacion = archivo
                .encabezado
                .tensores
                .keys()
                .map(|n| (n.clone(), 0))
                .collect();
            return Ok(Self {
                archivos: vec![archivo],
                ubicacion,
            });
        }
        let mut texto = Vec::new();
        abrir_regular(&ruta_indice)?
            .take(MAX_ENCABEZADO as u64 + 1)
            .read_to_end(&mut texto)
            .map_err(leer_err(&ruta_indice))?;
        if texto.len() > MAX_ENCABEZADO {
            return Err(Error::Indice("el índice es demasiado grande".into()));
        }
        let indice: IndiceJson = serde_json::from_slice(&texto)?;
        Self::desde_indice(carpeta, &indice.weight_map)
    }

    fn desde_indice(carpeta: &Path, mapa: &BTreeMap<String, String>) -> Resultado<Self> {
        if mapa.is_empty() {
            return Err(Error::Indice("weight_map vacío".into()));
        }
        let mut shards: Vec<&str> = mapa.values().map(String::as_str).collect();
        shards.sort_unstable();
        shards.dedup();
        if let Some(malo) = shards.iter().find(|s| !shard_valido(s)) {
            return Err(Error::Indice(format!("nombre de shard inválido: {malo:?}")));
        }
        let archivos = shards
            .iter()
            .map(|s| Archivo::abrir(&carpeta.join(s)))
            .collect::<Resultado<Vec<_>>>()?;
        let mut ubicacion = BTreeMap::new();
        for (nombre, shard) in mapa {
            let i = shards
                .binary_search(&shard.as_str())
                .map_err(|_| Error::Indice(format!("{nombre}: shard desconocido")))?;
            if !archivos[i].encabezado.tensores.contains_key(nombre) {
                return Err(Error::Indice(format!("{nombre} no está en {shard}")));
            }
            ubicacion.insert(nombre.clone(), i);
        }
        for (i, a) in archivos.iter().enumerate() {
            if let Some(n) = a
                .encabezado
                .tensores
                .keys()
                .find(|n| ubicacion.get(*n) != Some(&i))
            {
                return Err(Error::Indice(format!(
                    "{n} está en {} pero el índice no lo ubica ahí",
                    shards[i]
                )));
            }
        }
        Ok(Self {
            archivos,
            ubicacion,
        })
    }

    pub fn tensor(&self, nombre: &str) -> Option<Tensor<'_>> {
        self.archivos
            .get(*self.ubicacion.get(nombre)?)?
            .tensor(nombre)
    }

    pub fn nombres(&self) -> impl ExactSizeIterator<Item = &str> {
        self.ubicacion.keys().map(String::as_str)
    }

    pub fn archivos(&self) -> &[Archivo] {
        &self.archivos
    }

    /// Los tensores cuyo nombre empieza con `prefijo` (p. ej. `model.layers.3.`), para cargar el modelo capa por capa.
    pub fn con_prefijo<'a>(&'a self, prefijo: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.ubicacion
            .range(prefijo.to_owned()..)
            .map(|(n, _)| n.as_str())
            .take_while(move |n| n.starts_with(prefijo))
    }

    /// Cantidad de capas `model.layers.N.` (la mayor N más uno).
    pub fn capas(&self) -> usize {
        self.nombres()
            .filter_map(|n| {
                n.strip_prefix("model.layers.")?
                    .split('.')
                    .next()?
                    .parse::<usize>()
                    .ok()
            })
            .max()
            .map_or(0, |n| n + 1)
    }

    /// Bytes de pesos en total.
    pub fn bytes(&self) -> usize {
        self.nombres()
            .filter_map(|n| self.tensor(n))
            .map(|t| t.bytes.len())
            .sum()
    }
}

