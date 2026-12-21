//! Calendario local de SOLH. Guarda eventos en su propia base SQLite, sin red: un evento puede nacer
//! de un correo, pero una vez creado vive en este equipo. La interfaz pide solo el rango de fechas que
//! muestra, para no cargar miles de eventos al abrir la vista mensual.

use crate::error::{Error, Resultado};
use crate::http::Peticion;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

mod trabajos;

const MAX_EVENTOS: i64 = 10_000;

/// Carpeta de datos de SOLH (`~/.local/share/solh`). El calendario guarda su base ahí, a la par de la de Correo pero sin depender de ese programa.
fn dir_datos() -> std::path::PathBuf {
    let base = crate::entorno::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| crate::entorno::casa().map(|c| c.join(".local/share")))
        .unwrap_or_else(|| std::path::PathBuf::from(".local/share"));
    base.join("solh")
}

fn ruta() -> std::path::PathBuf {
    dir_datos().join("calendario.db")
}

fn abrir() -> Result<Connection, String> {
    if let Some(padre) = ruta().parent() {
        std::fs::create_dir_all(padre).map_err(|e| e.to_string())?;
    }
    let c =
        Connection::open(ruta()).map_err(|e| format!("No se pudo abrir el calendario: {}", e))?;
    let _ = c.busy_timeout(std::time::Duration::from_secs(5));
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;
         CREATE TABLE IF NOT EXISTS eventos(
           id TEXT PRIMARY KEY, titulo TEXT NOT NULL, inicio INTEGER NOT NULL, fin INTEGER NOT NULL,
           todo_dia INTEGER NOT NULL DEFAULT 0, ubicacion TEXT NOT NULL DEFAULT '',
           descripcion TEXT NOT NULL DEFAULT '', recordatorio INTEGER NOT NULL DEFAULT 0,
           cuenta TEXT NOT NULL DEFAULT '', creado INTEGER NOT NULL DEFAULT 0,
           actualizado INTEGER NOT NULL DEFAULT 0);
         CREATE INDEX IF NOT EXISTS eventos_inicio ON eventos(inicio);
         CREATE TABLE IF NOT EXISTS trabajos_eventos(
           evento_id TEXT PRIMARY KEY REFERENCES eventos(id) ON DELETE CASCADE,
           estado TEXT NOT NULL DEFAULT 'por-hacer'
             CHECK(estado IN ('por-hacer','haciendo','en-pruebas','terminadas')));
         CREATE TABLE IF NOT EXISTS cumpleanios_eventos(
           evento_id TEXT PRIMARY KEY REFERENCES eventos(id) ON DELETE CASCADE);",
    )
    .map_err(|e| format!("No se pudo preparar el calendario: {}", e))?;
    Ok(c)
}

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
        "v{}",
        b.iter().map(|x| format!("{:02x}", x)).collect::<String>()
    )
}

fn desde_fila(f: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": f.get::<_, String>(0)?, "titulo": f.get::<_, String>(1)?,
        "inicio": f.get::<_, i64>(2)?, "fin": f.get::<_, i64>(3)?,
        "todo_dia": f.get::<_, i64>(4)? != 0, "ubicacion": f.get::<_, String>(5)?,
        "descripcion": f.get::<_, String>(6)?, "recordatorio": f.get::<_, i64>(7)?,
        "cuenta": f.get::<_, String>(8)?, "creado": f.get::<_, i64>(9)?,
        "actualizado": f.get::<_, i64>(10)?,
        "tipo": f.get::<_, String>(11)?,
    }))
}

const COLUMNAS: &str = "id, titulo, inicio, fin, todo_dia, ubicacion, descripcion, recordatorio, cuenta, creado, actualizado,
    CASE WHEN EXISTS(SELECT 1 FROM trabajos_eventos WHERE evento_id=eventos.id) THEN 'trabajo'
    WHEN EXISTS(SELECT 1 FROM cumpleanios_eventos WHERE evento_id=eventos.id) THEN 'cumpleanos' ELSE 'evento' END";

fn eventos_entre(desde: i64, hasta: i64, limite: usize) -> Vec<Value> {
    let Ok(c) = abrir() else { return Vec::new() };
    let sql = format!("SELECT {COLUMNAS} FROM eventos WHERE inicio < ?2 AND (fin > ?1 OR inicio >= ?1) ORDER BY inicio, id LIMIT ?3");
    let Ok(mut s) = c.prepare(&sql) else {
        return Vec::new();
    };
    s.query_map(params![desde, hasta, limite as i64], desde_fila)
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

fn buscar(id: &str) -> Option<Value> {
    let c = abrir().ok()?;
    let sql = format!("SELECT {COLUMNAS} FROM eventos WHERE id=?1");
    c.query_row(&sql, params![id], desde_fila)
        .optional()
        .ok()
        .flatten()
}

fn resumen_agenda(desde: i64, hasta: i64) -> Resultado {
    let c = abrir().map_err(interno)?;
    // El total y la lista salen de la misma lectura; el límite solo reduce las filas visibles.
    let sql = format!(
        "SELECT {COLUMNAS}, COUNT(*) OVER() FROM eventos
        WHERE inicio < ?2 AND (fin > ?1 OR inicio >= ?1) ORDER BY inicio, id LIMIT 50"
    );
    let mut consulta = c.prepare(&sql).map_err(|e| interno(e.to_string()))?;
    let filas = consulta
        .query_map(params![desde, hasta], |f| {
            Ok((desde_fila(f)?, f.get::<_, i64>(12)?))
        })
        .map_err(|e| interno(e.to_string()))?;
    let mut eventos = Vec::new();
    let mut total = 0;
    for fila in filas {
        let (evento, cantidad) = fila.map_err(|e| interno(e.to_string()))?;
        total = cantidad;
        eventos.push(evento);
    }
    Ok(json!({"eventos": eventos, "total": total}))
}

pub fn manejar(p: &Peticion, accion: &str) -> Resultado {
    match (p.metodo.as_str(), accion) {
        ("GET", "agenda") => {
            let desde = p.param("desde").and_then(|v| v.parse::<i64>().ok());
            let hasta = p.param("hasta").and_then(|v| v.parse::<i64>().ok());
            match (desde, hasta) {
                (Some(desde), Some(hasta)) if hasta > desde => resumen_agenda(desde, hasta),
                _ => Err(Error::Http(
                    400,
                    "Indica un rango válido para la agenda.".into(),
                )),
            }
        }
        ("GET", "trabajos") => trabajos::listar(),
        ("POST", "trabajo") => trabajos::crear(&cuerpo(p)?),
        ("POST", "trabajo/mover") => trabajos::mover(&cuerpo(p)?),
        ("GET", "eventos") => {
            let ahora = ahora();
            let desde = p
                .param("desde")
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(ahora - 30 * 86_400_000);
            let hasta = p
                .param("hasta")
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(ahora + 60 * 86_400_000);
            let limite = p
                .param("limite")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(500)
                .clamp(1, 2000);
            Ok(json!({ "eventos": eventos_entre(desde, hasta, limite) }))
        }
        ("GET", "proximos") => {
            let ahora = ahora();
            let ventana = p
                .param("ventana")
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(3_600_000)
                .clamp(60_000, 86_400_000);
            Ok(
                json!({ "eventos": eventos_entre(ahora, ahora + ventana, 100)
                .into_iter().filter(|e| e["recordatorio"].as_i64().unwrap_or(0) > 0).collect::<Vec<_>>() }),
            )
        }
        ("GET", "evento") => {
            let id = p.param("id").unwrap_or("");
            buscar(id).ok_or(Error::Http(404, "No existe ese evento.".into()))
        }
        ("POST", "evento") => guardar(&cuerpo(p)?),
        ("POST", "evento/borrar") => {
            let v = cuerpo(p)?;
            let id = v["id"].as_str().unwrap_or("");
            abrir()
                .map_err(interno)?
                .execute("DELETE FROM eventos WHERE id=?1", params![id])
                .map_err(|e| interno(e.to_string()))?;
            Ok(json!({ "ok": true }))
        }
        _ => Err(Error::Http(404, "Acción de calendario desconocida.".into())),
    }
}

fn cuerpo(p: &Peticion) -> Result<Value, Error> {
    serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "La petición de calendario no es válida.".into()))
}

fn texto<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

fn guardar(v: &Value) -> Resultado {
    let tipo = match v.get("tipo") {
        None => None,
        Some(Value::String(tipo))
            if tipo == "evento" || tipo == "trabajo" || tipo == "cumpleanos" =>
        {
            Some(tipo.as_str())
        }
        _ => {
            return Err(Error::Http(
                400,
                "Elige Evento, Trabajo o Cumpleaños.".into(),
            ))
        }
    };
    let titulo: String = texto(v, "titulo").trim().chars().take(200).collect();
    if titulo.is_empty() {
        return Err(Error::Http(400, "Ponle un título al evento.".into()));
    }
    let inicio = v["inicio"].as_i64().unwrap_or(0);
    let fin = v["fin"].as_i64().unwrap_or(inicio);
    if inicio <= 0 {
        return Err(Error::Http(400, "Falta la fecha de inicio.".into()));
    }
    if fin < inicio || fin - inicio > 30 * 86_400_000 {
        return Err(Error::Http(
            400,
            "Revisa la fecha de fin: un evento dura como máximo 30 días.".into(),
        ));
    }
    let recordatorio = v["recordatorio"].as_i64().unwrap_or(0);
    if ![0, 5, 15, 30, 60, 1440].contains(&recordatorio) {
        return Err(Error::Http(400, "Recordatorio no válido.".into()));
    }
    let mut c = abrir().map_err(interno)?;
    let tx = c.transaction().map_err(|e| interno(e.to_string()))?;
    let id = texto(v, "id");
    let id = if id.is_empty() {
        id_nuevo()
    } else {
        id.chars().take(80).collect()
    };
    let existe = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM eventos WHERE id=?1)",
            params![id],
            |f| f.get::<_, bool>(0),
        )
        .map_err(|e| interno(e.to_string()))?;
    let vinculado = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM trabajos_eventos WHERE evento_id=?1)",
            params![id],
            |f| f.get::<_, bool>(0),
        )
        .map_err(|e| interno(e.to_string()))?;
    let cumpleanos = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM cumpleanios_eventos WHERE evento_id=?1)",
            params![id],
            |f| f.get::<_, bool>(0),
        )
        .map_err(|e| interno(e.to_string()))?;
    let tipo_actual = if vinculado {
        "trabajo"
    } else if cumpleanos {
        "cumpleanos"
    } else {
        "evento"
    };
    if existe && tipo.is_some_and(|tipo| tipo != tipo_actual) {
        return Err(Error::Http(
            400,
            "El tipo se elige al crear el evento y no se puede cambiar al editarlo.".into(),
        ));
    }
    if !existe {
        let total: i64 = tx
            .query_row("SELECT COUNT(*) FROM eventos", [], |f| f.get(0))
            .unwrap_or(0);
        if total >= MAX_EVENTOS {
            return Err(Error::Http(
                400,
                format!("El calendario está lleno ({} eventos).", MAX_EVENTOS),
            ));
        }
    }
    let creado = v["creado"].as_i64().unwrap_or_else(ahora);
    let ubicacion: String = texto(v, "ubicacion").chars().take(200).collect();
    let descripcion: String = texto(v, "descripcion").chars().take(4000).collect();
    let cuenta: String = texto(v, "cuenta").chars().take(80).collect();
    let todo_dia = if v["todo_dia"].as_bool().unwrap_or(false) {
        1
    } else {
        0
    };
    tx.execute(
        "INSERT INTO eventos(id, titulo, inicio, fin, todo_dia, ubicacion, descripcion, recordatorio, cuenta, creado, actualizado)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
         ON CONFLICT(id) DO UPDATE SET titulo=excluded.titulo, inicio=excluded.inicio, fin=excluded.fin,
           todo_dia=excluded.todo_dia, ubicacion=excluded.ubicacion, descripcion=excluded.descripcion,
           recordatorio=excluded.recordatorio, cuenta=excluded.cuenta, actualizado=excluded.actualizado",
        params![id, titulo, inicio, fin, todo_dia, ubicacion, descripcion, recordatorio, cuenta, creado, ahora()],
    ).map_err(|e| interno(e.to_string()))?;
    if tipo == Some("trabajo") || vinculado {
        tx.execute(
            "INSERT INTO trabajos_eventos(evento_id) VALUES(?1) ON CONFLICT(evento_id) DO NOTHING",
            params![id],
        )
        .map_err(|e| interno(e.to_string()))?;
    }
    if tipo == Some("cumpleanos") || cumpleanos {
        tx.execute(
            "INSERT INTO cumpleanios_eventos(evento_id) VALUES(?1) ON CONFLICT(evento_id) DO NOTHING",
            params![id],
        )
        .map_err(|e| interno(e.to_string()))?;
    }
    let sql = format!("SELECT {COLUMNAS} FROM eventos WHERE id=?1");
    let guardado = tx
        .query_row(&sql, params![id], desde_fila)
        .map_err(|e| interno(e.to_string()))?;
    tx.commit().map_err(|e| interno(e.to_string()))?;
    Ok(guardado)
}

fn interno(e: String) -> Error {
    Error::Http(500, e)
}

pub(crate) fn rutas(p: &Peticion) -> Option<crate::http::Respuesta> {
    if p.ruta != "/api/calendario" && !p.ruta.starts_with("/api/calendario/") {
        return None;
    }
    Some(crate::respuesta_valor(manejar(
        p,
        p.ruta
            .strip_prefix("/api/calendario")
            .unwrap_or("")
            .trim_start_matches('/'),
    )))
}

#[cfg(test)]
mod pruebas_de_dias {
    use super::*;

    #[test]
    fn un_evento_que_termina_a_medianoche_no_aparece_al_dia_siguiente() {
        const DIA: i64 = 86_400_000;
        let casa = std::env::temp_dir().join(format!("solh-cal-{}", std::process::id()));
        std::fs::create_dir_all(&casa).unwrap();
        crate::entorno::con_casa(&casa, || {
            let c = abrir().unwrap();
            for (id, inicio, fin) in [
                ("dia", 10 * DIA, 11 * DIA),
                ("instante", 11 * DIA, 11 * DIA),
            ] {
                c.execute(
                    "INSERT INTO eventos(id,titulo,inicio,fin,todo_dia,ubicacion,descripcion,recordatorio,cuenta,creado,actualizado)
                     VALUES(?1,?1,?2,?3,1,'','',0,'',0,0)",
                    params![id, inicio, fin],
                )
                .unwrap();
            }
            let ids = |d: i64| {
                eventos_entre(d * DIA, (d + 1) * DIA, 10)
                    .iter()
                    .map(|e| e["id"].as_str().unwrap().to_string())
                    .collect::<Vec<_>>()
            };
            assert_eq!(ids(10), ["dia"]);
            assert_eq!(ids(11), ["instante"]);
        });
        let _ = std::fs::remove_dir_all(&casa);
    }
}
