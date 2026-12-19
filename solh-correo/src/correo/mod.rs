//! Correo: cuentas IMAP/SMTP, sincronización de cabeceras, lectura de mensajes y envío.
//!
//! La interfaz habla solo con este módulo. La red se usa en dos momentos: al sincronizar (en un hilo aparte
//! con progreso consultable) y al abrir o enviar un mensaje. Las cabeceras y los cuerpos ya leídos quedan en
//! SQLite, así que la bandeja se puede ver sin conexión.

pub mod almacen;
pub mod config;
pub mod contactos;
pub mod filtros;
pub mod firmas;
pub mod html;
pub mod imap;
pub mod mime;
pub mod oauth;
pub mod servidores;
pub mod smtp;

mod cuentas;
use cuentas::*;
mod archivo_local;
use archivo_local::*;
mod sincronizacion;
mod thunderbird;
use sincronizacion::*;
mod mensajes;
use mensajes::*;
mod envio;
use envio::*;
pub use envio::{iniciar_cola, ocupado};
mod adjuntos;
use adjuntos::*;
mod red;
use red::*;

use crate::bloquear;
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use servidores::{Buzon, Piezas, Servidores};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LIMITE_SYNC: usize = 120;
const LIMITE_SYNC_MAX: usize = 500;
const MAX_MENSAJE: usize = 25 * 1024 * 1024;
const MAX_ADJUNTOS_ENVIO: usize = 20 * 1024 * 1024;

// ------------------------------------------------------------------ Trabajos de sincronización

struct Trabajo {
    cuenta: String,
    fase: Mutex<String>,
    hechos: AtomicU64,
    total: AtomicU64,
    nuevos: AtomicU64,
    fin: AtomicBool,
    error: Mutex<String>,
    inicio: Instant,
}

/// El estado del servicio: las sincronizaciones en curso (y las últimas terminadas), las contraseñas que se recuerdan solo en memoria
/// y las autorizaciones de OAuth que esperan al proveedor. Viaja en [`Piezas`]: nada de esto es global.
#[derive(Default)]
pub struct Estado {
    trabajos: Mutex<HashMap<String, Arc<Trabajo>>>,
    importacion: Mutex<()>,
    claves: Mutex<HashMap<String, String>>,
    oauth: oauth::Autorizaciones,
}

impl Estado {
    fn sincronizando(&self) -> bool {
        bloquear(&self.trabajos)
            .values()
            .any(|t| !t.fin.load(Ordering::SeqCst))
    }
    fn clave_recordada(&self, id: &str) -> Option<String> {
        bloquear(&self.claves).get(id).cloned()
    }
    fn recordar_clave(&self, id: &str, clave: &str) {
        if !clave.is_empty() {
            bloquear(&self.claves).insert(id.to_string(), clave.to_string());
        }
    }
    fn olvidar_clave(&self, id: &str) {
        bloquear(&self.claves).remove(id);
    }
}
static CONTADOR: AtomicU64 = AtomicU64::new(0);

fn trabajo_json(t: &Trabajo) -> Value {
    json!({
        "cuenta": t.cuenta,
        "fase": bloquear(&t.fase).clone(),
        "hechos": t.hechos.load(Ordering::Relaxed),
        "total": t.total.load(Ordering::Relaxed),
        "nuevos": t.nuevos.load(Ordering::Relaxed),
        "fin": t.fin.load(Ordering::Relaxed),
        "error": bloquear(&t.error).clone(),
    })
}

fn paso(t: &Trabajo, fase: &str, hechos: u64, total: u64) {
    *bloquear(&t.fase) = fase.to_string();
    t.hechos.store(hechos, Ordering::Relaxed);
    t.total.store(total, Ordering::Relaxed);
}

/// Reintenta una operación de red con esperas crecientes y acotadas. La primera espera es corta para que
/// un corte momentáneo se recupere sin que la interfaz lo note; después se espacia para no saturar el servidor.
fn con_reintentos<T>(
    intentos: u32,
    mut operacion: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    let mut espera = Duration::from_millis(400);
    let mut ultimo = String::new();
    for i in 0..intentos.max(1) {
        match operacion() {
            Ok(v) => return Ok(v),
            Err(e) => {
                ultimo = e;
                if i + 1 < intentos {
                    std::thread::sleep(espera);
                    espera = (espera * 2).min(Duration::from_secs(6));
                }
            }
        }
    }
    Err(ultimo)
}

/// Espera antes del siguiente envío de la cola: crece con cada intento hasta media hora.
fn espera_envio(intentos: i64) -> i64 {
    let segundos = 30i64
        .saturating_mul(1i64 << intentos.clamp(0, 6) as u32)
        .min(1800);
    ahora() + segundos * 1000
}

/// Entrada del servicio: las peticiones de `/api/correo/*` y nada más.
pub(crate) fn rutas(p: &Peticion, piezas: &Piezas) -> Option<crate::http::Respuesta> {
    if p.ruta != "/api/correo" && !p.ruta.starts_with("/api/correo/") {
        return None;
    }
    Some(crate::respuesta_valor(manejar(
        p,
        p.ruta
            .strip_prefix("/api/correo")
            .unwrap_or("")
            .trim_start_matches('/'),
        piezas,
    )))
}

// ------------------------------------------------------------------ Entrada

/// `piezas`: los servidores de correo y los programas externos, reales o de ejemplo (los elige `main.rs`).
pub fn manejar(p: &Peticion, accion: &str, piezas: &Piezas) -> Resultado {
    match (p.metodo.as_str(), accion) {
        ("GET", "estado") => estado(piezas),
        ("POST", "cuenta") => guardar_cuenta(p, piezas),
        ("POST", "probar") => probar(p, piezas),
        ("POST", "borrar") => borrar_cuenta(p, piezas),
        ("GET", "carpetas") => carpetas(p),
        ("POST", "sincronizar") => sincronizar(p, piezas),
        ("GET", "trabajo") => consultar_trabajo(p, piezas),
        ("GET", "mensajes") => mensajes(p),
        ("GET", "unificado") => mensajes_unificados(p),
        ("GET", "mensaje") => abrir_mensaje(p, piezas),
        ("POST", "marcar") => marcar(p, piezas),
        ("POST", "mover") => mover(p, piezas),
        ("POST", "enviar") => enviar(p, piezas),
        ("GET", "borradores") => Ok(json!({ "borradores": almacen::borradores(&cuenta_id(p)?) })),
        ("POST", "borrador") => guardar_borrador(p),
        ("POST", "borrador/borrar") => {
            let v = cuerpo(p)?;
            let id = texto(&v, "id");
            if id.is_empty() {
                return Err(Error::Http(400, "Falta el borrador.".into()));
            }
            almacen::borrar_borrador(id).map_err(interno)?;
            Ok(json!({ "ok": true }))
        }
        ("GET", "salida") => Ok(json!({ "salida": almacen::salida(&cuenta_id(p)?) })),
        ("GET", "pendientes") => Ok(json!({ "pendientes": almacen::pendientes(&cuenta_id(p)?) })),
        ("POST", "salida/reintentar") => reintentar_salida(p, piezas),
        ("POST", "salida/descartar") => descartar_salida(p),
        ("POST", "adjunto/guardar") => guardar_adjunto(p, piezas, false),
        ("POST", "adjunto/abrir") => guardar_adjunto(p, piezas, true),
        ("POST", "carpeta/crear") => crear_carpeta(p, piezas),
        ("POST", "oauth/iniciar") => oauth_iniciar(p, piezas),
        ("GET", "oauth/callback") => oauth_callback(p, piezas),
        ("POST", "importar") => importar(p),
        ("POST", "exportar") => exportar(p),
        // Copia de seguridad completa (cuentas, libreta y reglas), con secretos incluidos.
        ("POST", "config/exportar") => exportar_config(),
        ("POST", "config/importar") => importar_config(p, piezas),
        ("POST", "config/thunderbird") => thunderbird::importar_thunderbird(p, piezas),
        ("POST", "archivo/guardar") => archivar_local(p, piezas),
        // Etapa 4: libreta, reglas y firmas. Se sirven desde el mismo token que el resto del correo.
        ("GET", "contactos") => Ok(json!({ "contactos": contactos::listar(
            p.param("q").unwrap_or(""),
            p.param("limite").and_then(|v| v.parse::<usize>().ok()).unwrap_or(200).clamp(1, 500),
        ) })),
        ("POST", "contacto") => {
            let v = cuerpo(p)?;
            contactos::guardar(&v).map_err(interno)
        }
        ("POST", "contacto/borrar") => {
            let v = cuerpo(p)?;
            contactos::borrar(texto(&v, "id")).map_err(interno)?;
            Ok(json!({ "ok": true }))
        }
        ("POST", "contacto/desde_mensaje") => {
            let v = cuerpo(p)?;
            contactos::desde_remitente(texto(&v, "de"), texto(&v, "cuenta")).map_err(interno)
        }
        ("GET", "filtros") => {
            let cuenta = match p.param("cuenta") {
                Some("@todas") | None | Some("") => None,
                Some(id) => Some(id),
            };
            Ok(json!({ "filtros": filtros::listar(cuenta) }))
        }
        ("POST", "filtro") => {
            let v = cuerpo(p)?;
            filtros::guardar(&v).map_err(interno)
        }
        ("POST", "filtro/borrar") => {
            let v = cuerpo(p)?;
            filtros::borrar(texto(&v, "id")).map_err(interno)?;
            Ok(json!({ "ok": true }))
        }
        ("POST", "filtro/activar") => {
            let v = cuerpo(p)?;
            filtros::activar(texto(&v, "id"), v["activo"].as_bool().unwrap_or(true))
                .map_err(interno)?;
            Ok(json!({ "ok": true }))
        }
        ("POST", "filtro/probar") => {
            let v = cuerpo(p)?;
            Ok(json!({ "mensajes": filtros::probar(&v) }))
        }
        ("POST", "filtro/aplicar") => {
            let v = cuerpo(p)?;
            let cuenta = texto(&v, "cuenta");
            Ok(
                json!({ "aplicadas": filtros::aplicar_a_cache(if cuenta.is_empty() { None } else { Some(cuenta) }) }),
            )
        }
        ("GET", "firmas") => firmas::listar(&cuenta_id(p)?),
        ("POST", "firma") => {
            let v = cuerpo(p)?;
            firmas::guardar(texto(&v, "cuenta"), &v)
        }
        ("POST", "firma/borrar") => {
            let v = cuerpo(p)?;
            firmas::borrar(texto(&v, "cuenta"), texto(&v, "id"))
        }
        ("POST", "firma/activa") => {
            let v = cuerpo(p)?;
            firmas::activar(texto(&v, "cuenta"), texto(&v, "id"))
        }
        _ => Err(Error::Http(404, "Acción de correo desconocida.".into())),
    }
}

fn interno(e: String) -> Error {
    // Los fallos de espacio que vienen de la caché SQLite o de los adjuntos conservan su código.
    if e.starts_with("No hay espacio suficiente en el destino:") {
        Error::de(507, e)
    } else {
        Error::Http(500, e)
    }
}

fn texto<'a>(v: &'a Value, clave: &str) -> &'a str {
    v.get(clave).and_then(|x| x.as_str()).unwrap_or("")
}

fn cuerpo(p: &Peticion) -> Result<Value, Error> {
    serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "La petición de correo no es válida.".into()))
}

fn oauth_de(v: &Value) -> config::OAuth {
    let o = &v["oauth"];
    config::OAuth {
        nombre: texto(o, "nombre").chars().take(60).collect(),
        autorizar: texto(o, "autorizar").trim().chars().take(500).collect(),
        token: texto(o, "token").trim().chars().take(500).collect(),
        cliente: texto(o, "cliente").trim().chars().take(300).collect(),
        alcances: texto(o, "alcances").trim().chars().take(1000).collect(),
    }
}

fn cuenta_id(p: &Peticion) -> Result<String, Error> {
    let pedida = p.param("cuenta").unwrap_or("");
    if !pedida.is_empty() {
        return config::buscar(pedida)
            .map(|c| c.id)
            .ok_or(Error::Http(404, "No existe esa cuenta de correo.".into()));
    }
    config::cuentas()
        .first()
        .map(|c| c.id.clone())
        .ok_or(Error::Http(
            400,
            "Configura una cuenta de correo antes de continuar.".into(),
        ))
}

fn cuenta(p: &Peticion) -> Result<config::Cuenta, Error> {
    config::buscar(&cuenta_id(p)?).ok_or(Error::Http(404, "No existe esa cuenta de correo.".into()))
}

fn clave_cuenta(c: &config::Cuenta, piezas: &Piezas) -> Result<String, Error> {
    if c.auth == "oauth2" {
        return token_cuenta(c, piezas.red.as_ref());
    }
    if !c.secreto.is_empty() {
        return config::descifrar(&c.secreto).map_err(|e| Error::Http(500, e));
    }
    let guardada = piezas.estado.clave_recordada(&c.id);
    guardada.ok_or(Error::Http(
        401,
        "Escribe la contraseña de la cuenta: no se guardó en este equipo.".into(),
    ))
}

/// Devuelve un token vigente. Si caducó y hay refresh token se renueva una sola vez; si no hay forma de
/// renovarlo se pide reautorización explícita en la interfaz. Ningún token se escribe en los registros.
fn token_cuenta(c: &config::Cuenta, red: &dyn Servidores) -> Result<String, Error> {
    if c.oauth_datos.is_empty() {
        return Err(Error::Http(
            401,
            "Esta cuenta todavía no se autorizó. Abre «Reautorizar cuenta» en el menú de correo."
                .into(),
        ));
    }
    let guardados = config::descifrar_datos(&c.oauth_datos).map_err(|e| Error::Http(500, e))?;
    let acceso = texto(&guardados, "access").to_string();
    if !acceso.is_empty() && c.token_caduca > ahora() + 60_000 {
        return Ok(acceso);
    }
    let proveedor = proveedor_de(c);
    let secreto_app = texto(&guardados, "secreto").to_string();
    let refresh = texto(&guardados, "refresh").to_string();
    let nuevo = oauth::refrescar(&proveedor, &secreto_app, &refresh, red).map_err(|e| {
        (
            401,
            format!("{} Abre «Reautorizar cuenta» en el menú de correo.", e),
        )
    })?;
    let acceso_nuevo = texto(&nuevo, "access").to_string();
    let refresco_nuevo = {
        let r = texto(&nuevo, "refresh").to_string();
        if r.is_empty() {
            refresh
        } else {
            r
        }
    };
    let datos = json!({
        "secreto": secreto_app,
        "access": acceso_nuevo.clone(),
        "refresh": refresco_nuevo,
        "caduca": nuevo["caduca"].as_i64().unwrap_or_else(ahora),
    });
    let mut actualizada = c.clone();
    actualizada.oauth_datos = config::cifrar_datos(&datos).map_err(interno)?;
    actualizada.token_caduca = datos["caduca"].as_i64().unwrap_or(0);
    config::guardar(&actualizada).map_err(interno)?;
    Ok(acceso_nuevo)
}

fn proveedor_de(c: &config::Cuenta) -> oauth::Proveedor {
    oauth::Proveedor {
        nombre: c.oauth.nombre.clone(),
        autorizar: c.oauth.autorizar.clone(),
        token: c.oauth.token.clone(),
        cliente: c.oauth.cliente.clone(),
        alcances: c.oauth.alcances.clone(),
    }
}

/// Contraseñas de cuentas configuradas sin «recordar»: viven en memoria hasta reiniciar el servicio.
fn usuario(c: &config::Cuenta) -> &str {
    if c.usuario.is_empty() {
        &c.email
    } else {
        &c.usuario
    }
}

#[cfg(test)]
mod pruebas;
