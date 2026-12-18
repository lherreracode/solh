//! Vigilancia de la carpeta del proyecto del Editor con inotify: avisa qué rutas cambiaron (crear, guardar, borrar, mover)
//! para recargar pestañas y refrescar el explorador sin esperar a que el usuario vuelva a la ventana.
//!
//! Un vigilante por carpeta (como máximo `MAX_VIGILANTES`), con un hilo que lee los eventos y un registro circular de
//! cambios numerados. El cliente pregunta con espera larga (`desde` = último número que vio). Si nadie pregunta durante
//! `INACTIVO`, el hilo termina y suelta el descriptor de inotify. Solo informa rutas: no lee ni escribe archivos.
use crate::archivos::normalizar;
use crate::bloquear;
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::respuesta_valor;
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const MAX_VIGILANTES: usize = 4;
const MAX_CARPETAS: usize = 4000;
const MAX_REGISTRO: usize = 2000;
const MAX_RESPUESTA: usize = 500;
#[cfg(not(test))]
const INACTIVO: Duration = Duration::from_secs(90);
#[cfg(test)]
static INACTIVO_PRUEBA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(90);

fn inactivo() -> Duration {
    #[cfg(test)]
    {
        Duration::from_secs(INACTIVO_PRUEBA.load(std::sync::atomic::Ordering::Relaxed))
    }
    #[cfg(not(test))]
    {
        INACTIVO
    }
}
/// Carpetas que no se vigilan (las mismas que ignora el Editor al listar y buscar).
const IGNORADOS: [&str; 7] = [
    ".git",
    "node_modules",
    "target",
    "__pycache__",
    ".cache",
    ".venv",
    ".svn",
];
const MASCARA: u32 = ::libc::IN_CLOSE_WRITE
    | ::libc::IN_CREATE
    | ::libc::IN_DELETE
    | ::libc::IN_MOVED_FROM
    | ::libc::IN_MOVED_TO
    | ::libc::IN_DELETE_SELF;

struct Datos {
    seq: u64,
    registro: VecDeque<(u64, String)>, // ("" = se perdieron eventos: hay que refrescar todo)
    vivo: bool,
    ultimo_uso: Instant,
    truncado: bool,
}
struct Vigilante {
    datos: Mutex<Datos>,
    aviso: Condvar,
}

static VIGILANTES: Mutex<BTreeMap<PathBuf, Arc<Vigilante>>> = Mutex::new(BTreeMap::new());

pub(crate) fn rutas(p: &Peticion) -> Option<Respuesta> {
    match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/editor/vigilar") => {
            let desde = p.param("desde").and_then(|v| v.parse().ok()).unwrap_or(0);
            let espera = p.param("espera").and_then(|v| v.parse().ok()).unwrap_or(20);
            Some(respuesta_valor(esperar(
                p.param("raiz").unwrap_or(""),
                desde,
                espera,
            )))
        }
        _ => None,
    }
}

fn ignorado(nombre: &[u8]) -> bool {
    IGNORADOS.iter().any(|i| i.as_bytes() == nombre)
}

/// Vigila `dir` y sus subcarpetas (sin seguir enlaces ni entrar en las ignoradas). Devuelve false si se llegó al tope.
fn agregar_arbol(fd: i32, dir: &Path, wds: &mut HashMap<i32, PathBuf>) -> bool {
    let mut pendientes = vec![dir.to_path_buf()];
    while let Some(d) = pendientes.pop() {
        if wds.len() >= MAX_CARPETAS {
            return false;
        }
        let Ok(c) = CString::new(d.as_os_str().as_bytes()) else {
            continue;
        };
        // SAFETY: `fd` es el descriptor de inotify de este hilo, abierto hasta el `close` del final; `c` termina en NUL y vive durante la llamada.
        let wd =
            unsafe { ::libc::inotify_add_watch(fd, c.as_ptr(), MASCARA | ::libc::IN_DONT_FOLLOW) };
        if wd < 0 {
            continue; // sin permiso o ya no existe: se sigue con el resto
        }
        wds.insert(wd, d.clone());
        if let Ok(lectura) = std::fs::read_dir(&d) {
            for e in lectura.flatten() {
                let es_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false); // file_type no sigue enlaces
                if es_dir && !ignorado(e.file_name().as_bytes()) {
                    pendientes.push(e.path());
                }
            }
        }
    }
    true
}

fn registrar(v: &Vigilante, rutas: Vec<String>) {
    if rutas.is_empty() {
        return;
    }
    let mut d = bloquear(&v.datos);
    // Solo se agrupan avisos de la misma lectura de inotify. El cliente ya
    // puede haber recibido la tanda anterior, aunque termine con la misma ruta.
    let mut vistas = HashSet::new();
    for ruta in &rutas {
        if !vistas.insert(ruta) {
            continue;
        }
        d.seq += 1;
        let s = d.seq;
        d.registro.push_back((s, ruta.clone()));
        if d.registro.len() > MAX_REGISTRO {
            d.registro.pop_front();
        }
    }
    v.aviso.notify_all();
}

fn hilo(fd: i32, raiz: PathBuf, v: Arc<Vigilante>) {
    let mut wds = HashMap::new();
    let completo = agregar_arbol(fd, &raiz, &mut wds);
    bloquear(&v.datos).truncado = !completo;
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        {
            let mut d = bloquear(&v.datos);
            if !d.vivo || d.ultimo_uso.elapsed() > inactivo() {
                d.vivo = false;
                v.aviso.notify_all();
                break;
            }
        }
        let mut pfd = ::libc::pollfd {
            fd,
            events: ::libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `pfd` es un `pollfd` válido que vive durante la llamada y se pasa 1 como cantidad.
        if unsafe { ::libc::poll(&mut pfd, 1, 1000) } <= 0 {
            continue;
        }
        // SAFETY: `buf` tiene `buf.len()` bytes escribibles y vive durante la llamada; `fd` sigue abierto.
        let n = unsafe { ::libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            continue;
        }
        let mut cambios = Vec::new();
        let mut i = 0usize;
        let cab = std::mem::size_of::<::libc::inotify_event>();
        while i + cab <= n as usize {
            // SAFETY: `i + cab <= n` deja el encabezado entero dentro de los `n` bytes leídos de `buf`; `read_unaligned` no pide alineación y
            // `inotify_event` es de enteros, así que cualquier contenido es válido.
            let ev: ::libc::inotify_event =
                unsafe { std::ptr::read_unaligned(buf.as_ptr().add(i).cast()) };
            let largo = ev.len as usize;
            let nombre_bytes = &buf[i + cab..(i + cab + largo).min(n as usize)];
            let nombre = &nombre_bytes[..nombre_bytes
                .iter()
                .position(|b| *b == 0)
                .unwrap_or(nombre_bytes.len())];
            i += cab + largo;
            if ev.mask & ::libc::IN_Q_OVERFLOW != 0 {
                cambios.push(String::new());
                continue;
            }
            if ev.mask & ::libc::IN_IGNORED != 0 {
                wds.remove(&ev.wd);
                continue;
            }
            let Some(dir) = wds.get(&ev.wd).cloned() else {
                continue;
            };
            if ev.mask & ::libc::IN_DELETE_SELF != 0 {
                cambios.push(dir.display().to_string());
                continue;
            }
            if nombre.is_empty() || ignorado(nombre) {
                continue;
            }
            let ruta = dir.join(std::ffi::OsStr::from_bytes(nombre));
            if ev.mask & ::libc::IN_ISDIR != 0
                && ev.mask & (::libc::IN_CREATE | ::libc::IN_MOVED_TO) != 0
                && !agregar_arbol(fd, &ruta, &mut wds)
            {
                bloquear(&v.datos).truncado = true;
            }
            cambios.push(ruta.display().to_string());
        }
        registrar(&v, cambios);
    }
    // SAFETY: este hilo es el único dueño de `fd` (`obtener` se lo pasó) y lo cierra una sola vez: el bucle solo sale por aquí (un pánico lo
    // dejaría sin cerrar, nunca cerrado dos veces).
    unsafe { ::libc::close(fd) };
}

fn obtener(raiz: &Path) -> Result<Arc<Vigilante>, Error> {
    let mut mapa = bloquear(&VIGILANTES);
    mapa.retain(|_, v| bloquear(&v.datos).vivo);
    if let Some(v) = mapa.get(raiz) {
        return Ok(v.clone());
    }
    if mapa.len() >= MAX_VIGILANTES {
        // se libera el que hace más tiempo que nadie consulta
        let viejo = mapa
            .iter()
            .min_by_key(|(_, v)| bloquear(&v.datos).ultimo_uso)
            .map(|(k, _)| k.clone());
        if let Some(k) = viejo.and_then(|k| mapa.remove(&k)) {
            bloquear(&k.datos).vivo = false;
        }
    }
    // SAFETY: `inotify_init1` solo recibe banderas; el resultado se comprueba antes de usarlo.
    let fd = unsafe { ::libc::inotify_init1(::libc::IN_CLOEXEC | ::libc::IN_NONBLOCK) };
    if fd < 0 {
        return Err(Error::Http(
            503,
            "No se pudo vigilar la carpeta (límite de inotify del sistema).".into(),
        ));
    }
    let v = Arc::new(Vigilante {
        datos: Mutex::new(Datos {
            seq: 1, /* 0 lo usa el cliente para «empezar» */
            registro: VecDeque::new(),
            vivo: true,
            ultimo_uso: Instant::now(),
            truncado: false,
        }),
        aviso: Condvar::new(),
    });
    let (v2, r2) = (v.clone(), raiz.to_path_buf());
    if std::thread::Builder::new()
        .name("solhd-vigilancia".into())
        .spawn(move || hilo(fd, r2, v2))
        .is_err()
    {
        // SAFETY: el hilo no se creó, así que nadie más tiene `fd`: se cierra una sola vez aquí.
        unsafe { ::libc::close(fd) };
        return Err(Error::Http(503, "No se pudo vigilar la carpeta.".into()));
    }
    mapa.insert(raiz.to_path_buf(), v.clone());
    Ok(v)
}

/// Cambios con número mayor que `desde`. Con `desde` = 0 solo devuelve el número actual (para empezar a escuchar).
pub fn esperar(raiz: &str, desde: u64, espera: u64) -> Resultado {
    let r = normalizar(raiz)?;
    if !r.is_dir() {
        return Err(Error::Http(400, "No es una carpeta.".into()));
    }
    let v = obtener(&r)?;
    let limite = Instant::now() + Duration::from_secs(espera.min(25));
    let mut d = bloquear(&v.datos);
    d.ultimo_uso = Instant::now();
    if desde > 0 {
        while d.seq <= desde && d.vivo {
            let resta = limite.saturating_duration_since(Instant::now());
            if resta.is_zero() {
                break;
            }
            d = v
                .aviso
                .wait_timeout(d, resta)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
    d.ultimo_uso = Instant::now();
    // Si el cliente se quedó atrás más de lo que guarda el registro, o hubo desborde, debe refrescar todo.
    let primero = d.registro.front().map(|x| x.0);
    let mut desbordado = desde > 0 && primero.is_some_and(|p| p > desde + 1);
    let mut cambios: Vec<&str> = Vec::new();
    if desde > 0 {
        for (s, ruta) in &d.registro {
            if *s <= desde {
                continue;
            }
            if ruta.is_empty() {
                desbordado = true;
            } else if !cambios.contains(&ruta.as_str()) {
                cambios.push(ruta);
            }
        }
    }
    if cambios.len() > MAX_RESPUESTA {
        cambios.clear();
        desbordado = true;
    }
    Ok(
        json!({ "seq": d.seq, "cambios": cambios, "desbordado": desbordado, "truncado": d.truncado, "vivo": d.vivo }),
    )
}

/// ¿Hay carpetas vigiladas? Mientras sea así el servicio no se apaga.
pub(crate) fn ocupado() -> bool {
    let mut mapa = bloquear(&VIGILANTES);
    mapa.retain(|_, v| {
        let mut datos = bloquear(&v.datos);
        let vigente = datos.vivo && datos.ultimo_uso.elapsed() <= inactivo();
        if !vigente {
            datos.vivo = false;
            v.aviso.notify_all();
        }
        vigente
    });
    !mapa.is_empty()
}

