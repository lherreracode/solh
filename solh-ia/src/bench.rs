//! `solh-ia bench` (M8): mide prefill y decode con un modelo real en la GPU y guarda el resultado en `metricas/`.
//!
//! El prompt es una secuencia fija de ids (la velocidad no depende del texto). Cada paso de decode incluye lo mismo que en
//! `generar`: el pase hacia adelante con la KV cache, bajar los logits de la última posición y elegir el token en el host (greedy).
//! Antes de medir se hace una pasada corta para compilar las tuberías. Solo números medidos: nada se estima salvo el ancho de banda
//! efectivo, que es la cuenta de bytes de pesos leídos por token dividida por el tiempo medido.
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use ia_modelo::{Config, Decoder, KvCache, Logits};
use ia_tensor::Motor;
use serde_json::{json, Value};

pub struct Opciones {
    pub carpeta: PathBuf,
    pub prefill: usize,
    pub decode: usize,
    pub repeticiones: usize,
    pub salida: PathBuf,
    /// Una pasada más con timestamps por kernel (no cuenta para los tiempos).
    pub perfil: bool,
    /// Medir los pesos originales aunque haya cuantizados (`q4/`).
    pub denso: bool,
}

pub const USO: &str = "Uso: solh-ia bench CARPETA_DEL_MODELO [--prefill N] [--decode N] [--repeticiones N] [--salida DIR] [--perfil] [--denso]";

pub fn argumentos(args: &[std::ffi::OsString]) -> Result<Opciones, String> {
    let mut args = args.iter();
    let carpeta = args.next().ok_or(USO)?;
    let mut o = Opciones {
        carpeta: PathBuf::from(carpeta),
        prefill: 512,
        decode: 128,
        repeticiones: 3,
        salida: PathBuf::from("metricas"),
        perfil: false,
        denso: false,
    };
    while let Some(a) = args.next() {
        if a == "--perfil" {
            o.perfil = true;
            continue;
        }
        if a == "--denso" {
            o.denso = true;
            continue;
        }
        let valor = args.next().ok_or(USO)?;
        let numero = || {
            valor
                .to_str()
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| {
                    format!(
                        "{}: tiene que ser un número mayor que 0",
                        a.to_string_lossy()
                    )
                })
        };
        match a.to_str() {
            Some("--prefill") => o.prefill = numero()?,
            Some("--decode") => o.decode = numero()?,
            Some("--repeticiones") => o.repeticiones = numero()?,
            Some("--salida") => o.salida = PathBuf::from(valor),
            _ => return Err(USO.into()),
        }
    }
    Ok(o)
}

pub fn ejecutar(o: &Opciones) -> Result<(Value, PathBuf), String> {
    if cfg!(debug_assertions) {
        eprintln!("Aviso: binario sin optimizar; para números publicables usá `cargo run --release -- bench`.");
    }
    let config = Config::leer(&o.carpeta.join("config.json")).map_err(|e| e.to_string())?;
    if o.prefill + o.decode > config.max_position_embeddings {
        return Err(format!(
            "prefill + decode ({}) pasa el contexto del modelo ({})",
            o.prefill + o.decode,
            config.max_position_embeddings
        ));
    }
    // Los pesos que usa el motor: los cuantizados a 4 bits si hay (M9).
    let pesos = if o.denso {
        o.carpeta.clone()
    } else {
        ia_modelo::requisitos::carpeta_pesos(&o.carpeta)
    };
    let archivos = ia_safetensors::Modelo::abrir(&pesos).map_err(|e| e.to_string())?;
    let bytes_pesos = archivos.bytes();
    let bytes_embed = archivos
        .tensor("model.embed_tokens.weight")
        .map_or(0, |t| t.bytes.len());
    // Por token se leen todos los pesos una vez, salvo la tabla de embeddings (solo una fila), que con embeddings atados se lee entera
    // como cabeza.
    let bytes_por_token = if config.tie_word_embeddings {
        bytes_pesos
    } else {
        bytes_pesos - bytes_embed
    };
    let mut motor = Motor::abrir(&ia_vulkan::Opciones::default())
        .map_err(|e| format!("No se pudo abrir la GPU: {e}"))?;
    let t0 = Instant::now();
    let modelo =
        Decoder::cargar(&mut motor, &archivos, config.clone()).map_err(|e| e.to_string())?;
    let carga_ms = ms(t0);

    let prompt: Vec<u32> = (0..o.prefill as u32)
        .map(|i| 100 + (i * 7919) % 30_000)
        .collect();
    // Calentamiento: compila las tuberías de todas las formas que se usan.
    correr(&modelo, &mut motor, &prompt[..prompt.len().min(8)], 2)?;

    let mut prefill_ms = Vec::new();
    let mut decode_ms = Vec::new();
    let mut grabar_ms = Vec::new();
    for _ in 0..o.repeticiones {
        tomar_grabar();
        let (p, d) = correr(&modelo, &mut motor, &prompt, o.decode)?;
        prefill_ms.push(p);
        decode_ms.extend(d);
        // el primero es el prefill
        grabar_ms.extend(tomar_grabar().into_iter().skip(1));
    }
    let prefill_med = mediana(&prefill_ms);
    let decode_med = mediana(&decode_ms);
    let perfil = if o.perfil {
        perfilar(&modelo, &mut motor, &prompt, o.decode)?
    } else {
        Value::Null
    };
    let info = motor.contexto().info().clone();
    let (commit, sucio) = commit();
    let fecha = fecha_utc();
    let resultado = json!({
        "fecha": fecha,
        "version": env!("CARGO_PKG_VERSION"),
        "commit": commit,
        "cambios_sin_commit": sucio,
        "optimizado": !cfg!(debug_assertions),
        "gpu": {
            "nombre": info.nombre,
            "controlador": info.controlador,
            "pci": info.pci,
            "api": format!("{}.{}.{}", info.api >> 22, (info.api >> 12) & 0x3ff, info.api & 0xfff),
        },
        "modelo": {
            "carpeta": o.carpeta,
            "descarga": leer_json(&o.carpeta.join("modelo.json")),
            "capas": config.num_hidden_layers,
            "hidden": config.hidden_size,
            "vocab": config.vocab_size,
            "bytes_pesos": bytes_pesos,
            "cuantizacion": (pesos != o.carpeta).then(|| leer_json(&pesos.join("cuantizacion.json"))),
            "carga_ms": redondear(carga_ms),
        },
        "parametros": { "prefill": o.prefill, "decode": o.decode, "repeticiones": o.repeticiones },
        "prefill": {
            "ms": prefill_ms.iter().map(|v| redondear(*v)).collect::<Vec<_>>(),
            "mediana_ms": redondear(prefill_med),
            "tokens_s": redondear(o.prefill as f64 * 1000.0 / prefill_med),
        },
        "decode": {
            "mediana_ms": redondear(decode_med),
            "p10_ms": redondear(percentil(&decode_ms, 0.10)),
            "p90_ms": redondear(percentil(&decode_ms, 0.90)),
            "tokens_s": redondear(1000.0 / decode_med),
            // en la CPU: grabar y enviar el pase (lo que no se superpone con la GPU limita el decode)
            "grabar_mediana_ms": redondear(mediana(&grabar_ms)),
            "bytes_por_token": bytes_por_token,
            "gb_s_efectivos": redondear(bytes_por_token as f64 / (decode_med / 1000.0) / 1e9),
        },
        "perfil": perfil,
    });
    std::fs::create_dir_all(&o.salida)
        .map_err(|e| format!("No se pudo crear {}: {e}", o.salida.display()))?;
    let archivo = o
        .salida
        .join(format!("{}-{}.json", fecha.replace(':', ""), commit));
    std::fs::write(&archivo, format!("{resultado:#}\n"))
        .map_err(|e| format!("No se pudo escribir {}: {e}", archivo.display()))?;
    Ok((resultado, archivo))
}

/// Un prefill de `prompt` y `decode` pasos. Devuelve los milisegundos del prefill (hasta tener los logits en el host) y los de cada
/// paso.
fn correr(
    modelo: &Decoder,
    motor: &mut Motor,
    prompt: &[u32],
    decode: usize,
) -> Result<(f64, Vec<f64>), String> {
    let mut cache: KvCache = modelo
        .nueva_cache(motor, prompt.len() + decode)
        .map_err(|e| e.to_string())?;
    let t = Instant::now();
    let mut token = paso(modelo, motor, prompt, &mut cache)?;
    let prefill = ms(t);
    let mut pasos = Vec::with_capacity(decode);
    for _ in 0..decode {
        let t = Instant::now();
        token = paso(modelo, motor, &[token], &mut cache)?;
        pasos.push(ms(t));
    }
    Ok((prefill, pasos))
}

/// Una pasada con timestamps: lo que ocupa cada kernel en la GPU en el prefill y, en promedio, en un paso de decode, frente al tiempo
/// de reloj.
fn perfilar(
    modelo: &Decoder,
    motor: &mut Motor,
    prompt: &[u32],
    decode: usize,
) -> Result<Value, String> {
    let e = |e: ia_vulkan::Error| e.to_string();
    let mut cache = modelo
        .nueva_cache(motor, prompt.len() + decode)
        .map_err(|e| e.to_string())?;
    motor.contexto().perfilar(true).map_err(e)?;
    let t = Instant::now();
    let mut token = paso(modelo, motor, prompt, &mut cache)?;
    let reloj_prefill = ms(t);
    let prefill = motor.contexto().tomar_perfil().map_err(e)?;
    let mut kernels = ia_vulkan::Medicion::default();
    let mut reloj_decode = 0.0;
    let mut secuencia = Vec::new();
    for paso_n in 0..decode {
        let t = Instant::now();
        token = paso(modelo, motor, &[token], &mut cache)?;
        reloj_decode += ms(t);
        let m = motor.contexto().tomar_perfil().map_err(e)?;
        if paso_n == 0 {
            // el orden de los despachos de un paso, para ver qué forma tarda qué (las capas se repiten)
            secuencia = m
                .kernels
                .iter()
                .map(|(k, ns)| json!([k, redondear(ns / 1e3)]))
                .collect();
        }
        kernels.kernels.extend(m.kernels);
        kernels.sin_medir += m.sin_medir;
    }
    motor.contexto().perfilar(false).map_err(e)?;
    let resumen = |m: &ia_vulkan::Medicion, reloj_ms: f64, pasos: usize| {
        let pasos = pasos as f64;
        json!({
            "reloj_ms": redondear(reloj_ms / pasos),
            "gpu_ms": redondear(m.total_ns() / 1e6 / pasos),
            "despachos": m.kernels.len() as f64 / pasos,
            "sin_medir": m.sin_medir,
            "kernels": m.por_kernel().iter().map(|(k, ns, n)| json!({
                "kernel": k,
                "ms": redondear(ns / 1e6 / pasos),
                "despachos": *n as f64 / pasos,
            })).collect::<Vec<_>>(),
        })
    };
    Ok(json!({
        "prefill": resumen(&prefill, reloj_prefill, 1),
        "decode_por_token": resumen(&kernels, reloj_decode, decode),
        "secuencia_primer_paso_us": secuencia,
    }))
}

thread_local! {
    /// Milisegundos de cada `adelante` (grabar y enviar, sin esperar a la GPU) desde el último `tomar_grabar`.
    static GRABAR: std::cell::RefCell<Vec<f64>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn tomar_grabar() -> Vec<f64> {
    GRABAR.with(|g| std::mem::take(&mut *g.borrow_mut()))
}

fn paso(
    modelo: &Decoder,
    motor: &mut Motor,
    ids: &[u32],
    cache: &mut KvCache,
) -> Result<u32, String> {
    let t = Instant::now();
    let logits = modelo
        .adelante(motor, ids, cache, Logits::Ultimo)
        .map_err(|e| e.to_string())?;
    GRABAR.with(|g| g.borrow_mut().push(ms(t)));
    let valores = motor.a_f32(&logits).map_err(|e| e.to_string())?;
    let mut mejor = 0;
    for (i, v) in valores.iter().enumerate() {
        if *v > valores[mejor] {
            mejor = i;
        }
    }
    Ok(mejor as u32)
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn redondear(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn mediana(v: &[f64]) -> f64 {
    percentil(v, 0.5)
}

/// Percentil por el rango más cercano.
fn percentil(v: &[f64], p: f64) -> f64 {
    let mut v = v.to_vec();
    v.sort_by(f64::total_cmp);
    let i = ((p * v.len() as f64).ceil() as usize).clamp(1, v.len()) - 1;
    v[i]
}

pub(crate) fn leer_json(ruta: &Path) -> Value {
    std::fs::read(ruta)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

/// Commit del directorio actual (el bench se corre desde el repositorio) y si hay cambios sin commit en archivos seguidos.
pub(crate) fn commit() -> (String, bool) {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .output()
            .ok()
            .filter(|s| s.status.success())
            .map(|s| String::from_utf8_lossy(&s.stdout).trim().to_owned())
    };
    match git(&["rev-parse", "--short=12", "HEAD"]) {
        Some(c) => {
            let sucio = git(&["status", "--porcelain", "--untracked-files=no"])
                .is_some_and(|s| !s.is_empty());
            (c, sucio)
        }
        None => ("sin-git".into(), false),
    }
}

/// `AAAA-MM-DDTHH:MM:SSZ`, sin dependencias (días civiles de Howard Hinnant).
pub(crate) fn fecha_utc() -> String {
    let s = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    let (dias, resto) = (s.div_euclid(86_400), s.rem_euclid(86_400));
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let anio = yoe + era * 400 + i64::from(mes <= 2);
    format!(
        "{anio:04}-{mes:02}-{dia:02}T{:02}:{:02}:{:02}Z",
        resto / 3600,
        resto % 3600 / 60,
        resto % 60
    )
}

