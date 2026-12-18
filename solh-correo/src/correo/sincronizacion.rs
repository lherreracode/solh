use super::*;

// ------------------------------------------------------------------ Carpetas

pub(super) fn carpetas(p: &Peticion) -> Resultado {
    let c = cuenta(p)?;
    Ok(json!({ "carpetas": almacen::carpetas(&c.id) }))
}

pub(super) fn crear_carpeta(p: &Peticion, piezas: &Piezas) -> Resultado {
    let v = cuerpo(p)?;
    let c = cuenta(p)?;
    let nombre = texto(&v, "nombre").trim();
    if nombre.is_empty()
        || nombre.len() > 200
        || nombre
            .chars()
            .any(|c| c.is_control() || c == '"' || c == '\\')
    {
        return Err(Error::Http(
            400,
            "El nombre de la carpeta no es válido.".into(),
        ));
    }
    let mut imap = conectar_imap(&c, piezas)?;
    imap.crear(nombre).map_err(|e| Error::Http(502, e))?;
    let filas: Vec<(String, String, String)> = imap.carpetas().map_err(|e| Error::Http(502, e))?;
    imap.desconectar();
    almacen::guardar_carpetas(&c.id, &filas).map_err(interno)?;
    Ok(json!({ "ok": true }))
}

// ------------------------------------------------------------------ Sincronización

pub(super) fn sincronizar(p: &Peticion, piezas: &Piezas) -> Resultado {
    let c = cuenta(p)?;
    let limite = p
        .param("limite")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(LIMITE_SYNC)
        .clamp(10, LIMITE_SYNC_MAX);
    let clave = clave_cuenta(&c, piezas)?;
    let mut m = bloquear(&piezas.estado.trabajos);
    if let Some((id, _)) = m
        .iter()
        .find(|(_, t)| t.cuenta == c.id && !t.fin.load(Ordering::Relaxed))
    {
        return Ok(json!({ "trabajo": id, "reutilizado": true }));
    }
    if m.len() >= 12 {
        let mut viejos: Vec<(String, Instant)> = m
            .iter()
            .filter(|(_, t)| t.fin.load(Ordering::Relaxed))
            .map(|(k, t)| (k.clone(), t.inicio))
            .collect();
        viejos.sort_by_key(|x| x.1);
        for (k, _) in viejos.into_iter().take(6) {
            m.remove(&k);
        }
    }
    let id = format!("t{}", CONTADOR.fetch_add(1, Ordering::Relaxed) + 1);
    let t = Arc::new(Trabajo {
        cuenta: c.id.clone(),
        fase: Mutex::new("Preparando…".into()),
        hechos: AtomicU64::new(0),
        total: AtomicU64::new(0),
        nuevos: AtomicU64::new(0),
        fin: AtomicBool::new(false),
        error: Mutex::new(String::new()),
        inicio: Instant::now(),
    });
    m.insert(id.clone(), Arc::clone(&t));
    drop(m);
    let (cuenta, piezas) = (c.clone(), piezas.clone());
    // Con el entorno de esta petición: en las pruebas, la base temporal; sin esto escribía en la carpeta personal de verdad.
    crate::entorno::hilo(move || {
        let resultado = sincronizar_red(&cuenta, &clave, limite, &t, &piezas);
        match resultado {
            Ok(nuevos) => {
                t.nuevos.store(nuevos, Ordering::Relaxed);
                *bloquear(&t.fase) = "Listo".into();
            }
            Err(e) => *bloquear(&t.error) = e,
        }
        // Se drene o no la sincronización de IMAP, una reconexión es buena ocasión para reanudar
        // los envíos vencidos de la cola.
        let enviados = procesar_salida(&cuenta, &clave, &piezas);
        if enviados > 0 {
            *bloquear(&t.fase) = format!("Listo. {} mensajes enviados desde la cola.", enviados);
        }
        t.fin.store(true, Ordering::Relaxed);
    });
    Ok(json!({ "trabajo": id }))
}

pub(super) fn consultar_trabajo(p: &Peticion, piezas: &Piezas) -> Resultado {
    let id = p.param("id").unwrap_or("");
    let t = bloquear(&piezas.estado.trabajos)
        .get(id)
        .cloned()
        .ok_or(Error::Http(404, "Ese trabajo ya no existe.".into()))?;
    Ok(trabajo_json(&t))
}

pub(super) fn sincronizar_red(
    c: &config::Cuenta,
    clave: &str,
    limite: usize,
    t: &Trabajo,
    piezas: &Piezas,
) -> Result<u64, String> {
    paso(t, "Conectando…", 0, 1);
    let mut imap = abrir_imap(c, piezas.red.as_ref()).map_err(|e| e.mensaje().to_string())?;
    autenticar_imap(c, imap.as_mut(), clave).map_err(|e| e.mensaje().to_string())?;
    paso(t, "Listando carpetas…", 0, 1);
    let carpetas = imap.carpetas()?;
    let filas: Vec<(String, String, String)> = carpetas
        .iter()
        .filter(|(_, _, flags)| !flags.to_ascii_lowercase().contains("\\noselect"))
        .cloned()
        .collect();
    almacen::guardar_carpetas(&c.id, &filas)?;
    // Se sincroniza la bandeja de entrada y las carpetas especiales; el resto se abre a pedido.
    let mut elegidas: Vec<String> = Vec::new();
    for (nombre, _, flags) in &filas {
        let f = flags.to_ascii_lowercase();
        let especial = f.contains("\\inbox")
            || f.contains("\\sent")
            || f.contains("\\drafts")
            || f.contains("\\trash")
            || f.contains("\\archive")
            || f.contains("\\junk");
        if especial || nombre.eq_ignore_ascii_case("inbox") {
            elegidas.push(nombre.clone());
        }
    }
    if elegidas.is_empty() {
        elegidas.push("INBOX".to_string());
    }
    // Un movimiento pendiente puede venir de una carpeta que no se sincroniza por defecto.
    for carpeta in almacen::pendientes_carpetas(&c.id) {
        if !elegidas.contains(&carpeta) {
            elegidas.push(carpeta);
        }
    }
    let total_pasos = elegidas.len() as u64;
    let mut nuevos = 0;
    for (i, carpeta) in elegidas.iter().enumerate() {
        paso(
            t,
            &format!("Sincronizando «{}»…", carpeta),
            i as u64,
            total_pasos,
        );
        let (uidvalidez, _) = match imap.seleccionar(carpeta) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let conocida = almacen::uidvalidez(&c.id, carpeta);
        if uidvalidez > 0 && conocida.is_some() && conocida != Some(uidvalidez) {
            // UIDVALIDITY cambió: los UID viejos ya no significan lo mismo. Se reconstruye la caché
            // y se descartan las operaciones pendientes: aplicarlas a los UID nuevos sería peligroso.
            almacen::descartar_pendientes(&c.id, carpeta)?;
            almacen::vaciar_carpeta(&c.id, carpeta)?;
        }
        if uidvalidez > 0 {
            almacen::fijar_uidvalidez(&c.id, carpeta, uidvalidez)?;
        }
        let todos = imap.buscar_todos()?;
        let conocidos: HashSet<i64> = almacen::uids_conocidos(&c.id, carpeta)
            .into_iter()
            .collect();
        let desde = todos.len().saturating_sub(limite);
        let pendientes: Vec<i64> = todos[desde..]
            .iter()
            .copied()
            .filter(|u| !conocidos.contains(u))
            .collect();
        let recientes = todos[desde..].to_vec();
        let mut movidos: HashSet<i64> = HashSet::new();
        for lote in pendientes.chunks(40) {
            let cabeceras = imap.cabeceras(lote)?;
            let filas: Vec<almacen::Cabecera> = cabeceras
                .into_iter()
                .map(|h| {
                    let campos = mime::Cabeceras::parse(&h.cabecera);
                    almacen::Cabecera {
                        uid: h.uid,
                        asunto: mime::cabecera(campos.get("subject").unwrap_or("")),
                        de: mime::cabecera(campos.get("from").unwrap_or("")),
                        para: mime::cabecera(campos.get("to").unwrap_or("")),
                        cc: mime::cabecera(campos.get("cc").unwrap_or("")),
                        fecha: mime::fecha(campos.get("date").unwrap_or("")),
                        tamano: h.tamano,
                        flags: h.flags,
                        extracto: String::new(),
                    }
                })
                .collect();
            nuevos += filas.iter().filter(|f| !f.flags.contains("\\Seen")).count() as u64;
            almacen::guardar_cabeceras(&c.id, carpeta, &filas)?;
            // Los filtros actúan sobre las cabeceras tal como llegan. Si uno mueve el mensaje, se anota
            // su UID para no volver a insertarlo en la carpeta de origen al refrescar las marcas.
            let (_, fuera) = filtros::aplicar_a_lote(&c.id, carpeta, &filas);
            movidos.extend(fuera);
        }
        // Las cabeceras que ya estaban se refrescan si el servidor cambió sus marcas.
        let visibles: Vec<i64> = recientes
            .iter()
            .copied()
            .filter(|u| !movidos.contains(u))
            .collect();
        if !visibles.is_empty() {
            if let Ok(cabeceras) = imap.cabeceras(&visibles) {
                let filas: Vec<almacen::Cabecera> = cabeceras
                    .into_iter()
                    .map(|h| {
                        let campos = mime::Cabeceras::parse(&h.cabecera);
                        almacen::Cabecera {
                            uid: h.uid,
                            asunto: mime::cabecera(campos.get("subject").unwrap_or("")),
                            de: mime::cabecera(campos.get("from").unwrap_or("")),
                            para: mime::cabecera(campos.get("to").unwrap_or("")),
                            cc: mime::cabecera(campos.get("cc").unwrap_or("")),
                            fecha: mime::fecha(campos.get("date").unwrap_or("")),
                            tamano: h.tamano,
                            flags: h.flags,
                            extracto: String::new(),
                        }
                    })
                    .collect();
                if !filas.is_empty() {
                    almacen::guardar_cabeceras(&c.id, carpeta, &filas)?;
                }
            }
        }
        almacen::marcar_sincronizada(&c.id, carpeta, recientes.len() as i64)?;
        // Las acciones locales pendientes se aplican ahora que sabemos que el buzón sigue siendo el mismo.
        aplicar_pendientes(c, carpeta, imap.as_mut());
    }
    imap.desconectar();
    paso(t, "Listo", total_pasos, total_pasos);
    Ok(nuevos)
}

/// Aplica al servidor las marcas y movimientos que se hicieron en este equipo mientras no había red.
/// Si UIDVALIDITY cambió, `sincronizar_red` ya descartó las operaciones de esta carpeta.
pub(super) fn aplicar_pendientes(c: &config::Cuenta, carpeta: &str, imap: &mut dyn Buzon) {
    let actual = almacen::uidvalidez(&c.id, carpeta);
    for p in almacen::pendientes_de(&c.id, carpeta) {
        if p.uidvalidez.is_some() && actual.is_some() && p.uidvalidez != actual {
            // No se aplican acciones pensadas para otro buzón, aunque la sincronización no lo haya vaciado.
            let _ = almacen::resolver_pendiente(p.id);
            continue;
        }
        let datos: Value = serde_json::from_str(&p.datos).unwrap_or_else(|_| json!({}));
        let aplicada = match p.clase.as_str() {
            "marcar" => {
                let flag = datos["flag"].as_str().unwrap_or("\\Seen");
                let poner = datos["poner"].as_bool().unwrap_or(true);
                imap.marcar(p.uid, flag, poner).is_ok()
            }
            "mover" => {
                let destino = datos["destino"].as_str().unwrap_or("");
                if destino.is_empty() {
                    true
                } else if !imap.existe(p.uid) {
                    // El mensaje ya no está en el origen: un intento anterior terminó el movimiento.
                    true
                } else {
                    imap.copiar(p.uid, destino)
                        .and_then(|_| imap.marcar(p.uid, "\\Deleted", true))
                        .and_then(|_| imap.expurgar(p.uid))
                        .is_ok()
                }
            }
            _ => true,
        };
        if aplicada {
            let _ = almacen::resolver_pendiente(p.id);
        }
    }
}
