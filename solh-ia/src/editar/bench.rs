//! `solh-ia bench editar` (E4 de `docs/editar.md`): mide si el agente que escribe resuelve pedidos chicos de edición en PHP, HTML,
//! CSS y JS. Es la línea base contra la que se compara el adaptador propio (P7).
//!
//! Cada caso es una carpeta de `pruebas/editar/` con `proyecto/` (los archivos de partida) y `caso.json`:
//! `{"pedido": "…", "comprobar": [{"archivo": "a.php", "existe": true, "regex": ["…"], "no_regex": ["…"]}],
//!   "intactos": ["otro.php"], "max_lineas_cambiadas": 12}`.
//! Para cada caso se copia `proyecto/` a una carpeta temporal, el agente propone y **se aplican todos los cambios** (así también se
//! prueba `aplicar`), y el caso está **resuelto** solo si se cumplen todas estas condiciones, decididas mecánicamente:
//! - cada archivo de `comprobar` existe (o no, con `"existe": false`) y su contenido cumple todos los `regex` y ningún `no_regex`;
//! - los archivos `intactos` quedaron byte a byte como estaban;
//! - los chequeos de sintaxis (`php -l`, `node --check`, …) pasan en lo que cambió;
//! - las líneas agregadas y quitadas no pasan `max_lineas_cambiadas` (para medir que cambia poco lo que hay que cambiar poco).
//!
//! No ejecuta el código que escribe el modelo: las condiciones son de contenido, y por eso se escriben como regex que aceptan las
//! formas razonables de resolverlo. Una solución correcta que no entra en ellas cuenta como no resuelta: el costo de no ejecutar.
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use ia_modelo::Muestreo;
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};

use super::agente::{proponer, Ajustes, Propuesta};
use super::borrador;

pub const USO: &str = "Uso: solh-ia bench editar --modelo CARPETA [--modelo CARPETA…] [--casos DIR] [--contexto N] [--respuesta N] [--salida DIR] [--crudo]";

pub struct Opciones {
    pub modelos: Vec<PathBuf>,
    pub casos: PathBuf,
    pub contexto: usize,
    pub respuesta: usize,
    pub salida: PathBuf,
    pub crudo: bool,
}

pub fn argumentos(args: &[std::ffi::OsString]) -> Result<Opciones, String> {
    let mut args = args.iter();
    let mut o = Opciones {
        modelos: Vec::new(),
        casos: PathBuf::from("pruebas/editar"),
        contexto: 12288,
        respuesta: 1024,
        salida: PathBuf::from("metricas"),
        crudo: false,
    };
    while let Some(a) = args.next() {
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
struct Comprobacion {
    archivo: String,
    #[serde(default = "verdadero")]
    existe: bool,
    #[serde(default)]
    regex: Vec<String>,
    #[serde(default)]
    no_regex: Vec<String>,
}

fn verdadero() -> bool {
    true
}

#[derive(Deserialize)]
struct Definicion {
    pedido: String,
    comprobar: Vec<Comprobacion>,
    #[serde(default)]
    intactos: Vec<String>,
    max_lineas_cambiadas: Option<usize>,
}

struct Caso {
    nombre: String,
    dir: PathBuf,
    def: Definicion,
}

fn leer_casos(dir: &Path) -> Result<Vec<Caso>, String> {
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let ruta = e.map_err(|e| e.to_string())?.path();
        let json = ruta.join("caso.json");
        if !json.is_file() {
            continue;
        }
        let nombre = ruta
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("nombre de caso que no es UTF-8")?
            .to_owned();
        let def: Definicion = serde_json::from_slice(
            &std::fs::read(&json).map_err(|e| format!("{}: {e}", json.display()))?,
        )
        .map_err(|e| format!("{}: {e}", json.display()))?;
        for c in &def.comprobar {
            for r in c.regex.iter().chain(&c.no_regex) {
                Regex::new(r).map_err(|e| format!("{nombre}: regex {r:?}: {e}"))?;
            }
        }
        if !ruta.join("proyecto").is_dir() {
            return Err(format!("{nombre}: falta la carpeta proyecto/"));
        }
        v.push(Caso {
            nombre,
            dir: ruta,
            def,
        });
    }
    v.sort_by(|a, b| a.nombre.cmp(&b.nombre));
    if v.is_empty() {
        return Err(format!("{}: no hay casos", dir.display()));
    }
    Ok(v)
}

fn copiar(origen: &Path, destino: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destino).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(origen).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        let d = destino.join(e.file_name());
        if e.path().is_dir() {
            copiar(&e.path(), &d)?;
        } else {
            std::fs::copy(e.path(), &d).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Líneas agregadas y quitadas por los cambios.
fn lineas_cambiadas(p: &Propuesta) -> usize {
    p.cambios
        .iter()
        .flat_map(|c| c.diff().lines().map(str::to_owned).collect::<Vec<_>>())
        .filter(|l| {
            (l.starts_with('+') && !l.starts_with("+++"))
                || (l.starts_with('-') && !l.starts_with("---"))
        })
        .count()
}

/// Las condiciones que no se cumplen (vacío: resuelto). `trabajo` es la carpeta donde se aplicó, `original` la de partida.
fn evaluar(caso: &Caso, trabajo: &Path, original: &Path, p: &Propuesta) -> Vec<String> {
    let mut fallas = Vec::new();
    for c in &caso.def.comprobar {
        let ruta = trabajo.join(&c.archivo);
        let contenido = std::fs::read_to_string(&ruta).ok();
        match (c.existe, &contenido) {
            (true, None) => {
                fallas.push(format!("{}: no existe", c.archivo));
                continue;
            }
            (false, Some(_)) => {
                fallas.push(format!("{}: sigue existiendo", c.archivo));
                continue;
            }
            _ => {}
        }
        let Some(t) = contenido else { continue };
        for r in &c.regex {
            if !Regex::new(r).is_ok_and(|re| re.is_match(&t)) {
                fallas.push(format!("{}: falta /{r}/", c.archivo));
            }
        }
        for r in &c.no_regex {
            if Regex::new(r).is_ok_and(|re| re.is_match(&t)) {
                fallas.push(format!("{}: no debería tener /{r}/", c.archivo));
            }
        }
    }
    for i in &caso.def.intactos {
        if std::fs::read(trabajo.join(i)).ok() != std::fs::read(original.join(i)).ok() {
            fallas.push(format!("{i}: cambió y tenía que quedar igual"));
        }
    }
    if p.sin_arreglar > 0 {
        fallas.push(format!(
            "{} archivo(s) con errores de sintaxis",
            p.sin_arreglar
        ));
    }
    if let Some(max) = caso.def.max_lineas_cambiadas {
        let n = lineas_cambiadas(p);
        if n > max {
            fallas.push(format!("cambió {n} líneas (máximo {max})"));
        }
    }
    fallas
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
    *gpu = crate::motor::gpu(&mut c);
    let carga_s = t0.elapsed().as_secs_f64();
    let ajustes = Ajustes {
        capacidad: o.contexto,
        respuesta: o.respuesta,
        muestreo: Muestreo {
            penalizacion_repeticion: c.por_omision.penalizacion_repeticion,
            ..Muestreo::greedy()
        },
        crudo: o.crudo,
    };
    let (mut resueltos, mut sin_cambios, mut llamadas, mut errores, mut incompletos, mut segundos) =
        (0, 0, 0, 0, 0, 0.0);
    let mut filas = Vec::new();
    for caso in casos {
        let trabajo = temporal.join(&caso.nombre);
        let original = caso.dir.join("proyecto");
        copiar(&original, &trabajo)?;
        let t = Instant::now();
        let p = proponer(
            &mut c,
            &trabajo,
            &caso.def.pedido,
            &ajustes,
            &AtomicBool::new(false),
            |_| {},
        )?;
        let seg = t.elapsed().as_secs_f64();
        // se aplica como lo haría el Editor: un error de aplicación es una falla del caso
        let aplicado = borrador::aplicar(&trabajo, &p.cambios);
        let mut fallas = evaluar(caso, &trabajo, &original, &p);
        if let Err(e) = &aplicado {
            fallas.push(format!("no se pudo aplicar: {e}"));
        }
        let resuelto = fallas.is_empty();
        resueltos += usize::from(resuelto);
        sin_cambios += usize::from(p.cambios.is_empty());
        llamadas += p.llamadas;
        errores += p.errores;
        incompletos += usize::from(p.incompleto);
        segundos += seg;
        eprintln!(
            "  {}: {}{} ({} cambios, {} llamadas, {} con error, {:.0} s)",
            caso.nombre,
            if resuelto { "RESUELTO" } else { "no resuelto" },
            if fallas.is_empty() {
                String::new()
            } else {
                format!(": {}", fallas.join("; "))
            },
            p.cambios.len(),
            p.llamadas,
            p.errores,
            seg
        );
        filas.push(json!({
            "caso": caso.nombre,
            "pedido": caso.def.pedido,
            "resuelto": resuelto,
            "fallas": fallas,
            "archivos_cambiados": p.cambios.iter().map(|c| c.ruta.clone()).collect::<Vec<_>>(),
            "lineas_cambiadas": lineas_cambiadas(&p),
            "llamadas": p.llamadas,
            "llamadas_con_error": p.errores,
            "chequeos_fallidos": p.chequeos_fallidos,
            "sin_arreglar": p.sin_arreglar,
            "incompleto": p.incompleto,
            "respuesta": p.respuesta,
            "tokens_generados": p.tokens_generados,
            "segundos": (seg * 10.0).round() / 10.0,
        }));
    }
    eprintln!(
        "  => {resueltos}/{} resueltos, {sin_cambios} sin proponer cambios, {errores} de {llamadas} llamadas con error, {incompletos} incompletos, {segundos:.0} s",
        casos.len()
    );
    Ok(json!({
        "modelo": crate::revisar::modelo_legible(modelo),
        "carpeta": modelo,
        "descarga": crate::bench::leer_json(&modelo.join("modelo.json")),
        "carga_s": (carga_s * 10.0).round() / 10.0,
        "resumen": {
            "casos": casos.len(),
            "resueltos": resueltos,
            "sin_cambios": sin_cambios,
            "llamadas": llamadas,
            "llamadas_con_error": errores,
            "incompletos": incompletos,
            "segundos": segundos.round(),
        },
        "casos": filas,
    }))
}

pub fn ejecutar(o: &Opciones) -> Result<(Value, PathBuf), String> {
    if cfg!(debug_assertions) {
        eprintln!(
            "Aviso: binario sin optimizar; para medir usá `cargo run --release -- bench editar`."
        );
    }
    let casos = leer_casos(&o.casos)?;
    let temporal =
        std::env::temp_dir().join(format!("solh-ia-bench-editar-{}", std::process::id()));
    let mut gpu = Value::Null;
    let mut modelos = Vec::new();
    for m in &o.modelos {
        let r = medir_modelo(o, m, &casos, &temporal, &mut gpu);
        let _ = std::fs::remove_dir_all(&temporal);
        modelos.push(r?);
    }
    let (commit, sucio) = crate::bench::commit();
    let fecha = crate::bench::fecha_utc();
    let resultado = json!({
        "fecha": fecha,
        "bench": "editar",
        "version": env!("CARGO_PKG_VERSION"),
        "commit": commit,
        "cambios_sin_commit": sucio,
        "optimizado": !cfg!(debug_assertions),
        "gpu": gpu,
        "parametros": {"casos": o.casos, "contexto": o.contexto, "respuesta": o.respuesta},
        "modelos": modelos,
    });
    std::fs::create_dir_all(&o.salida)
        .map_err(|e| format!("No se pudo crear {}: {e}", o.salida.display()))?;
    let archivo = o
        .salida
        .join(format!("{}-{}-editar.json", fecha.replace(':', ""), commit));
    std::fs::write(&archivo, format!("{resultado:#}\n"))
        .map_err(|e| format!("No se pudo escribir {}: {e}", archivo.display()))?;
    Ok((resultado, archivo))
}

