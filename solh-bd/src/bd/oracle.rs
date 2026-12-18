use super::*;
use solh_complemento::procesos::{en_grupo, vigilar, Fin};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

const MAX_RESPUESTA: u64 = 18 * 1024 * 1024;

fn ejecutar_oracle(
    c: &Conexion,
    sql: &str,
    limite: usize,
    tiempo: u64,
    activa: &Activa,
) -> Result<Value, String> {
    let pedido = json!({
        "host": c.host, "puerto": c.puerto, "usuario": c.usuario, "base": c.base,
        "clave": c.clave.as_deref().unwrap_or(""), "ssl": c.ssl,
        "sql": sql, "limite": limite, "tiempo": tiempo, "probar": sql.is_empty(),
    });
    let mut orden = Command::new("/usr/bin/python3");
    orden
        .args(["-I", "-c", include_str!("oracle.py")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut hijo = en_grupo(&mut orden)
        .spawn()
        .map_err(|_| "No se pudo iniciar el controlador de Oracle.".to_string())?;
    let mut stdin = hijo.stdin.take().expect("stdin del controlador");
    let stdout = hijo.stdout.take().expect("stdout del controlador");
    let escritura = std::thread::spawn(move || stdin.write_all(pedido.to_string().as_bytes()));
    let lectura = std::thread::spawn(move || {
        let mut datos = Vec::new();
        stdout
            .take(MAX_RESPUESTA)
            .read_to_end(&mut datos)
            .map(|_| datos)
    });
    let fin = vigilar(
        &mut hijo,
        Duration::from_secs(tiempo + 1),
        Duration::from_millis(100),
        || motivo_corte(activa).map_or(Ok(()), Err),
    );
    let _ = escritura.join();
    let datos = lectura.join().ok().and_then(Result::ok);
    match fin {
        Ok(Fin::Cortado(motivo)) => Err(motivo.into()),
        Ok(Fin::Vencio) => Err("La consulta Oracle superó el tiempo máximo.".into()),
        Ok(Fin::Termino(estado)) if estado.success() => datos
            .and_then(|d| serde_json::from_slice(&d).ok())
            .ok_or_else(|| "El controlador Oracle devolvió una respuesta inválida.".into()),
        _ => Err("El controlador Oracle se cerró antes de responder.".into()),
    }
}

pub(super) fn motor_oracle(p: &Pedido, activa: &Activa) -> Vec<Value> {
    let sentencias = super::sql::dividir(&p.sql, "oracle");
    let prueba = p.sql.is_empty();
    let fallo = |mensaje: &str, detalle: String| vec![error(mensaje.into(), detalle, &p.sql, 0)];
    if p.escritura
        || (!prueba
            && (sentencias.len() != 1 || super::sql::primera_palabra(&sentencias[0]) != "select"))
    {
        return fallo(
            "Oracle admite una consulta SELECT por vez en modo de solo lectura.",
            String::new(),
        );
    }
    let sql = if prueba { "" } else { &sentencias[0] };
    match ejecutar_oracle(&p.conexion, sql, p.limite, p.tiempo_max, activa) {
        Ok(r) if prueba && r["version"].is_string() => vec![filas(
            vec!["Versión".into()],
            vec![vec![Some(texto(&r, "version").to_string())]],
            false,
            0,
        )],
        Ok(r) if r["columnas"].is_array() => vec![json!({"tipo": "filas",
            "columnas": r["columnas"], "filas": r["filas"], "truncado": r["truncado"], "ms": r["ms"]})],
        Ok(r) => fallo(
            if r["fase"] == "conexion" {
                "No se pudo conectar."
            } else {
                "Error de Oracle."
            },
            texto(&r, "error").to_string(),
        ),
        Err(m) => fallo(&m, String::new()),
    }
}

