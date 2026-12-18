use super::*;

pub(crate) fn ruta_sqlite(c: &Conexion, escritura: bool) -> Result<PathBuf, String> {
    let p = Path::new(&c.archivo);
    if escritura {
        let padre = p
            .parent()
            .and_then(|d| fs::canonicalize(d).ok())
            .ok_or("La carpeta del archivo no existe.")?;
        if !dentro_de_casa(&padre) {
            return Err(
                "Solo se puede escribir en archivos SQLite dentro de tu carpeta personal.".into(),
            );
        }
        Ok(padre.join(p.file_name().ok_or("Nombre de archivo no válido.")?))
    } else {
        fs::canonicalize(p).map_err(|_| "No se encuentra el archivo SQLite.".to_string())
    }
}

pub(crate) fn sqlite_abrir(c: &Conexion, escritura: bool) -> Result<rusqlite::Connection, String> {
    use rusqlite::OpenFlags;
    let ruta = ruta_sqlite(c, escritura)?;
    let flags = if escritura {
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    } | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = rusqlite::Connection::open_with_flags(&ruta, flags).map_err(|e| e.to_string())?;
    let _ = conn.busy_timeout(Duration::from_secs(5));
    Ok(conn)
}

pub(crate) fn valor_sqlite(v: rusqlite::types::ValueRef) -> Option<String> {
    use rusqlite::types::ValueRef::*;
    match v {
        Null => None,
        Integer(i) => Some(i.to_string()),
        Real(f) => Some(f.to_string()),
        Text(t) => Some(String::from_utf8_lossy(t).to_string()),
        Blob(b) => Some(format!("<blob {} bytes>", b.len())),
    }
}

pub(crate) fn motor_sqlite(p: &Pedido, a: &Activa) -> Vec<Value> {
    let conn = match sqlite_abrir(&p.conexion, p.escritura) {
        Ok(c) => c,
        Err(e) => return vec![error("No se pudo abrir la base SQLite.".into(), e, "", 0)],
    };
    let manejador = conn.get_interrupt_handle();
    *bloquear(&a.cancelar) = Some(Arc::new(move || manejador.interrupt()));
    let mut salida = Vec::new();
    use fallible_iterator::FallibleIterator;
    let mut lote = rusqlite::Batch::new(&conn, &p.sql);
    loop {
        let t = Instant::now();
        let mut st = match lote.next() {
            Ok(Some(s)) => s,
            Ok(None) => break,
            Err(e) => {
                salida.push(error(
                    e.to_string(),
                    String::new(),
                    "",
                    t.elapsed().as_millis(),
                ));
                break;
            }
        };
        let texto_st = st.expanded_sql().unwrap_or_default();
        if !p.escritura {
            if let Err(m) = solo_lectura("sqlite", &texto_st) {
                salida.push(error(m, String::new(), &texto_st, 0));
                break;
            }
        }
        let r: Result<Value, rusqlite::Error> = (|| {
            if st.column_count() > 0 {
                let cols: Vec<String> = st.column_names().map(|s| s.to_string()).collect();
                let n = cols.len();
                let mut rows = st.query([])?;
                let (mut datos, mut trunc) = (Vec::new(), false);
                while let Some(fila) = rows.next()? {
                    if datos.len() >= p.limite {
                        trunc = true;
                        break;
                    }
                    datos.push(
                        (0..n)
                            .map(|i| fila.get_ref(i).ok().and_then(valor_sqlite))
                            .collect::<Vec<_>>(),
                    );
                }
                Ok(filas(cols, datos, trunc, t.elapsed().as_millis()))
            } else {
                let n = st.execute([])?;
                Ok(afectadas(
                    n as u64,
                    format!(
                        "{} fila{} afectada{}",
                        n,
                        if n == 1 { "" } else { "s" },
                        if n == 1 { "" } else { "s" }
                    ),
                    t.elapsed().as_millis(),
                ))
            }
        })();
        match r {
            Ok(v) => salida.push(v),
            Err(e) => {
                let m = motivo_corte(a)
                    .map(|x| x.to_string())
                    .unwrap_or_else(|| e.to_string());
                salida.push(error(m, String::new(), &texto_st, t.elapsed().as_millis()));
                break;
            }
        }
        if motivo_corte(a).is_some() {
            break;
        }
    }
    salida
}

// ---- PostgreSQL

pub(crate) fn error_pg(e: &postgres::Error) -> (String, String) {
    match e.as_db_error() {
        Some(d) => {
            let mut det = String::new();
            if let Some(x) = d.detail() {
                det.push_str(x);
            }
            if let Some(x) = d.hint() {
                if !det.is_empty() {
                    det.push(' ');
                }
                det.push_str(&format!("Sugerencia: {}", x));
            }
            (d.message().to_string(), det)
        }
        None => (e.to_string(), e.source_texto()),
    }
}
pub(crate) trait FuenteTexto {
    fn source_texto(&self) -> String;
}
impl FuenteTexto for postgres::Error {
    fn source_texto(&self) -> String {
        std::error::Error::source(self)
            .map(|s| s.to_string())
            .unwrap_or_default()
    }
}

pub(crate) fn pg_conectar(
    c: &Conexion,
    base: Option<&str>,
    escritura: bool,
    tiempo_max: u64,
) -> Result<(postgres::Client, Cancelador), String> {
    use postgres::config::SslMode;
    let mut cfg = postgres::Config::new();
    cfg.host(&c.host)
        .port(c.puerto)
        .user(if c.usuario.is_empty() {
            "postgres"
        } else {
            &c.usuario
        });
    let bd = base
        .filter(|b| !b.is_empty())
        .unwrap_or(if c.base.is_empty() {
            "postgres"
        } else {
            &c.base
        });
    cfg.dbname(bd)
        .connect_timeout(Duration::from_secs(10))
        .application_name("SOLH");
    if let Some(k) = &c.clave {
        cfg.password(k);
    }
    let mut opciones = format!("-c statement_timeout={}", tiempo_max * 1000 + 2000);
    if !escritura {
        opciones.push_str(" -c default_transaction_read_only=on");
    }
    cfg.options(&opciones);
    if c.ssl == "no" {
        cfg.ssl_mode(SslMode::Disable);
        let cl = cfg.connect(postgres::NoTls).map_err(|e| {
            let (m, d) = error_pg(&e);
            if d.is_empty() {
                m
            } else {
                format!("{} {}", m, d)
            }
        })?;
        let t = cl.cancel_token();
        Ok((
            cl,
            Arc::new(move || {
                let _ = t.cancel_query(postgres::NoTls);
            }),
        ))
    } else {
        let mut b = native_tls::TlsConnector::builder();
        b.danger_accept_invalid_certs(c.ssl == "preferir");
        if c.ssl == "exigir" && !c.ca.is_empty() {
            let pem = fs::read(&c.ca)
                .map_err(|e| format!("No se pudo leer el certificado de CA: {}", e))?;
            b.add_root_certificate(
                native_tls::Certificate::from_pem(&pem)
                    .map_err(|e| format!("El certificado de CA no es válido: {}", e))?,
            );
        }
        let conector = b.build().map_err(|e| e.to_string())?;
        let tls = postgres_native_tls::MakeTlsConnector::new(conector);
        cfg.ssl_mode(if c.ssl == "exigir" {
            SslMode::Require
        } else {
            SslMode::Prefer
        });
        let cl = cfg.connect(tls.clone()).map_err(|e| {
            let (m, d) = error_pg(&e);
            if d.is_empty() {
                m
            } else {
                format!("{} {}", m, d)
            }
        })?;
        let t = cl.cancel_token();
        Ok((
            cl,
            Arc::new(move || {
                let _ = t.cancel_query(tls.clone());
            }),
        ))
    }
}

pub(crate) fn mensajes_a_resultado(
    msgs: Vec<postgres::SimpleQueryMessage>,
    limite: usize,
    t: Instant,
) -> Vec<Value> {
    use postgres::SimpleQueryMessage::*;
    let mut cols: Vec<String> = Vec::new();
    let mut datos: Vec<Vec<Option<String>>> = Vec::new();
    let mut hay_filas = false;
    let mut salida: Vec<Value> = Vec::new();
    let mut trunc = false;
    for m in msgs {
        match m {
            RowDescription(d) => {
                cols = d.iter().map(|c| c.name().to_string()).collect();
                hay_filas = true;
            }
            Row(f) => {
                hay_filas = true;
                if cols.is_empty() {
                    cols = f.columns().iter().map(|c| c.name().to_string()).collect();
                }
                if datos.len() >= limite {
                    trunc = true;
                    continue;
                }
                datos.push(
                    (0..f.len())
                        .map(|i| f.get(i).map(|s| s.to_string()))
                        .collect(),
                );
            }
            CommandComplete(n) => {
                if hay_filas {
                    salida.push(filas(
                        std::mem::take(&mut cols),
                        std::mem::take(&mut datos),
                        trunc,
                        t.elapsed().as_millis(),
                    ));
                    trunc = false;
                    hay_filas = false;
                } else {
                    salida.push(afectadas(
                        n,
                        format!(
                            "{} fila{} afectada{}",
                            n,
                            if n == 1 { "" } else { "s" },
                            if n == 1 { "" } else { "s" }
                        ),
                        t.elapsed().as_millis(),
                    ));
                }
            }
            _ => {}
        }
    }
    salida
}

/// El `SELECT 1` fija la foto de la transacción: desde ahí PostgreSQL no deja pasarla a escritura.
const PG_SOLO_LECTURA: &str = "BEGIN READ ONLY; SELECT 1";

pub(crate) fn motor_pg(p: &Pedido, a: &Activa) -> Vec<Value> {
    let (mut cl, cancel) =
        match pg_conectar(&p.conexion, p.base.as_deref(), p.escritura, p.tiempo_max) {
            Ok(x) => x,
            Err(e) => return vec![error("No se pudo conectar.".into(), e, "", 0)],
        };
    *bloquear(&a.cancelar) = Some(cancel);
    let sentencias = dividir(&p.sql, "postgres");
    // Con BEGIN/START explícitos del usuario no se envuelve nada: se respeta su transacción.
    // En solo lectura no hay transacciones propias: cada sentencia va sola en una, que siempre se deshace.
    let transaccion_propia = p.escritura
        && sentencias
            .iter()
            .any(|s| matches!(primera_palabra(s).as_str(), "begin" | "start"));
    let mut salida = Vec::new();
    for s in &sentencias {
        let t = Instant::now();
        if !p.escritura {
            if let Err(m) = solo_lectura("postgres", s) {
                salida.push(error(m, String::new(), s, 0));
                break;
            }
        }
        let con_cursor = !transaccion_propia
            && matches!(
                primera_palabra(s).as_str(),
                "select" | "with" | "values" | "table"
            );
        let abrir = if p.escritura {
            "BEGIN"
        } else {
            PG_SOLO_LECTURA
        };
        let r: Result<Vec<Value>, postgres::Error> = (|| {
            // El protocolo extendido admite una sola orden: que haya una sola lo decide el servidor, no el divisor de este programa.
            if !p.escritura {
                cl.prepare(s)?;
            }
            if con_cursor {
                // Un cursor evita traer toda una tabla enorme a la memoria: solo se piden `límite + 1` filas.
                cl.batch_execute(abrir)?;
                match cl.batch_execute(&format!("DECLARE solh_c NO SCROLL CURSOR FOR {}", s)) {
                    Ok(()) => {
                        let msgs =
                            cl.simple_query(&format!("FETCH FORWARD {} FROM solh_c", p.limite + 1));
                        let cierre = if p.escritura { "COMMIT" } else { "ROLLBACK" };
                        let _ = cl.batch_execute(&format!("CLOSE solh_c; {}", cierre));
                        return msgs.map(|m| mensajes_a_resultado(m, p.limite, t));
                    }
                    Err(_) => {
                        let _ = cl.batch_execute("ROLLBACK");
                    } // p. ej. WITH con INSERT: no admite cursor; se ejecuta directo
                }
            }
            if p.escritura {
                return cl
                    .simple_query(s)
                    .map(|m| mensajes_a_resultado(m, p.limite, t));
            }
            cl.batch_execute(abrir)?;
            let msgs = cl.simple_query(s);
            let cierre = cl.batch_execute("ROLLBACK");
            let msgs = msgs?;
            cierre?;
            Ok(mensajes_a_resultado(msgs, p.limite, t))
        })();
        match r {
            Ok(v) => salida.extend(v),
            Err(e) => {
                let _ = cl.batch_execute("ROLLBACK");
                let (m, d) = error_pg(&e);
                let m = motivo_corte(a).map(|x| x.to_string()).unwrap_or(m);
                salida.push(error(m, d, s, t.elapsed().as_millis()));
                break;
            }
        }
        if motivo_corte(a).is_some() {
            break;
        }
    }
    salida
}

// ---- MySQL / MariaDB

pub(crate) fn mysql_texto(v: mysql::Value) -> Option<String> {
    use mysql::Value::*;
    match v {
        NULL => None,
        Bytes(b) => Some(String::from_utf8(b.clone()).unwrap_or_else(|_| {
            format!(
                "0x{}",
                b.iter().map(|x| format!("{:02x}", x)).collect::<String>()
            )
        })),
        Int(i) => Some(i.to_string()),
        UInt(u) => Some(u.to_string()),
        Float(f) => Some(f.to_string()),
        Double(d) => Some(d.to_string()),
        Date(y, m, d, h, i, s, us) => Some(if h == 0 && i == 0 && s == 0 && us == 0 {
            format!("{:04}-{:02}-{:02}", y, m, d)
        } else {
            format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, h, i, s)
        }),
        Time(neg, d, h, i, s, _) => Some(format!(
            "{}{:02}:{:02}:{:02}",
            if neg { "-" } else { "" },
            d * 24 + h as u32,
            i,
            s
        )),
    }
}

pub(crate) fn mysql_opciones(c: &Conexion, base: Option<&str>) -> mysql::OptsBuilder {
    let bd = base
        .filter(|b| !b.is_empty())
        .or(Some(&c.base[..]).filter(|b| !b.is_empty()));
    let mut o = mysql::OptsBuilder::new()
        .ip_or_hostname(Some(c.host.clone()))
        .tcp_port(c.puerto)
        .user(Some(if c.usuario.is_empty() {
            "root".to_string()
        } else {
            c.usuario.clone()
        }))
        .pass(c.clave.clone())
        .db_name(bd.map(|b| b.to_string()))
        .tcp_connect_timeout(Some(Duration::from_secs(10)))
        .prefer_socket(false);
    if c.ssl != "no" {
        let mut so = mysql::SslOpts::default()
            .with_danger_accept_invalid_certs(c.ssl == "preferir")
            .with_danger_skip_domain_validation(c.ssl == "preferir");
        if c.ssl == "exigir" && !c.ca.is_empty() {
            so = so.with_root_cert_path(Some(PathBuf::from(&c.ca)));
        }
        o = o.ssl_opts(Some(so));
    }
    o
}

/// Activa la sesión de solo lectura y devuelve la orden que funcionó, para repetirla antes de cada sentencia. `None`: el servidor no conoce ninguna
/// de las tres formas (1193 en todas: MySQL viejo o un proxy); entonces solo protegen el filtro de [`solo_lectura`] y una transacción que se deshace.
fn mysql_sesion_solo_lectura(
    mut ejecutar: impl FnMut(&'static str) -> Result<(), mysql::Error>,
) -> Result<Option<&'static str>, mysql::Error> {
    // Algunos servidores rechazan la sintaxis SET SESSION TRANSACTION, pero exponen el mismo ajuste como variable de sesión.
    let normal = "SET SESSION TRANSACTION READ ONLY";
    let variable = "SET SESSION transaction_read_only = ON";
    let antigua = "SET SESSION tx_read_only = ON";
    for orden in [normal, variable] {
        match ejecutar(orden) {
            Ok(()) => return Ok(Some(orden)),
            Err(mysql::Error::MySqlError(e)) if e.code == 1193 => continue,
            Err(e) => return Err(e),
        }
    }
    match ejecutar(antigua) {
        Ok(()) => Ok(Some(antigua)),
        Err(mysql::Error::MySqlError(e)) if e.code == 1193 => Ok(None),
        Err(e) => Err(e),
    }
}

/// Cómo se protege una ejecución MySQL sin escritura.
#[derive(Clone, Copy)]
enum ProteccionMysql {
    /// La sesión es de solo lectura (con esta orden) y cada sentencia va en una transacción de solo lectura.
    Sesion(&'static str),
    /// El servidor no admite solo lectura: el filtro de consultas y una transacción común que se deshace al terminar cada sentencia.
    SoloFiltro,
}

/// Aviso de la respuesta cuando el servidor no admite la sesión de solo lectura.
const AVISO_MYSQL_SIN_SOLO_LECTURA: &str = "Este servidor MySQL no admite sesiones de solo lectura: solo se permiten consultas (SELECT, SHOW, EXPLAIN…) y cada una se deshace al terminar, pero la protección es menor. Para más seguridad, usa un usuario con solo permisos de lectura.";

pub(crate) fn motor_mysql(p: &Pedido, a: &Activa) -> Vec<Value> {
    use mysql::prelude::Queryable;
    let mut conn = match mysql::Conn::new(mysql_opciones(&p.conexion, p.base.as_deref())) {
        Ok(c) => c,
        Err(e) => return vec![error("No se pudo conectar.".into(), e.to_string(), "", 0)],
    };
    let sesion_solo_lectura = if p.escritura {
        None
    } else {
        match mysql_sesion_solo_lectura(|orden| conn.query_drop(orden)) {
            Ok(Some(orden)) => Some(ProteccionMysql::Sesion(orden)),
            Ok(None) => {
                *bloquear(&a.aviso) = Some(AVISO_MYSQL_SIN_SOLO_LECTURA);
                Some(ProteccionMysql::SoloFiltro)
            }
            Err(e) => {
                return vec![error(
                    "No se pudo activar el modo de solo lectura.".into(),
                    e.to_string(),
                    "",
                    0,
                )]
            }
        }
    };
    let _ = conn.query_drop(format!(
        "SET SESSION max_execution_time={}",
        p.tiempo_max * 1000
    )); // MySQL
    let _ = conn.query_drop(format!("SET SESSION max_statement_time={}", p.tiempo_max)); // MariaDB
    let hilo = conn.connection_id();
    let opciones = mysql_opciones(&p.conexion, p.base.as_deref());
    let matar: Cancelador = Arc::new(move || {
        if let Ok(mut otra) = mysql::Conn::new(opciones.clone()) {
            let _ = otra.query_drop(format!("KILL QUERY {}", hilo));
        }
    });
    *bloquear(&a.cancelar) = Some(Arc::clone(&matar));
    let mut salida = Vec::new();
    for s in dividir(&p.sql, "mysql") {
        let t = Instant::now();
        if !p.escritura {
            if let Err(m) = solo_lectura("mysql", &s) {
                salida.push(error(m, String::new(), &s, 0));
                break;
            }
        }
        let r: Result<(), mysql::Error> = (|| {
            if let Some(proteccion) = sesion_solo_lectura {
                if let ProteccionMysql::Sesion(orden) = proteccion {
                    conn.query_drop(orden)?;
                }
                // Preparar admite una sola orden. 1295: la orden no se puede preparar (algunos SHOW), pero se entendió como una.
                match conn.prep(&s) {
                    Ok(_) => {}
                    Err(mysql::Error::MySqlError(e)) if e.code == 1295 => {}
                    Err(e) => return Err(e),
                }
                conn.query_drop(match proteccion {
                    ProteccionMysql::Sesion(_) => "START TRANSACTION READ ONLY",
                    ProteccionMysql::SoloFiltro => "START TRANSACTION",
                })?;
            }
            let mut res = conn.query_iter(&s)?;
            while let Some(conjunto) = res.iter() {
                let cols: Vec<String> = conjunto
                    .columns()
                    .as_ref()
                    .iter()
                    .map(|c| c.name_str().to_string())
                    .collect();
                if cols.is_empty() {
                    let n = conjunto.affected_rows();
                    salida.push(afectadas(
                        n,
                        format!(
                            "{} fila{} afectada{}",
                            n,
                            if n == 1 { "" } else { "s" },
                            if n == 1 { "" } else { "s" }
                        ),
                        t.elapsed().as_millis(),
                    ));
                    continue;
                }
                let (mut datos, mut trunc) = (Vec::new(), false);
                for fila in conjunto {
                    let fila = fila?;
                    if datos.len() >= p.limite {
                        trunc = true;
                        break;
                    }
                    // `Row::unwrap` es el de la biblioteca mysql: entrega los valores de la fila (no es el `unwrap` que entra en pánico).
                    datos.push(
                        mysql::Row::unwrap(fila)
                            .into_iter()
                            .map(mysql_texto)
                            .collect::<Vec<_>>(),
                    );
                }
                if trunc {
                    matar();
                } // no se sigue leyendo un resultado enorme
                salida.push(filas(cols, datos, trunc, t.elapsed().as_millis()));
                if trunc {
                    break;
                }
            }
            Ok(())
        })();
        if !p.escritura {
            let _ = conn.query_drop("ROLLBACK");
        }
        if let Err(e) = r {
            let m = motivo_corte(a)
                .map(|x| x.to_string())
                .unwrap_or_else(|| match &e {
                    mysql::Error::MySqlError(d) => d.message.clone(),
                    o => o.to_string(),
                });
            salida.push(error(m, String::new(), &s, t.elapsed().as_millis()));
            break;
        }
        if motivo_corte(a).is_some() {
            break;
        }
    }
    salida
}

// ---------------------------------------------------------------- Probar

pub fn probar(cuerpo: &[u8], est: &Estado) -> Resultado {
    let v: Value = serde_json::from_slice(cuerpo)
        .map_err(|_| Error::Http(400, "Los datos de la conexión no son válidos.".to_string()))?;
    let mut c = Conexion::desde_json(&v)?;
    if c.clave.is_none() && !c.id.is_empty() {
        if let Some(g) = cargar(est)?.into_iter().find(|x| x.id == c.id) {
            c.clave = g.clave;
        }
        if let Some(m) = clave_en_memoria(&c.id, est) {
            c.clave = Some(m);
        }
    }
    let t = Instant::now();
    let consulta = match c.motor.as_str() {
        "sqlite" => "SELECT sqlite_version()",
        "mysql" => "SELECT VERSION()",
        "oracle" => "",
        _ => "SELECT version()",
    };
    let p = Pedido {
        conexion: c,
        sql: consulta.to_string(),
        limite: 1,
        escritura: false,
        base: None,
        ejec: String::new(),
        tiempo_max: 15,
    };
    let r = correr(p, est);
    let primero = r["resultados"].get(0).cloned().unwrap_or(Value::Null);
    match primero["tipo"].as_str() {
        Some("filas") => Ok(
            json!({ "ok": true, "version": primero["filas"][0][0], "ms": t.elapsed().as_millis() as u64 }),
        ),
        Some("error") => Err(Error::Http(
            400,
            format!(
                "{}{}",
                primero["mensaje"].as_str().unwrap_or("Error"),
                primero["detalle"]
                    .as_str()
                    .filter(|d| !d.is_empty())
                    .map(|d| format!(" — {}", d))
                    .unwrap_or_default()
            ),
        )),
        _ => Err(Error::Http(
            500,
            "Respuesta inesperada del servidor de base de datos.".into(),
        )),
    }
}

