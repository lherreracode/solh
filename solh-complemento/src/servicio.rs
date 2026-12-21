//! El servicio de un complemento: un servidor de un socket Unix privado (`$XDG_RUNTIME_DIR/solh-<id>.sock`, modo 0600, solo el mismo usuario).
//!
//! No es un servidor web: `solhd` recibe la petición del shell (con su token y su control de origen) y se la pasa por aquí. Una línea de JSON por conexión:
//!
//!   petición   {"metodo":"POST","ruta":"/api/discos/formatear","consulta":[["id","x"]],"cuerpo":"{…}"}
//!   respuesta  {"estado":200,"cuerpo":"{…}"}
//!
//! El programa se arranca con `<programa> servir <socket>` y termina solo tras un rato sin peticiones ni trabajo pendiente (lo decide `ocupado`).
use crate::entorno;
use crate::http::{Peticion, Respuesta};
use crate::ordenes::{Reales, Simuladas, Sistema};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Lo que cada complemento aporta: atender una petición (o decir que no es suya) y decir si tiene trabajo en curso que impida apagarlo.
pub type Atender = dyn Fn(&Peticion, &Contexto) -> Option<Respuesta> + Send + Sync;

/// Lo que el servicio le da a cada petición: las piezas del sistema, reales o simuladas. `principal` lo arma una sola vez según
/// `SOLH_SIMULAR` y ese es el único lugar que mira el modo: las rutas usan estas piezas sin preguntar (como `Config` en solhd).
#[derive(Clone)]
pub struct Contexto {
    /// Programas externos (`lsblk`, `udisksctl`…): ver [`crate::ordenes`].
    pub ordenes: Sistema,
}

impl Contexto {
    /// Con el sistema de verdad.
    pub fn real() -> Contexto {
        Contexto {
            ordenes: Arc::new(Reales),
        }
    }
    /// Con órdenes de mentira que responden lo que cada orden declara con `si_simula`. `pausa` separa las líneas de las órdenes largas.
    pub fn simulado(pausa: Duration) -> Contexto {
        Contexto {
            ordenes: Arc::new(Simuladas::nuevas(pausa)),
        }
    }
    /// El de este proceso según `SOLH_SIMULAR`: es el único lugar que mira el modo. `principal` lo usa, y un complemento que necesite
    /// las piezas antes de atender (una cola que trabaja sola, por ejemplo) lo pide aquí para que la decisión sea la misma.
    pub fn del_entorno() -> Contexto {
        if std::env::var("SOLH_SIMULAR").is_ok_and(|v| v == "1") {
            Contexto::simulado(Duration::from_millis(400))
        } else {
            Contexto::real()
        }
    }
    /// Solo para informar a la interfaz (`"simulado": true`) y para elegir en `main` otras piezas propias del complemento.
    pub fn es_simulado(&self) -> bool {
        self.ordenes.simulado()
    }
}
pub type Ocupado = dyn Fn() -> bool + Send + Sync;

fn ahora_s() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Una línea de petición → la respuesta (siempre una respuesta: un JSON roto es un 400, y una ruta que no es del complemento un 404).
pub fn atender_linea(linea: &str, ctx: &Contexto, atender: &Atender) -> Value {
    let Ok(v) = serde_json::from_str::<Value>(linea) else {
        return json!({ "estado": 400, "cuerpo": json!({ "error": "Petición no válida." }).to_string() });
    };
    let texto = |c: &str| v[c].as_str().unwrap_or("").to_string();
    let consulta = v["consulta"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|p| Some((p[0].as_str()?.to_string(), p[1].as_str()?.to_string())))
                .collect()
        })
        .unwrap_or_default();
    let p = Peticion {
        metodo: texto("metodo"),
        ruta: texto("ruta"),
        consulta,
        cabeceras: Vec::new(),
        cuerpo: texto("cuerpo").into_bytes(),
    };
    match atender(&p, ctx) {
        Some(r) => match r.binario {
            Some((tipo, bytes)) => {
                use base64::Engine;
                let cache = r
                    .extra
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("cache-control"))
                    .map(|(_, v)| v.clone());
                json!({ "estado": r.estado, "tipo": tipo, "base64": base64::engine::general_purpose::STANDARD.encode(bytes), "cache": cache })
            }
            None => json!({ "estado": r.estado, "cuerpo": r.cuerpo }),
        },
        None => json!({ "estado": 404, "cuerpo": json!({ "error": "No encontrado" }).to_string() }),
    }
}

/// Cuántas peticiones se atienden a la vez; las siguientes esperan en la cola del socket.
const MAX_EN_CURSO: usize = 64;

/// Las peticiones en curso: limita los hilos e impide apagar el servicio con una a medias.
#[derive(Default)]
struct Turnos {
    en_curso: Mutex<usize>,
    libre: Condvar,
}

impl Turnos {
    fn en_curso(&self) -> usize {
        *self.en_curso.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Espera a que haya menos de `max` en curso y ocupa un turno hasta que se suelte. Al soltarlo cuenta como uso.
    fn tomar(self: &Arc<Self>, max: usize, ultima: Arc<AtomicU64>) -> Turno {
        let guardia = self.en_curso.lock().unwrap_or_else(PoisonError::into_inner);
        let mut n = self
            .libre
            .wait_while(guardia, |n| *n >= max)
            .unwrap_or_else(PoisonError::into_inner);
        *n += 1;
        Turno {
            turnos: self.clone(),
            ultima,
        }
    }
}

/// Se libera al salir de ámbito, también si el hilo se interrumpe por un pánico.
struct Turno {
    turnos: Arc<Turnos>,
    ultima: Arc<AtomicU64>,
}

impl Drop for Turno {
    fn drop(&mut self) {
        self.ultima.store(ahora_s(), Ordering::SeqCst);
        *self
            .turnos
            .en_curso
            .lock()
            .unwrap_or_else(PoisonError::into_inner) -= 1;
        self.turnos.libre.notify_one();
    }
}

/// `POST /api/<id>/apagar`: el shell cerró la última ventana del complemento. Lo atiende esta biblioteca, igual para todos.
pub(crate) fn es_apagar(linea: &str) -> bool {
    serde_json::from_str::<Value>(linea).is_ok_and(|v| {
        v["metodo"] == "POST"
            && v["ruta"]
                .as_str()
                .and_then(|r| r.strip_prefix("/api/")?.strip_suffix("/apagar"))
                .is_some_and(|id| !id.is_empty() && !id.contains('/'))
    })
}

fn conexion(
    mut flujo: UnixStream,
    ctx: &Contexto,
    atender: &Atender,
    ultima: &AtomicU64,
    cerrado: &AtomicBool,
    vigia: &std::thread::Thread,
) {
    // Cada hilo lleva su propia copia del entorno (la misma que en solhd): así el código de los complementos usa `entorno::casa()` y se puede probar aislado.
    entorno::Estado::del_entorno().instalar();
    ultima.store(ahora_s(), Ordering::SeqCst);
    let _ = flujo.set_read_timeout(Some(Duration::from_secs(10)));
    let mut linea = String::new();
    // El tope evita que una petición sin fin llene la memoria.
    let leido = BufReader::new(std::io::Read::take(&flujo, 24 << 20)).read_line(&mut linea);
    if leido.is_err() || linea.is_empty() {
        return;
    }
    let apagar = es_apagar(&linea);
    // Cualquier otro pedido significa que la ventana se volvió a abrir.
    cerrado.store(apagar, Ordering::SeqCst);
    let respuesta = if apagar {
        json!({ "estado": 200, "cuerpo": "{}" })
    } else {
        atender_linea(&linea, ctx, atender)
    };
    let _ = writeln!(flujo, "{respuesta}");
    ultima.store(ahora_s(), Ordering::SeqCst);
    if apagar {
        vigia.unpark();
    }
}

/// Cuánto puede dormir el vigía antes de volver a mirar: hasta que venza la inactividad. Ya vencida (hay trabajo en curso), mira cada 30 s como mucho.
fn pausa(sin_uso: u64, inactividad: u64) -> Duration {
    match inactividad.saturating_sub(sin_uso) {
        0 => Duration::from_secs(inactividad.clamp(1, 30)),
        falta => Duration::from_secs(falta),
    }
}

/// Si ya se puede apagar: venció la inactividad y no queda ninguna petición ni trabajo en curso.
fn puede_apagarse(sin_uso: u64, inactividad: u64, en_curso: usize, ocupado: &Ocupado) -> bool {
    sin_uso >= inactividad && en_curso == 0 && !ocupado()
}

/// Atiende el socket hasta que no haya uso ni trabajo en curso durante `inactividad` (o se cierre su ventana y no quede trabajo);
/// entonces borra el socket y termina el proceso.
pub fn servir(
    socket: &Path,
    inactividad: Duration,
    ctx: Contexto,
    atender: Arc<Atender>,
    ocupado: Arc<Ocupado>,
) -> Result<(), String> {
    // Si ya hay una instancia viva atendiendo este socket, no se le roba: dos procesos con el mismo servicio se repartirían el estado
    // (vigilancia de carpetas, sesiones LSP…) y los pedidos irían a uno u otro según el momento. Solo se borra un socket que nadie atiende.
    if std::os::unix::net::UnixStream::connect(socket).is_ok() {
        return Ok(());
    }
    let _ = std::fs::remove_file(socket);
    let escucha = UnixListener::bind(socket)
        .map_err(|e| format!("No se pudo abrir {}: {e}", socket.display()))?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| e.to_string())?;
    let propio = std::fs::metadata(socket)
        .map(|m| std::os::unix::fs::MetadataExt::ino(&m))
        .ok();
    let ultima = Arc::new(AtomicU64::new(ahora_s()));
    let turnos = Arc::new(Turnos::default());
    let cerrado = Arc::new(AtomicBool::new(false));
    let vigia = {
        let (ultima, ruta, turnos) = (ultima.clone(), socket.to_path_buf(), turnos.clone());
        let cerrado = cerrado.clone();
        std::thread::spawn(move || loop {
            let sin_uso = || ahora_s().saturating_sub(ultima.load(Ordering::SeqCst));
            let limite = || {
                if cerrado.load(Ordering::SeqCst) {
                    0
                } else {
                    inactividad.as_secs()
                }
            };
            std::thread::park_timeout(pausa(sin_uso(), limite()));
            if puede_apagarse(sin_uso(), limite(), turnos.en_curso(), &*ocupado) {
                // Solo se borra el socket si sigue siendo el nuestro (mismo inodo): nunca el de otra instancia que lo haya creado después.
                if std::fs::metadata(&ruta)
                    .map(|m| std::os::unix::fs::MetadataExt::ino(&m))
                    .ok()
                    == propio
                {
                    let _ = std::fs::remove_file(&ruta);
                }
                std::process::exit(0);
            }
        })
        .thread()
        .clone()
    };
    for flujo in escucha.incoming().flatten() {
        let (ultima, atender, ctx) = (ultima.clone(), atender.clone(), ctx.clone());
        let turno = turnos.tomar(MAX_EN_CURSO, ultima.clone());
        let (cerrado, vigia) = (cerrado.clone(), vigia.clone());
        std::thread::spawn(move || {
            let _turno = turno;
            conexion(flujo, &ctx, &*atender, &ultima, &cerrado, &vigia)
        });
    }
    Ok(())
}

fn socket_por_omision(id: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            // Sin carpeta de ejecución, una propia dentro de `/tmp`: suelto allí, otro usuario podría poner antes un socket con ese nombre.
            // SAFETY: getuid no tiene precondiciones ni puede fallar.
            let dir = std::env::temp_dir().join(format!("solh-{}", unsafe { libc::getuid() }));
            crate::seguridad::carpeta_propia(&dir)
                .map_or_else(|_| PathBuf::from("/nonexistent"), |()| dir)
        });
    dir.join(format!("solh-{id}.sock"))
}

/// La función `main` de un complemento: `<programa> servir [SOCKET]` o `<programa> version`. `SOLH_SIMULAR=1` activa el modo de pruebas y
/// `SOLH_INACTIVIDAD` (segundos) cambia el tiempo sin uso antes de apagarse (`inactividad_defecto` si no está).
pub fn principal(
    id: &str,
    version: &str,
    inactividad_defecto: Duration,
    atender: Arc<Atender>,
    ocupado: Arc<Ocupado>,
) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ctx = Contexto::del_entorno();
    match args.first().map(String::as_str) {
        Some("servir") => {
            let socket = args
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| socket_por_omision(id));
            let inactividad = std::env::var("SOLH_INACTIVIDAD")
                .ok()
                .and_then(|s| s.parse().ok())
                .map_or(inactividad_defecto, Duration::from_secs);
            if let Err(m) = servir(&socket, inactividad, ctx, atender, ocupado) {
                eprintln!("solh-{id}: {m}");
                std::process::exit(1);
            }
        }
        Some("version") => println!("solh-{id} {version}"),
        _ => {
            eprintln!("Uso: solh-{id} servir [SOCKET] | version\nNo se usa a mano: lo arranca solhd cuando el shell lo necesita.");
            std::process::exit(2);
        }
    }
}
