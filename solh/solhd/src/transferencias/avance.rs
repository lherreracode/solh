//! Avance de las subidas: el ayudante lo informa por su salida de errores y solhd lo anota y lo sirve.
use super::*;

// ---------------------------------------------------------------- avance de las subidas
// El ayudante cuenta los bytes que lee de los archivos que sube y los informa por la salida de errores («progreso ENVIADOS TOTAL»,
// como mucho cinco veces por segundo). solhd los guarda por el identificador que mandó la interfaz y los sirve en
// `/api/archivos/ftp/progreso`; además corta la subida si deja de avanzar (ver `operar_api`).
pub(super) static INFORMAR: AtomicBool = AtomicBool::new(false);
pub(super) static ENVIADOS: AtomicU64 = AtomicU64::new(0);
pub(super) static TOTAL: AtomicU64 = AtomicU64::new(0);
pub(super) static ULTIMO_AVISO: Mutex<Option<Instant>> = Mutex::new(None);

/// Escribe el avance si pasó el intervalo (o siempre, con `forzar`). También sirve de latido entre archivos de una carpeta.
pub(super) fn avisar(forzar: bool) {
    if !INFORMAR.load(Ordering::Relaxed) {
        return;
    }
    let mut ultimo = ULTIMO_AVISO.lock().unwrap_or_else(|e| e.into_inner());
    if !forzar && ultimo.is_some_and(|t| t.elapsed() < Duration::from_millis(200)) {
        return;
    }
    *ultimo = Some(Instant::now());
    let mut err = std::io::stderr().lock();
    let _ = writeln!(
        err,
        "progreso {} {}",
        ENVIADOS.load(Ordering::Relaxed),
        TOTAL.load(Ordering::Relaxed)
    );
    let _ = err.flush();
}

// ---------------------------------------------------------------- cancelar una subida
// La interfaz pide cancelar a solhd, que deja una marca; el ayudante la mira mientras lee y no renombra el temporal.
thread_local! {
    static MARCA: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn marca_de_cancelacion(id: &str) -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(format!("solh-cancelar-{id}"))
}

/// Desde ahora, la transferencia de este hilo se corta cuando aparezca `marca`.
pub(super) fn vigilar_cancelacion(marca: Option<PathBuf>) {
    MARCA.with(|m| *m.borrow_mut() = marca);
}

fn cancelada() -> bool {
    MARCA.with(|m| m.borrow().as_ref().is_some_and(|p| p.exists()))
}

/// Falla si el usuario canceló. Hay que llamarlo antes de publicar lo subido, porque `Contado` corta con un fin de archivo.
pub(super) fn comprobar_cancelacion() -> R<()> {
    if cancelada() {
        return msg("Subida cancelada.");
    }
    Ok(())
}

pub(super) fn cancelar(id: &str) -> crate::error::Resultado {
    use crate::error::Error;
    if !id_valido(id) {
        return Err(Error::Invalido("Identificador de subida no válido.".into()));
    }
    fs::write(marca_de_cancelacion(id), "").map_err(|e| Error::Http(500, e.to_string()))?;
    Ok(json!({ "ok": true }))
}

/// Lector que suma al avance lo que se lee del archivo local.
pub(super) struct Contado<'a>(pub(super) &'a mut File);
impl Read for Contado<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if cancelada() {
            return Ok(0);
        }
        let n = self.0.read(buf)?;
        ENVIADOS.fetch_add(n as u64, Ordering::Relaxed);
        avisar(false);
        Ok(n)
    }
}

/// Escritor que suma al avance lo que se baja del servidor.
pub(super) struct Recibido<'a>(pub(super) &'a mut File);
impl Write for Recibido<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.0.write(buf)?;
        ENVIADOS.fetch_add(n as u64, Ordering::Relaxed);
        avisar(false);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

/// Avance de una subida en curso, por el identificador que eligió la interfaz.
pub(super) struct Avance {
    pub(super) id: String,
    pub(super) enviados: u64,
    pub(super) total: u64,
}
pub(super) static AVANCES: Mutex<Vec<Avance>> = Mutex::new(Vec::new());
/// Sin avance (ni bytes ni archivos terminados) durante este tiempo, la subida se da por colgada y se corta.
pub(super) const PLAZO_SIN_AVANCE: Duration = Duration::from_secs(120);

pub(super) fn id_valido(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub(super) fn progreso(id: &str) -> crate::error::Resultado {
    if !id_valido(id) {
        return Err(crate::error::Error::Invalido(
            "Identificador de subida no válido.".into(),
        ));
    }
    let avances = AVANCES.lock().unwrap_or_else(|e| e.into_inner());
    Ok(match avances.iter().find(|a| a.id == id) {
        Some(a) => json!({ "enviados": a.enviados, "total": a.total }),
        None => json!({ "enviados": null, "total": null }),
    })
}

/// Un aviso «progreso ENVIADOS TOTAL» del ayudante: lo anota en `AVANCES` si hay identificador. Las demás líneas se ignoran.
pub(super) fn anotar_avance(linea: &str, id: Option<&str>) {
    let mut partes = linea
        .strip_prefix("progreso ")
        .unwrap_or("")
        .split(' ')
        .map(str::parse::<u64>);
    let (Some(Ok(enviados)), Some(Ok(total))) = (partes.next(), partes.next()) else {
        return;
    };
    let Some(id) = id else { return };
    let mut avances = AVANCES.lock().unwrap_or_else(|e| e.into_inner());
    match avances.iter_mut().find(|a| a.id == id) {
        Some(a) => {
            a.enviados = enviados;
            a.total = total;
        }
        None => avances.push(Avance {
            id: id.to_string(),
            enviados,
            total,
        }),
    }
}
