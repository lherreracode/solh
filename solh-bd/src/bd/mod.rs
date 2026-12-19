//! Bases de datos: conexiones guardadas y ejecución de SQL en PostgreSQL, MySQL/MariaDB y SQLite.
//! Todo es de **solo lectura por omisión**: el propio motor rechaza las escrituras. Escribir exige pedirlo en cada
//! ejecución (`escritura`). La clave de una conexión vive solo en memoria, salvo que se pida guardarla en el equipo.
use crate::bloquear;
use crate::editor::dentro_de_casa;
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::respuesta_valor;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// El estado del servicio: las contraseñas que se recuerdan solo en memoria, la caché de `bases.json` y las consultas en curso (con
/// el temporizador que corta las que vencen). Lo arma `main.rs` una sola vez y viaja a las rutas: nada de esto es global.
#[derive(Default)]
pub struct Estado {
    pub(crate) claves: Mutex<HashMap<String, String>>,
    pub(crate) cache: Mutex<Option<(Instant, PathBuf, Vec<Conexion>)>>,
    pub(crate) activas: Arc<Mutex<HashMap<String, Arc<ejecucion::Activa>>>>,
    pub(crate) temporizador: AtomicBool,
}

impl Estado {
    /// ¿Hay una consulta o una importación en curso? Mientras la haya, el servicio no se apaga solo.
    pub fn ocupado(&self) -> bool {
        !bloquear(&self.activas).is_empty()
    }
}

pub(crate) fn rutas(p: &Peticion, est: &Estado) -> Option<Respuesta> {
    Some(match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/bd/conexiones") => respuesta_valor(conexiones(est)),
        ("POST", "/api/bd/conexion") => respuesta_valor(guardar_conexion(&p.cuerpo, est)),
        ("POST", "/api/bd/borrar") => respuesta_valor(borrar(p.param("id").unwrap_or(""), est)),
        ("POST", "/api/bd/clave") => respuesta_valor(poner_clave(
            p.param("id").unwrap_or(""),
            &String::from_utf8_lossy(&p.cuerpo),
            est,
        )),
        ("POST", "/api/bd/probar") => respuesta_valor(probar(&p.cuerpo, est)),
        ("POST", "/api/bd/exportar") => respuesta_valor(exportar(&p.cuerpo, est)),
        ("POST", "/api/bd/importar") => respuesta_valor(importar(&p.cuerpo, est)),
        ("POST", "/api/bd/dbeaver/importar") => respuesta_valor(dbeaver::importar(&p.cuerpo, est)),
        ("POST", "/api/bd/dbeaver/exportar") => respuesta_valor(dbeaver::exportar(&p.cuerpo, est)),
        ("POST", "/api/bd/ejecutar") => respuesta_valor(ejecutar(&p.cuerpo, est)),
        ("POST", "/api/bd/cancelar") => {
            respuesta_valor(cancelar(p.param("ejec").unwrap_or(""), est))
        }
        (_, r) if r.starts_with("/api/bd/") => Respuesta::error(405, "Método no permitido"),
        _ => return None,
    })
}

const MOTORES: [&str; 4] = ["postgres", "mysql", "sqlite", "oracle"];
const LIMITE_FILAS: usize = 20_000;

// ---------------------------------------------------------------- Conexiones

fn es_local(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

#[derive(Clone, Debug, Default)]
pub struct Conexion {
    pub id: String,
    pub nombre: String,
    pub motor: String,
    pub host: String,
    pub puerto: u16,
    pub usuario: String,
    pub base: String,
    pub archivo: String,
    pub ssl: String,
    pub ca: String,
    pub carpeta: String,
    pub guardar_clave: bool,
    pub clave: Option<String>,
    pub historial: bool,
}

fn texto<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").trim()
}

impl Conexion {
    pub fn desde_json(v: &Value) -> Result<Conexion, Error> {
        let motor = texto(v, "motor").to_string();
        if !MOTORES.contains(&motor.as_str()) {
            return Err(Error::Http(
                400,
                "Motor no admitido (postgres, mysql, sqlite u oracle).".into(),
            ));
        }
        let nombre = texto(v, "nombre").to_string();
        if nombre.is_empty()
            || nombre.chars().count() > 80
            || nombre.chars().any(|c| c.is_control())
        {
            return Err(Error::Http(
                400,
                "Ponle un nombre a la conexión (hasta 80 caracteres).".into(),
            ));
        }
        let (host, usuario, base, archivo) = (
            texto(v, "host").to_string(),
            texto(v, "usuario").to_string(),
            texto(v, "base").to_string(),
            texto(v, "archivo").to_string(),
        );
        if motor == "sqlite" {
            if !archivo.starts_with('/') || archivo.contains('\0') {
                return Err(Error::Http(
                    400,
                    "Indica la ruta completa del archivo SQLite.".into(),
                ));
            }
        } else {
            if host.is_empty()
                || host.len() > 253
                || !host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-:".contains(&b))
            {
                return Err(Error::Http(
                    400,
                    "El servidor no es válido (nombre o dirección sin espacios).".into(),
                ));
            }
            if usuario.len() > 128
                || base.len() > 128
                || usuario.chars().chain(base.chars()).any(|c| c.is_control())
            {
                return Err(Error::Http(400, "Usuario o base no válidos.".into()));
            }
        }
        if motor == "oracle" && (usuario.is_empty() || base.is_empty()) {
            return Err(Error::de(
                400,
                "Indica el usuario y el nombre del servicio Oracle.",
            ));
        }
        let por_omision = match motor.as_str() {
            "postgres" => 5432,
            "oracle" => 1521,
            _ => 3306,
        };
        let puerto = v
            .get("puerto")
            .and_then(|x| x.as_u64())
            .unwrap_or(por_omision);
        if puerto == 0 || puerto > 65535 {
            return Err(Error::Http(400, "Puerto fuera de rango.".into()));
        }
        // Sin indicación, solo el propio equipo va sin cifrar: a otro servidor se cifra y se verifica el certificado.
        let ssl = match texto(v, "ssl") {
            "preferir" => "preferir",
            "exigir" => "exigir",
            "" if !es_local(&host) => "exigir",
            _ => "no",
        }
        .to_string();
        if motor == "oracle" && ssl == "preferir" {
            return Err(Error::de(
                400,
                "Oracle requiere elegir TCP o TLS con verificación.",
            ));
        }
        let ca = texto(v, "ca").to_string();
        if !ca.is_empty() && (!ca.starts_with('/') || ca.contains('\0') || ca.len() > 4096) {
            return Err(Error::Http(
                400,
                "El certificado de CA debe indicarse con su ruta completa (.pem).".into(),
            ));
        }
        if motor == "oracle" && !ca.is_empty() {
            return Err(Error::de(
                400,
                "Oracle usa los certificados de confianza del sistema para TLS.",
            ));
        }
        let carpeta = texto(v, "carpeta").to_string();
        if carpeta.chars().count() > 80 {
            return Err(Error::Http(
                400,
                "El nombre de la carpeta es demasiado largo.".into(),
            ));
        }
        Ok(Conexion {
            id: texto(v, "id").to_string(),
            nombre,
            motor,
            host,
            puerto: puerto as u16,
            usuario,
            base,
            archivo,
            ssl,
            ca,
            carpeta,
            guardar_clave: v
                .get("guardar_clave")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
            clave: v
                .get("clave")
                .and_then(|x| x.as_str())
                .filter(|c| !c.is_empty())
                .map(|c| c.to_string()),
            historial: v
                .get("historial")
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
        })
    }

    fn a_guardado(&self) -> Result<Value, Error> {
        let mut v = self.a_publico_sin_clave();
        if self.guardar_clave {
            if let Some(c) = &self.clave {
                v["clave"] = conexiones::cifrar_clave(c)?;
            }
        }
        Ok(v)
    }
    fn a_publico_sin_clave(&self) -> Value {
        json!({ "id": self.id, "nombre": self.nombre, "motor": self.motor, "host": self.host, "puerto": self.puerto, "usuario": self.usuario,
            "base": self.base, "archivo": self.archivo, "ssl": self.ssl, "ca": self.ca, "carpeta": self.carpeta, "guardar_clave": self.guardar_clave, "historial": self.historial })
    }
}

// División P1-4: cada bloque conserva su API pública.
mod conexiones;
mod dbeaver;
mod ejecucion;
mod exportacion;
mod motores;
mod oracle;
mod sql;
pub(crate) use conexiones::{
    borrar, cargar, clave_en_memoria, con_clave, conexiones, guardar_conexion, poner_clave,
};
pub(crate) use ejecucion::{
    afectadas, cancelar, correr, ejecutar, error, filas, motivo_corte, Activa, Cancelador, Pedido,
};
pub(crate) use exportacion::{exportar, importar};
pub(crate) use motores::{motor_mysql, motor_pg, motor_sqlite, probar};
pub(crate) use sql::{dividir, primera_palabra, solo_lectura};

#[cfg(test)]
mod pruebas;
