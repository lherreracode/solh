use super::*;

pub struct Pedido {
    pub conexion: Conexion,
    pub sql: String,
    pub limite: usize,
    pub escritura: bool,
    pub base: Option<String>,
    pub ejec: String,
    pub tiempo_max: u64,
}

pub(crate) type Cancelador = Arc<dyn Fn() + Send + Sync>;
pub(crate) struct Activa {
    registro: String,
    pub(crate) cancelar: Mutex<Option<Cancelador>>,
    cancelado: AtomicBool,
    vencido: AtomicBool,
    vence: Instant,
    /// Advertencia para quien ejecutó (p. ej. el servidor no admite solo lectura); va en la respuesta como `aviso`.
    pub(crate) aviso: Mutex<Option<&'static str>>,
}
/// Corta las consultas que superan su tiempo máximo. Uno por [`Estado`]: termina solo cuando ese estado deja de existir (en las
/// pruebas, al terminar cada una; en el servicio, nunca).
pub(crate) fn iniciar_temporizador(est: &Estado) {
    if est.temporizador.swap(true, Ordering::AcqRel) {
        return;
    }
    let lista = Arc::downgrade(&est.activas);
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(100));
        let Some(lista) = lista.upgrade() else { return };
        let activas: Vec<_> = bloquear(&lista).values().cloned().collect();
        for activa in activas {
            if Instant::now() >= activa.vence && !activa.cancelado.load(Ordering::SeqCst) {
                activa.vencido.store(true, Ordering::SeqCst);
                disparar(&activa);
            }
        }
    });
}

pub(crate) fn registrar(ejec: &str, tiempo_max: u64, est: &Estado) -> Arc<Activa> {
    iniciar_temporizador(est);
    static SIGUIENTE_TEMPORAL: AtomicU64 = AtomicU64::new(1);
    let registro = if ejec.is_empty() {
        format!(
            "solh-interno-{}",
            SIGUIENTE_TEMPORAL.fetch_add(1, Ordering::Relaxed)
        )
    } else {
        ejec.to_string()
    };
    let a = Arc::new(Activa {
        registro: registro.clone(),
        cancelar: Mutex::new(None),
        cancelado: AtomicBool::new(false),
        vencido: AtomicBool::new(false),
        vence: Instant::now() + Duration::from_secs(tiempo_max),
        aviso: Mutex::new(None),
    });
    bloquear(&est.activas).insert(registro, Arc::clone(&a));
    a
}
pub(crate) fn disparar(a: &Activa) {
    if let Some(f) = bloquear(&a.cancelar).clone() {
        f();
    }
}

pub fn cancelar(ejec: &str, est: &Estado) -> Resultado {
    let a = bloquear(&est.activas)
        .get(ejec)
        .cloned()
        .ok_or(Error::Http(404, "Esa consulta ya terminó.".to_string()))?;
    a.cancelado.store(true, Ordering::SeqCst);
    disparar(&a);
    Ok(json!({ "ok": true }))
}

pub fn ejecutar(cuerpo: &[u8], est: &Estado) -> Resultado {
    let v: Value = serde_json::from_slice(cuerpo)
        .map_err(|_| Error::Http(400, "La petición no es válida.".to_string()))?;
    let id = texto(&v, "conexion");
    let c = cargar(est)?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or(Error::Http(404, "No existe esa conexión.".to_string()))?;
    let sql = v
        .get("sql")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if sql.trim().is_empty() {
        return Err(Error::Http(400, "Escribe una consulta.".into()));
    }
    if sql.len() > 12 * 1024 * 1024 {
        return Err(Error::Http(413, "El script es demasiado grande.".into()));
    }
    let pedido = Pedido {
        conexion: con_clave(c, est),
        sql,
        limite: v
            .get("limite")
            .and_then(|x| x.as_u64())
            .unwrap_or(1000)
            .clamp(1, LIMITE_FILAS as u64) as usize,
        escritura: v
            .get("escritura")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        base: Some(texto(&v, "base").to_string())
            .filter(|b| !b.is_empty() && b.len() <= 128 && !b.chars().any(|c| c.is_control())),
        ejec: texto(&v, "ejec").chars().take(60).collect(),
        tiempo_max: v
            .get("tiempo_max")
            .and_then(|x| x.as_u64())
            .unwrap_or(60)
            .clamp(1, 600),
    };
    Ok(correr(pedido, est))
}

pub(crate) fn correr(p: Pedido, est: &Estado) -> Value {
    let inicio = Instant::now();
    let activa = registrar(&p.ejec, p.tiempo_max, est);
    let resultados = match p.conexion.motor.as_str() {
        "postgres" => motor_pg(&p, &activa),
        "mysql" => motor_mysql(&p, &activa),
        "oracle" => super::oracle::motor_oracle(&p, &activa),
        _ => motor_sqlite(&p, &activa),
    };
    bloquear(&est.activas).remove(&activa.registro);
    let aviso = *bloquear(&activa.aviso);
    json!({ "resultados": resultados, "aviso": aviso, "ms": inicio.elapsed().as_millis() as u64, "cancelado": activa.cancelado.load(Ordering::SeqCst), "tiempo_agotado": activa.vencido.load(Ordering::SeqCst) })
}

pub(crate) fn filas(
    cols: Vec<String>,
    filas: Vec<Vec<Option<String>>>,
    truncado: bool,
    ms: u128,
) -> Value {
    json!({ "tipo": "filas", "columnas": cols, "filas": filas, "truncado": truncado, "ms": ms as u64 })
}
pub(crate) fn afectadas(n: u64, mensaje: String, ms: u128) -> Value {
    json!({ "tipo": "afectadas", "afectadas": n, "mensaje": mensaje, "ms": ms as u64 })
}
pub(crate) fn error(mensaje: String, detalle: String, sentencia: &str, ms: u128) -> Value {
    json!({ "tipo": "error", "mensaje": mensaje, "detalle": detalle, "sentencia": sentencia.chars().take(120).collect::<String>(), "ms": ms as u64 })
}
pub(crate) fn motivo_corte(a: &Activa) -> Option<&'static str> {
    if a.vencido.load(Ordering::SeqCst) {
        Some("La consulta superó el tiempo máximo y se canceló.")
    } else if a.cancelado.load(Ordering::SeqCst) {
        Some("Consulta cancelada.")
    } else {
        None
    }
}

// ---- SQLite
