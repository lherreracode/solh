//! Reglas de clasificación local. Se evalúan cuando llegan cabeceras nuevas y, a petición, sobre la caché.
//! Solo marcan leído/estrella o mueven: no ofrecemos borrar automáticamente sin confirmación.
//! Los cambios se aplican en local y se anotan como pendientes con su UIDVALIDITY, igual que una acción
//! del usuario, para que la reconexión los envíe sin duplicar copias.

use crate::correo::almacen;
use rusqlite::params;
use serde_json::{json, Value};

const MAX_REGLAS: i64 = 200;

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
        "f{}",
        b.iter().map(|x| format!("{:02x}", x)).collect::<String>()
    )
}

fn campo_valor(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}

fn fila(v: &Value) -> Value {
    json!({
        "id": v["id"].as_str().unwrap_or(""),
        "nombre": v["nombre"].as_str().unwrap_or(""),
        "cuenta": v["cuenta"].as_str().unwrap_or(""),
        "campo": v["campo"].as_str().unwrap_or(""),
        "condicion": v["condicion"].as_str().unwrap_or(""),
        "valor": v["valor"].as_str().unwrap_or(""),
        "accion": v["accion"].as_str().unwrap_or(""),
        "destino": v["destino"].as_str().unwrap_or(""),
        "activo": v["activo"].as_i64().unwrap_or(0) != 0,
        "orden": v["orden"].as_i64().unwrap_or(0),
        "creado": v["creado"].as_i64().unwrap_or(0),
        "aciertos": v["aciertos"].as_i64().unwrap_or(0),
        "ultimo": v["ultimo"].as_i64().unwrap_or(0),
    })
}

fn desde_fila(f: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": f.get::<_, String>(0)?, "nombre": f.get::<_, String>(1)?,
        "cuenta": f.get::<_, String>(2)?, "campo": f.get::<_, String>(3)?,
        "condicion": f.get::<_, String>(4)?, "valor": f.get::<_, String>(5)?,
        "accion": f.get::<_, String>(6)?, "destino": f.get::<_, String>(7)?,
        "activo": f.get::<_, i64>(8)?, "orden": f.get::<_, i64>(9)?,
        "creado": f.get::<_, i64>(10)?, "aciertos": f.get::<_, i64>(11)?,
        "ultimo": f.get::<_, i64>(12)?,
    }))
}

const COLUMNAS: &str = "id, nombre, cuenta, campo, condicion, valor, accion, destino, activo, orden, creado, aciertos, ultimo";

/// `cuenta` vacío o None devuelve todas; si no, solo las de esa cuenta y las globales.
pub fn listar(cuenta: Option<&str>) -> Vec<Value> {
    let Ok(c) = almacen::abrir() else {
        return Vec::new();
    };
    let sql = format!(
        "SELECT {COLUMNAS} FROM filtros WHERE ?1 = '' OR cuenta = '' OR cuenta = ?1
         ORDER BY orden, creado, id LIMIT 200"
    );
    let Ok(mut s) = c.prepare(&sql) else {
        return Vec::new();
    };
    s.query_map(params![cuenta.unwrap_or("")], desde_fila)
        .map(|r| r.filter_map(|x| x.ok()).map(|v| fila(&v)).collect())
        .unwrap_or_default()
}

fn validar(v: &Value) -> Result<(), String> {
    if campo_valor(v, "nombre").is_empty() {
        return Err("Ponle un nombre a la regla.".into());
    }
    if !["de", "para", "asunto"].contains(&campo_valor(v, "campo").as_str()) {
        return Err("Campo desconocido: usa De, Para o Asunto.".into());
    }
    if !["contiene", "no_contiene", "empieza", "es"].contains(&campo_valor(v, "condicion").as_str())
    {
        return Err("Condición desconocida.".into());
    }
    if campo_valor(v, "valor").is_empty() {
        return Err("Escribe el texto a buscar.".into());
    }
    if !["leido", "estrella", "mover"].contains(&campo_valor(v, "accion").as_str()) {
        return Err("Acción desconocida.".into());
    }
    if campo_valor(v, "accion") == "mover" && campo_valor(v, "destino").is_empty() {
        return Err("Elige la carpeta de destino de la regla.".into());
    }
    Ok(())
}

pub fn guardar(v: &Value) -> Result<Value, String> {
    validar(v)?;
    let c = almacen::abrir()?;
    let id = campo_valor(v, "id");
    let id = if id.is_empty() { id_nuevo() } else { id };
    let existe: bool = c
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM filtros WHERE id=?1)",
            params![id],
            |f| f.get(0),
        )
        .unwrap_or(false);
    if !existe {
        let total: i64 = c
            .query_row("SELECT COUNT(*) FROM filtros", [], |f| f.get(0))
            .unwrap_or(0);
        if total >= MAX_REGLAS {
            return Err(format!("Se alcanzó el límite de {} reglas.", MAX_REGLAS));
        }
    }
    let nombre: String = campo_valor(v, "nombre").chars().take(80).collect();
    let cuenta: String = campo_valor(v, "cuenta").chars().take(80).collect();
    let campo = campo_valor(v, "campo");
    let condicion = campo_valor(v, "condicion");
    let valor: String = campo_valor(v, "valor").chars().take(300).collect();
    let accion = campo_valor(v, "accion");
    let destino: String = campo_valor(v, "destino").chars().take(200).collect();
    let activo = if v["activo"].as_bool().unwrap_or(true) {
        1
    } else {
        0
    };
    let orden = v["orden"].as_i64().unwrap_or(0).clamp(-1000, 1000);
    let creado = v["creado"].as_i64().unwrap_or_else(ahora);
    c.execute(
        "INSERT INTO filtros(id, nombre, cuenta, campo, condicion, valor, accion, destino, activo, orden, creado)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT(id) DO UPDATE SET nombre=excluded.nombre, cuenta=excluded.cuenta, campo=excluded.campo,
           condicion=excluded.condicion, valor=excluded.valor, accion=excluded.accion,
           destino=excluded.destino, activo=excluded.activo, orden=excluded.orden",
        params![id, nombre, cuenta, campo, condicion, valor, accion, destino, activo, orden, creado],
    ).map_err(|e| format!("No se pudo guardar la regla: {}", e))?;
    Ok(fila(&json!({
        "id": id, "nombre": nombre, "cuenta": cuenta, "campo": campo, "condicion": condicion,
        "valor": valor, "accion": accion, "destino": destino, "activo": activo, "orden": orden,
        "creado": creado, "aciertos": 0, "ultimo": 0,
    })))
}

pub fn activar(id: &str, activo: bool) -> Result<(), String> {
    almacen::abrir()?
        .execute(
            "UPDATE filtros SET activo=?2 WHERE id=?1",
            params![id, if activo { 1 } else { 0 }],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn borrar(id: &str) -> Result<(), String> {
    almacen::abrir()?
        .execute("DELETE FROM filtros WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

struct CoincidenciaPreparada {
    valor: String,
    campo: usize,
}

fn preparar_coincidencia(regla: &Value) -> Option<CoincidenciaPreparada> {
    let campo = match regla["campo"].as_str().unwrap_or("") {
        "de" => 0,
        "para" => 1,
        "asunto" => 2,
        _ => return None,
    };
    Some(CoincidenciaPreparada {
        valor: regla["valor"].as_str().unwrap_or("").to_lowercase(),
        campo,
    })
}

fn coincide_preparada(
    regla: &Value,
    preparada: &CoincidenciaPreparada,
    campos: [&str; 3],
    minusculas: &mut [Option<String>; 3],
) -> bool {
    let campo =
        minusculas[preparada.campo].get_or_insert_with(|| campos[preparada.campo].to_lowercase());
    match regla["condicion"].as_str().unwrap_or("") {
        "contiene" => campo.contains(&preparada.valor),
        "no_contiene" => !campo.contains(&preparada.valor),
        "empieza" => campo.starts_with(&preparada.valor),
        "es" => campo.trim() == preparada.valor,
        _ => false,
    }
}

fn ajustar_flag(flags: &str, flag: &str) -> String {
    let mut partes: Vec<&str> = flags.split_whitespace().filter(|f| *f != flag).collect();
    partes.push(flag);
    partes.join(" ")
}

/// Aplica una regla a un mensaje ya guardado. No habla con IMAP: deja la operación pendiente para la
/// sincronización, que ya tiene una conexión abierta y sabrá descartarla si cambia el UIDVALIDITY.
fn ejecutar(
    c: &rusqlite::Connection,
    regla: &Value,
    cuenta: &str,
    carpeta: &str,
    uid: i64,
) -> Result<(), String> {
    match regla["accion"].as_str().unwrap_or("") {
        "leido" | "estrella" => {
            let flag = if regla["accion"].as_str() == Some("leido") {
                "\\Seen"
            } else {
                "\\Flagged"
            };
            let actual = almacen::mensaje(cuenta, carpeta, uid)
                .map(|m| m.flags)
                .unwrap_or_default();
            let nuevo = ajustar_flag(&actual, flag);
            if nuevo != actual {
                almacen::fijar_flags(cuenta, carpeta, uid, &nuevo)?;
                let datos = json!({ "flag": flag, "poner": true }).to_string();
                almacen::encolar_pendiente(
                    cuenta,
                    carpeta,
                    uid,
                    almacen::uidvalidez(cuenta, carpeta),
                    "marcar",
                    &datos,
                )?;
            }
        }
        "mover" => {
            let destino = regla["destino"].as_str().unwrap_or("");
            if !destino.is_empty() && destino != carpeta {
                c.execute(
                    "INSERT INTO carpetas(cuenta, nombre, delimitador, flags) VALUES(?1, ?2, '/', '')
                     ON CONFLICT(cuenta, nombre) DO NOTHING",
                    params![cuenta, destino],
                ).map_err(|e| e.to_string())?;
                almacen::mover_local(cuenta, carpeta, uid, destino)?;
                let datos = json!({ "destino": destino }).to_string();
                almacen::encolar_pendiente(
                    cuenta,
                    carpeta,
                    uid,
                    almacen::uidvalidez(cuenta, carpeta),
                    "mover",
                    &datos,
                )?;
            }
        }
        _ => return Ok(()),
    }
    c.execute(
        "UPDATE filtros SET aciertos=aciertos+1, ultimo=?2 WHERE id=?1",
        params![regla["id"].as_str().unwrap_or(""), ahora()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Se llama justo después de guardar un lote de cabeceras nuevas. Devuelve el número de acciones y los
/// UIDs que salieron de la carpeta, para que el refresco de marcas no los vuelva a insertar aquí.
pub fn aplicar_a_lote(
    cuenta: &str,
    carpeta: &str,
    filas: &[almacen::Cabecera],
) -> (usize, Vec<i64>) {
    if filas.is_empty() {
        return (0, Vec::new());
    }
    let reglas: Vec<Value> = listar(Some(cuenta))
        .into_iter()
        .filter(|r| r["activo"].as_bool() == Some(true))
        .collect();
    if reglas.is_empty() {
        return (0, Vec::new());
    }
    let preparadas: Vec<_> = reglas.iter().map(preparar_coincidencia).collect();
    let Ok(c) = almacen::abrir() else {
        return (0, Vec::new());
    };
    let mut aplicadas = 0;
    let mut movidos = Vec::new();
    for fila in filas {
        let campos = [fila.de.as_str(), fila.para.as_str(), fila.asunto.as_str()];
        let mut minusculas = [None, None, None];
        for (regla, preparada) in reglas.iter().zip(&preparadas) {
            if preparada
                .as_ref()
                .is_some_and(|p| coincide_preparada(regla, p, campos, &mut minusculas))
                && ejecutar(&c, regla, cuenta, carpeta, fila.uid).is_ok()
            {
                aplicadas += 1;
                if regla["accion"].as_str() == Some("mover") {
                    movidos.push(fila.uid);
                }
            }
        }
    }
    (aplicadas, movidos)
}

/// Prueba en seco: devuelve mensajes de la caché que coincidirían, sin cambiar nada.
pub fn probar(v: &Value) -> Vec<Value> {
    if validar(v).is_err() {
        return Vec::new();
    }
    let Ok(c) = almacen::abrir() else {
        return Vec::new();
    };
    let Ok(mut s) = c.prepare(
        "SELECT cuenta, carpeta, uid, asunto, de, para FROM mensajes ORDER BY fecha DESC LIMIT 5000",
    ) else { return Vec::new() };
    let Ok(filas) = s.query_map([], |f| {
        Ok((
            f.get::<_, String>(0)?,
            f.get::<_, String>(1)?,
            f.get::<_, i64>(2)?,
            f.get::<_, String>(3)?,
            f.get::<_, String>(4)?,
            f.get::<_, String>(5)?,
        ))
    }) else {
        return Vec::new();
    };
    let cuenta = campo_valor(v, "cuenta");
    let Some(preparada) = preparar_coincidencia(v) else {
        return Vec::new();
    };
    filas
        .filter_map(Result::ok)
        .filter(|(c, _, _, _, _, _)| cuenta.is_empty() || cuenta == *c)
        .filter(|(_, _, _, asunto, de, para)| {
            coincide_preparada(v, &preparada, [de, para, asunto], &mut [None, None, None])
        })
        .take(50)
        .map(|(c, carpeta, uid, asunto, de, _)| {
            json!({
                "cuenta": c, "carpeta": carpeta, "uid": uid, "asunto": asunto, "de": de,
            })
        })
        .collect()
}

/// Aplica todas las reglas activas a los mensajes ya descargados. El llamador pide confirmación antes.
pub fn aplicar_a_cache(cuenta: Option<&str>) -> usize {
    let reglas: Vec<Value> = listar(cuenta)
        .into_iter()
        .filter(|r| r["activo"].as_bool() == Some(true))
        .collect();
    if reglas.is_empty() {
        return 0;
    }
    let preparadas: Vec<_> = reglas.iter().map(preparar_coincidencia).collect();
    let Ok(c) = almacen::abrir() else { return 0 };
    let Ok(mut s) = c.prepare("SELECT cuenta, carpeta, uid, asunto, de, para FROM mensajes ORDER BY fecha DESC LIMIT 10000") else { return 0 };
    let Ok(filas) = s.query_map([], |f| {
        Ok((
            f.get::<_, String>(0)?,
            f.get::<_, String>(1)?,
            f.get::<_, i64>(2)?,
            f.get::<_, String>(3)?,
            f.get::<_, String>(4)?,
            f.get::<_, String>(5)?,
        ))
    }) else {
        return 0;
    };
    // Se materializan antes de escribir: `ejecutar` abre conexiones nuevas y una consulta abierta
    // en otra conexión bloquea el cambio de journal_mode al abrirlas.
    let candidatos: Vec<(String, String, i64, String, String, String)> =
        filas.filter_map(Result::ok).collect();
    drop(s);
    let destino = cuenta.unwrap_or("");
    let mut aplicadas = 0;
    for fila in candidatos {
        if !destino.is_empty() && fila.0 != destino {
            continue;
        }
        let campos = [fila.4.as_str(), fila.5.as_str(), fila.3.as_str()];
        let mut minusculas = [None, None, None];
        for (regla, preparada) in reglas.iter().zip(&preparadas) {
            if preparada
                .as_ref()
                .is_some_and(|p| coincide_preparada(regla, p, campos, &mut minusculas))
                && ejecutar(&c, regla, &fila.0, &fila.1, fila.2).is_ok()
            {
                aplicadas += 1;
            }
        }
    }
    aplicadas
}

