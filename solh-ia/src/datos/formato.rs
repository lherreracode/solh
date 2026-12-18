//! `solh-ia datos formatear`: las tareas aceptadas (`tareas.jsonl`) a conversaciones en el formato exacto del agente que escribe
//! (`src/editar/agente.rs`), listas para entrenar con TRL (`prompt` y `completion` conversacionales, con las herramientas).
//!
//! Nada de esto lo escribe un modelo: el prompt de sistema, el primer mensaje y el resultado de la herramienta salen del mismo código
//! que usa el agente, corriendo `reemplazar` de verdad sobre el archivo de la tarea en una carpeta temporal. Cada tarea da dos
//! ejemplos, uno por cada vez que el agente genera:
//!
//! 1. sistema + pedido → `<analisis>…</analisis>` y la llamada a `reemplazar`;
//! 2. lo anterior (con el análisis quitado, como lo ve el agente en el historial) + el resultado → `<analisis>…</analisis>` y el
//!    resumen, sin llamadas.
//!
//! La separación en entrenamiento, validación y prueba es por página de origen: los ejemplos de una misma página van juntos.
use std::io::{BufRead as _, Write as _};
use std::path::Path;

use serde_json::{json, Value};

use super::extraer::huella;
use super::generar::Tarea;
use crate::editar::agente;
use crate::editar::herramientas::Herramientas;

/// `buscar` y `poner` para pasar de `antes` a `despues` con un solo `reemplazar`: las líneas que cambian, con las de alrededor que
/// hagan falta para que `buscar` aparezca una sola vez en `antes`.
pub fn llamada(antes: &str, despues: &str) -> Result<(String, String), String> {
    let a: Vec<&str> = antes.split_inclusive('\n').collect();
    let d: Vec<&str> = despues.split_inclusive('\n').collect();
    if a == d {
        return Err("no cambia nada".into());
    }
    let mut p = 0;
    while p < a.len() && p < d.len() && a[p] == d[p] {
        p += 1;
    }
    let mut s = 0;
    while s < a.len() - p && s < d.len() - p && a[a.len() - 1 - s] == d[d.len() - 1 - s] {
        s += 1;
    }
    for k in 0..=a.len() {
        let (desde, hasta_a, hasta_d) = (
            p.saturating_sub(k),
            (a.len() - s + k).min(a.len()),
            (d.len() - s + k).min(d.len()),
        );
        let buscar = a[desde..hasta_a].concat();
        if buscar.trim().is_empty() || antes.matches(&buscar).count() != 1 {
            continue;
        }
        return Ok((buscar, d[desde..hasta_d].concat()));
    }
    Err("no hay un texto único que reemplazar".into())
}

/// Los dos ejemplos de entrenamiento de una tarea.
pub fn ejemplos(t: &Tarea) -> Result<[Value; 2], String> {
    let dir = solh_complemento::seguridad::carpeta_temporal("solh-ia-datos")?;
    let r = (|| {
        let ruta = dir.join(&t.archivo);
        std::fs::create_dir_all(ruta.parent().unwrap_or(&dir)).map_err(|e| e.to_string())?;
        std::fs::write(&ruta, &t.antes).map_err(|e| e.to_string())?;
        let mut herr = Herramientas::abrir(&dir)?;
        let inicial = agente::mensaje_inicial(&herr, &t.pedido);
        if !inicial.contains(&format!("<<<ARCHIVO {}", t.archivo)) {
            return Err("el pedido no nombra el archivo: el agente no lo vería".into());
        }
        let (buscar, poner) = llamada(&t.antes, &t.despues)?;
        let argumentos = json!({"ruta": t.archivo, "buscar": buscar, "poner": poner});
        let resultado = herr.ejecutar("reemplazar", &argumentos);
        let cambios = herr.cambios();
        if resultado.starts_with("Error:")
            || cambios.len() != 1
            || cambios[0].despues.as_deref() != Some(t.despues.as_str())
        {
            return Err(format!("reemplazar no da el archivo esperado: {resultado}"));
        }
        let sistema = json!({"role": "system", "content": agente::SISTEMA});
        let usuario = json!({"role": "user", "content": inicial});
        let llamada = json!([{"type": "function", "function": {"name": "reemplazar", "arguments": argumentos}}]);
        let paso1 = json!({"role": "assistant", "content": format!("<analisis>\n{}\n</analisis>", t.analisis.trim()), "tool_calls": llamada});
        // en el historial el agente guarda el turno sin el análisis (`sin_analisis`)
        let historial = json!({"role": "assistant", "content": "", "tool_calls": llamada});
        let herramienta = json!({"role": "tool", "content": resultado});
        let paso2 = json!({"role": "assistant", "content": format!(
            "<analisis>\nYa está el cambio en {}: no falta nada más.\n</analisis>\n{}", t.archivo, t.resumen.trim())});
        let base = json!({"id": t.id, "fuente": t.fuente, "ruta": t.ruta, "commit": t.commit, "licencia": t.licencia,
            "lenguaje": t.lenguaje, "tools": Herramientas::esquemas()});
        let con = |prompt: Value, completion: Value| {
            let mut v = base.clone();
            v["prompt"] = prompt;
            v["completion"] = json!([completion]);
            v
        };
        Ok([
            con(json!([sistema, usuario]), paso1),
            con(json!([sistema, usuario, historial, herramienta]), paso2),
        ])
    })();
    let _ = std::fs::remove_dir_all(&dir);
    r
}

/// En qué conjunto va una página: 90 % entrenamiento, 5 % validación, 5 % prueba.
pub fn conjunto(fuente: &str, ruta: &str) -> &'static str {
    let h = u64::from_str_radix(&huella(&format!("{fuente}/{ruta}")), 16).unwrap_or(0);
    match h % 100 {
        0..=89 => "entrenamiento",
        90..=94 => "validacion",
        _ => "prueba",
    }
}

pub fn ejecutar(docs: &Path) -> Result<String, String> {
    let datos = docs.join("datos");
    let entrada = datos.join("tareas.jsonl");
    let f = std::fs::File::open(&entrada)
        .map_err(|e| format!("{}: {e} (¿corriste «datos generar»?)", entrada.display()))?;
    let mut salidas = std::collections::BTreeMap::new();
    for nombre in ["entrenamiento", "validacion", "prueba"] {
        let w = std::fs::File::create(datos.join(format!("{nombre}.jsonl")))
            .map_err(|e| e.to_string())?;
        salidas.insert(nombre, (std::io::BufWriter::new(w), 0usize));
    }
    let mut descartadas = 0;
    for linea in std::io::BufReader::new(f).lines() {
        let linea = linea.map_err(|e| e.to_string())?;
        let t: Tarea = serde_json::from_str(&linea).map_err(|e| format!("tareas.jsonl: {e}"))?;
        let Ok(ejemplos) = ejemplos(&t) else {
            descartadas += 1;
            continue;
        };
        let (w, n) = salidas
            .get_mut(conjunto(&t.fuente, &t.ruta))
            .ok_or("conjunto")?;
        for e in ejemplos {
            serde_json::to_writer(&mut *w, &e).map_err(|e| e.to_string())?;
            w.write_all(b"\n").map_err(|e| e.to_string())?;
            *n += 1;
        }
    }
    let mut s = String::new();
    for (nombre, (mut w, n)) in salidas {
        w.flush().map_err(|e| e.to_string())?;
        s.push_str(&format!("{nombre}: {n} ejemplos\n"));
    }
    if descartadas > 0 {
        s.push_str(&format!("{descartadas} tareas descartadas al formatear\n"));
    }
    Ok(s)
}

