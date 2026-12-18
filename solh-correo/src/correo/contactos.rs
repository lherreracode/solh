//! Libreta de contactos local. Es global al equipo (no por cuenta) para que el autocompletado sirva al
//! redactar desde cualquier identidad. Se consulta bajo demanda: nada se precarga en el arranque.

use crate::correo::{almacen, config};
use rusqlite::params;
use serde_json::{json, Value};

const MAX_CONTACTOS: i64 = 5_000;

fn ahora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn id_nuevo() -> String {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    format!(
        "t{}",
        b.iter().map(|x| format!("{:02x}", x)).collect::<String>()
    )
}

/// Divide un encabezado «Nombre <correo>» sin interpretar nada del contenido como instrucciones.
fn partir(valor: &str) -> (String, String) {
    let s = valor.trim();
    if let Some(i) = s.rfind('<') {
        if let Some(j) = s[i..].find('>') {
            let email = s[i + 1..i + j].trim().to_string();
            let nombre = s[..i].trim().trim_matches('"').trim().to_string();
            return (nombre, email);
        }
    }
    (String::new(), s.to_string())
}

fn fila(v: &Value) -> Value {
    json!({
        "id": v["id"].as_str().unwrap_or(""),
        "nombre": v["nombre"].as_str().unwrap_or(""),
        "email": v["email"].as_str().unwrap_or(""),
        "telefono": v["telefono"].as_str().unwrap_or(""),
        "notas": v["notas"].as_str().unwrap_or(""),
        "cuenta": v["cuenta"].as_str().unwrap_or(""),
        "creado": v["creado"].as_i64().unwrap_or(0),
        "actualizado": v["actualizado"].as_i64().unwrap_or(0),
    })
}

pub fn listar(q: &str, limite: usize) -> Vec<Value> {
    let Ok(c) = almacen::abrir() else {
        return Vec::new();
    };
    // El patrón se busca con LIKE y se entrecomilla para que '%' y '_' sean literales.
    let patron = format!(
        "%{}%",
        q.trim()
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    );
    let Ok(mut s) = c.prepare(
        "SELECT id, nombre, email, telefono, notas, cuenta, creado, actualizado FROM contactos
         WHERE ?1 = '' OR nombre LIKE ?2 ESCAPE '\\' OR email LIKE ?2 ESCAPE '\\'
         ORDER BY nombre COLLATE NOCASE, email COLLATE NOCASE LIMIT ?3",
    ) else {
        return Vec::new();
    };
    let filas = s.query_map(params![q.trim(), patron, limite as i64], |f| {
        Ok(json!({
            "id": f.get::<_, String>(0)?, "nombre": f.get::<_, String>(1)?,
            "email": f.get::<_, String>(2)?, "telefono": f.get::<_, String>(3)?,
            "notas": f.get::<_, String>(4)?, "cuenta": f.get::<_, String>(5)?,
            "creado": f.get::<_, i64>(6)?, "actualizado": f.get::<_, i64>(7)?,
        }))
    });
    filas
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

pub fn buscar_email(email: &str) -> Option<Value> {
    let c = almacen::abrir().ok()?;
    c.query_row(
        "SELECT id, nombre, email, telefono, notas, cuenta, creado, actualizado
         FROM contactos WHERE email = ?1 COLLATE NOCASE",
        params![email.trim()],
        |f| {
            Ok(json!({
                "id": f.get::<_, String>(0)?, "nombre": f.get::<_, String>(1)?,
                "email": f.get::<_, String>(2)?, "telefono": f.get::<_, String>(3)?,
                "notas": f.get::<_, String>(4)?, "cuenta": f.get::<_, String>(5)?,
                "creado": f.get::<_, i64>(6)?, "actualizado": f.get::<_, i64>(7)?,
            }))
        },
    )
    .ok()
}

/// Crea o actualiza un contacto. El correo es la clave: guardar dos veces el mismo remitente no duplica
/// la libreta, algo importante al guardar contactos desde mensajes recibidos.
pub fn guardar(v: &Value) -> Result<Value, String> {
    let email = v["email"].as_str().unwrap_or("").trim().to_string();
    if !config::email_valido(&email) {
        return Err("Escribe una dirección de correo válida.".into());
    }
    let c = almacen::abrir()?;
    let existente = buscar_email(&email);
    let id = v["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            existente
                .as_ref()
                .and_then(|x| x["id"].as_str().map(str::to_string))
        })
        .unwrap_or_else(id_nuevo);
    if existente.is_none() {
        let total: i64 = c
            .query_row("SELECT COUNT(*) FROM contactos", [], |f| f.get(0))
            .unwrap_or(0);
        if total >= MAX_CONTACTOS {
            return Err(format!(
                "La libreta está llena ({} contactos).",
                MAX_CONTACTOS
            ));
        }
    }
    let ahora = ahora();
    let creado = existente
        .as_ref()
        .and_then(|x| x["creado"].as_i64())
        .unwrap_or(ahora);
    let nombre: String = v["nombre"]
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .take(120)
        .collect();
    let telefono: String = v["telefono"]
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .take(60)
        .collect();
    let notas: String = v["notas"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(2000)
        .collect();
    let cuenta: String = v["cuenta"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(80)
        .collect();
    c.execute(
        "INSERT INTO contactos(id, nombre, email, telefono, notas, cuenta, creado, actualizado)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(email COLLATE NOCASE) DO UPDATE SET
           nombre=excluded.nombre, telefono=excluded.telefono, notas=excluded.notas,
           cuenta=excluded.cuenta, actualizado=excluded.actualizado",
        params![id, nombre, email, telefono, notas, cuenta, creado, ahora],
    )
    .map_err(|e| format!("No se pudo guardar el contacto: {}", e))?;
    Ok(fila(&json!({
        "id": id, "nombre": nombre, "email": email, "telefono": telefono,
        "notas": notas, "cuenta": cuenta, "creado": creado, "actualizado": ahora,
    })))
}

pub fn borrar(id: &str) -> Result<(), String> {
    almacen::abrir()?
        .execute("DELETE FROM contactos WHERE id=?1", params![id])
        .map_err(|e| format!("No se pudo borrar el contacto: {}", e))?;
    Ok(())
}

/// Guarda al remitente de un mensaje ya abierto, reutilizando el contacto si el correo ya estaba.
pub fn desde_remitente(de: &str, cuenta: &str) -> Result<Value, String> {
    let (nombre, email) = partir(de);
    if email.is_empty() {
        return Err("Ese mensaje no tiene un remitente con dirección.".into());
    }
    if let Some(contacto) = buscar_email(&email) {
        return Ok(contacto);
    }
    guardar(&json!({ "nombre": nombre, "email": email, "cuenta": cuenta }))
}

