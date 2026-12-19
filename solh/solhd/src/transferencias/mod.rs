//! Operaciones de archivos remotos pedidas por el gestor FTP, FTPS y SFTP. Corre como proceso aparte
//! (`solhd --ayudante transferencias ACCION`): lee la petición en JSON por la entrada estándar y escribe la respuesta en JSON.
//!
//! Acciones: `leer_texto`, `guardar_texto`, `listar`, `subir`, `subir_carpeta`, `bajar`, `bajar_carpeta`, `crear`, `renombrar`, `borrar`. Reglas de seguridad: los archivos locales solo pueden
//! estar dentro de la carpeta personal, no se siguen enlaces, solo el guardado de texto reemplaza archivos remotos, y las subidas se hacen a un
//! nombre temporal que se renombra al terminar. En SFTP la huella de la clave del servidor se fija por el usuario («confiar en
//! la primera vez»): sin huella fijada se devuelve la del servidor (`huella_servidor`) en vez de conectar.
//! En FTPS, un certificado que no vale para el nombre del servidor o que no firmó una autoridad reconocida se trata igual: se devuelve su huella
//! SHA-256 y, una vez fijada por el usuario, se acepta solo ese certificado exacto (ver `ftp.rs`).
use crate::ordenes::Sistema;
use serde_json::{json, Value};
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const PLAZO_CONEXION: Duration = Duration::from_secs(12);
const MAX_FILAS: usize = 2000;

#[derive(Debug)]
pub enum Fallo {
    Huella(String),
    Msg(String),
}
impl<T: std::fmt::Display> From<T> for Fallo {
    fn from(e: T) -> Fallo {
        Fallo::Msg(e.to_string())
    }
}
type R<T> = Result<T, Fallo>;

impl From<Fallo> for crate::error::Error {
    fn from(fallo: Fallo) -> Self {
        match fallo {
            Fallo::Msg(m) => Self::Invalido(m),
            Fallo::Huella(_) => Self::Invalido("Huella SFTP no válida.".into()),
        }
    }
}

fn msg<T>(m: &str) -> R<T> {
    Err(Fallo::Msg(m.to_string()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fila {
    pub nombre: String,
    pub carpeta: bool,
    pub tamano: Option<u64>,
}

pub trait Remoto {
    fn listar(&mut self, ruta: &str) -> R<(String, Vec<Fila>)>;
    fn bajar(&mut self, ruta: &str, destino: &mut dyn Write) -> R<()>;
    fn subir(&mut self, ruta: &str, origen: &mut dyn Read) -> R<()>;
    fn reemplazar(&mut self, ruta: &str, origen: &mut dyn Read) -> R<()>;
    fn operar(&mut self, accion: &str, ruta: &str, otro: &str, carpeta: bool) -> R<()>;
    /// Whether `ruta` is certainly a folder of its own and not a link to one. By default the listing already tells them apart (SFTP).
    fn carpeta_real(&mut self, _ruta: &str) -> R<bool> {
        Ok(true)
    }
    /// Huella SHA256 de la clave del servidor ya aceptada (solo SFTP).
    fn huella(&self) -> Option<String> {
        None
    }
}

// ---------------------------------------------------------------- validación y rutas
fn campo(datos: &Value, clave: &str, defecto: &str) -> R<String> {
    match datos.get(clave) {
        None | Some(Value::Null) => Ok(defecto.to_string()),
        Some(Value::String(s)) if !s.contains(['\r', '\n', '\0']) => Ok(s.clone()),
        _ => Err(Fallo::Msg(format!("Valor no válido para {clave}."))),
    }
}

fn nombre(datos: &Value, clave: &str) -> R<String> {
    let v = campo(datos, clave, "")?;
    if v.is_empty() || v == "." || v == ".." || v.contains('/') {
        return msg("Ingresa un nombre de archivo o carpeta válido.");
    }
    Ok(v)
}

pub fn unir(ruta: &str, nombre: &str) -> String {
    if ruta.is_empty() {
        nombre.to_string()
    } else if ruta.ends_with('/') {
        format!("{ruta}{nombre}")
    } else {
        format!("{ruta}/{nombre}")
    }
}
pub fn dirname(ruta: &str) -> String {
    match ruta.rfind('/') {
        None => String::new(),
        Some(0) => "/".into(),
        Some(i) => ruta[..i].to_string(),
    }
}
pub fn basename(ruta: &str) -> &str {
    ruta.rsplit('/').next().unwrap_or(ruta)
}

fn temporal_remoto(ruta: &str) -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    unir(
        &dirname(ruta),
        &format!(
            ".solh-{}",
            b.iter().map(|x| format!("{x:02x}")).collect::<String>()
        ),
    )
}

// ---------------------------------------------------------------- operaciones
fn validar_conexion(datos: &Value) -> R<(String, String, u16, String, String)> {
    let protocolo = campo(datos, "protocolo", "")?;
    let servidor = campo(datos, "servidor", "")?.trim().to_string();
    if servidor.is_empty() || servidor.chars().any(char::is_whitespace) || servidor.contains('/') {
        return msg("Ingresa un servidor válido.");
    }
    let puerto = match datos.get("puerto") {
        None | Some(Value::Null) => {
            if protocolo == "sftp" {
                22
            } else {
                21
            }
        }
        Some(v) => v
            .as_u64()
            .filter(|p| (1..=65535).contains(p))
            .ok_or("El puerto debe estar entre 1 y 65535.")? as u16,
    };
    let (usuario, clave) = (campo(datos, "usuario", "")?, campo(datos, "clave", "")?);
    match protocolo.as_str() {
        "ftp" | "ftp-auto" | "ftps" => {
            campo(datos, "huella", "")?;
        }
        "sftp" if usuario.is_empty() => return msg("Para SFTP ingresa el usuario del servidor."),
        "sftp" => {
            campo(datos, "huella", "")?;
        }
        _ => return msg("Protocolo no admitido (ftp, ftps o sftp)."),
    }
    Ok((protocolo, servidor, puerto, usuario, clave))
}

pub fn conectar(datos: &Value) -> R<Box<dyn Remoto>> {
    let (protocolo, servidor, puerto, usuario, clave) = validar_conexion(datos)?;
    match protocolo.as_str() {
        "ftp" | "ftp-auto" | "ftps" => conectar_ftp(
            &protocolo,
            &servidor,
            puerto,
            &usuario,
            &clave,
            &campo(datos, "huella", "")?,
        ),
        "sftp" => conectar_sftp(datos, &servidor, puerto, &usuario, &clave),
        _ => msg("Protocolo no admitido (ftp, ftps o sftp)."),
    }
}

mod local;
use local::*;
mod avance;
use avance::*;
mod ftp;
use ftp::*;
mod sftp;
use sftp::*;
mod api;
mod ayudante;
mod texto;

pub(crate) use api::rutas;
pub use ayudante::ayudante;

#[cfg(test)]
mod pruebas;
