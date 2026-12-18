//! El borrador del agente que escribe (E1 de `docs/editar.md`): los cambios que propone, en memoria, sin tocar el disco.
//!
//! El modelo nunca escribe archivos: cada herramienta (`reemplazar`, `crear_archivo`, `borrar_archivo`) modifica el borrador, y el
//! modelo ve sus propios cambios al volver a leer. Al terminar, el borrador da la lista de [`Cambio`]s (contenido de antes y de
//! después, y el diff para mostrar). Solo [`aplicar`], con los cambios que aceptó el usuario, escribe; y antes comprueba que cada
//! archivo siga como estaba cuando se propuso, así nunca pisa algo que el usuario cambió mientras tanto.
//!
//! Reglas de rutas (las mismas para proponer y para aplicar): relativas, sin `..`, sin `.git` ni lockfiles o generados, sin
//! enlaces simbólicos, y resueltas tienen que quedar dentro de la carpeta del proyecto. Archivos de texto UTF-8 hasta
//! `recolectar::MAX_ARCHIVO`.
use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::diff;
use crate::revisar::recolectar::{self, MAX_ARCHIVO};

/// Un archivo que cambia. `antes`/`despues` en `None`: el archivo no existe (se crea o se borra).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cambio {
    pub ruta: String,
    pub antes: Option<String>,
    pub despues: Option<String>,
}

impl Cambio {
    pub fn diff(&self) -> String {
        diff::unificado(&self.ruta, self.antes.as_deref(), self.despues.as_deref())
    }
}

pub struct Borrador {
    /// La carpeta del proyecto, resuelta.
    dentro: PathBuf,
    /// Por ruta: (lo que había en el disco al tocarla por primera vez, lo que queda).
    archivos: BTreeMap<String, (Option<String>, Option<String>)>,
}

impl Borrador {
    pub fn nuevo(carpeta: &Path) -> Result<Self, String> {
        let dentro = carpeta
            .canonicalize()
            .map_err(|e| format!("{}: {e}", carpeta.display()))?;
        if !dentro.is_dir() {
            return Err(format!("{} no es una carpeta", carpeta.display()));
        }
        Ok(Self {
            dentro,
            archivos: BTreeMap::new(),
        })
    }

    /// El contenido actual de `ruta` (con los cambios del borrador).
    pub fn leer(&self, ruta: &str) -> Result<String, String> {
        validar_ruta(ruta)?;
        match self.archivos.get(ruta) {
            Some((_, Some(t))) => Ok(t.clone()),
            Some((_, None)) => Err(format!("{ruta}: lo borraste en este borrador")),
            None => del_disco(&self.dentro, ruta)?.ok_or_else(|| format!("{ruta}: no existe")),
        }
    }

    /// Cambia el único lugar donde aparece `buscar` por `poner`. Devuelve un resumen para el modelo.
    pub fn reemplazar(&mut self, ruta: &str, buscar: &str, poner: &str) -> Result<String, String> {
        if buscar.is_empty() {
            return Err(
                "«buscar» no puede estar vacío: para un archivo nuevo, crear_archivo".into(),
            );
        }
        let actual = self.leer(ruta)?;
        let veces = actual.matches(buscar).count();
        if veces == 0 {
            return Err(format!(
                "{ruta}: el texto de «buscar» no está en el archivo. Copialo exacto (espacios y saltos de línea incluidos) de leer_archivo."
            ));
        }
        if veces > 1 {
            return Err(format!(
                "{ruta}: el texto de «buscar» aparece {veces} veces; agregá líneas de alrededor para que sea único."
            ));
        }
        let nuevo = actual.replacen(buscar, poner, 1);
        let linea = actual[..actual.find(buscar).unwrap_or(0)]
            .matches('\n')
            .count()
            + 1;
        self.poner(ruta, Some(nuevo))?;
        Ok(format!(
            "{ruta}: reemplazadas {} líneas por {} desde la línea {linea}.",
            buscar.lines().count().max(1),
            poner.lines().count()
        ))
    }

    pub fn crear(&mut self, ruta: &str, contenido: &str) -> Result<String, String> {
        if self.leer(ruta).is_ok() {
            return Err(format!("{ruta}: ya existe; para cambiarlo, reemplazar"));
        }
        self.poner(ruta, Some(contenido.to_owned()))?;
        Ok(format!(
            "{ruta}: creado ({} líneas).",
            contenido.lines().count()
        ))
    }

    pub fn borrar(&mut self, ruta: &str) -> Result<String, String> {
        self.leer(ruta)?;
        self.poner(ruta, None)?;
        Ok(format!("{ruta}: borrado."))
    }

    fn poner(&mut self, ruta: &str, despues: Option<String>) -> Result<(), String> {
        validar_ruta(ruta)?;
        if despues.as_ref().is_some_and(|t| t.len() > MAX_ARCHIVO) {
            return Err(format!("{ruta}: pasaría los {} KiB", MAX_ARCHIVO / 1024));
        }
        if !self.archivos.contains_key(ruta) {
            let antes = del_disco(&self.dentro, ruta)?;
            self.archivos.insert(ruta.to_owned(), (antes, None));
        }
        if let Some(e) = self.archivos.get_mut(ruta) {
            e.1 = despues;
        }
        Ok(())
    }

    /// Los archivos que quedan distintos de como estaban.
    pub fn cambios(&self) -> Vec<Cambio> {
        self.archivos
            .iter()
            .filter(|(_, (a, d))| a != d)
            .map(|(r, (a, d))| Cambio {
                ruta: r.clone(),
                antes: a.clone(),
                despues: d.clone(),
            })
            .collect()
    }
}

/// Escribe `cambios` en `carpeta`: primero comprueba todos (rutas y que cada archivo siga como en `antes`) y, si alguno no
/// cumple, no escribe ninguno. Cada escritura es atómica (archivo temporal y `rename`, conservando los permisos).
pub fn aplicar(carpeta: &Path, cambios: &[Cambio]) -> Result<(), String> {
    let dentro = carpeta
        .canonicalize()
        .map_err(|e| format!("{}: {e}", carpeta.display()))?;
    for c in cambios {
        validar_ruta(&c.ruta)?;
        if c.antes.is_none() && c.despues.is_none() {
            return Err(format!("{}: un cambio sin antes ni después", c.ruta));
        }
        if c.despues.as_ref().is_some_and(|t| t.len() > MAX_ARCHIVO) {
            return Err(format!("{}: pasa los {} KiB", c.ruta, MAX_ARCHIVO / 1024));
        }
        if del_disco(&dentro, &c.ruta)? != c.antes {
            return Err(format!(
                "{}: cambió desde que se propuso; no se aplicó nada",
                c.ruta
            ));
        }
        if c.antes.is_none() {
            carpeta_padre(&dentro, &c.ruta, false)?;
        }
    }
    for c in cambios {
        let completa = dentro.join(&c.ruta);
        match &c.despues {
            None => std::fs::remove_file(&completa).map_err(|e| format!("{}: {e}", c.ruta))?,
            Some(t) => {
                let padre = carpeta_padre(&dentro, &c.ruta, true)?;
                escribir(&padre, &completa, t).map_err(|e| format!("{}: {e}", c.ruta))?;
            }
        }
    }
    Ok(())
}

/// Relativa, sin `..` ni `.`, sin `.git`, ni lockfiles o generados.
fn validar_ruta(ruta: &str) -> Result<(), String> {
    let p = Path::new(ruta);
    if ruta.is_empty() || ruta.contains('\0') || ruta.contains('\\') || ruta.ends_with('/') {
        return Err(format!("«{ruta}» no es una ruta de archivo válida"));
    }
    for c in p.components() {
        match c {
            Component::Normal(n) if n != ".git" => {}
            _ => {
                return Err(format!(
                    "«{ruta}»: tiene que ser relativa a la carpeta, sin «..», «.» ni «.git»"
                ))
            }
        }
    }
    if recolectar::excluido(ruta) {
        return Err(format!(
            "{ruta}: lockfiles, minificados y generados no se editan"
        ));
    }
    Ok(())
}

/// Lo que hay en el disco en `ruta`: `None` si no existe; error si no se puede leer con las reglas de siempre.
fn del_disco(dentro: &Path, ruta: &str) -> Result<Option<String>, String> {
    match std::fs::symlink_metadata(dentro.join(ruta)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // que no exista no alcanza: la carpeta de arriba no puede salir del proyecto
            carpeta_padre(dentro, ruta, false)?;
            Ok(None)
        }
        Err(e) => Err(format!("{ruta}: {e}")),
        Ok(_) => recolectar::leer(dentro, dentro, ruta)
            .map(Some)
            .map_err(|e| format!("{ruta}: {e}")),
    }
}

/// La carpeta de `ruta`, comprobando que la parte que existe quede dentro del proyecto (sin enlaces que salgan). Con `crear`, la
/// crea si falta.
fn carpeta_padre(dentro: &Path, ruta: &str, crear: bool) -> Result<PathBuf, String> {
    let padre = dentro
        .join(ruta)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dentro.to_path_buf());
    let mut existe = padre.as_path();
    while std::fs::symlink_metadata(existe).is_err() {
        existe = existe
            .parent()
            .ok_or_else(|| format!("{ruta}: ruta inválida"))?;
    }
    let resuelta = existe.canonicalize().map_err(|e| format!("{ruta}: {e}"))?;
    if !resuelta.starts_with(dentro) || !resuelta.is_dir() {
        return Err(format!("{ruta}: queda fuera de la carpeta del proyecto"));
    }
    if crear {
        std::fs::create_dir_all(&padre).map_err(|e| format!("{ruta}: {e}"))?;
        let resuelta = padre.canonicalize().map_err(|e| format!("{ruta}: {e}"))?;
        if !resuelta.starts_with(dentro) {
            return Err(format!("{ruta}: queda fuera de la carpeta del proyecto"));
        }
        return Ok(resuelta);
    }
    Ok(padre)
}

fn escribir(padre: &Path, destino: &Path, texto: &str) -> std::io::Result<()> {
    let nombre = destino
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archivo");
    let temporal = padre.join(format!(".{nombre}.solh-ia-{}.tmp", std::process::id()));
    let permisos = std::fs::metadata(destino).ok().map(|m| m.permissions());
    let r = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporal)?;
        f.write_all(texto.as_bytes())?;
        f.sync_all()?;
        if let Some(p) = permisos {
            std::fs::set_permissions(&temporal, p)?;
        }
        std::fs::rename(&temporal, destino)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&temporal);
    }
    r
}

