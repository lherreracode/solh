//! Administrador de procesos: lista /proc con CPU y memoria y permite terminar procesos del propio usuario.
//! Lo esencial para la sesión (el escritorio, el compositor, este servicio y sus ancestros) está protegido: el servicio lo
//! rechaza aunque la interfaz lo pidiera. Cada orden lleva el instante de arranque del proceso para no señalar otro
//! que haya reutilizado el mismo número (PID).
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub nombre: String,
    pub estado: char,
    pub ticks: u64,
    pub inicio: u64,
    pub hilos: u32,
    pub rss_paginas: u64,
    pub uid: u32,
    pub comando: String,
}

fn leer_comando(pid: u32) -> String {
    use std::io::Read;
    let mut buf = Vec::new();
    if let Ok(f) = fs::File::open(format!("/proc/{pid}/cmdline")) {
        let _ = f.take(4096).read_to_end(&mut buf);
    }
    let t: String = String::from_utf8_lossy(&buf)
        .split('\0')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    t.chars().filter(|c| !c.is_control()).take(300).collect()
}

pub fn leer_todos() -> HashMap<u32, Proc> {
    let mut t = HashMap::new();
    let Ok(d) = fs::read_dir("/proc") else {
        return t;
    };
    for e in d.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        let Some(solh_comun::procesos::Stat {
            nombre,
            estado,
            ppid,
            ticks,
            inicio,
            hilos,
            rss_paginas: rss,
            ..
        }) = solh_comun::procesos::leer_stat(pid)
        else {
            continue;
        };
        let uid = fs::metadata(format!("/proc/{pid}"))
            .map(|m| m.uid())
            .unwrap_or(u32::MAX);
        let mut comando = leer_comando(pid);
        if comando.is_empty() {
            comando = format!("[{nombre}]"); // hilo del núcleo o proceso que no expone su línea de comandos
        }
        t.insert(
            pid,
            Proc {
                pid,
                ppid,
                nombre,
                estado,
                ticks,
                inicio,
                hilos,
                rss_paginas: rss,
                uid,
                comando,
            },
        );
    }
    t
}

fn descendientes(tabla: &HashMap<u32, Proc>, raiz: u32) -> Vec<u32> {
    let mut hijos: HashMap<u32, Vec<u32>> = HashMap::new();
    for p in tabla.values() {
        hijos.entry(p.ppid).or_default().push(p.pid);
    }
    let (mut salida, mut pila) = (Vec::new(), vec![raiz]);
    let mut vistos = HashSet::from([raiz]);
    while let Some(n) = pila.pop() {
        for h in hijos.get(&n).into_iter().flatten() {
            if vistos.insert(*h) {
                salida.push(*h);
                pila.push(*h);
            }
        }
    }
    salida
}

const ESENCIALES: [&str; 7] = [
    "labwc",
    "Xwayland",
    "dbus-daemon",
    "dbus-run-session",
    "pipewire",
    "pipewire-pulse",
    "wireplumber",
];

/// pid → motivo por el que NO se puede cerrar desde aquí. No incluye el caso «de otro usuario», que se trata aparte.
pub fn protecciones(tabla: &HashMap<u32, Proc>, yo: u32) -> HashMap<u32, &'static str> {
    let mut m: HashMap<u32, &'static str> = HashMap::new();
    // Este servicio y toda su cadena de ancestros (solh-sesion wsession, labwc, solh-sesion kiosk, la consola…).
    let mut actual = yo;
    for _ in 0..64 {
        let Some(p) = tabla.get(&actual) else { break };
        m.insert(
            p.pid,
            if p.pid == yo {
                "Es el servicio del sistema de SOLH (solhd)."
            } else {
                "Mantiene viva la sesión gráfica."
            },
        );
        if p.ppid == 0 || p.ppid == p.pid {
            break;
        }
        actual = p.ppid;
    }
    for p in tabla.values() {
        let por_nombre = ESENCIALES.contains(&p.nombre.as_str()) || p.pid == 1;
        // Solo el programa o, si es un intérprete, su script: `vim solh-notas.txt` no cuenta.
        let mut t = p.comando.split_whitespace();
        let base = |x: &str| x.rsplit('/').next().unwrap_or("").to_string();
        let primero = t.next().map(base).unwrap_or_default();
        let objetivo =
            if ["python3", "python", "sh", "bash", "dash", "node"].contains(&primero.as_str()) {
                t.next().map(base).unwrap_or_default()
            } else {
                primero
            };
        let por_comando = objetivo.starts_with("solh-") || objetivo == "solhd";
        if por_nombre || por_comando {
            m.entry(p.pid).or_insert("Es parte de la sesión de SOLH.");
        }
        // El escritorio es el visor: sus procesos de dibujo, GPU y red cuelgan de él (con CEF son el mismo `solh-visor --type=…`; con WebKitGTK,
        // `WebKitWebProcess` y `WebKitNetworkProcess`), también los de las aplicaciones web y las páginas del Navegador SOLH.
        if objetivo == "solh-visor" {
            m.entry(p.pid).or_insert("Es el escritorio de SOLH.");
            for d in descendientes(tabla, p.pid) {
                m.entry(d).or_insert("Es parte del escritorio de SOLH.");
            }
        }
    }
    m
}

// ---------------------------------------------------------------- CPU entre dos muestras
/// La última medición: cuándo se tomó, los ticks de cada proceso (la base de la próxima) y el % de CPU que dio (pid → (inicio, %)).
struct Muestra {
    cuando: Instant,
    ticks: HashMap<u32, (u64, u64)>,
    cpu: HashMap<u32, (u64, f64)>,
}
static MUESTRA: Mutex<Option<Muestra>> = Mutex::new(None);
static ESCANEO: Mutex<()> = Mutex::new(());
/// Menos que esto entre dos muestras da porcentajes poco fiables: se repite la medición anterior.
const MUESTRA_MINIMA: Duration = Duration::from_millis(500);
/// Más que esto y la base ya no sirve (el promedio taparía lo que pasa ahora): se toma una nueva.
const MUESTRA_MAXIMA: Duration = Duration::from_secs(15);

fn ticks_de(t: &HashMap<u32, Proc>) -> HashMap<u32, (u64, u64)> {
    t.values().map(|p| (p.pid, (p.inicio, p.ticks))).collect()
}

/// % de CPU de cada proceso de `tabla` entre la muestra `base` (de hace `dt` segundos) y ahora. Un pid reutilizado (otro `inicio`) no cuenta.
fn porcentajes(
    tabla: &HashMap<u32, Proc>,
    base: &HashMap<u32, (u64, u64)>,
    dt: f64,
    hz: f64,
) -> HashMap<u32, (u64, f64)> {
    tabla
        .values()
        .filter_map(|p| {
            let (inicio, t) = base.get(&p.pid)?;
            (*inicio == p.inicio).then(|| {
                (
                    p.pid,
                    (
                        p.inicio,
                        (p.ticks.saturating_sub(*t) as f64 / hz / dt.max(0.001) * 100.0 * 10.0)
                            .round()
                            / 10.0,
                    ),
                )
            })
        })
        .collect()
}

/// Devuelve la tabla actual y el uso de CPU (% de un núcleo) de cada proceso desde la muestra anterior. Si no hay una
/// muestra reciente (0,5–15 s), toma dos con 300 ms de por medio: así la primera consulta ya trae datos. Si la anterior es de hace menos de 0,5 s (dos pedidos
/// seguidos, el refresco tras terminar un proceso), no se espera: se devuelve la tabla de ahora con los porcentajes de esa medición, y la base queda para la próxima.
fn con_cpu() -> (HashMap<u32, Proc>, HashMap<u32, f64>) {
    let _escaneo = ESCANEO.lock().unwrap_or_else(|e| e.into_inner());
    let mut muestra = MUESTRA.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: sysconf con una constante no tiene precondiciones.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
    let edad = muestra.as_ref().map(|m| m.cuando.elapsed());
    if let (Some(m), Some(edad)) = (muestra.as_ref(), edad) {
        if edad < MUESTRA_MINIMA {
            let tabla = leer_todos();
            let cpu = repetir_medicion(&tabla, &m.cpu);
            return (tabla, cpu);
        }
    }
    let (t0, base, tabla) = match muestra.take() {
        Some(m) if edad.is_some_and(|e| e <= MUESTRA_MAXIMA) => (m.cuando, m.ticks, leer_todos()),
        _ => {
            drop(muestra); // los 300 ms de espera no retienen el cerrojo de la muestra (sí el del escaneo)
            let primera = leer_todos();
            let (t, base) = (Instant::now(), ticks_de(&primera));
            std::thread::sleep(Duration::from_millis(300));
            muestra = MUESTRA.lock().unwrap_or_else(|e| e.into_inner());
            (t, base, leer_todos())
        }
    };
    let ahora_t = Instant::now();
    let cpu = porcentajes(&tabla, &base, ahora_t.duration_since(t0).as_secs_f64(), hz);
    let resultado = cpu.iter().map(|(pid, (_, c))| (*pid, *c)).collect();
    *muestra = Some(Muestra {
        cuando: ahora_t,
        ticks: ticks_de(&tabla),
        cpu,
    });
    (tabla, resultado)
}

/// Los % de la medición anterior para los procesos de `tabla` que siguen siendo los mismos (mismo pid e inicio).
fn repetir_medicion(
    tabla: &HashMap<u32, Proc>,
    anterior: &HashMap<u32, (u64, f64)>,
) -> HashMap<u32, f64> {
    tabla
        .values()
        .filter_map(|p| {
            anterior
                .get(&p.pid)
                .filter(|(inicio, _)| *inicio == p.inicio)
                .map(|(_, c)| (p.pid, *c))
        })
        .collect()
}

type NombresUsuarios = Arc<HashMap<u32, String>>;
type CacheUsuarios = Option<(Instant, NombresUsuarios)>;
const VIGENCIA_USUARIOS: Duration = Duration::from_secs(30);
static USUARIOS: Mutex<CacheUsuarios> = Mutex::new(None);

fn usuarios_en_cache(
    cache: &mut CacheUsuarios,
    ahora: Instant,
    leer: impl FnOnce() -> std::io::Result<String>,
) -> NombresUsuarios {
    if let Some((actualizado, nombres)) = cache {
        if ahora.saturating_duration_since(*actualizado) < VIGENCIA_USUARIOS {
            return Arc::clone(nombres);
        }
    }

    let nombres = match leer() {
        Ok(texto) => Arc::new(
            texto
                .lines()
                .filter_map(|linea| {
                    let mut campos = linea.split(':');
                    let nombre = campos.next()?;
                    let uid = campos.nth(1)?.parse().ok()?;
                    Some((uid, nombre.to_string()))
                })
                .collect(),
        ),
        Err(_) => cache
            .as_ref()
            .map(|(_, nombres)| Arc::clone(nombres))
            .unwrap_or_default(),
    };
    *cache = Some((ahora, Arc::clone(&nombres)));
    nombres
}

fn usuarios() -> NombresUsuarios {
    let mut cache = crate::bloquear(&USUARIOS);
    usuarios_en_cache(&mut cache, Instant::now(), || {
        fs::read_to_string("/etc/passwd")
    })
}

pub fn listar() -> Resultado {
    let (tabla, cpu) = con_cpu();
    // SAFETY: getuid no tiene precondiciones ni puede fallar.
    let (yo, mi_uid) = (std::process::id(), unsafe { libc::getuid() });
    let prot = protecciones(&tabla, yo);
    // SAFETY: sysconf con una constante no tiene precondiciones.
    let pagina = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(1) as u64;
    let nombres = usuarios();
    let mut v: Vec<&Proc> = tabla.values().collect();
    v.sort_by_key(|p| p.pid);
    let procesos: Vec<Value> = v.iter().map(|p| {
        let motivo = if let Some(m) = prot.get(&p.pid) { Some(m.to_string()) } else if p.uid != mi_uid { Some("Pertenece a otro usuario.".to_string()) } else { None };
        json!({
            "pid": p.pid, "ppid": p.ppid, "inicio": p.inicio, "nombre": p.nombre, "comando": p.comando, "estado": p.estado.to_string(),
            "usuario": nombres.get(&p.uid).cloned().unwrap_or_else(|| p.uid.to_string()), "mio": p.uid == mi_uid,
            "cpu": cpu.get(&p.pid), "memoria": p.rss_paginas * pagina, "hilos": p.hilos, "bloqueado": motivo,
        })
    }).collect();
    let nucleos = std::thread::available_parallelism().map_or(1, |n| n.get());
    Ok(json!({ "procesos": procesos, "nucleos": nucleos }))
}

fn senal_de(nombre: &str) -> Option<i32> {
    match nombre {
        "TERM" => Some(libc::SIGTERM),
        "KILL" => Some(libc::SIGKILL),
        _ => None,
    }
}

/// POST /api/procesos/terminar?pid=&inicio=&senal=TERM|KILL[&arbol=1]
pub fn terminar(p: &Peticion) -> Resultado {
    let num = |k: &str| p.param(k).and_then(|v| v.parse::<u64>().ok());
    let (Some(pid), Some(inicio)) = (
        num("pid").and_then(|x| u32::try_from(x).ok()),
        num("inicio"),
    ) else {
        return Err(Error::Http(
            400,
            "Faltan el proceso o su instante de arranque.".into(),
        ));
    };
    let senal = senal_de(p.param("senal").unwrap_or("TERM")).ok_or(Error::Http(
        400,
        "Señal no admitida (solo TERM o KILL).".to_string(),
    ))?;
    terminar_proceso(pid, inicio, senal, p.param("arbol") == Some("1"))
}

pub fn terminar_proceso(pid: u32, inicio: u64, senal: i32, arbol: bool) -> Resultado {
    if pid <= 1 {
        return Err(Error::Http(403, "Ese proceso no se puede cerrar.".into()));
    }
    let tabla = leer_todos();
    // SAFETY: getuid no tiene precondiciones ni puede fallar.
    let (yo, mi_uid) = (std::process::id(), unsafe { libc::getuid() });
    let objetivo = tabla
        .get(&pid)
        .ok_or(Error::Http(404, "El proceso ya no existe.".to_string()))?;
    if objetivo.inicio != inicio {
        return Err(Error::Http(
            409,
            "Ese número de proceso ahora es de otro programa; actualiza la lista.".into(),
        ));
    }
    let prot = protecciones(&tabla, yo);
    if let Some(m) = prot.get(&pid) {
        return Err(Error::Http(403, m.to_string()));
    }
    if objetivo.uid != mi_uid {
        return Err(Error::Http(403, "Pertenece a otro usuario.".into()));
    }
    // Con «árbol» se incluyen sus descendientes (los más profundos primero), salvo los protegidos o ajenos.
    let mut destinos: Vec<u32> = if arbol {
        descendientes(&tabla, pid)
            .into_iter()
            .rev()
            .filter(|d| !prot.contains_key(d) && tabla[d].uid == mi_uid)
            .collect()
    } else {
        Vec::new()
    };
    destinos.push(pid);
    let mut enviadas = 0;
    for d in destinos {
        // SAFETY: kill solo envía una señal: no accede a la memoria del proceso.
        if unsafe { libc::kill(d as i32, senal) } == 0 {
            enviadas += 1;
        } else if d == pid {
            let e = std::io::Error::last_os_error();
            return Err(match e.raw_os_error() {
                Some(libc::ESRCH) => Error::Http(404, "El proceso ya no existe.".into()),
                Some(libc::EPERM) => {
                    Error::Http(403, "Sin permiso para cerrar ese proceso.".into())
                }
                _ => Error::Http(500, format!("No se pudo enviar la señal: {e}")),
            });
        }
    }
    Ok(json!({ "ok": true, "enviadas": enviadas }))
}

pub(crate) fn rutas(p: &Peticion) -> Option<crate::http::Respuesta> {
    use crate::http::Respuesta;
    match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/procesos") => Some(crate::respuesta_valor(listar())),
        ("POST", "/api/procesos/terminar") => Some(crate::respuesta_valor(terminar(p))),
        (_, "/api/procesos" | "/api/procesos/terminar") => {
            Some(Respuesta::error(405, "Método no permitido"))
        }
        _ => None,
    }
}


