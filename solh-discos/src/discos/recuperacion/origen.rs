//! Etapa 2: recuperar desde un dispositivo extraíble.
//!
//! El dispositivo se abre solo para leer (`Udisks::abrir_origen`), se copia entero a una imagen nueva en la carpeta privada del trabajo y
//! esa imagen pasa por el mismo análisis que una imagen importada. El original nunca se monta, formatea ni escribe, y no se vuelve a leer
//! para analizar. Mientras dura el trabajo, formatear y grabar quedan bloqueados (`hay_trabajo_activo`).

use super::*;

/// Lo que se lee y se escribe de una vez.
pub(super) const BLOQUE: usize = 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum FalloCopia {
    Cancelado,
    /// El dispositivo dio un error de lectura tras `.0` bytes.
    Lectura(u64),
    /// El dispositivo dejó de entregar datos (se desconectó o tiene menos de lo anunciado) tras `.0` bytes.
    Corto(u64),
    Escritura(String),
}

/// Copia `total` bytes del origen a `destino`. Los bloques de ceros quedan como huecos del archivo (el contenido leído es el mismo).
/// Ante el primer error de lectura se detiene: no reintenta ni salta sectores, para no castigar un medio dañado.
pub fn copiar(
    origen: &mut dyn Read,
    destino: &mut File,
    total: u64,
    cancelar: &AtomicBool,
    avance: &mut dyn FnMut(u64),
) -> Result<(), FalloCopia> {
    let escritura = |e: std::io::Error| FalloCopia::Escritura(e.to_string());
    let mut buf = vec![0u8; BLOQUE];
    let mut hecho = 0u64;
    while hecho < total {
        if cancelar.load(Relaxed) {
            return Err(FalloCopia::Cancelado);
        }
        let pedir = usize::try_from(total - hecho).map_or(BLOQUE, |r| r.min(BLOQUE));
        let n = match origen.read(&mut buf[..pedir]) {
            Ok(0) => return Err(FalloCopia::Corto(hecho)),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(FalloCopia::Lectura(hecho)),
        };
        if buf[..n].iter().all(|b| *b == 0) {
            destino
                .seek(SeekFrom::Current(n as i64))
                .map_err(escritura)?;
        } else {
            destino.write_all(&buf[..n]).map_err(escritura)?;
        }
        hecho += n as u64;
        avance(hecho);
    }
    destino.set_len(total).map_err(escritura)?;
    destino.sync_all().map_err(escritura)
}

/// Espacio que hace falta: la imagen y, en el peor caso, otro tanto de resultados (más un margen). Imagen y resultados van al mismo volumen.
pub fn espacio_necesario(tamano: u64) -> u64 {
    tamano.saturating_mul(2).saturating_add(MARGEN_ESPACIO)
}

/// El dispositivo elegido contra los discos de ahora. Es la barrera antes de abrirlo: se llama al preparar el plan y otra vez al arrancar.
/// A diferencia de formatear, sirve cualquier disco conectado (también un SATA interno) menos el del sistema en marcha, y uno protegido contra
/// escritura es ideal para leer. Que se pueda abrir un disco interno lo decide polkit (solo el servicio de Discos) y este código solo lo lee.
pub fn validar_origen<'a>(
    ruta: &str,
    tamano: u64,
    serie: Option<&str>,
    discos: &'a [Disco],
) -> Result<&'a Disco, Error> {
    let Some(d) = discos.iter().find(|d| d.ruta == ruta) else {
        let es_particion = discos
            .iter()
            .any(|d| d.particiones.iter().any(|x| x.ruta == ruta));
        return Err(if es_particion {
            Error::Http(
                400,
                "Elige el dispositivo completo, no una partición.".into(),
            )
        } else {
            Error::Http(
                404,
                "No se encontró ese dispositivo (¿se desconectó?).".into(),
            )
        });
    };
    let no = |m: &str| {
        Error::Http(
            403,
            format!("No se puede recuperar desde este dispositivo: {m}"),
        )
    };
    if d.sistema {
        return Err(no("es el disco del sistema en marcha."));
    }
    if d.tamano == 0 {
        return Err(no("no tiene medio (tamaño 0)."));
    }
    if d.tamano != tamano {
        return Err(Error::Http(
            409,
            "El tamaño del dispositivo cambió desde que lo elegiste; vuelve a elegirlo.".into(),
        ));
    }
    if d.serie.is_some() && d.serie.as_deref() != serie {
        return Err(Error::Http(
            409,
            "El dispositivo no es el que elegiste (otro número de serie); vuelve a elegirlo."
                .into(),
        ));
    }
    if !d.montajes.is_empty()
        || d.particiones
            .iter()
            .any(|x| !x.montajes.is_empty() || x.tiene_hijos)
    {
        return Err(Error::Http(409, "El dispositivo está en uso: desmóntalo y cierra sus volúmenes antes. SOLH no lo monta ni lo toca.".into()));
    }
    Ok(d)
}

/// ¿Los resultados se guardarían en el mismo disco que se va a leer? Se toma el montaje más específico que contiene la carpeta de trabajo y se mira de
/// qué disco es. Copiar un disco sobre sí mismo cambia lo que se está leyendo.
pub fn destino_en_el_disco(base: &Path, disco: &Disco, discos: &[Disco]) -> bool {
    let base = std::fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    discos
        .iter()
        .flat_map(|d| {
            d.montajes
                .iter()
                .chain(d.particiones.iter().flat_map(|p| p.montajes.iter()))
                .map(move |m| (d.ruta.as_str(), m))
        })
        .filter(|(_, m)| base.starts_with(m.as_str()))
        .max_by_key(|(_, m)| m.len())
        .is_some_and(|(ruta, _)| ruta == disco.ruta)
}

fn volumen_del_origen(dev: u64, disco: &Disco) -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::iter::once(disco.ruta.as_str())
        .chain(disco.particiones.iter().map(|p| p.ruta.as_str()))
        .any(|ruta| {
            std::fs::metadata(ruta)
                .is_ok_and(|m| m.file_type().is_block_device() && m.rdev() == dev)
        })
}

/// Un destino bajo `/run/media` o `/media` tiene que estar dentro de una unidad montada: si no, se escribiría en la carpeta vacía del montaje,
/// que está en el disco del sistema.
pub(super) fn verificar_montaje_destino(ruta: &Path, discos: &[Disco]) -> Result<(), Error> {
    for media in [Path::new("/run/media"), Path::new("/media")] {
        verificar_montaje_en(media, ruta, discos)?;
    }
    Ok(())
}

fn verificar_montaje_en(media: &Path, ruta: &Path, discos: &[Disco]) -> Result<(), Error> {
    if ruta.starts_with(media)
        && !discos
            .iter()
            .flat_map(|d| {
                d.montajes
                    .iter()
                    .chain(d.particiones.iter().flat_map(|p| p.montajes.iter()))
            })
            .map(Path::new)
            .any(|montaje| {
                montaje != media && montaje.starts_with(media) && ruta.starts_with(montaje)
            })
    {
        return Err(Error::Http(
            409,
            "Monta la unidad de destino antes de guardar el respaldo.".into(),
        ));
    }
    Ok(())
}

fn mismo_disco() -> Error {
    Error::Http(409, "Tus resultados se guardan en ese mismo disco: no se puede copiar un disco sobre sí mismo. Elige otro.".into())
}

/// Los discos que se pueden elegir como origen: todos los conectados menos el del sistema y el que guarda los resultados. Un disco montado figura
/// (la interfaz avisa que hay que desmontarlo), pero `validar_origen` lo rechaza al preparar el plan.
pub(super) fn dispositivos(sis: &Sistema, est: &Estado, base: &Path) -> Resultado {
    let discos = discos_de(&lsblk(sis, est)?);
    let lista: Vec<Value> = discos
        .iter()
        .filter(|d| !d.sistema && d.tamano > 0 && !destino_en_el_disco(base, d, &discos))
        .map(|d| {
            let mut v = json_disco(d);
            v["extraible"] = json!(d.extraible);
            v
        })
        .collect();
    Ok(json!({ "dispositivos": lista }))
}

fn sin_espacio(libre: u64, necesita: u64, elegido: bool) -> Error {
    let lugar = if elegido {
        "el destino"
    } else {
        "tu carpeta personal"
    };
    Error::Http(409, format!("No hay espacio suficiente en {lugar}: la copia del dispositivo y los resultados necesitan hasta {necesita} bytes y hay {libre}."))
}

pub(super) fn crear_plan_fisico(v: &Value, sis: &Sistema, est: &Estado, base: &Path) -> Resultado {
    let ruta = v["dispositivo"]
        .as_str()
        .filter(|r| r.len() <= 64)
        .ok_or(Error::Http(400, "Dispositivo no válido.".into()))?;
    let tamano = v["tamano"].as_u64().unwrap_or(0);
    let serie = v["serie"].as_str().filter(|s| !s.is_empty());
    let (metodo, tipos) = metodo_y_tipos(v)?;
    let discos = discos_de(&lsblk(sis, est)?);
    let d = validar_origen(ruta, tamano, serie, &discos)?;
    let destino = match &v["destino"] {
        Value::Null => None,
        v => {
            let texto = v
                .as_str()
                .ok_or(Error::Http(400, "Elige una carpeta de destino.".into()))?;
            let (ruta, carpeta) = abrir_destino(texto, &destinos_permitidos(), base)?;
            let m = carpeta
                .metadata()
                .map_err(|e| Error::io(&e, "identificar el destino"))?;
            Some((ruta, m.dev(), m.ino(), carpeta))
        }
    };
    let ruta_destino = destino
        .as_ref()
        .map(|(ruta, _, _, _)| ruta.as_path())
        .unwrap_or(base);
    if destino_en_el_disco(ruta_destino, d, &discos)
        || destino
            .as_ref()
            .is_some_and(|(_, dev, _, _)| volumen_del_origen(*dev, d))
    {
        return Err(mismo_disco());
    }
    if destino.is_some() {
        verificar_montaje_destino(ruta_destino, &discos)?;
    }
    let libre = espacio_libre(
        &destino
            .as_ref()
            .map(|(_, _, _, f)| ruta_abierta(f))
            .unwrap_or_else(|| base.into()),
    )
    .unwrap_or(0);
    let necesita = espacio_necesario(d.tamano);
    if libre < necesita {
        return Err(sin_espacio(libre, necesita, destino.is_some()));
    }
    let id = id_nuevo()?;
    let elegida = destino.as_ref().map(|(ruta, _, _, _)| ruta.clone());
    {
        let mut g = bloquear(&est.planes);
        g.retain(PlanRecuperacion::vigente);
        while g.len() >= MAX_PLANES {
            g.remove(0);
        }
        g.push(PlanRecuperacion {
            id: id.clone(),
            fuente: Fuente::Dispositivo {
                ruta: d.ruta.clone(),
                tamano: d.tamano,
                serie: d.serie.clone(),
                destino: destino.map(|(ruta, dev, ino, _)| (ruta, dev, ino)),
            },
            tipos: tipos.clone(),
            metodo,
            creado: SystemTime::now(),
        });
    }
    let mut avisos = vec![
        if elegida.is_some() {
            "SOLH solo lee el dispositivo: guarda la imagen completa y los archivos recuperados en el destino elegido."
        } else {
            "SOLH solo lee el dispositivo: no lo monta, formatea ni escribe. Primero lo copia entero a una imagen en tu carpeta personal y analiza la copia."
        },
        "No lo desconectes durante la copia. Si hay errores de lectura, la copia se detiene y no se insiste sobre el original.",
        "Deja de usar el dispositivo: no guardes archivos en él ni lo formatees.",
        "No se puede recuperar lo que ya se sobrescribió, y no se promete ningún porcentaje de éxito.",
        "Los resultados son candidatos: pueden incluir archivos que no estaban borrados, privados, dañados o duplicados.",
    ];
    avisos.extend(avisos_del_metodo(metodo));
    let mut respuesta = json!({
        "plan": id, "metodo": metodo.clave(), "origen": { "dispositivo": d.ruta, "nombre": d.nombre, "modelo": d.modelo, "tamano": d.tamano }, "tipos": tipos,
        "necesita": necesita, "libre": libre, "vence_en": VIDA_PLAN.as_secs(),
        "avisos": avisos,
    });
    if let Some(elegida) = elegida {
        respuesta["destino"] = json!(elegida);
    }
    Ok(respuesta)
}

pub(super) fn reabrir_destino(
    (ruta, dev, ino): &(PathBuf, u64, u64),
    permitidos: &[PathBuf],
    base: &Path,
) -> Result<(PathBuf, File), Error> {
    let (actual, carpeta) = abrir_destino(&ruta.to_string_lossy(), permitidos, base)?;
    let m = carpeta
        .metadata()
        .map_err(|e| Error::io(&e, "identificar el destino"))?;
    if &actual != ruta || m.dev() != *dev || m.ino() != *ino {
        return Err(Error::Http(
            409,
            "La carpeta de destino cambió: vuelve a preparar la recuperación.".into(),
        ));
    }
    Ok((actual, carpeta))
}

/// Arranca la copia y el análisis de un plan de dispositivo (ya gastado por el llamador).
pub(super) fn iniciar_fisico(
    sis: &Sistema,
    u: &dyn Udisks,
    est: &Estado,
    base: &Path,
    plan: &PlanRecuperacion,
) -> Resultado {
    let Fuente::Dispositivo {
        ruta,
        tamano,
        serie,
        destino,
    } = &plan.fuente
    else {
        return Err(Error::Http(500, "El plan no es de un dispositivo.".into()));
    };
    // el mismo candado que formatear y grabar: no se puede empezar una cosa mientras otra revisa si hay trabajos
    let _operacion = bloquear(&est.operaciones);
    if est.hay_trabajo_activo() {
        return Err(Error::Http(
            409,
            "Ya hay un trabajo en curso; espera a que termine o cancélalo.".into(),
        ));
    }
    let discos = discos_de(&lsblk(sis, est)?);
    let d = validar_origen(ruta, *tamano, serie.as_deref(), &discos)?;
    let externa = destino
        .as_ref()
        .map(|d| reabrir_destino(d, &destinos_permitidos(), base))
        .transpose()?;
    if destino_en_el_disco(
        externa
            .as_ref()
            .map(|(ruta, _)| ruta.as_path())
            .unwrap_or(base),
        d,
        &discos,
    ) || destino
        .as_ref()
        .is_some_and(|(_, dev, _)| volumen_del_origen(*dev, d))
    {
        return Err(mismo_disco());
    }
    if let Some((ruta, _)) = &externa {
        verificar_montaje_destino(ruta, &discos)?;
    }
    let volumen = externa
        .as_ref()
        .map(|(_, f)| ruta_abierta(f))
        .unwrap_or_else(|| base.into());
    let (libre, necesita) = (
        espacio_libre(&volumen).unwrap_or(0),
        espacio_necesario(*tamano),
    );
    if libre < necesita {
        return Err(sin_espacio(libre, necesita, destino.is_some()));
    }
    let mut origen = u.abrir_origen(&d.ruta).map_err(|m| Error::Http(409, m))?;
    if origen
        .tamano()
        .map_err(|e| Error::io(&e, "medir el dispositivo"))?
        != *tamano
    {
        return Err(Error::Http(
            409,
            "El dispositivo no tiene el tamaño que se anunció; vuelve a elegirlo.".into(),
        ));
    }
    let id = id_nuevo()?;
    use std::os::unix::fs::DirBuilderExt;
    let local = base.join(&id);
    let crear = |dir: &Path| {
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(dir)
            .map_err(|e| Error::io(&e, "crear la carpeta del trabajo"))
    };
    crear(&local)?;
    let (dir, ancla) = if let Some((padre, f)) = externa {
        let ruta = ruta_abierta(&f).join(format!("solh-recuperacion-{id}"));
        crear(&ruta)?;
        let ancla =
            abrir_carpeta(&ruta).map_err(|e| Error::io(&e, "abrir la carpeta del trabajo"))?;
        let m = ancla
            .metadata()
            .map_err(|e| Error::io(&e, "identificar la carpeta del trabajo"))?;
        if m.mode() & 0o077 != 0 {
            return Err(Error::Http(
                403,
                "La unidad no permite crear una carpeta privada para el respaldo.".into(),
            ));
        }
        guardar_atomico(
            &local.join("destino.json"),
            json!({ "padre": padre, "dev": m.dev(), "ino": m.ino() })
                .to_string()
                .as_bytes(),
        )
        .map_err(|e| Error::io(&e, "guardar la ubicación del trabajo"))?;
        (ruta_abierta(&ancla), Some(ancla))
    } else {
        (local, None)
    };
    let rec = Arc::new(Recup {
        estado: Mutex::new(EstadoRec {
            estado: Situacion::Adquiriendo,
            mensaje: "Copiando el dispositivo (solo lectura)…".into(),
            codigo: None,
            imagen: d.nombre.clone(),
            tamano: *tamano,
            tipos: plan.tipos.clone(),
            encontrados: 0,
            bytes: 0,
            adquirido: 0,
            inicio: Instant::now(),
            fin: None,
        }),
        cancelar: AtomicBool::new(false),
    });
    {
        let mut g = bloquear(&est.recuperaciones);
        g.push((id.clone(), rec.clone()));
        while g.len() > MAX_TRABAJOS_GUARDADOS {
            g.remove(0);
        }
    }
    let _ = guardar_atomico(
        &dir.join("estado.json"),
        bloquear(&rec.estado).json(&id).to_string().as_bytes(),
    );
    let (sis, rec2, tipos, id2, metodo) = (
        sis.clone(),
        rec.clone(),
        plan.tipos.clone(),
        id.clone(),
        plan.metodo,
    );
    std::thread::spawn(move || {
        let conservar = ancla.is_some();
        copiar_y_analizar(
            sis,
            rec2,
            &mut *origen,
            dir,
            id2,
            Busqueda { tipos, metodo },
            conservar,
        );
        drop(ancla);
    });
    Ok(json!({ "trabajo": id }))
}

/// Cómo termina la copia cuando no sale bien.
pub fn fallo_copia(f: &FalloCopia, tamano: u64) -> (Situacion, &'static str, String) {
    match f {
        FalloCopia::Cancelado => (Situacion::Cancelado, "cancelado", "Cancelado: la copia parcial se borró y el dispositivo no se tocó.".into()),
        FalloCopia::Lectura(n) => (Situacion::Fallido, "origen_error", format!(
            "No se pudo leer todo el dispositivo (se leyeron {n} de {tamano} bytes). La imagen quedó incompleta, se borró y no se analizó. \
             No insistas con el original: si los datos son críticos, consulta a un servicio especializado.")),
        FalloCopia::Corto(n) => (Situacion::Fallido, "origen_corto", format!(
            "El dispositivo dejó de entregar datos (¿se desconectó?) tras {n} de {tamano} bytes. La imagen quedó incompleta, se borró y no se analizó.")),
        FalloCopia::Escritura(m) => (Situacion::Fallido, "escritura", format!("No se pudo guardar la imagen: {m}")),
    }
}

/// Deja el estado final de un trabajo que no llegó al análisis, primero en disco y después en memoria.
fn cerrar(
    rec: &Recup,
    dir: &Path,
    id: &str,
    estado: Situacion,
    codigo: &'static str,
    mensaje: String,
) {
    let mut f = bloquear(&rec.estado).clone();
    f.estado = estado;
    f.codigo = Some(codigo);
    f.mensaje = mensaje;
    f.fin = Some(Instant::now());
    let _ = guardar_atomico(&dir.join("estado.json"), f.json(id).to_string().as_bytes());
    *bloquear(&rec.estado) = f;
}

/// Qué se busca en la copia y con qué método.
pub(super) struct Busqueda {
    pub(super) tipos: Vec<&'static str>,
    pub(super) metodo: Metodo,
}

/// Una copia incompleta no se presenta como respaldo. La copia completa elegida se conserva, incluso si el análisis falla.
pub(super) fn copiar_y_analizar(
    sis: Sistema,
    rec: Arc<Recup>,
    origen: &mut dyn Read,
    dir: PathBuf,
    id: String,
    busqueda: Busqueda,
    conservar: bool,
) {
    let Busqueda { tipos, metodo } = busqueda;
    let tamano = bloquear(&rec.estado).tamano;
    let imagen = dir.join("imagen.raw");
    let parcial = dir.join("imagen.raw.parcial");
    let resultado = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&parcial)
        .map_err(|e| FalloCopia::Escritura(e.to_string()))
        .and_then(|mut destino| {
            copiar(origen, &mut destino, tamano, &rec.cancelar, &mut |h| {
                bloquear(&rec.estado).adquirido = h
            })
        })
        .and_then(|()| {
            std::fs::rename(&parcial, &imagen).map_err(|e| FalloCopia::Escritura(e.to_string()))
        });
    let identidad = match resultado {
        Ok(()) => std::fs::metadata(&imagen)
            .map(|m| Identidad::de(&m))
            .map_err(|e| FalloCopia::Escritura(e.to_string())),
        Err(f) => Err(f),
    };
    match identidad {
        Ok(identidad) => {
            {
                // una cancelación que llegó justo al terminar la copia se respeta: `correr` la ve en la bandera
                let mut e = bloquear(&rec.estado);
                if e.estado == Situacion::Adquiriendo {
                    e.estado = Situacion::Analizando;
                    e.mensaje = "Buscando archivos…".into();
                }
            }
            let motor = match metodo {
                Metodo::Firmas => {
                    Motor::Firmas(Box::new(orden_photorec(&imagen, tamano, &tipos, &dir)))
                }
                Metodo::Nombres => Motor::Nombres,
            };
            correr(
                sis,
                rec,
                Lanzado {
                    id,
                    dir,
                    motor,
                    imagen: imagen.clone(),
                    identidad,
                    presupuesto: tamano.saturating_add(16 * 1024 * 1024),
                },
            );
            if !conservar {
                let _ = std::fs::remove_file(&imagen);
            }
        }
        Err(f) => {
            let _ = std::fs::remove_file(&parcial);
            let (estado, codigo, mensaje) = fallo_copia(&f, tamano);
            cerrar(&rec, &dir, &id, estado, codigo, mensaje);
        }
    }
}
