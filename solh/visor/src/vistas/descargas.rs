//! Descargas: el cupo por minuto, los destinos en curso, la carpeta y el nombre seguro de cada archivo y los avisos al shell.
//! Todo corre en el hilo de interfaz de CEF.
use super::*;

thread_local! {
    /// Descargas en curso: para cancelarlas desde el shell.
    pub(super) static DESCARGAS: RefCell<HashMap<u32, DownloadItemCallback>> = RefCell::new(HashMap::new());
    pub(super) static ULTIMO_AVISO: RefCell<HashMap<u32, Instant>> = RefCell::new(HashMap::new());
    /// Destino de cada descarga en curso: el archivo todavía no existe y otra no puede tomar el mismo nombre.
    pub(super) static DESTINOS: RefCell<HashMap<u32, PathBuf>> = RefCell::new(HashMap::new());
    pub(super) static RECHAZADAS: RefCell<HashSet<u32>> = RefCell::new(HashSet::new());
    /// Cuándo empezaron las descargas del último minuto.
    pub(super) static INICIOS: RefCell<VecDeque<Instant>> = const { RefCell::new(VecDeque::new()) };
}

/// Una página puede pedir descargas sin que nadie haga clic: entre todas las vistas empiezan como mucho estas por minuto.
pub(super) const CUPO: usize = 20;

pub(super) fn admitir_descarga(inicios: &mut VecDeque<Instant>, ahora: Instant) -> bool {
    while inicios
        .front()
        .is_some_and(|t| ahora.duration_since(*t) >= Duration::from_secs(60))
    {
        inicios.pop_front();
    }
    let admitida = inicios.len() < CUPO;
    if admitida {
        inicios.push_back(ahora);
    }
    admitida
}

/// Cada cuánto se avisa el progreso, como mucho: el panel no necesita más y cada aviso es un evento en la página del escritorio.
pub(super) const CADA: Duration = Duration::from_millis(250);

pub fn hay_descargas() -> bool {
    DESCARGAS.with(|d| !d.borrow().is_empty())
}

pub fn cancelar_descarga(id: u32) {
    if let Some(cb) = DESCARGAS.with(|d| d.borrow().get(&id).cloned()) {
        cb.cancel();
    }
}

/// Nombre de archivo seguro para una descarga: solo el último componente, sin puntos al principio ni caracteres de control.
pub fn nombre_seguro(sugerido: &str) -> String {
    let base = sugerido.rsplit(['/', '\\']).next().unwrap_or("");
    let limpio: String = base.chars().filter(|c| !c.is_control()).collect();
    let limpio = limpio.trim().trim_start_matches('.');
    let mut nombre: String = limpio.chars().take(200).collect();
    if nombre.is_empty() {
        nombre = "descarga".into();
    }
    nombre
}

/// Primer nombre libre: `a.txt`, `a (1).txt`, `a (2).txt`… `None` si no queda ninguno: antes que pisar un archivo, no se descarga. Un enlace roto cuenta
/// como ocupado, para no escribir donde apunta.
pub fn ruta_libre(dir: &Path, nombre: &str, reservada: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let (raiz, ext) = match nombre.rfind('.') {
        Some(i) if i > 0 => (&nombre[..i], &nombre[i..]),
        _ => (nombre, ""),
    };
    std::iter::once(dir.join(nombre))
        .chain((1..1000).map(|n| dir.join(format!("{raiz} ({n}){ext}"))))
        .find(|p| p.symlink_metadata().is_err() && !reservada(p))
}

/// Dónde se guardan las descargas: `~/Descargas` (o `~/Downloads` si ya existe y la otra no).
pub fn carpeta_descargas() -> Option<PathBuf> {
    let casa = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(
        ["Descargas", "Downloads"]
            .iter()
            .map(|nombre| casa.join(nombre))
            .find(|ruta| ruta.is_dir())
            .unwrap_or_else(|| casa.join("Descargas")),
    )
}

pub(super) fn destino_descarga(sugerido: &str) -> Option<PathBuf> {
    let Some(carpeta) = carpeta_descargas() else {
        eprintln!("solh-visor: descarga fallida: no se encontró la carpeta personal");
        return None;
    };
    if let Err(e) = std::fs::create_dir_all(&carpeta) {
        eprintln!("solh-visor: descarga fallida: no se pudo crear Descargas: {e}");
        return None;
    }
    ruta_libre(&carpeta, &nombre_seguro(sugerido), |p| {
        DESTINOS.with(|d| d.borrow().values().any(|r| r == p))
    })
}

/// El aviso de una descarga para el shell (`{tipo:"descarga", …}`): nombre y carpeta salen del destino.
pub fn aviso(
    id: u32,
    destino: Option<&str>,
    estado: &str,
    error: Option<&str>,
    recibidos: u64,
    total: u64,
) -> Value {
    let nombre = destino
        .and_then(|r| Path::new(r).file_name()?.to_str())
        .unwrap_or("Descarga");
    let carpeta = destino.and_then(|r| Path::new(r).parent()?.to_str());
    json!({"tipo": "descarga", "id": id, "nombre": nombre, "carpeta": carpeta, "estado": estado, "error": error, "recibidos": recibidos, "total": total})
}

/// Avisa al shell cómo va una descarga: el Navegador por `solh:navegador`; Teams, WhatsApp, Meet y la vista web del Editor por `solh:tewha-descarga`; las demás vistas, a nadie.
pub(super) fn avisar_descarga(
    rol: &Rol,
    item: &DownloadItem,
    estado: &str,
    error: Option<&str>,
    siempre: bool,
) {
    avisar_descarga_en(rol, item, estado, error, siempre, None);
}

/// Como `avisar_descarga`, con el destino ya decidido: al empezar (`on_before_download`) el elemento aún no lo trae y el shell mostraría «Descarga» en vez del nombre.
pub(super) fn avisar_descarga_en(
    rol: &Rol,
    item: &DownloadItem,
    estado: &str,
    error: Option<&str>,
    siempre: bool,
    destino_conocido: Option<&str>,
) {
    let id = item.id();
    let (evento_nombre, app) = match rol {
        Rol::Pestana(_) => ("navegador", None),
        Rol::App(d) if matches!(d.id, "teams" | "whatsapp" | "meet" | "editor-web") => {
            ("tewha-descarga", Some(d.id))
        }
        _ => return,
    };
    if !siempre {
        let ahora = Instant::now();
        let reciente = ULTIMO_AVISO.with(|u| {
            u.borrow()
                .get(&id)
                .is_some_and(|t| ahora.duration_since(*t) < CADA)
        });
        if reciente {
            return;
        }
        ULTIMO_AVISO.with(|u| u.borrow_mut().insert(id, ahora));
    } else if estado != "en curso" {
        ULTIMO_AVISO.with(|u| u.borrow_mut().remove(&id));
    }
    let destino = destino_conocido
        .map(str::to_owned)
        .unwrap_or_else(|| CefString::from(&item.full_path()).to_string());
    // CEF llama a `on_download_updated` antes de que `on_before_download` fije el destino: ese aviso saldría sin nombre («Descarga») y pisaría al bueno. El shell ya
    // recibió el del comienzo.
    if destino.is_empty() && estado == "en curso" {
        return;
    }
    let (recibidos, total) = (
        item.received_bytes().max(0) as u64,
        item.total_bytes().max(0) as u64,
    );
    let mut datos = aviso(
        id,
        Some(&destino).filter(|d| !d.is_empty()).map(String::as_str),
        estado,
        error,
        recibidos,
        total,
    );
    // El shell nombra la aplicación en la notificación («Editor», «TeWha»).
    if let Some(app) = app {
        datos["app"] = json!(app);
    }
    evento(evento_nombre, &datos, false);
}
