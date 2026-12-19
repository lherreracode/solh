//! Caché local de correo en SQLite: carpetas, cabeceras, cuerpos, adjuntos, borradores y cola de salida.
//! La base vive en `~/.local/share/solh/correo/correo.db`. Cada operación abre su propia conexión: son
//! rápidas y así el estado no queda en hilos ni hay que compartir un `Connection` entre peticiones.

use crate::correo::config;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

fn ruta() -> PathBuf {
    config::dir_datos().join("correo.db")
}

fn comprobar(dir: &Path, bytes: u64) -> Result<(), String> {
    crate::sistema::comprobar_espacio(dir, bytes).map_err(|e| e.mensaje().to_string())
}

/// Abre la base para una escritura. Solo se usa en operaciones que pueden hacer crecer el archivo:
/// borrar y liberar espacio nunca debe quedar bloqueado por un disco lleno.
fn abrir_para_escribir(bytes: u64) -> Result<Connection, String> {
    comprobar(&config::dir_datos(), bytes)?;
    abrir()
}

pub fn abrir() -> Result<Connection, String> {
    config::preparar_directorios()?;
    let mut c = Connection::open(ruta())
        .map_err(|e| format!("No se pudo abrir la base de correo: {}", e))?;
    preparar_conexion(&mut c).map_err(|e| format!("No se pudo preparar la base de correo: {e}"))?;
    Ok(c)
}

fn version(c: &Connection) -> rusqlite::Result<i64> {
    c.query_row("PRAGMA user_version", [], |fila| fila.get(0))
}

fn preparar_conexion(c: &mut Connection) -> rusqlite::Result<()> {
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute_batch("PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;")?;
    if version(c)? >= 1 {
        return Ok(());
    }

    // Dos primeras aperturas del servicio pueden coincidir incluso al activar WAL.
    static MIGRACION: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guardia = MIGRACION.lock().unwrap_or_else(|e| e.into_inner());
    if version(c)? >= 1 {
        return Ok(());
    }
    c.execute_batch("PRAGMA journal_mode=WAL;")?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    if version(&tx)? >= 1 {
        return tx.commit();
    }
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS carpetas(
           cuenta TEXT NOT NULL, nombre TEXT NOT NULL, delimitador TEXT NOT NULL DEFAULT '/',
           flags TEXT NOT NULL DEFAULT '', uidvalidez INTEGER, ultima INTEGER, total INTEGER NOT NULL DEFAULT 0,
           PRIMARY KEY(cuenta, nombre));
         CREATE TABLE IF NOT EXISTS mensajes(
           cuenta TEXT NOT NULL, carpeta TEXT NOT NULL, uid INTEGER NOT NULL,
           asunto TEXT NOT NULL DEFAULT '', de TEXT NOT NULL DEFAULT '', para TEXT NOT NULL DEFAULT '',
           cc TEXT NOT NULL DEFAULT '', fecha INTEGER NOT NULL DEFAULT 0, tamano INTEGER NOT NULL DEFAULT 0,
           flags TEXT NOT NULL DEFAULT '', extracto TEXT NOT NULL DEFAULT '', adjuntos INTEGER NOT NULL DEFAULT 0,
           bajado INTEGER NOT NULL DEFAULT 0, crudo BLOB,
           PRIMARY KEY(cuenta, carpeta, uid));
         CREATE INDEX IF NOT EXISTS mensajes_orden ON mensajes(cuenta, carpeta, fecha DESC);
         CREATE INDEX IF NOT EXISTS mensajes_sin_leer ON mensajes(cuenta, carpeta)
           WHERE flags NOT LIKE '%\\Seen%';
         CREATE TABLE IF NOT EXISTS adjuntos(
           cuenta TEXT NOT NULL, carpeta TEXT NOT NULL, uid INTEGER NOT NULL, indice INTEGER NOT NULL,
           nombre TEXT NOT NULL DEFAULT '', tipo TEXT NOT NULL DEFAULT 'application/octet-stream',
           tamano INTEGER NOT NULL DEFAULT 0, archivo TEXT NOT NULL DEFAULT '',
           PRIMARY KEY(cuenta, carpeta, uid, indice));
         CREATE TABLE IF NOT EXISTS borradores(
           id TEXT PRIMARY KEY, cuenta TEXT NOT NULL, para TEXT NOT NULL DEFAULT '', cc TEXT NOT NULL DEFAULT '',
           cco TEXT NOT NULL DEFAULT '', asunto TEXT NOT NULL DEFAULT '', texto TEXT NOT NULL DEFAULT '',
           en_respuesta_a TEXT NOT NULL DEFAULT '', referencias TEXT NOT NULL DEFAULT '',
           actualizado INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS salida(
           id TEXT PRIMARY KEY, cuenta TEXT NOT NULL, para TEXT NOT NULL DEFAULT '', cc TEXT NOT NULL DEFAULT '',
           cco TEXT NOT NULL DEFAULT '', asunto TEXT NOT NULL DEFAULT '', texto TEXT NOT NULL DEFAULT '',
           adjuntos TEXT NOT NULL DEFAULT '[]', estado TEXT NOT NULL DEFAULT 'pendiente',
           error TEXT NOT NULL DEFAULT '', creado INTEGER NOT NULL DEFAULT 0, actualizado INTEGER NOT NULL DEFAULT 0,
           datos TEXT NOT NULL DEFAULT '{}', intentos INTEGER NOT NULL DEFAULT 0, proximo INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE IF NOT EXISTS pendientes(
           id INTEGER PRIMARY KEY AUTOINCREMENT, cuenta TEXT NOT NULL, carpeta TEXT NOT NULL, uid INTEGER NOT NULL,
           uidvalidez INTEGER, clase TEXT NOT NULL, datos TEXT NOT NULL DEFAULT '',
           error TEXT NOT NULL DEFAULT '', creado INTEGER NOT NULL DEFAULT 0,
           UNIQUE(cuenta, carpeta, uid, clase));
         CREATE TABLE IF NOT EXISTS contactos(
           id TEXT PRIMARY KEY, nombre TEXT NOT NULL DEFAULT '', email TEXT NOT NULL,
           telefono TEXT NOT NULL DEFAULT '', notas TEXT NOT NULL DEFAULT '',
           cuenta TEXT NOT NULL DEFAULT '', creado INTEGER NOT NULL DEFAULT 0,
           actualizado INTEGER NOT NULL DEFAULT 0);
         CREATE UNIQUE INDEX IF NOT EXISTS contactos_email ON contactos(email COLLATE NOCASE);
         CREATE TABLE IF NOT EXISTS filtros(
           id TEXT PRIMARY KEY, nombre TEXT NOT NULL, cuenta TEXT NOT NULL DEFAULT '',
           campo TEXT NOT NULL, condicion TEXT NOT NULL, valor TEXT NOT NULL,
           accion TEXT NOT NULL, destino TEXT NOT NULL DEFAULT '',
           activo INTEGER NOT NULL DEFAULT 1, orden INTEGER NOT NULL DEFAULT 0,
           creado INTEGER NOT NULL DEFAULT 0, aciertos INTEGER NOT NULL DEFAULT 0,
           ultimo INTEGER NOT NULL DEFAULT 0);",
    )?;
    // Las cachés anteriores pueden tener solo parte de las columnas de reintentos.
    for (nombre, definicion) in [
        ("datos", "TEXT NOT NULL DEFAULT '{}'"),
        ("intentos", "INTEGER NOT NULL DEFAULT 0"),
        ("proximo", "INTEGER NOT NULL DEFAULT 0"),
    ] {
        let existe: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('salida') WHERE name=?1 COLLATE NOCASE)",
            [nombre],
            |f| f.get(0),
        )?;
        if !existe {
            tx.execute(
                &format!("ALTER TABLE salida ADD COLUMN {nombre} {definicion}"),
                [],
            )?;
        }
    }
    tx.pragma_update(None, "user_version", 1)?;
    tx.commit()
}

fn ahora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

mod salida;
pub use salida::*;
mod pendientes;
pub use pendientes::*;

// ------------------------------------------------------------------ Carpetas

pub fn guardar_carpetas(cuenta: &str, lista: &[(String, String, String)]) -> Result<(), String> {
    let mut c = abrir_para_escribir(0)?;
    let tx = c.transaction().map_err(|e| e.to_string())?;
    for (nombre, delimitador, flags) in lista {
        tx.execute(
            "INSERT INTO carpetas(cuenta, nombre, delimitador, flags) VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(cuenta, nombre) DO UPDATE SET delimitador=excluded.delimitador, flags=excluded.flags",
            params![cuenta, nombre, delimitador, flags],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

pub fn carpetas(cuenta: &str) -> Vec<Value> {
    let Ok(c) = abrir() else { return Vec::new() };
    let mut s = match c.prepare(
        "SELECT c.nombre, c.delimitador, c.flags, c.uidvalidez, c.ultima, c.total,
                (SELECT COUNT(*) FROM mensajes m WHERE m.cuenta=c.cuenta AND m.carpeta=c.nombre
                   AND m.flags NOT LIKE '%\\Seen%')
           FROM carpetas c WHERE c.cuenta=?1 ORDER BY c.nombre COLLATE NOCASE",
    ) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let filas = s.query_map(params![cuenta], |f| {
        Ok(json!({
            "nombre": f.get::<_, String>(0)?,
            "delimitador": f.get::<_, String>(1)?,
            "flags": f.get::<_, String>(2)?,
            "uidvalidez": f.get::<_, Option<i64>>(3)?,
            "ultima": f.get::<_, Option<i64>>(4)?,
            "total": f.get::<_, i64>(5)?,
            "sin_leer": f.get::<_, i64>(6)?,
        }))
    });
    filas
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

pub fn uidvalidez(cuenta: &str, carpeta: &str) -> Option<i64> {
    abrir()
        .ok()?
        .query_row(
            "SELECT uidvalidez FROM carpetas WHERE cuenta=?1 AND nombre=?2",
            params![cuenta, carpeta],
            |f| f.get::<_, Option<i64>>(0),
        )
        .ok()
        .flatten()
}

pub fn fijar_uidvalidez(cuenta: &str, carpeta: &str, valor: i64) -> Result<(), String> {
    abrir_para_escribir(0)?
        .execute(
            "UPDATE carpetas SET uidvalidez=?3 WHERE cuenta=?1 AND nombre=?2",
            params![cuenta, carpeta, valor],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn vaciar_carpeta(cuenta: &str, carpeta: &str) -> Result<(), String> {
    let c = abrir()?;
    c.execute(
        "DELETE FROM mensajes WHERE cuenta=?1 AND carpeta=?2",
        params![cuenta, carpeta],
    )
    .map_err(|e| e.to_string())?;
    c.execute(
        "DELETE FROM adjuntos WHERE cuenta=?1 AND carpeta=?2",
        params![cuenta, carpeta],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn marcar_sincronizada(cuenta: &str, carpeta: &str, total: i64) -> Result<(), String> {
    abrir_para_escribir(0)?
        .execute(
            "UPDATE carpetas SET ultima=?3, total=?4 WHERE cuenta=?1 AND nombre=?2",
            params![cuenta, carpeta, ahora(), total],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn uids_conocidos(cuenta: &str, carpeta: &str) -> HashSet<i64> {
    let Ok(c) = abrir() else {
        return HashSet::new();
    };
    let Ok(mut s) = c.prepare("SELECT uid FROM mensajes WHERE cuenta=?1 AND carpeta=?2") else {
        return HashSet::new();
    };
    let Ok(filas) = s.query_map(params![cuenta, carpeta], |f| f.get::<_, i64>(0)) else {
        return HashSet::new();
    };
    filas.filter_map(|x| x.ok()).collect()
}

// ------------------------------------------------------------------ Mensajes

/// Cabecera tal como llega de IMAP (ya decodificada).
pub struct Cabecera {
    pub uid: i64,
    pub asunto: String,
    pub de: String,
    pub para: String,
    pub cc: String,
    pub fecha: i64,
    pub tamano: i64,
    pub flags: String,
    pub extracto: String,
}

pub fn guardar_cabeceras(cuenta: &str, carpeta: &str, lista: &[Cabecera]) -> Result<(), String> {
    let bytes: u64 = lista
        .iter()
        .map(|c| {
            c.asunto.len() as u64
                + c.de.len() as u64
                + c.para.len() as u64
                + c.extracto.len() as u64
                + 128
        })
        .sum();
    let mut c = abrir_para_escribir(bytes)?;
    let tx = c.transaction().map_err(|e| e.to_string())?;
    for m in lista {
        tx.execute(
            "INSERT INTO mensajes(cuenta, carpeta, uid, asunto, de, para, cc, fecha, tamano, flags, extracto)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(cuenta, carpeta, uid) DO UPDATE SET
               asunto=excluded.asunto, de=excluded.de, para=excluded.para, cc=excluded.cc,
               fecha=excluded.fecha, tamano=excluded.tamano, flags=excluded.flags,
               extracto=CASE WHEN excluded.extracto<>'' THEN excluded.extracto ELSE mensajes.extracto END",
            params![cuenta, carpeta, m.uid, m.asunto, m.de, m.para, m.cc, m.fecha, m.tamano, m.flags, m.extracto],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}

pub fn mensajes(
    cuenta: &str,
    carpeta: &str,
    limite: usize,
    desde: Option<i64>,
    q: &str,
) -> Vec<Value> {
    let Ok(c) = abrir() else { return Vec::new() };
    let limite = limite.clamp(1, 500) as i64;
    let patron = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
    let sql = "SELECT uid, asunto, de, para, cc, fecha, tamano, flags, extracto, adjuntos, bajado
               FROM mensajes WHERE cuenta=?1 AND carpeta=?2
                 AND (?3 IS NULL OR fecha < ?3)
                 AND (?4='' OR asunto LIKE ?5 ESCAPE '\\' OR de LIKE ?5 ESCAPE '\\' OR extracto LIKE ?5 ESCAPE '\\')
               ORDER BY fecha DESC, uid DESC LIMIT ?6";
    let Ok(mut s) = c.prepare(sql) else {
        return Vec::new();
    };
    let filas = s.query_map(params![cuenta, carpeta, desde, q, patron, limite], |f| {
        Ok(json!({
            "uid": f.get::<_, i64>(0)?, "asunto": f.get::<_, String>(1)?, "de": f.get::<_, String>(2)?,
            "para": f.get::<_, String>(3)?, "cc": f.get::<_, String>(4)?, "fecha": f.get::<_, i64>(5)?,
            "tamano": f.get::<_, i64>(6)?, "flags": f.get::<_, String>(7)?,
            "extracto": f.get::<_, String>(8)?, "adjuntos": f.get::<_, i64>(9)? != 0,
            "bajado": f.get::<_, i64>(10)? != 0,
        }))
    });
    filas
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

/// Bandeja unificada: solo las bandejas de entrada de cada cuenta, ordenadas por fecha. La carpeta y la
/// cuenta viajan con cada fila para que la lectura, la respuesta y las marcas usen la identidad correcta.
pub fn mensajes_unificados(limite: usize, desde: Option<i64>, q: &str) -> Vec<Value> {
    let Ok(c) = abrir() else { return Vec::new() };
    let limite = limite.clamp(1, 500) as i64;
    let patron = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
    let sql = "SELECT m.cuenta, m.carpeta, m.uid, m.asunto, m.de, m.para, m.cc, m.fecha, m.tamano,
                      m.flags, m.extracto, m.adjuntos, m.bajado
               FROM mensajes m
               WHERE (?1 IS NULL OR m.fecha < ?1)
                 AND (?2='' OR m.asunto LIKE ?3 ESCAPE '\\' OR m.de LIKE ?3 ESCAPE '\\' OR m.extracto LIKE ?3 ESCAPE '\\')
                 AND m.carpeta IN (
                       SELECT c.nombre FROM carpetas c WHERE c.cuenta=m.cuenta
                         AND (c.flags LIKE '%\\Inbox%' OR c.nombre='INBOX'))
               ORDER BY m.fecha DESC, m.uid DESC LIMIT ?4";
    let Ok(mut s) = c.prepare(sql) else {
        return Vec::new();
    };
    let filas = s.query_map(params![desde, q, patron, limite], |f| {
        Ok(json!({
            "cuenta": f.get::<_, String>(0)?, "carpeta": f.get::<_, String>(1)?,
            "uid": f.get::<_, i64>(2)?, "asunto": f.get::<_, String>(3)?, "de": f.get::<_, String>(4)?,
            "para": f.get::<_, String>(5)?, "cc": f.get::<_, String>(6)?, "fecha": f.get::<_, i64>(7)?,
            "tamano": f.get::<_, i64>(8)?, "flags": f.get::<_, String>(9)?,
            "extracto": f.get::<_, String>(10)?, "adjuntos": f.get::<_, i64>(11)? != 0,
            "bajado": f.get::<_, i64>(12)? != 0,
        }))
    });
    filas
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

pub struct Fila {
    pub fecha: i64,
    pub flags: String,
    pub bajado: bool,
}

pub fn mensaje(cuenta: &str, carpeta: &str, uid: i64) -> Option<Fila> {
    abrir()
        .ok()?
        .query_row(
            "SELECT fecha, flags, bajado
         FROM mensajes WHERE cuenta=?1 AND carpeta=?2 AND uid=?3",
            params![cuenta, carpeta, uid],
            |f| {
                Ok(Fila {
                    fecha: f.get(0)?,
                    flags: f.get(1)?,
                    bajado: f.get::<_, i64>(2)? != 0,
                })
            },
        )
        .optional()
        .ok()
        .flatten()
}

pub fn crudo(cuenta: &str, carpeta: &str, uid: i64) -> Option<Vec<u8>> {
    abrir()
        .ok()?
        .query_row(
            "SELECT crudo FROM mensajes WHERE cuenta=?1 AND carpeta=?2 AND uid=?3",
            params![cuenta, carpeta, uid],
            |f| f.get::<_, Option<Vec<u8>>>(0),
        )
        .optional()
        .ok()
        .flatten()
        .flatten()
}

/// Publica el contenido completo antes de que otro mensaje pueda reutilizarlo.
fn guardar_adjunto(destino: &Path, datos: &[u8]) -> io::Result<()> {
    let completo = || {
        fs::symlink_metadata(destino).is_ok_and(|m| m.is_file() && m.len() == datos.len() as u64)
    };
    if completo() {
        return Ok(());
    }
    let carpeta = destino.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "el adjunto no tiene carpeta")
    })?;
    let mut temporal = tempfile::NamedTempFile::new_in(carpeta)?;
    temporal.write_all(datos)?;
    temporal.as_file().sync_all()?;
    match temporal.persist_noclobber(destino) {
        Ok(_) => Ok(()),
        Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists && completo() => Ok(()),
        Err(e) => Err(e.error),
    }
}

/// Guarda el cuerpo ya interpretado y, si vienen, los adjuntos en disco. Devuelve cuántos se guardaron.
pub fn guardar_cuerpo(
    cuenta: &str,
    carpeta: &str,
    uid: i64,
    crudo: &[u8],
    adjuntos: &[(String, String, Vec<u8>)],
    extracto: &str,
    flags: &str,
) -> Result<usize, String> {
    let dir = config::dir_datos();
    let mut total = 0;
    let mut nuevos = HashSet::new();
    let mut en_disco = crudo.len() as u64;
    let destinos: Vec<_> = adjuntos
        .iter()
        .map(|(_, _, datos)| {
            if datos.is_empty()
                || datos.len() > 20 * 1024 * 1024
                || total + datos.len() > 60 * 1024 * 1024
            {
                return None;
            }
            total += datos.len();
            let hash = openssl::sha::sha256(datos);
            let nombre: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
            let destino = dir.join("adjuntos").join(nombre);
            if nuevos.insert(hash) && !destino.is_file() {
                en_disco += datos.len() as u64;
            }
            Some(destino)
        })
        .collect();
    comprobar(&dir, en_disco)?;
    let mut c = abrir()?;
    let tx = c.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "UPDATE mensajes SET crudo=?4, bajado=1, adjuntos=?5,
           extracto=CASE WHEN extracto='' THEN ?6 ELSE extracto END, flags=?7
         WHERE cuenta=?1 AND carpeta=?2 AND uid=?3",
        params![
            cuenta,
            carpeta,
            uid,
            crudo,
            if adjuntos.is_empty() { 0 } else { 1 },
            extracto,
            flags
        ],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM adjuntos WHERE cuenta=?1 AND carpeta=?2 AND uid=?3",
        params![cuenta, carpeta, uid],
    )
    .map_err(|e| e.to_string())?;
    let mut guardados = 0;
    for (i, ((nombre, tipo, datos), destino)) in adjuntos.iter().zip(destinos).enumerate() {
        let archivo = match destino {
            Some(ruta) if guardar_adjunto(&ruta, datos).is_ok() => {
                guardados += 1;
                ruta.to_string_lossy().into_owned()
            }
            _ => String::new(),
        };
        tx.execute(
            "INSERT INTO adjuntos(cuenta, carpeta, uid, indice, nombre, tipo, tamano, archivo) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![cuenta, carpeta, uid, i as i64, nombre, tipo, datos.len() as i64, archivo],
        ).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(guardados)
}

pub fn adjuntos(cuenta: &str, carpeta: &str, uid: i64) -> Vec<Value> {
    let Ok(c) = abrir() else { return Vec::new() };
    let Ok(mut s) = c.prepare("SELECT indice, nombre, tipo, tamano FROM adjuntos WHERE cuenta=?1 AND carpeta=?2 AND uid=?3 ORDER BY indice") else { return Vec::new() };
    let filas = s.query_map(params![cuenta, carpeta, uid], |f| {
        Ok(json!({ "indice": f.get::<_, i64>(0)?, "nombre": f.get::<_, String>(1)?, "tipo": f.get::<_, String>(2)?, "tamano": f.get::<_, i64>(3)? }))
    });
    filas
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

pub fn adjunto_archivo(
    cuenta: &str,
    carpeta: &str,
    uid: i64,
    indice: i64,
) -> Option<(String, String, Vec<u8>)> {
    let (nombre, tipo, archivo) = abrir().ok()?.query_row(
        "SELECT nombre, tipo, archivo FROM adjuntos WHERE cuenta=?1 AND carpeta=?2 AND uid=?3 AND indice=?4",
        params![cuenta, carpeta, uid, indice],
        |f| Ok((f.get::<_, String>(0)?, f.get::<_, String>(1)?, f.get::<_, String>(2)?)),
    ).optional().ok().flatten()?;
    let datos = fs::read(&archivo).ok()?;
    Some((nombre, tipo, datos))
}

pub fn fijar_flags(cuenta: &str, carpeta: &str, uid: i64, flags: &str) -> Result<(), String> {
    abrir_para_escribir(0)?
        .execute(
            "UPDATE mensajes SET flags=?4 WHERE cuenta=?1 AND carpeta=?2 AND uid=?3",
            params![cuenta, carpeta, uid, flags],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn mover_local(cuenta: &str, origen: &str, uid: i64, destino: &str) -> Result<(), String> {
    abrir_para_escribir(0)?
        .execute(
            "UPDATE mensajes SET carpeta=?4 WHERE cuenta=?1 AND carpeta=?2 AND uid=?3",
            params![cuenta, origen, uid, destino],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn sin_leer(cuenta: &str) -> i64 {
    abrir()
        .ok()
        .and_then(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM mensajes WHERE cuenta=?1 AND flags NOT LIKE '%\\Seen%'",
                params![cuenta],
                |f| f.get::<_, i64>(0),
            )
            .ok()
        })
        .unwrap_or(0)
}

/// Total de todas las cuentas: el contador de la barra no debe depender de cuál esté abierta.
pub fn sin_leer_total() -> i64 {
    abrir()
        .ok()
        .and_then(|c| {
            c.query_row(
                "SELECT COUNT(*) FROM mensajes WHERE flags NOT LIKE '%\\Seen%'",
                [],
                |f| f.get::<_, i64>(0),
            )
            .ok()
        })
        .unwrap_or(0)
}

/// UIDs del archivo local son negativos para no confundirse con los UIDs que asigna un servidor IMAP.
pub fn siguiente_uid_local(cuenta: &str, carpeta: &str) -> i64 {
    abrir()
        .ok()
        .and_then(|c| {
            c.query_row(
                "SELECT COALESCE(MIN(uid), 0) - 1 FROM mensajes WHERE cuenta=?1 AND carpeta=?2",
                params![cuenta, carpeta],
                |f| f.get::<_, i64>(0),
            )
            .ok()
        })
        .unwrap_or(-1)
}

/// El archivo local no existe en el servidor: se registra aparte para que la sincronización no lo toque.
pub fn guardar_carpeta_local(cuenta: &str, nombre: &str) -> Result<(), String> {
    abrir_para_escribir(0)?.execute(
        "INSERT INTO carpetas(cuenta, nombre, delimitador, flags) VALUES(?1, ?2, '/', '\\Local')
         ON CONFLICT(cuenta, nombre) DO NOTHING",
        params![cuenta, nombre],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

/// Ejecuta `f` con una base y una configuración aisladas. El estado se inyecta por hilo: las
/// pruebas no cambian el entorno del proceso ni necesitan serializarse.
#[cfg(test)]
pub(crate) fn con_base_temporal<T>(f: impl FnOnce() -> T) -> T {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SIGUIENTE: AtomicU64 = AtomicU64::new(0);
    let id = SIGUIENTE.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("solh-correo-prueba-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let resultado = crate::entorno::con_vars(
        [
            ("XDG_DATA_HOME", dir.clone()),
            ("XDG_CONFIG_HOME", dir.clone()),
        ],
        f,
    );
    let _ = fs::remove_dir_all(&dir);
    resultado
}

#[cfg(test)]
mod pruebas;
