//! Registro de trabajos largos en segundo plano (hoy, las operaciones de la Tienda): quien los lanza recibe un id, escribe líneas de avance
//! y la interfaz las va consultando con `trabajo`. Se olvidan los terminados más viejos cuando pasan de 20.
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const MAX_LINEAS: usize = 5000;

use crate::bloquear;

pub(crate) struct Trabajo {
    lineas: Vec<String>,
    fin: bool,
    ok: bool,
    inicio: Instant,
}
static TRABAJOS: Mutex<Option<HashMap<String, Arc<Mutex<Trabajo>>>>> = Mutex::new(None);
static CONTADOR: AtomicU64 = AtomicU64::new(0);

pub(crate) fn nuevo_trabajo() -> (String, Arc<Mutex<Trabajo>>) {
    let id = format!("t{}", CONTADOR.fetch_add(1, Ordering::SeqCst) + 1);
    let t = Arc::new(Mutex::new(Trabajo {
        lineas: Vec::new(),
        fin: false,
        ok: false,
        inicio: Instant::now(),
    }));
    let mut g = bloquear(&TRABAJOS);
    let m = g.get_or_insert_with(HashMap::new);
    if m.len() >= 20 {
        // se olvidan los terminados más viejos
        let mut viejos: Vec<_> = m
            .iter()
            .filter(|(_, t)| bloquear(t).fin)
            .map(|(k, t)| (k.clone(), bloquear(t).inicio))
            .collect();
        viejos.sort_by_key(|x| x.1);
        for (k, _) in viejos.into_iter().take(10) {
            m.remove(&k);
        }
    }
    m.insert(id.clone(), Arc::clone(&t));
    (id, t)
}
pub(crate) fn linea(t: &Arc<Mutex<Trabajo>>, s: String) {
    let mut g = bloquear(t);
    if g.lineas.len() < MAX_LINEAS {
        g.lineas.push(s);
    }
}
pub(crate) fn terminar(t: &Arc<Mutex<Trabajo>>, ok: bool) {
    let mut g = bloquear(t);
    g.fin = true;
    g.ok = ok;
}

pub(crate) fn trabajo(p: &Peticion) -> Resultado {
    let id = p.param("id").unwrap_or("");
    let t = bloquear(&TRABAJOS)
        .as_ref()
        .and_then(|m| m.get(id).cloned())
        .ok_or(Error::Http(404, "Ese trabajo ya no existe.".to_string()))?;
    let desde = p
        .param("desde")
        .and_then(|d| d.parse::<usize>().ok())
        .unwrap_or(0);
    let g = bloquear(&t);
    Ok(
        json!({ "lineas": g.lineas.iter().skip(desde).collect::<Vec<_>>(), "total": g.lineas.len(), "fin": g.fin, "ok": g.ok }),
    )
}
