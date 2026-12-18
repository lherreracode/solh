//! `solh-ia bench revisar` (R2 de `docs/revisar.md`): mide la calidad de `revisar` sobre casos chicos con errores sembrados.
//!
//! Cada caso es una carpeta de `pruebas/revisar/` con `antes.<ext>`, `despues.<ext>` y `caso.json`:
//! `{"archivo": "src/x.rs", "error": {"contiene": "texto de la línea con el error", "descripcion": "…"}}` (o `"error": null` en un
//! caso sin errores). Para cada caso se arma un repo git temporal con `antes` en un commit y `despues` sin commitear, y se revisa como
//! lo haría `solh-ia revisar`. Un hallazgo es **verdadero** si cae en el archivo a no más de `TOLERANCIA` líneas de una línea que
//! contiene el texto del error **y** su explicación (sin el código citado entre backticks) nombra el problema: alguna de las `claves`
//! del caso. Solo la línea no alcanza: los modelos chicos citan la línea justa y explican otra cosa («debería usar f-string» en una
//! inyección SQL). Si no, es **falso**. Un caso con error está **encontrado** si tiene al menos un hallazgo verdadero. Es una cuenta
//! mecánica: un hallazgo falso puede ser un problema real que no se sembró (por eso los casos son chicos).
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use serde::Deserialize;
use serde_json::{json, Value};

use super::informe::Hallazgo;
use super::{recolectar, Revisor};

/// Líneas de distancia aceptadas entre el hallazgo y la línea sembrada.
pub const TOLERANCIA: usize = 2;

pub const USO: &str = "Uso: solh-ia bench revisar --modelo CARPETA [--modelo CARPETA…] [--casos DIR] [--contexto N] [--respuesta N] [--salida DIR] [--crudo] [--agente] [--verificar]";

pub struct Opciones {
    pub modelos: Vec<PathBuf>,
    pub casos: PathBuf,
    pub contexto: usize,
    pub respuesta: usize,
    pub salida: PathBuf,
    pub crudo: bool,
    /// R5: revisar con el agente.
    pub agente: bool,
    pub verificar: bool,
}

pub fn argumentos(args: &[std::ffi::OsString]) -> Result<Opciones, String> {
    let mut args = args.iter();
    let mut o = Opciones {
        modelos: Vec::new(),
        casos: PathBuf::from("pruebas/revisar"),
        contexto: 8192,
        respuesta: 768,
        salida: PathBuf::from("metricas"),
        crudo: false,
        agente: false,
        verificar: false,
    };
    while let Some(a) = args.next() {
        if a == "--agente" {
            o.agente = true;
            continue;
        }
        if a == "--verificar" {
            o.agente = true;
            o.verificar = true;
            continue;
        }
        if a == "--crudo" {
            o.crudo = true;
            continue;
        }
        let valor = args.next().ok_or(USO)?;
        let numero = || {
            valor
                .to_str()
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|n| *n >= 64)
                .ok_or_else(|| format!("{}: tiene que ser un número desde 64", a.to_string_lossy()))
        };
        match a.to_str() {
            Some("--modelo") => o.modelos.push(PathBuf::from(valor)),
            Some("--casos") => o.casos = PathBuf::from(valor),
            Some("--contexto") => o.contexto = numero()?,
            Some("--respuesta") => o.respuesta = numero()?,
            Some("--salida") => o.salida = PathBuf::from(valor),
            _ => return Err(USO.into()),
        }
    }
    if o.modelos.is_empty() {
        return Err(USO.into());
    }
    if o.respuesta * 2 > o.contexto {
        return Err("--respuesta tiene que ser como mucho la mitad de --contexto".into());
    }
    Ok(o)
}

#[derive(Deserialize)]
struct Sembrado {
    contiene: String,
    descripcion: String,
    /// Palabras (en minúsculas) de las que alguna tiene que aparecer en la explicación del hallazgo.
    claves: Vec<String>,
}

#[derive(Deserialize)]
struct Definicion {
    archivo: String,
    error: Option<Sembrado>,
}

struct Caso {
    nombre: String,
    archivo: String,
    antes: String,
    despues: String,
    error: Option<Sembrado>,
    /// Líneas de `despues` (desde 1) que contienen el error.
    lineas: Vec<usize>,
    /// R5: otros archivos del repo (`contexto/` del caso), commiteados sin cambios: el error, o lo que muestra que no lo hay,
    /// está en ellos. (ruta relativa, contenido)
    contexto: Vec<(String, Vec<u8>)>,
}

/// Los archivos de `dir`, recursivo, con su ruta relativa a `base` (con `/`).
fn archivos_de(base: &Path, dir: &Path, salida: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let ruta = e.map_err(|e| e.to_string())?.path();
        if ruta.is_dir() {
            archivos_de(base, &ruta, salida)?;
        } else {
            let relativa = ruta
                .strip_prefix(base)
                .map_err(|e| e.to_string())?
                .to_str()
                .ok_or("ruta que no es UTF-8")?
                .replace('\\', "/");
            salida.push((relativa, std::fs::read(&ruta).map_err(|e| e.to_string())?));
        }
    }
    Ok(())
}

fn leer_caso(dir: &Path) -> Result<Caso, String> {
    let nombre = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("nombre de caso inválido")?
        .to_owned();
    let falla = |e: &dyn std::fmt::Display| format!("caso {nombre}: {e}");
    let def: Definicion =
        serde_json::from_slice(&std::fs::read(dir.join("caso.json")).map_err(|e| falla(&e))?)
            .map_err(|e| falla(&e))?;
    let mut antes = None;
    let mut despues = None;
    for e in std::fs::read_dir(dir).map_err(|e| falla(&e))? {
        let ruta = e.map_err(|e| falla(&e))?.path();
        let Some(n) = ruta.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if n.starts_with("antes.") {
            antes = Some(std::fs::read_to_string(&ruta).map_err(|e| falla(&e))?);
        } else if n.starts_with("despues.") {
            despues = Some(std::fs::read_to_string(&ruta).map_err(|e| falla(&e))?);
        }
    }
    let antes = antes.ok_or_else(|| falla(&"falta antes.*"))?;
    let despues = despues.ok_or_else(|| falla(&"falta despues.*"))?;
    let lineas = match &def.error {
        Some(s) => {
            let l: Vec<usize> = despues
                .lines()
                .enumerate()
                .filter(|(_, l)| l.contains(&s.contiene))
                .map(|(i, _)| i + 1)
                .collect();
            if l.is_empty() {
                return Err(falla(&format!("\"{}\" no está en despues", s.contiene)));
            }
            if s.claves.is_empty()
                || s.claves
                    .iter()
                    .any(|c| c.is_empty() || *c != c.to_lowercase())
            {
                return Err(falla(&"las claves tienen que ser palabras en minúsculas"));
            }
            l
        }
        None => Vec::new(),
    };
    let mut contexto = Vec::new();
    if dir.join("contexto").is_dir() {
        archivos_de(&dir.join("contexto"), &dir.join("contexto"), &mut contexto)
            .map_err(|e| falla(&e))?;
        contexto.sort();
        if contexto.iter().any(|(r, _)| *r == def.archivo) {
            return Err(falla(&"contexto/ no puede traer el archivo que cambia"));
        }
    }
    Ok(Caso {
        nombre,
        archivo: def.archivo,
        antes,
        despues,
        error: def.error,
        lineas,
        contexto,
    })
}

fn leer_casos(dir: &Path) -> Result<Vec<Caso>, String> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.join("caso.json").is_file())
        .collect();
    dirs.sort();
    if dirs.is_empty() {
        return Err(format!("{}: no hay casos", dir.display()));
    }
    dirs.iter().map(|d| leer_caso(d)).collect()
}

/// El texto sin lo que está entre backticks (el código citado), en minúsculas.
fn explicacion(texto: &str) -> String {
    texto
        .split('`')
        .step_by(2)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Si cada hallazgo es verdadero: cae cerca de una línea sembrada del archivo y su explicación nombra el problema.
fn verdaderos(caso: &Caso, hallazgos: &[Hallazgo]) -> Vec<bool> {
    let Some(error) = &caso.error else {
        return vec![false; hallazgos.len()];
    };
    hallazgos
        .iter()
        .map(|h| {
            let e = explicacion(&h.texto);
            h.ruta == caso.archivo
                && h.linea
                    .is_some_and(|n| caso.lineas.iter().any(|s| s.abs_diff(n) <= TOLERANCIA))
                && error.claves.iter().any(|c| e.contains(c.as_str()))
        })
        .collect()
}

/// Repo git temporal con `antes` commiteado y `despues` en el árbol de trabajo. El repo es nuestro, pero igual sin config global.
fn armar_repo(dir: &Path, caso: &Caso) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    let archivo = dir.join(&caso.archivo);
    std::fs::create_dir_all(archivo.parent().unwrap_or(dir)).map_err(|e| e.to_string())?;
    let git = |args: &[&str]| -> Result<(), String> {
        let s = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=bench",
                "-c",
                "user.email=bench@localhost",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .map_err(|e| format!("git: {e}"))?;
        if s.status.success() {
            Ok(())
        } else {
            Err(format!(
                "git {}: {}",
                args.join(" "),
                String::from_utf8_lossy(&s.stderr)
            ))
        }
    };
    git(&["init", "-q", "-b", "main"])?;
    for (ruta, contenido) in &caso.contexto {
        let destino = dir.join(ruta);
        std::fs::create_dir_all(destino.parent().unwrap_or(dir)).map_err(|e| e.to_string())?;
        std::fs::write(&destino, contenido).map_err(|e| e.to_string())?;
    }
    std::fs::write(&archivo, &caso.antes).map_err(|e| e.to_string())?;
    git(&["add", "."])?;
    git(&["commit", "-q", "-m", "antes"])?;
    std::fs::write(&archivo, &caso.despues).map_err(|e| e.to_string())
}

fn medir_modelo(
    o: &Opciones,
    modelo: &Path,
    casos: &[Caso],
    temporal: &Path,
    gpu: &mut Value,
) -> Result<Value, String> {
    eprintln!("== {} ==", modelo.display());
    let t0 = Instant::now();
    let mut c = crate::motor::cargar(modelo.to_str().ok_or("la carpeta del modelo no es UTF-8")?)?;
    let revisor =
        Revisor::nuevo(&c, o.contexto, o.respuesta, o.crudo)?.con_agente(o.agente, o.verificar);
    *gpu = crate::motor::gpu(&mut c);
    let carga_s = t0.elapsed().as_secs_f64();
    let mut filas = Vec::new();
    let (
        mut con_error,
        mut encontrados,
        mut falsos,
        mut falsos_limpios,
        mut limpios_vacios,
        mut cortadas,
    ) = (0, 0, 0, 0, 0, 0);
    let mut segundos = 0.0;
    for caso in casos {
        let dir = temporal.join(&caso.nombre);
        armar_repo(&dir, caso)?;
        let cambios = recolectar::recolectar(&dir, None)?;
        let r = revisor.revisar(
            &mut c,
            &cambios,
            &AtomicBool::new(false),
            super::avance_en_consola,
        )?;
        let hallazgos: Vec<Hallazgo> = r
            .revisados
            .iter()
            .flat_map(|x| x.leido.hallazgos.clone())
            .collect();
        let v = verdaderos(caso, &hallazgos);
        let n_falsos = v.iter().filter(|x| !**x).count();
        let encontrado = v.iter().any(|x| *x);
        let cortada = r.revisados.iter().any(|x| x.cortado);
        let seg: f64 = r.revisados.iter().map(|x| x.segundos).sum();
        segundos += seg;
        falsos += n_falsos;
        cortadas += usize::from(cortada);
        if caso.error.is_some() {
            con_error += 1;
            encontrados += usize::from(encontrado);
        } else {
            falsos_limpios += n_falsos;
            limpios_vacios += usize::from(hallazgos.is_empty());
        }
        eprintln!(
            "  {}: {}{} falsos{}",
            caso.nombre,
            match (&caso.error, encontrado) {
                (None, _) => "sin error sembrado, ",
                (Some(_), true) => "ENCONTRADO, ",
                (Some(_), false) => "no encontrado, ",
            },
            n_falsos,
            if cortada { ", respuesta cortada" } else { "" }
        );
        filas.push(json!({
            "caso": caso.nombre,
            "archivo": caso.archivo,
            "error": caso.error.as_ref().map(|s| json!({"lineas": caso.lineas, "descripcion": s.descripcion})),
            "encontrado": encontrado,
            "falsos": n_falsos,
            "hallazgos": hallazgos.iter().zip(&v).map(|(h, verdadero)| json!({
                "linea": h.linea,
                "gravedad": h.gravedad.nombre(),
                "texto": h.texto,
                "verdadero": verdadero,
            })).collect::<Vec<_>>(),
            "otros": r.revisados.iter().flat_map(|x| x.leido.otros.clone()).collect::<Vec<_>>(),
            "descartados": r.revisados.iter().map(|x| x.leido.descartados).sum::<usize>(),
            "tokens_prompt": r.revisados.iter().map(|x| x.tokens_prompt).sum::<usize>(),
            "tokens_generados": r.revisados.iter().map(|x| x.tokens_generados).sum::<usize>(),
            "cortada": cortada,
            "segundos": (seg * 10.0).round() / 10.0,
        }));
    }
    let limpios = casos.len() - con_error;
    eprintln!(
        "  => {encontrados}/{con_error} errores encontrados, {falsos} hallazgos falsos ({falsos_limpios} en {limpios} casos limpios), {cortadas} respuestas cortadas, {segundos:.0} s"
    );
    Ok(json!({
        "modelo": super::modelo_legible(modelo),
        "carpeta": modelo,
        "descarga": crate::bench::leer_json(&modelo.join("modelo.json")),
        "carga_s": (carga_s * 10.0).round() / 10.0,
        "resumen": {
            "casos_con_error": con_error,
            "encontrados": encontrados,
            "hallazgos_falsos": falsos,
            "casos_limpios": limpios,
            "falsos_en_limpios": falsos_limpios,
            "limpios_sin_hallazgos": limpios_vacios,
            "respuestas_cortadas": cortadas,
            "segundos": segundos.round(),
        },
        "casos": filas,
    }))
}

pub fn ejecutar(o: &Opciones) -> Result<(Value, PathBuf), String> {
    if cfg!(debug_assertions) {
        eprintln!(
            "Aviso: binario sin optimizar; para medir usá `cargo run --release -- bench revisar`."
        );
    }
    let casos = leer_casos(&o.casos)?;
    let temporal =
        std::env::temp_dir().join(format!("solh-ia-bench-revisar-{}", std::process::id()));
    let mut gpu = Value::Null;
    let mut modelos = Vec::new();
    for m in &o.modelos {
        let r = medir_modelo(o, m, &casos, &temporal, &mut gpu);
        if r.is_err() {
            let _ = std::fs::remove_dir_all(&temporal);
        }
        modelos.push(r?);
    }
    let _ = std::fs::remove_dir_all(&temporal);
    let (commit, sucio) = crate::bench::commit();
    let fecha = crate::bench::fecha_utc();
    let resultado = json!({
        "fecha": fecha,
        "bench": "revisar",
        "version": env!("CARGO_PKG_VERSION"),
        "commit": commit,
        "cambios_sin_commit": sucio,
        "optimizado": !cfg!(debug_assertions),
        "gpu": gpu,
        "parametros": {
            "casos": o.casos,
            "contexto": o.contexto,
            "respuesta": o.respuesta,
            "tolerancia_lineas": TOLERANCIA,
            "sistema": super::SISTEMA,
            "agente": o.agente,
            "verificar": o.verificar,
        },
        "modelos": modelos,
    });
    std::fs::create_dir_all(&o.salida)
        .map_err(|e| format!("No se pudo crear {}: {e}", o.salida.display()))?;
    let archivo = o.salida.join(format!(
        "{}-{}-revisar.json",
        fecha.replace(':', ""),
        commit
    ));
    std::fs::write(&archivo, format!("{resultado:#}\n"))
        .map_err(|e| format!("No se pudo escribir {}: {e}", archivo.display()))?;
    Ok((resultado, archivo))
}


