use super::*;

// ------------------------------------------------------------------ Borradores y salida

pub fn guardar_borrador(id: Option<&str>, cuenta: &str, v: &Value) -> Result<String, String> {
    let id = id.map(|x| x.to_string()).unwrap_or_else(|| {
        let mut b = [0u8; 8];
        let _ = getrandom::fill(&mut b);
        format!(
            "b{}",
            b.iter().map(|x| format!("{:02x}", x)).collect::<String>()
        )
    });
    let texto = |k: &str| v[k].as_str().unwrap_or("").to_string();
    abrir_para_escribir(v.to_string().len() as u64)?.execute(
        "INSERT INTO borradores(id, cuenta, para, cc, cco, asunto, texto, en_respuesta_a, referencias, actualizado)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)
         ON CONFLICT(id) DO UPDATE SET para=excluded.para, cc=excluded.cc, cco=excluded.cco,
           asunto=excluded.asunto, texto=excluded.texto, en_respuesta_a=excluded.en_respuesta_a,
           referencias=excluded.referencias, actualizado=excluded.actualizado",
        params![id, cuenta, texto("para"), texto("cc"), texto("cco"), texto("asunto"), texto("texto"),
                texto("en_respuesta_a"), texto("referencias"), ahora()],
    ).map_err(|e| e.to_string())?;
    Ok(id)
}

pub fn borradores(cuenta: &str) -> Vec<Value> {
    let Ok(c) = abrir() else { return Vec::new() };
    let Ok(mut s) = c.prepare(
        "SELECT id, para, cc, cco, asunto, texto, en_respuesta_a, referencias, actualizado
                               FROM borradores WHERE cuenta=?1 ORDER BY actualizado DESC LIMIT 200",
    ) else {
        return Vec::new();
    };
    let filas = s.query_map(params![cuenta], |f| {
        Ok(json!({
            "id": f.get::<_, String>(0)?, "cuenta": cuenta, "para": f.get::<_, String>(1)?, "cc": f.get::<_, String>(2)?,
            "cco": f.get::<_, String>(3)?, "asunto": f.get::<_, String>(4)?, "texto": f.get::<_, String>(5)?,
            "en_respuesta_a": f.get::<_, String>(6)?, "referencias": f.get::<_, String>(7)?,
            "actualizado": f.get::<_, i64>(8)?,
        }))
    });
    filas
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

pub fn borrar_borrador(id: &str) -> Result<(), String> {
    abrir()?
        .execute("DELETE FROM borradores WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Registra un envío en la cola. La petición completa se guarda en `datos` para poder rearmar el mensaje
/// al reintentarlo; las columnas sueltas solo sirven para mostrar el historial.
/// Estados: `pendiente`, `enviando`, `enviado`, `sin_confirmar`, `fallido`.
pub fn registrar_salida(
    id: &str,
    cuenta: &str,
    v: &Value,
    estado: &str,
    error: &str,
) -> Result<(), String> {
    let texto = |k: &str| v[k].as_str().unwrap_or("").to_string();
    abrir_para_escribir(v.to_string().len() as u64)?.execute(
        "INSERT INTO salida(id, cuenta, para, cc, cco, asunto, texto, adjuntos, estado, error, creado, actualizado, datos)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11,?12)
         ON CONFLICT(id) DO UPDATE SET estado=excluded.estado, error=excluded.error,
           actualizado=excluded.actualizado, datos=excluded.datos",
        params![id, cuenta, texto("para"), texto("cc"), texto("cco"), texto("asunto"), texto("texto"),
                v["adjuntos"].to_string(), estado, error, ahora(), v.to_string()],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

/// Actualiza un envío ya registrado: cuántos intentos lleva y cuándo se puede volver a probar.
pub fn actualizar_salida(
    id: &str,
    estado: &str,
    error: &str,
    intentos: i64,
    proximo: i64,
) -> Result<(), String> {
    abrir_para_escribir(0)?.execute(
        "UPDATE salida SET estado=?2, error=?3, intentos=?4, proximo=?5, actualizado=?6 WHERE id=?1",
        params![id, estado, error, intentos, proximo, ahora()],
    ).map_err(|e| e.to_string())?;
    Ok(())
}

/// Toma la fila para mandarla: pasa a `enviando` solo si sigue en `desde`. `false` es que otro la tomó antes (o ya salió): no se manda.
pub fn reservar_salida(id: &str, desde: &str) -> Result<bool, String> {
    abrir_para_escribir(0)?
        .execute(
            "UPDATE salida SET estado='enviando', actualizado=?3 WHERE id=?1 AND estado=?2",
            params![id, desde, ahora()],
        )
        .map(|filas| filas == 1)
        .map_err(|e| e.to_string())
}

pub fn salida(cuenta: &str) -> Vec<Value> {
    let Ok(c) = abrir() else { return Vec::new() };
    let Ok(mut s) = c.prepare(
        "SELECT id, para, asunto, estado, error, actualizado, intentos, proximo FROM salida
                               WHERE cuenta=?1 ORDER BY actualizado DESC LIMIT 100",
    ) else {
        return Vec::new();
    };
    let filas = s.query_map(params![cuenta], |f| {
        Ok(json!({
            "id": f.get::<_, String>(0)?, "cuenta": cuenta, "para": f.get::<_, String>(1)?, "asunto": f.get::<_, String>(2)?,
            "estado": f.get::<_, String>(3)?, "error": f.get::<_, String>(4)?, "actualizado": f.get::<_, i64>(5)?,
            "intentos": f.get::<_, i64>(6)?, "proximo": f.get::<_, i64>(7)?,
        }))
    });
    filas
        .map(|r| r.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
}

/// Un envío de la cola con la petición original, listo para rearmarse.
pub struct Envio {
    pub id: String,
    pub datos: Value,
    pub intentos: i64,
}

pub(super) fn a_envio(fila: rusqlite::Result<(String, String, i64)>) -> Option<Envio> {
    let (id, datos, intentos) = fila.ok()?;
    serde_json::from_str(&datos).ok().map(|datos| Envio {
        id,
        datos,
        intentos,
    })
}

/// Envíos que hay que volver a intentar: fallos temporales ya vencidos.
/// ¿Hay envíos esperando en la cola de salida (ya sea para ahora o para un reintento posterior)? Mientras los haya, el servicio no se apaga.
pub fn salida_en_espera(cuenta: &str) -> bool {
    let Ok(c) = abrir() else { return false };
    c.query_row(
        "SELECT 1 FROM salida WHERE cuenta=?1 AND estado IN ('pendiente','enviando') LIMIT 1",
        params![cuenta],
        |_| Ok(()),
    )
    .is_ok()
}

pub fn salida_pendiente(cuenta: &str) -> Vec<Envio> {
    let Ok(c) = abrir() else { return Vec::new() };
    let Ok(mut s) = c.prepare("SELECT id, datos, intentos FROM salida
                               WHERE cuenta=?1 AND estado='pendiente' AND proximo<=?2 ORDER BY creado") else { return Vec::new() };
    let Ok(filas) = s.query_map(params![cuenta, ahora()], |f| {
        Ok((
            f.get::<_, String>(0)?,
            f.get::<_, String>(1)?,
            f.get::<_, i64>(2)?,
        ))
    }) else {
        return Vec::new();
    };
    filas.filter_map(a_envio).collect()
}

/// Un envío concreto que se puede reintentar a mano (nunca `sin_confirmar`: ese exige revisión).
pub fn envio_reintentable(id: &str) -> Option<Envio> {
    let c = abrir().ok()?;
    let mut s = c
        .prepare(
            "SELECT id, datos, intentos FROM salida
                           WHERE id=?1 AND estado IN ('pendiente','fallido')",
        )
        .ok()?;
    let filas = s
        .query_map(params![id], |f| {
            Ok((
                f.get::<_, String>(0)?,
                f.get::<_, String>(1)?,
                f.get::<_, i64>(2)?,
            ))
        })
        .ok()?;
    // El `let` hace falta: el iterador toma prestado `s`, y como expresión final viviría hasta después de soltar `s` y `c`.
    #[allow(clippy::let_and_return)]
    let encontrado = filas.filter_map(a_envio).next();
    encontrado
}

/// Si el proceso se apagó a mitad de un envío, el estado `enviando` no sabe si el servidor llegó a
/// aceptarlo. Lo pasamos a revisión manual en vez de reenviarlo por nuestra cuenta.
pub fn revision_interrumpidos() -> Result<(), String> {
    abrir_para_escribir(0)?
        .execute(
            "UPDATE salida SET estado='sin_confirmar',
           error='El envío se interrumpió; revisa Enviados antes de reenviarlo.',
           actualizado=?1 WHERE estado='enviando'",
            params![ahora()],
        )
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Un envío sin confirmar, solo para el reenvío que el usuario revisó y pidió a mano.
pub fn envio_revision(id: &str) -> Option<Envio> {
    let c = abrir().ok()?;
    let mut s = c
        .prepare("SELECT id, datos, intentos FROM salida WHERE id=?1 AND estado='sin_confirmar'")
        .ok()?;
    let filas = s
        .query_map(params![id], |f| {
            Ok((
                f.get::<_, String>(0)?,
                f.get::<_, String>(1)?,
                f.get::<_, i64>(2)?,
            ))
        })
        .ok()?;
    // El `let` hace falta: el iterador toma prestado `s`, y como expresión final viviría hasta después de soltar `s` y `c`.
    #[allow(clippy::let_and_return)]
    let encontrado = filas.filter_map(a_envio).next();
    encontrado
}

pub fn borrar_salida(id: &str) -> Result<(), String> {
    abrir()?
        .execute("DELETE FROM salida WHERE id=?1", params![id])
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Cuántos envíos y operaciones locales necesitan atención en esta cuenta.
pub fn atencion(cuenta: &str) -> i64 {
    let Ok(c) = abrir() else { return 0 };
    c.query_row(
        "SELECT (SELECT COUNT(*) FROM salida WHERE cuenta=?1 AND estado IN ('pendiente','sin_confirmar','fallido'))
           + (SELECT COUNT(*) FROM pendientes WHERE cuenta=?1)",
        params![cuenta], |f| f.get::<_, i64>(0),
    ).unwrap_or(0)
}

pub fn atencion_total() -> i64 {
    let Ok(c) = abrir() else { return 0 };
    c.query_row(
        "SELECT (SELECT COUNT(*) FROM salida WHERE estado IN ('pendiente','sin_confirmar','fallido'))
           + (SELECT COUNT(*) FROM pendientes)", [], |f| f.get::<_, i64>(0),
    ).unwrap_or(0)
}
