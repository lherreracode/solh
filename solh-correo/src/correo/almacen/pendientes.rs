use super::*;

// ------------------------------------------------------------------ Operaciones pendientes

/// Una marca o un movimiento que no se pudo confirmar en el servidor. El `uidvalidez` acota el alcance:
/// si el buzón cambia, los UID anotados dejan de significar lo mismo y la operación se descarta.
pub struct Pendiente {
    pub id: i64,
    pub uid: i64,
    pub uidvalidez: Option<i64>,
    pub clase: String,
    pub datos: String,
}

pub fn encolar_pendiente(
    cuenta: &str,
    carpeta: &str,
    uid: i64,
    uidvalidez: Option<i64>,
    clase: &str,
    datos: &str,
) -> Result<i64, String> {
    let c = abrir_para_escribir(datos.len() as u64)?;
    c.execute(
        "INSERT INTO pendientes(cuenta, carpeta, uid, uidvalidez, clase, datos, creado)
         VALUES(?1,?2,?3,?4,?5,?6,?7)
         ON CONFLICT(cuenta, carpeta, uid, clase) DO UPDATE SET
           uidvalidez=excluded.uidvalidez, datos=excluded.datos, error='', creado=excluded.creado",
        params![cuenta, carpeta, uid, uidvalidez, clase, datos, ahora()],
    )
    .map_err(|e| e.to_string())?;
    Ok(c.last_insert_rowid())
}

pub fn pendientes_de(cuenta: &str, carpeta: &str) -> Vec<Pendiente> {
    let Ok(c) = abrir() else { return Vec::new() };
    let Ok(mut s) = c.prepare(
        "SELECT id, uid, uidvalidez, clase, datos FROM pendientes
                               WHERE cuenta=?1 AND carpeta=?2 ORDER BY id",
    ) else {
        return Vec::new();
    };
    let filas = s.query_map(params![cuenta, carpeta], |f| {
        Ok(Pendiente {
            id: f.get(0)?,
            uid: f.get(1)?,
            uidvalidez: f.get(2)?,
            clase: f.get(3)?,
            datos: f.get(4)?,
        })
    });
    filas
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

pub fn pendientes(cuenta: &str) -> Vec<Value> {
    let Ok(c) = abrir() else { return Vec::new() };
    let Ok(mut s) = c.prepare(
        "SELECT carpeta, uid, clase, error, creado FROM pendientes
                               WHERE cuenta=?1 ORDER BY creado DESC LIMIT 200",
    ) else {
        return Vec::new();
    };
    let filas = s.query_map(params![cuenta], |f| {
        Ok(json!({
            "cuenta": cuenta, "carpeta": f.get::<_, String>(0)?, "uid": f.get::<_, i64>(1)?,
            "clase": f.get::<_, String>(2)?, "error": f.get::<_, String>(3)?,
            "creado": f.get::<_, i64>(4)?,
        }))
    });
    filas
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

pub fn resolver_pendiente(id: i64) -> Result<(), String> {
    abrir()?
        .execute("DELETE FROM pendientes WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Carpetas con operaciones pendientes, aunque no sean especiales y la sincronización no las incluya.
pub fn pendientes_carpetas(cuenta: &str) -> Vec<String> {
    let Ok(c) = abrir() else { return Vec::new() };
    let Ok(mut s) =
        c.prepare("SELECT DISTINCT carpeta FROM pendientes WHERE cuenta=?1 ORDER BY carpeta")
    else {
        return Vec::new();
    };
    let Ok(filas) = s.query_map(params![cuenta], |f| f.get::<_, String>(0)) else {
        return Vec::new();
    };
    filas.filter_map(|x| x.ok()).collect()
}

pub fn descartar_pendientes(cuenta: &str, carpeta: &str) -> Result<(), String> {
    abrir()?
        .execute(
            "DELETE FROM pendientes WHERE cuenta=?1 AND carpeta=?2",
            params![cuenta, carpeta],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Borra todos los datos locales de una cuenta (al eliminarla).
pub fn olvidar_cuenta(cuenta: &str) -> Result<(), String> {
    let c = abrir()?;
    for tabla in [
        "mensajes",
        "carpetas",
        "adjuntos",
        "borradores",
        "salida",
        "pendientes",
    ] {
        c.execute(
            &format!("DELETE FROM {} WHERE cuenta=?1", tabla),
            params![cuenta],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}
