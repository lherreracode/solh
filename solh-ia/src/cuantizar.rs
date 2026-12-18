//! `solh-ia cuantizar CARPETA [--grupo N]` (M9): pasa las capas lineales de un modelo bajado a 4 bits (formato q4,
//! `docs/cuantizacion.md`) y deja el resultado en `CARPETA/q4/`: `model.safetensors` y `cuantizacion.json`. El motor usa esos
//! pesos cuando están.
//!
//! Se cuantizan Q, K, V, O, gate, up, down y `lm_head`. El embedding, las normas y los bias se copian como están: son pocos bytes,
//! salvo el embedding, que queda en su tipo para no perder calidad en la entrada. Cada tensor se procesa entero en memoria (el más
//! grande de un 7B pesa 1 GB) y se escribe enseguida, así el archivo de gigas nunca está entero en RAM.
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use ia_safetensors::{Escritor, Modelo, Plan, Tipo};
use ia_tensor::cuantizar::{cuantizar, grupo_valido, Q4};
use ia_tensor::dtype::decodificar;
use serde_json::json;

pub const USO: &str = "Uso: solh-ia cuantizar CARPETA_DEL_MODELO [--grupo N]";
/// Grupos de 32: más preciso que 64 a cambio de medio bit por peso (docs/cuantizacion.md).
pub const GRUPO: usize = 32;

/// Las capas lineales que se cuantizan.
fn se_cuantiza(nombre: &str, forma: &[usize], grupo: usize) -> bool {
    let lineal = (nombre.starts_with("model.layers.")
        && nombre.ends_with("_proj.weight")
        && (nombre.contains(".self_attn.") || nombre.contains(".mlp.")))
        || nombre == "lm_head.weight";
    lineal && forma.len() == 2 && grupo_valido(forma[1], grupo)
}

fn tipo_de(t: Tipo) -> Option<ia_tensor::DType> {
    match t {
        Tipo::F32 => Some(ia_tensor::DType::F32),
        Tipo::F16 => Some(ia_tensor::DType::F16),
        Tipo::BF16 => Some(ia_tensor::DType::BF16),
        _ => None,
    }
}

/// Cuantiza [n, k] repartiendo las filas entre los núcleos.
fn cuantizar_en_paralelo(
    bytes: &[u8],
    tipo: ia_tensor::DType,
    n: usize,
    k: usize,
    grupo: usize,
) -> Result<Q4, String> {
    let hilos = std::thread::available_parallelism()
        .map_or(4, |h| h.get())
        .min(n.max(1));
    let por_hilo = n.div_ceil(hilos);
    let ancho = tipo.bytes_por_elemento() * k;
    let partes: Vec<Result<Q4, String>> = std::thread::scope(|s| {
        let tareas: Vec<_> = (0..n)
            .step_by(por_hilo)
            .map(|desde| {
                let filas = por_hilo.min(n - desde);
                let trozo = &bytes[desde * ancho..(desde + filas) * ancho];
                s.spawn(move || {
                    let w = decodificar(trozo, filas * k, tipo).map_err(|e| e.to_string())?;
                    cuantizar(&w, filas, k, grupo).map_err(|e| e.to_string())
                })
            })
            .collect();
        tareas
            .into_iter()
            .map(|t| {
                t.join()
                    .unwrap_or_else(|_| Err("un hilo de la cuantización falló".into()))
            })
            .collect()
    });
    let mut todo = Q4 {
        n,
        k,
        grupo,
        valores: Vec::new(),
        escalas: Vec::new(),
        minimos: Vec::new(),
    };
    for p in partes {
        let p = p?;
        todo.valores.extend(p.valores);
        todo.escalas.extend(p.escalas);
        todo.minimos.extend(p.minimos);
    }
    Ok(todo)
}

/// `solh-ia cuantizar`: los argumentos, y el avance por stderr.
pub fn ejecutar(args: &[std::ffi::OsString]) -> Result<PathBuf, String> {
    let mut args = args.iter();
    let carpeta = PathBuf::from(args.next().ok_or(USO)?);
    let mut grupo = GRUPO;
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--grupo") => {
                grupo = args
                    .next()
                    .and_then(|v| v.to_str()?.parse().ok())
                    .ok_or(USO)?;
            }
            _ => return Err(USO.into()),
        }
    }
    let t0 = Instant::now();
    cuantizar_modelo(&carpeta, grupo, &mut |hechos, total| {
        if hechos % 50 == 1 || hechos == total {
            eprintln!(
                "{hechos} de {total} tensores ({:.0} s)",
                t0.elapsed().as_secs_f64()
            );
        }
    })
}

/// Cuantiza el modelo de `carpeta` en `carpeta/q4`. `avance(hechos, total)` después de cada tensor.
pub fn cuantizar_modelo(
    carpeta: &std::path::Path,
    grupo: usize,
    avance: &mut dyn FnMut(usize, usize),
) -> Result<PathBuf, String> {
    let t0 = Instant::now();
    ia_modelo::Config::leer(&carpeta.join("config.json")).map_err(|e| e.to_string())?;
    let modelo = Modelo::abrir(carpeta).map_err(|e| e.to_string())?;
    let mut nombres: Vec<&str> = modelo.nombres().collect();
    nombres.sort_unstable();
    // El plan: los cuantizados como tres tensores, el resto como está.
    let mut plan = Vec::new();
    let mut cuantizados = 0;
    for &n in &nombres {
        let t = modelo.tensor(n).ok_or_else(|| format!("falta {n}"))?;
        if se_cuantiza(n, t.dimensiones, grupo) && tipo_de(t.tipo).is_some() {
            let (filas, k) = (t.dimensiones[0], t.dimensiones[1]);
            let base = n.trim_end_matches(".weight");
            plan.push(Plan {
                nombre: format!("{base}.qweight"),
                tipo: Tipo::U8,
                forma: vec![filas, k / 2],
            });
            plan.push(Plan {
                nombre: format!("{base}.scales"),
                tipo: Tipo::F16,
                forma: vec![filas, k / grupo],
            });
            plan.push(Plan {
                nombre: format!("{base}.mins"),
                tipo: Tipo::F16,
                forma: vec![filas, k / grupo],
            });
            cuantizados += 1;
        } else {
            plan.push(Plan {
                nombre: n.to_owned(),
                tipo: t.tipo,
                forma: t.dimensiones.to_vec(),
            });
        }
    }
    if cuantizados == 0 {
        return Err(format!(
            "no hay capas lineales para cuantizar con grupos de {grupo}"
        ));
    }
    let destino = carpeta.join("q4");
    std::fs::create_dir_all(&destino).map_err(|e| format!("{}: {e}", destino.display()))?;
    // Mientras se escribe no hay `cuantizacion.json`: un corte no deja una cuantización a medias que el motor tome por buena.
    let registro = destino.join("cuantizacion.json");
    let _ = std::fs::remove_file(&registro);
    let meta = BTreeMap::from([
        ("formato".to_owned(), "q4".to_owned()),
        ("grupo".to_owned(), grupo.to_string()),
    ]);
    let mut e = Escritor::crear(&destino.join("model.safetensors"), &plan, &meta)
        .map_err(|e| e.to_string())?;
    for (k, &n) in nombres.iter().enumerate() {
        let t = modelo.tensor(n).ok_or_else(|| format!("falta {n}"))?;
        match tipo_de(t.tipo).filter(|_| se_cuantiza(n, t.dimensiones, grupo)) {
            Some(tipo) => {
                let q = cuantizar_en_paralelo(
                    t.bytes,
                    tipo,
                    t.dimensiones[0],
                    t.dimensiones[1],
                    grupo,
                )?;
                let base = n.trim_end_matches(".weight");
                for (sufijo, bytes) in [
                    ("qweight", &q.valores),
                    ("scales", &q.escalas),
                    ("mins", &q.minimos),
                ] {
                    e.escribir(&format!("{base}.{sufijo}"), bytes)
                        .map_err(|e| e.to_string())?;
                }
            }
            None => e.escribir(n, t.bytes).map_err(|e| e.to_string())?,
        }
        avance(k + 1, nombres.len());
    }
    e.terminar().map_err(|e| e.to_string())?;
    let bytes = std::fs::metadata(destino.join("model.safetensors")).map_or(0, |m| m.len());
    let origen: serde_json::Value = std::fs::read(carpeta.join("modelo.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(serde_json::Value::Null);
    let informe = json!({
        "formato": "q4",
        "version": 1,
        "grupo": grupo,
        "capas_cuantizadas": cuantizados,
        "bytes": bytes,
        "bytes_original": ia_modelo::requisitos::bytes_safetensors(carpeta),
        "segundos": t0.elapsed().as_secs_f64(),
        // de qué pesos salió: los archivos con sus hashes, como los registró la descarga
        "origen": {
            "repo": origen["repo"],
            "revision": origen["revision"],
            "archivos": origen["archivos"].as_array().map(|a| a.iter().filter(|x| x["ruta"].as_str().is_some_and(|r| r.ends_with(".safetensors"))).cloned().collect::<Vec<_>>()),
        },
    });
    let texto = serde_json::to_vec_pretty(&informe).map_err(|e| e.to_string())?;
    std::fs::write(&registro, texto).map_err(|e| format!("{}: {e}", registro.display()))?;
    eprintln!(
        "{cuantizados} capas a 4 bits (grupos de {grupo}): {:.2} GB en {:.0} s",
        bytes as f64 / 1e9,
        t0.elapsed().as_secs_f64()
    );
    Ok(destino)
}

