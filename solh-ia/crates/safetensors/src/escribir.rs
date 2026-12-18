//! Escritor de Safetensors, tensor por tensor: el encabezado sale de la lista de tensores (nombre, tipo y forma) y después se
//! escriben los datos en ese mismo orden, sin tener el archivo entero en memoria (un 7B cuantizado son gigas). Escribe en
//! `<archivo>.parcial` y lo renombra al terminar, así un corte no deja un archivo a medias con el nombre bueno.
use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use crate::{nombre_valido, Error, Resultado, Tipo};

/// Un tensor por escribir.
pub struct Plan {
    pub nombre: String,
    pub tipo: Tipo,
    pub forma: Vec<usize>,
}

pub struct Escritor {
    archivo: BufWriter<File>,
    parcial: PathBuf,
    destino: PathBuf,
    /// Los que faltan, en orden, con su largo en bytes.
    pendientes: VecDeque<(String, usize)>,
}

fn escritura(ruta: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |origen| Error::Lectura {
        ruta: ruta.to_path_buf(),
        origen,
    }
}

impl Tipo {
    /// El nombre en el encabezado.
    pub fn nombre(self) -> &'static str {
        match self {
            Self::F32 => "F32",
            Self::F16 => "F16",
            Self::BF16 => "BF16",
            Self::I8 => "I8",
            Self::U8 => "U8",
        }
    }
}

impl Escritor {
    pub fn crear(
        destino: &Path,
        tensores: &[Plan],
        metadatos: &BTreeMap<String, String>,
    ) -> Resultado<Self> {
        let mut encabezado = Map::new();
        if !metadatos.is_empty() {
            encabezado.insert("__metadata__".into(), json!(metadatos));
        }
        let mut offset = 0usize;
        let mut pendientes = VecDeque::with_capacity(tensores.len());
        for t in tensores {
            if !nombre_valido(&t.nombre)
                || t.nombre == "__metadata__"
                || encabezado.contains_key(&t.nombre)
            {
                return Err(Error::NombreInvalido(t.nombre.clone()));
            }
            let largo = t
                .forma
                .iter()
                .try_fold(t.tipo.bytes(), |a, &d| a.checked_mul(d))
                .ok_or_else(|| Error::TensorInvalido(t.nombre.clone()))?;
            encabezado.insert(
                t.nombre.clone(),
                json!({"dtype": t.tipo.nombre(), "shape": t.forma, "data_offsets": [offset, offset + largo]}),
            );
            offset += largo;
            pendientes.push_back((t.nombre.clone(), largo));
        }
        let mut json = serde_json::to_vec(&Value::Object(encabezado))?;
        // los datos empiezan alineados a 8 bytes
        while !(json.len() + 8).is_multiple_of(8) {
            json.push(b' ');
        }
        let parcial = destino.with_extension("safetensors.parcial");
        let mut archivo = BufWriter::with_capacity(
            8 << 20,
            File::create(&parcial).map_err(escritura(&parcial))?,
        );
        archivo
            .write_all(&(json.len() as u64).to_le_bytes())
            .and_then(|_| archivo.write_all(&json))
            .map_err(escritura(&parcial))?;
        Ok(Self {
            archivo,
            parcial,
            destino: destino.to_path_buf(),
            pendientes,
        })
    }

    /// Los datos del próximo tensor de la lista.
    pub fn escribir(&mut self, nombre: &str, bytes: &[u8]) -> Resultado<()> {
        match self.pendientes.pop_front() {
            Some((n, largo)) if n == nombre && largo == bytes.len() => {}
            _ => return Err(Error::TensorInvalido(nombre.to_owned())),
        }
        self.archivo
            .write_all(bytes)
            .map_err(escritura(&self.parcial))
    }

    /// Cierra el archivo y le pone su nombre. Falla si faltó escribir algún tensor.
    pub fn terminar(mut self) -> Resultado<()> {
        if let Some((n, _)) = self.pendientes.front() {
            return Err(Error::TensorInvalido(n.clone()));
        }
        self.archivo.flush().map_err(escritura(&self.parcial))?;
        self.archivo
            .get_ref()
            .sync_all()
            .map_err(escritura(&self.parcial))?;
        fs::rename(&self.parcial, &self.destino).map_err(escritura(&self.destino))
    }
}

