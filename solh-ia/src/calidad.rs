//! `solh-ia calidad CARPETA [--texto ARCHIVO] [--tokens N]` (M9): cuánto cambia el modelo al cuantizarlo. Corre sobre el mismo
//! texto los pesos originales (si entran en la GPU) y los de `CARPETA/q4`, y compara posición por posición: perplejidad, acierto
//! del próximo token y cuántas veces coinciden los argmax de los dos. Guarda el resultado en `metricas/`.
//!
//! El texto por omisión es código de este repo (`src/revisar/informe.rs`): lo que IA LH tiene que leer bien para revisar.
use std::path::{Path, PathBuf};
use std::time::Instant;

use ia_modelo::{Config, Decoder, Logits};
use ia_tensor::Motor;
use ia_tokenizador::{Especiales, Tokenizador};
use serde_json::json;

pub const USO: &str = "Uso: solh-ia calidad CARPETA_DEL_MODELO [--texto ARCHIVO] [--tokens N]";
const TEXTO: &str = include_str!("revisar/informe.rs");
/// Tokens por pase: los logits de un pase ocupan `BLOQUE · vocab · 4` bytes (300 MB con el vocabulario de Qwen).
const BLOQUE: usize = 512;

/// Lo que dio una variante del modelo sobre el texto.
struct Pasada {
    nombre: &'static str,
    /// −log p del token real en cada posición (desde la segunda).
    nll: Vec<f64>,
    argmax: Vec<u32>,
    segundos: f64,
}

fn pasar(
    motor: &mut Motor,
    nombre: &'static str,
    pesos: &Path,
    c: &Config,
    ids: &[u32],
) -> Result<Pasada, String> {
    let t0 = Instant::now();
    let archivos = ia_safetensors::Modelo::abrir(pesos).map_err(|e| e.to_string())?;
    let modelo =
        Decoder::cargar(motor, &archivos, c.clone()).map_err(|e| format!("{nombre}: {e}"))?;
    let mut cache = modelo
        .nueva_cache(motor, ids.len())
        .map_err(|e| e.to_string())?;
    let (mut nll, mut argmax) = (Vec::new(), Vec::new());
    for (b, bloque) in ids.chunks(BLOQUE).enumerate() {
        let logits = modelo
            .adelante(motor, bloque, &mut cache, Logits::Todos)
            .map_err(|e| e.to_string())?;
        let v = motor.a_f32(&logits).map_err(|e| e.to_string())?;
        for (i, fila) in v.chunks(c.vocab_size).enumerate() {
            let pos = b * BLOQUE + i;
            let Some(&siguiente) = ids.get(pos + 1) else {
                break;
            };
            let max = fila.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let suma: f64 = fila.iter().map(|&x| f64::from(x - max).exp()).sum();
            nll.push(suma.ln() - f64::from(fila[siguiente as usize] - max));
            argmax.push(
                fila.iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(&a.0)))
                    .map_or(0, |(k, _)| k as u32),
            );
        }
    }
    Ok(Pasada {
        nombre,
        nll,
        argmax,
        segundos: t0.elapsed().as_secs_f64(),
    })
}

pub fn ejecutar(args: &[std::ffi::OsString]) -> Result<PathBuf, String> {
    let mut args = args.iter();
    let carpeta = PathBuf::from(args.next().ok_or(USO)?);
    let (mut texto, mut tokens) = (TEXTO.to_owned(), 2048usize);
    while let Some(a) = args.next() {
        let v = args.next().and_then(|v| v.to_str()).ok_or(USO)?;
        match a.to_str() {
            Some("--texto") => {
                texto = std::fs::read_to_string(v).map_err(|e| format!("{v}: {e}"))?
            }
            Some("--tokens") => tokens = v.parse().map_err(|_| USO)?,
            _ => return Err(USO.into()),
        }
    }
    let c = Config::leer(&carpeta.join("config.json")).map_err(|e| e.to_string())?;
    let tok = Tokenizador::abrir(&carpeta.join("tokenizer.json")).map_err(|e| e.to_string())?;
    let mut ids = tok.codificar(&texto, Especiales::Ignorar);
    ids.truncate(tokens.min(c.max_position_embeddings));
    if ids.len() < 2 {
        return Err("el texto es demasiado corto".into());
    }
    let q4 = ia_modelo::requisitos::carpeta_pesos(&carpeta);
    if q4 == carpeta {
        return Err(format!(
            "{} no tiene q4: primero `solh-ia cuantizar`",
            carpeta.display()
        ));
    }
    let mut motor = Motor::abrir(&ia_vulkan::Opciones::default())
        .map_err(|e| format!("No se pudo abrir la GPU: {e}"))?;
    let mut pasadas = Vec::new();
    // Los originales pueden no entrar (un 7B en bf16): entonces se mide solo q4.
    match pasar(&mut motor, "original", &carpeta, &c, &ids) {
        Ok(p) => pasadas.push(p),
        Err(e) => eprintln!("Sin los pesos originales ({e}): solo q4."),
    }
    pasadas.push(pasar(&mut motor, "q4", &q4, &c, &ids)?);
    let ppl = |p: &Pasada| (p.nll.iter().sum::<f64>() / p.nll.len() as f64).exp();
    let acierto = |p: &Pasada| {
        p.argmax
            .iter()
            .zip(&ids[1..])
            .filter(|(a, b)| a == b)
            .count() as f64
            / p.argmax.len() as f64
    };
    let mut resultado = serde_json::Map::new();
    for p in &pasadas {
        eprintln!(
            "{}: perplejidad {:.3}, acierto del próximo token {:.1} %, {:.1} s",
            p.nombre,
            ppl(p),
            100.0 * acierto(p),
            p.segundos
        );
        resultado.insert(
            p.nombre.into(),
            json!({"perplejidad": ppl(p), "acierto": acierto(p), "segundos": p.segundos}),
        );
    }
    if let [o, q] = pasadas.as_slice() {
        let iguales = o
            .argmax
            .iter()
            .zip(&q.argmax)
            .filter(|(a, b)| a == b)
            .count() as f64
            / o.argmax.len() as f64;
        eprintln!(
            "argmax iguales: {:.1} %; perplejidad {:+.2} %",
            100.0 * iguales,
            100.0 * (ppl(q) / ppl(o) - 1.0)
        );
        resultado.insert("argmax_iguales".into(), json!(iguales));
    }
    let (commit, sucio) = crate::bench::commit();
    let informe = json!({
        "fecha": crate::bench::fecha_utc(),
        "commit": commit,
        "sucio": sucio,
        "modelo": crate::revisar::modelo_legible(&carpeta),
        "cuantizacion": crate::bench::leer_json(&q4.join("cuantizacion.json")),
        "texto_tokens": ids.len(),
        "resultado": resultado,
    });
    std::fs::create_dir_all("metricas").map_err(|e| e.to_string())?;
    let ruta = PathBuf::from("metricas").join(format!(
        "{}-{}-calidad.json",
        crate::bench::fecha_utc().replace([':', '-'], ""),
        &commit[..commit.len().min(12)]
    ));
    std::fs::write(
        &ruta,
        serde_json::to_vec_pretty(&informe).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("{}: {e}", ruta.display()))?;
    Ok(ruta)
}
