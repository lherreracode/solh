//! Tablero local: tareas independientes y tarjetas vinculadas a eventos de la agenda.
use super::*;

const ESTADOS: [&str; 4] = ["por-hacer", "haciendo", "en-pruebas", "terminadas"];
const VINCULADOS: &str = "SELECT 'evento:' || e.id,e.titulo,e.descripcion,t.estado,e.id
    FROM trabajos_eventos t JOIN eventos e ON e.id=t.evento_id";

fn fila_vinculada(f: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    let mut tarea = fila_trabajo(f)?;
    tarea["evento_id"] = json!(f.get::<_, String>(4)?);
    Ok(tarea)
}

fn abrir_trabajos() -> Result<Connection, Error> {
    let ruta = dir_datos().join("trabajos.db");
    std::fs::create_dir_all(dir_datos()).map_err(|e| interno(e.to_string()))?;
    let c = Connection::open(ruta).map_err(|e| interno(e.to_string()))?;
    c.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| interno(e.to_string()))?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS trabajos(
            id TEXT PRIMARY KEY, titulo TEXT NOT NULL, descripcion TEXT NOT NULL DEFAULT '',
            estado TEXT NOT NULL DEFAULT 'por-hacer'
              CHECK(estado IN ('por-hacer','haciendo','en-pruebas','terminadas')));",
    )
    .map_err(|e| interno(e.to_string()))?;
    Ok(c)
}

fn fila_trabajo(f: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(
        json!({"id": f.get::<_, String>(0)?, "titulo": f.get::<_, String>(1)?,
        "descripcion": f.get::<_, String>(2)?, "estado": f.get::<_, String>(3)?}),
    )
}

fn leer_trabajo(c: &Connection, id: &str) -> Resultado {
    c.query_row(
        "SELECT id,titulo,descripcion,estado FROM trabajos WHERE id=?1",
        params![id],
        fila_trabajo,
    )
    .optional()
    .map_err(|e| interno(e.to_string()))?
    .ok_or(Error::Http(404, "No existe esa tarea.".into()))
}

pub(super) fn listar() -> Resultado {
    let c = abrir_trabajos()?;
    let mut consulta = c
        .prepare("SELECT id,titulo,descripcion,estado FROM trabajos ORDER BY rowid")
        .map_err(|e| interno(e.to_string()))?;
    let mut lista = consulta
        .query_map([], fila_trabajo)
        .map_err(|e| interno(e.to_string()))?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| interno(e.to_string()))?;
    let agenda = abrir().map_err(interno)?;
    let mut consulta = agenda
        .prepare(&format!("{VINCULADOS} ORDER BY e.creado,e.id"))
        .map_err(|e| interno(e.to_string()))?;
    let vinculadas = consulta
        .query_map([], fila_vinculada)
        .map_err(|e| interno(e.to_string()))?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| interno(e.to_string()))?;
    lista.extend(vinculadas);
    Ok(json!({"trabajos": lista}))
}

pub(super) fn crear(v: &Value) -> Resultado {
    let titulo: String = texto(v, "titulo").trim().chars().take(200).collect();
    if titulo.is_empty() {
        return Err(Error::Http(400, "Ponle un título a la tarea.".into()));
    }
    let descripcion: String = texto(v, "descripcion").chars().take(4000).collect();
    let c = abrir_trabajos()?;
    let id = id_nuevo();
    let insertadas = c
        .execute(
            "INSERT INTO trabajos(id,titulo,descripcion,estado)
         SELECT ?1,?2,?3,'por-hacer' WHERE (SELECT COUNT(*) FROM trabajos) < 10000",
            params![id, titulo, descripcion],
        )
        .map_err(|e| interno(e.to_string()))?;
    if insertadas == 0 {
        return Err(Error::Http(
            400,
            "El tablero está lleno (10000 tareas).".into(),
        ));
    }
    leer_trabajo(&c, &id)
}

pub(super) fn mover(v: &Value) -> Resultado {
    let id = texto(v, "id");
    let estado = texto(v, "estado");
    if id.is_empty() || !ESTADOS.contains(&estado) {
        return Err(Error::Http(
            400,
            "Revisa la tarea y su columna de destino.".into(),
        ));
    }
    if let Some(evento_id) = id.strip_prefix("evento:") {
        let c = abrir().map_err(interno)?;
        let cambiadas = c
            .execute(
                "UPDATE trabajos_eventos SET estado=?2 WHERE evento_id=?1",
                params![evento_id, estado],
            )
            .map_err(|e| interno(e.to_string()))?;
        if cambiadas == 0 {
            return Err(Error::Http(404, "No existe esa tarea.".into()));
        }
        return c
            .query_row(
                &format!("{VINCULADOS} WHERE e.id=?1"),
                params![evento_id],
                fila_vinculada,
            )
            .map_err(|e| interno(e.to_string()));
    }
    let c = abrir_trabajos()?;
    let cambiadas = c
        .execute(
            "UPDATE trabajos SET estado=?2 WHERE id=?1",
            params![id, estado],
        )
        .map_err(|e| interno(e.to_string()))?;
    if cambiadas == 0 {
        return Err(Error::Http(404, "No existe esa tarea.".into()));
    }
    leer_trabajo(&c, id)
}

