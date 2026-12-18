//! Pasa un `.pth` o `.pt` a Safetensors, el formato que lee el resto de IA LH.
//!
//! Los tensores salen ordenados por nombre y con el mismo tipo que traen (sin redondear nada). Los enteros (`num_batches_tracked`,
//! `position_ids`: contadores y tablas de índices, no pesos) se omiten y se informan. Un tipo que no se puede convertir sin perder
//! información (`float64`) es un error, no un redondeo en silencio.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use ia_safetensors::{Escritor, Plan, Tipo};

use crate::error::{Error, Resultado};
use crate::{Dtipo, Pth};

fn escribir<R: std::io::Read + std::io::Seek>(
    destino: &Path,
    planes: &[Plan],
    indices: &[usize],
    pth: &mut Pth<R>,
) -> Resultado<u64> {
    let metadatos = BTreeMap::from([("format".to_owned(), "pt".to_owned())]);
    let mut escritor = Escritor::crear(destino, planes, &metadatos).map_err(falla)?;
    let mut bytes = 0u64;
    for (plan, &i) in planes.iter().zip(indices) {
        let datos = pth.leer(i)?;
        bytes += datos.len() as u64;
        escritor.escribir(&plan.nombre, &datos).map_err(falla)?;
    }
    escritor.terminar().map_err(falla)?;
    Ok(bytes)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumen {
    pub convertidos: usize,
    pub bytes: u64,
    /// Los tensores enteros que no se copiaron.
    pub omitidos: Vec<String>,
}

fn tipo_de(d: Dtipo) -> Option<Tipo> {
    match d {
        Dtipo::F32 => Some(Tipo::F32),
        Dtipo::F16 => Some(Tipo::F16),
        Dtipo::BF16 => Some(Tipo::BF16),
        Dtipo::I8 => Some(Tipo::I8),
        Dtipo::U8 => Some(Tipo::U8),
        _ => None,
    }
}

fn es_entero(d: Dtipo) -> bool {
    matches!(d, Dtipo::I64 | Dtipo::I32 | Dtipo::I16 | Dtipo::Bool)
}

fn falla(e: impl std::fmt::Display) -> Error {
    Error::Conversion(e.to_string())
}

/// Convierte `origen` en `destino` (que debe terminar en `.safetensors` y no existir). Escribe en `destino.parcial` y lo renombra al
/// terminar: si algo falla no queda un archivo a medias con el nombre bueno.
pub fn a_safetensors(origen: &Path, destino: &Path) -> Resultado<Resumen> {
    if destino.extension().and_then(|e| e.to_str()) != Some("safetensors") {
        return Err(falla("el destino tiene que terminar en .safetensors"));
    }
    if destino.exists() {
        return Err(falla(format!(
            "{} ya existe: no se pisa",
            destino.display()
        )));
    }
    let mut pth = Pth::abrir_ruta(origen)?;
    let mut orden: Vec<usize> = (0..pth.tensores().len()).collect();
    orden.sort_by(|&a, &b| pth.tensores()[a].nombre.cmp(&pth.tensores()[b].nombre));

    let mut planes = Vec::new();
    let mut indices = Vec::new();
    let mut omitidos = Vec::new();
    for i in orden {
        let t = &pth.tensores()[i];
        match tipo_de(t.tipo) {
            Some(tipo) => {
                planes.push(Plan {
                    nombre: t.nombre.clone(),
                    tipo,
                    forma: t.forma.clone(),
                });
                indices.push(i);
            }
            None if es_entero(t.tipo) => omitidos.push(t.nombre.clone()),
            None => {
                return Err(falla(format!(
                    "{} es {:?}: no se convierte sin perder información",
                    t.nombre, t.tipo
                )))
            }
        }
    }
    if planes.is_empty() {
        return Err(falla("no hay pesos que convertir"));
    }
    let parcial = destino.with_extension("safetensors.parcial");
    let r = escribir(destino, &planes, &indices, &mut pth);
    match r {
        Ok(bytes) => Ok(Resumen {
            convertidos: planes.len(),
            bytes,
            omitidos,
        }),
        Err(e) => {
            let _ = fs::remove_file(&parcial);
            Err(e)
        }
    }
}

/// El nombre de los pesos de Kokoro que baja `ia-descargas` (`hub::PESOS_KOKORO`; una prueba del programa principal comprueba que
/// coincidan) y el de su versión en Safetensors.
pub const PESOS_KOKORO: &str = "kokoro-v1_0.pth";
pub const SALIDA_KOKORO: &str = "model.safetensors";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumenKokoro {
    pub pesos_convertidos: bool,
    pub voces_convertidas: usize,
    /// Las que ya tenían su `.safetensors` (se corrió antes).
    pub voces_que_ya_estaban: usize,
}

/// `Ok(true)` si `ruta` es un archivo común, `Ok(false)` si no existe; un enlace simbólico o una carpeta es un error.
fn archivo_comun(ruta: &Path) -> Resultado<bool> {
    match fs::symlink_metadata(ruta) {
        Ok(m) if m.is_file() => Ok(true),
        Ok(_) => Err(falla(format!("{} no es un archivo común", ruta.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Un identificador de voz: letras minúsculas y guion bajo (`ef_dora`), nada que pueda salirse de la carpeta.
fn voz_valida(nombre: &str) -> bool {
    (1..=40).contains(&nombre.len()) && nombre.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// Deja en la carpeta de un Kokoro bajado la versión Safetensors de sus pesos (`model.safetensors`) y de cada voz
/// (`voices/<voz>.safetensors`). Lo que ya está convertido no se repite, así que se puede volver a correr después de un corte.
pub fn kokoro(carpeta: &Path) -> Resultado<ResumenKokoro> {
    let pesos = carpeta.join(PESOS_KOKORO);
    if !archivo_comun(&pesos)? {
        return Err(falla(format!(
            "falta {PESOS_KOKORO} en {}",
            carpeta.display()
        )));
    }
    let salida = carpeta.join(SALIDA_KOKORO);
    let pesos_convertidos = !archivo_comun(&salida)?;
    if pesos_convertidos {
        a_safetensors(&pesos, &salida)?;
    }
    let (mut hechas, mut previas) = (0, 0);
    let voces = carpeta.join("voices");
    match fs::symlink_metadata(&voces) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => {
            return Err(falla(format!(
                "{} no es una carpeta común",
                voces.display()
            )))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(ResumenKokoro {
                pesos_convertidos,
                voces_convertidas: 0,
                voces_que_ya_estaban: 0,
            })
        }
        Err(e) => return Err(e.into()),
    }
    for entrada in fs::read_dir(&voces)? {
        let origen = entrada?.path();
        let Some(voz) = origen
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".pt"))
            .filter(|v| voz_valida(v))
        else {
            continue;
        };
        if !archivo_comun(&origen)? {
            continue;
        }
        let destino = voces.join(format!("{voz}.safetensors"));
        if archivo_comun(&destino)? {
            previas += 1;
        } else {
            a_safetensors(&origen, &destino)?;
            hechas += 1;
        }
    }
    Ok(ResumenKokoro {
        pesos_convertidos,
        voces_convertidas: hechas,
        voces_que_ya_estaban: previas,
    })
}
