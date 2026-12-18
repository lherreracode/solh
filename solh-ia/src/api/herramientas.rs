//! Contexto optativo del proyecto para el chat local.
use std::fs::{self, File};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use solh_complemento::http::{Peticion, Respuesta};
use solh_complemento::ordenes::{Orden, Ordenes};

use super::{cuerpo, error, ok, revisar::carpeta_dentro, App};

const MAX_TEXTO: usize = 12_000;

fn recortar(texto: &str) -> String {
    if texto.len() <= MAX_TEXTO {
        return texto.to_owned();
    }
    let mut fin = MAX_TEXTO;
    while !texto.is_char_boundary(fin) {
        fin -= 1;
    }
    format!("{}\n[Texto recortado]", &texto[..fin])
}

fn leer(ruta: &Path, raiz: &Path) -> Result<String, String> {
    let real = ruta.canonicalize().map_err(|e| e.to_string())?;
    if !real.starts_with(raiz) || !real.is_file() {
        return Err("El documento está fuera de la carpeta permitida.".into());
    }
    // O_NONBLOCK evita quedar esperando si el archivo se reemplaza por una tubería.
    let archivo = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(real)
        .map_err(|e| e.to_string())?;
    let abierta = fs::read_link(format!("/proc/self/fd/{}", archivo.as_raw_fd()))
        .map_err(|e| e.to_string())?;
    if !abierta.starts_with(raiz) || !archivo.metadata().is_ok_and(|m| m.is_file()) {
        return Err("El documento no es un archivo regular.".into());
    }
    let mut bytes = Vec::new();
    archivo
        .take((MAX_TEXTO + 4) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    Ok(recortar(&String::from_utf8_lossy(&bytes)))
}

fn documentos(proyecto: &Path) -> Vec<PathBuf> {
    let mut rutas = Vec::new();
    for (seccion, nombres) in [
        ("specs", &["spec.md"][..]),
        ("changes", &["proposal.md", "design.md", "tasks.md"][..]),
    ] {
        let raiz = proyecto.join("openspec").join(seccion);
        if raiz.canonicalize().ok().as_deref() != Some(raiz.as_path()) {
            continue;
        }
        let mut carpetas: Vec<_> = fs::read_dir(raiz)
            .into_iter()
            .flatten()
            .take(500)
            .flatten()
            .filter(|e| e.file_name() != "archive" && e.file_type().is_ok_and(|t| t.is_dir()))
            .collect();
        carpetas.sort_by_key(|e| e.file_name());
        for carpeta in carpetas {
            for nombre in nombres {
                let ruta = carpeta.path().join(nombre);
                if fs::symlink_metadata(&ruta).is_ok_and(|m| m.is_file()) {
                    rutas.push(ruta);
                }
            }
            if seccion == "changes" {
                let specs = carpeta.path().join("specs");
                if !fs::symlink_metadata(&specs).is_ok_and(|m| m.is_dir()) {
                    continue;
                }
                let mut deltas: Vec<_> = fs::read_dir(specs)
                    .into_iter()
                    .flatten()
                    .take(100)
                    .flatten()
                    .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                    .map(|e| e.path().join("spec.md"))
                    .filter(|r| fs::symlink_metadata(r).is_ok_and(|m| m.is_file()))
                    .collect();
                deltas.sort();
                rutas.extend(deltas);
            }
            if rutas.len() >= 300 {
                rutas.truncate(300);
                return rutas;
            }
        }
    }
    rutas
}

pub(super) fn ejecutable(casa: &Path, nombre: &str) -> Option<PathBuf> {
    let directorios = [
        casa.join(".local/bin"),
        casa.join(".npm-global/bin"),
        casa.join("go/bin"),
    ];
    let path = solh_complemento::entorno::var_os("PATH").unwrap_or_default();
    directorios
        .into_iter()
        .chain(std::env::split_paths(&path))
        .filter(|p| p.is_absolute())
        .map(|p| p.join(nombre))
        .find(|p| fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
}

fn ejecutar(
    sistema: &dyn Ordenes,
    app: &App,
    carpeta: &str,
    programa: &str,
    args: &[&str],
) -> Result<String, String> {
    let bin = ejecutable(&app.casa, programa)
        .ok_or_else(|| format!("No se encontró {programa} en este equipo."))?;
    let orden = Orden::nueva(bin.to_string_lossy())
        .args(args)
        .carpeta(carpeta)
        .env("HOME", &app.casa.to_string_lossy())
        .plazo(Duration::from_secs(5));
    sistema.ejecutar(&orden).map_err(|e| e.texto(programa))
}

fn habilidades(sistema: &dyn Ordenes, app: &App, carpeta: &str) -> Result<Vec<Value>, String> {
    let salida = ejecutar(
        sistema,
        app,
        carpeta,
        "gentle-ai",
        &["skill-registry", "list", "--json", "--cwd", carpeta],
    )?;
    let lista: Vec<Value> = serde_json::from_str(&salida).map_err(|_| {
        "Gentle AI no devolvió un catálogo de habilidades válido. Verificá su versión.".to_string()
    })?;
    Ok(lista
        .into_iter()
        .filter(|v| v["name"].is_string() && v["path"].is_string())
        .take(300)
        .collect())
}

fn operar(sistema: &dyn Ordenes, app: &App, v: &Value) -> Result<Value, String> {
    let campo = |nombre: &str| v[nombre].as_str().unwrap_or_default();
    let carpeta = carpeta_dentro(&app.casa, campo("carpeta"))?;
    let proyecto = Path::new(&carpeta);
    match campo("accion") {
        "openspec" => {
            let rutas = documentos(proyecto);
            let opciones = rutas
                .iter()
                .filter_map(|r| r.strip_prefix(proyecto).ok())
                .filter_map(Path::to_str);
            Ok(json!({"opciones": opciones.collect::<Vec<_>>()}))
        }
        "especificacion" => {
            let ruta = documentos(proyecto)
                .into_iter()
                .find(|r| r.strip_prefix(proyecto).ok().and_then(Path::to_str) == Some(campo("id")))
                .ok_or("No se encontró ese documento de OpenSpec.")?;
            Ok(json!({"texto": leer(&ruta, &proyecto.join("openspec"))?}))
        }
        "gentle-ai" => {
            let lista = habilidades(sistema, app, &carpeta)?;
            let nombres: Vec<_> = lista.iter().filter_map(|v| v["name"].as_str()).collect();
            Ok(json!({"opciones": nombres}))
        }
        "habilidad" => {
            let lista = habilidades(sistema, app, &carpeta)?;
            let ruta = lista
                .iter()
                .find(|v| v["name"].as_str() == Some(campo("id")))
                .and_then(|v| v["path"].as_str())
                .map(Path::new)
                .filter(|r| r.file_name().is_some_and(|n| n == "SKILL.md"))
                .ok_or("No se encontró esa habilidad de Gentle AI.")?;
            let casa = app.casa.canonicalize().map_err(|e| e.to_string())?;
            Ok(json!({"texto": leer(ruta, &casa)?}))
        }
        "engram" => Ok(
            json!({"texto": recortar(&ejecutar(sistema, app, &carpeta, "engram", &["context"])?)}),
        ),
        "guardar-memoria" => {
            let nota = campo("nota").trim();
            if nota.is_empty()
                || nota.len() > MAX_TEXTO
                || nota.contains('\0')
                || nota.starts_with('-')
            {
                return Err("Escribí una nota de hasta 12 KB que no empiece con un guion.".into());
            }
            ejecutar(
                sistema,
                app,
                &carpeta,
                "engram",
                &["save", "Nota de IA LH", nota],
            )?;
            Ok(json!({"guardado": true}))
        }
        _ => Err("Acción de herramientas desconocida.".into()),
    }
}

pub(super) fn atender(p: &Peticion, app: &App, sistema: &dyn Ordenes) -> Option<Respuesta> {
    let v = match cuerpo(p) {
        Ok(v) => v,
        Err(r) => return r,
    };
    match operar(sistema, app, &v) {
        Ok(v) => ok(v),
        Err(e) => error(400, e),
    }
}
