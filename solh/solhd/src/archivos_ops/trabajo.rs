use super::*;
use std::os::unix::fs::DirBuilderExt;

#[derive(Default)]
pub(crate) struct Trabajo {
    pub(crate) cancelar: AtomicBool,
    pub(crate) progreso: AtomicU64,
    pub(crate) total: AtomicU64,
    pub(crate) entradas: AtomicU64,
    /// Nombre del archivo que se está copiando ahora (lo muestra la ficha de progreso).
    pub(crate) actual: Mutex<String>,
    pub(crate) resultado: Mutex<Option<Resultado<Value>>>,
}

impl Trabajo {
    pub(crate) fn paso(&self) -> Resultado<()> {
        if self.cancelar.load(Ordering::Relaxed) {
            return Err(Error::Http(409, "Operación cancelada.".into()));
        }
        Ok(())
    }
    /// Un elemento más de una operación que puede ser tan grande como haga falta (copiar, mover a otro disco): se cuenta y se puede cancelar, pero
    /// no tiene tope, porque recorre de a una carpeta sin juntar las rutas en memoria.
    pub(crate) fn contar(&self) -> Resultado<()> {
        self.paso()?;
        self.entradas.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }
    /// Un elemento más de una operación que guarda lo que recorre (buscar, calcular tamaños) o de una selección: tiene el tope de `LIMITE`.
    pub(crate) fn entrada(&self) -> Resultado<()> {
        self.paso()?;
        if self.entradas.fetch_add(1, Ordering::Relaxed) >= LIMITE {
            return Err(Error::Http(
                413,
                "Se alcanzó el límite de elementos.".into(),
            ));
        }
        Ok(())
    }
}

pub fn iniciar(p: &http::Peticion, sis: &Sistema) -> Resultado<Value> {
    let datos: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| invalido("Petición de archivos no válida."))?;
    datos
        .as_object()
        .ok_or_else(|| invalido("Petición de archivos no válida."))?;
    let id = SIGUIENTE.fetch_add(1, Ordering::Relaxed);
    let trabajo = Arc::new(Trabajo {
        cancelar: AtomicBool::new(false),
        progreso: AtomicU64::new(0),
        total: AtomicU64::new(0),
        entradas: AtomicU64::new(0),
        actual: Mutex::new(String::new()),
        resultado: Mutex::new(None),
    });
    let mut trabajos = crate::bloquear(&TRABAJOS);
    if trabajos
        .values()
        .filter(|t| crate::bloquear(&t.resultado).is_none())
        .count()
        >= 8
    {
        return Err(Error::Http(
            409,
            "Hay demasiadas operaciones activas.".into(),
        ));
    }
    if trabajos.len() >= 64 {
        let viejos: Vec<_> = trabajos
            .iter()
            .filter(|(_, t)| crate::bloquear(&t.resultado).is_some())
            .take(16)
            .map(|(id, _)| *id)
            .collect();
        for viejo in viejos {
            trabajos.remove(&viejo);
        }
    }
    trabajos.insert(id, trabajo.clone());
    let sis = sis.clone();
    std::thread::spawn(move || {
        let resultado = operar(&datos, &trabajo, &sis);
        *crate::bloquear(&trabajo.resultado) = Some(resultado);
    });
    Ok(json!({"id": id}))
}

pub fn estado(id: &str, cancelar: bool) -> Resultado<Value> {
    let id = id
        .parse::<u64>()
        .map_err(|_| invalido("Operación no válida."))?;
    let t = TRABAJOS
        .lock()
        .unwrap()
        .get(&id)
        .cloned()
        .ok_or(Error::Http(404, "No existe esa operación.".into()))?;
    if cancelar {
        t.cancelar.store(true, Ordering::Relaxed);
    }
    let resultado = crate::bloquear(&t.resultado);
    Ok(
        json!({"terminado": resultado.is_some(), "bytes": t.progreso.load(Ordering::Relaxed),
        "total": t.total.load(Ordering::Relaxed), "elementos": t.entradas.load(Ordering::Relaxed),
        "actual": crate::bloquear(&t.actual).clone(),
        "resultado": resultado.as_ref().and_then(|r| r.as_ref().ok()),
        "error": resultado.as_ref().and_then(|r| r.as_ref().err()).map(|e| e.mensaje().to_string())}),
    )
}

pub(crate) fn texto<'a>(datos: &'a Value, clave: &str) -> &'a str {
    datos[clave].as_str().unwrap_or("")
}

pub(crate) fn rutas(datos: &Value) -> Resultado<Vec<&str>> {
    let rutas = datos["rutas"]
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= 1000)
        .ok_or_else(|| invalido("Selecciona entre 1 y 1000 elementos."))?;
    rutas
        .iter()
        .map(|v| v.as_str().ok_or_else(|| invalido("Ruta no válida.")))
        .collect()
}

pub(crate) fn operar(datos: &Value, t: &Trabajo, sis: &Sistema) -> Resultado<Value> {
    match texto(datos, "accion") {
        "copiar" | "mover" => transferir(datos, t),
        "buscar" | "tamanos" => explorar(datos, t),
        "comprimir" | "extraer" | "extraer-aqui" => comprimidos(datos, t),
        "convertir-mp3" => convertir_mp3(datos, t, sis),
        "descargar-youtube" => descargar_youtube(datos, t, sis),
        "restaurar" | "eliminar" | "vaciar" => gestionar_papelera(datos, t),
        "borrar" => {
            let seleccion = rutas(datos)?;
            if seleccion.len() != 1 {
                return Err(invalido("Elige un solo elemento para eliminar."));
            }
            let ruta = destino_modificable(seleccion[0])?;
            t.entrada()?;
            borrar(&ruta)?;
            Ok(json!({"hechos": 1}))
        }
        "papelera" => {
            let seleccion = rutas(datos)?
                .into_iter()
                .map(destino_modificable)
                .collect::<Resultado<Vec<_>>>()?;
            // Solo se copia si el elemento está en otro disco: la papelera vive en la carpeta personal.
            if let Some(casa) = editor::casa() {
                let base = preparar_papelera(&casa)?;
                let files = fs::canonicalize(base.join("files")).map_err(io)?;
                let bytes = tamano_de(&seleccion, &files, t, true)?;
                if bytes > 0 {
                    crate::sistema::comprobar_espacio(&files, bytes)?;
                }
            }
            let mut hechos = 0;
            for ruta in seleccion {
                t.entrada()?;
                editor::papelera_en(ruta, |origen, destino| {
                    mover_a(origen, destino, t, |ruta| publicar(ruta, destino, false))
                })
                .map_err(|e| {
                    let mensaje = format!("{hechos} enviados a la papelera. {}", e.mensaje());
                    e.con_mensaje(mensaje)
                })?;
                hechos += 1;
            }
            Ok(json!({"hechos": hechos}))
        }
        _ => Err(invalido("Operación desconocida.")),
    }
}

pub(crate) struct Temporal(pub(crate) PathBuf);
impl Temporal {
    pub(crate) fn nuevo(padre: &Path) -> Resultado<Self> {
        loop {
            let id = SIGUIENTE.fetch_add(1, Ordering::Relaxed);
            let ruta = padre.join(format!(".solh-archivos-{}-{id}", std::process::id()));
            match fs::DirBuilder::new().mode(0o700).create(&ruta) {
                Ok(()) => return Ok(Self(ruta)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(io(e)),
            }
        }
    }
}
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
