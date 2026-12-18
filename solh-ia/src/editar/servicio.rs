//! El agente que escribe desde el Editor (E5 de `docs/editar.md`): lo que corre en el motor (proponer y armar la respuesta) y el
//! registro local de cada pedido con lo que el usuario aceptó y rechazó (no se usa para entrenar).
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ia_modelo::Muestreo;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::agente::{proponer, Ajustes};
use super::borrador::Cambio;
use crate::motor::Cargado;

/// Los mismos ajustes que la línea base de `solh-ia bench editar` (E4): lo que se midió es lo que se usa.
const CONTEXTO: usize = 12288;
const RESPUESTA: usize = 1024;

/// Corre el agente sobre `carpeta` y devuelve la propuesta para la interfaz: cada cambio con su contenido de antes y de después (los
/// necesita `aplicar`), su diff y cuántas líneas agrega y quita. `avance(paso, pasos, "herramienta ruta", cambios)`.
pub fn en_motor(
    c: &mut Cargado,
    carpeta: &Path,
    pedido: &str,
    cancelar: &AtomicBool,
    mut avance: impl FnMut(usize, usize, String, usize),
) -> Result<Value, String> {
    let ajustes = Ajustes {
        capacidad: CONTEXTO,
        respuesta: RESPUESTA,
        muestreo: Muestreo {
            penalizacion_repeticion: c.por_omision.penalizacion_repeticion,
            ..Muestreo::greedy()
        },
        crudo: false,
    };
    let modelo = nombre_del_modelo(&c.carpeta);
    let t0 = Instant::now();
    let p = proponer(c, carpeta, pedido, &ajustes, cancelar, |a| {
        let que = match a.ruta {
            Some(r) => format!("{} {r}", a.herramienta),
            None => a.herramienta.to_owned(),
        };
        avance(a.paso, a.pasos, que, a.cambios);
    })?;
    Ok(json!({
        "cambios": p.cambios.iter().map(para_mostrar).collect::<Vec<_>>(),
        "respuesta": p.respuesta,
        "llamadas": p.llamadas,
        "errores": p.errores,
        "tokens": p.tokens_generados,
        "incompleto": p.incompleto,
        "cancelado": p.cancelado,
        "sin_arreglar": p.sin_arreglar,
        "segundos": t0.elapsed().as_secs_f64(),
        "modelo": modelo,
    }))
}

/// `…/Qwen--Qwen2.5-Coder-7B-Instruct/<revisión>/q4` → `Qwen--Qwen2.5-Coder-7B-Instruct/q4`: las últimas carpetas, sin la revisión.
fn nombre_del_modelo(carpeta: &str) -> String {
    let es_revision = |c: &&str| c.len() == 40 && c.bytes().all(|b| b.is_ascii_hexdigit());
    let partes: Vec<&str> = carpeta.trim_end_matches('/').split('/').collect();
    match partes.iter().rposition(es_revision) {
        // la carpeta de antes de la revisión es el modelo; lo de después, la variante (`q4`)
        Some(i) if i > 0 => [&partes[i - 1..i], &partes[i + 1..]].concat().join("/"),
        _ => partes.last().copied().unwrap_or_default().to_owned(),
    }
}

fn para_mostrar(c: &Cambio) -> Value {
    let diff = c.diff();
    // las dos primeras líneas son los encabezados (`--- a/…`, `+++ b/…`)
    let contar = |signo: char| {
        diff.lines()
            .skip(2)
            .filter(|l| l.starts_with(signo))
            .count()
    };
    let tipo = match (&c.antes, &c.despues) {
        (None, _) => "crear",
        (_, None) => "borrar",
        _ => "modificar",
    };
    json!({
        "ruta": c.ruta, "antes": c.antes, "despues": c.despues, "tipo": tipo, "diff": diff,
        "agregadas": contar('+'), "quitadas": contar('-'),
    })
}

/// Un pedido terminado, como se guarda en `~/.local/share/solh-ia/ediciones/` (solo en este equipo).
#[derive(Debug, Serialize, Deserialize)]
pub struct Registro {
    /// Segundos desde 1970.
    pub fecha: u64,
    pub carpeta: String,
    pub pedido: String,
    pub modelo: Option<String>,
    pub cambios: Vec<Decision>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Decision {
    #[serde(flatten)]
    pub cambio: Cambio,
    pub aceptado: bool,
}

/// Guarda `r` en `carpeta` con un nombre nuevo (escritura atómica) y devuelve su id.
pub fn guardar(carpeta: &Path, r: &Registro) -> Result<String, String> {
    let ahora = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let id = format!(
        "{}-{:06}-{}",
        ahora.as_secs(),
        ahora.subsec_micros(),
        std::process::id()
    );
    let escribir = || -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(carpeta)?;
        let destino = carpeta.join(format!("{id}.json"));
        let temporal = carpeta.join(format!(".{id}.tmp"));
        std::fs::write(&temporal, serde_json::to_vec_pretty(r)?)?;
        std::fs::rename(&temporal, &destino)?;
        Ok(destino)
    };
    escribir().map_err(|e| format!("No se pudo guardar el registro del pedido: {e}"))?;
    Ok(id)
}

