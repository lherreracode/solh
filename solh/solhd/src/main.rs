//! solhd: servicio local de SOLH. Escucha solo en 127.0.0.1, exige un token de sesión en la API
//! y sirve los archivos estáticos del shell.
mod agentes;
mod ajustes;
mod apps_linux;
mod archivos;
mod archivos_ops;
mod basico;
mod calculadora;
mod calendario;
mod captura;
mod comprimidos;
mod diagnostico;
mod editor;
mod enlace;
mod escritorio;
mod grabacion;
mod instalador;
mod terminal;
mod tienda;
mod trabajos;
// Entorno inyectable y órdenes externas: la misma pieza que usan los complementos, en `solh-base` (C5).
use solh_base::entorno;
mod claves_ftp;
mod complementos;
mod error;
mod http;
mod ia_red;
mod navegador;
mod notificaciones;
mod portapapeles;
mod procesos;
mod rutas;
mod sesion;
mod simulacion;
mod sistema;
mod transferencias;
mod ventanas;
mod wifi;
use solh_base::ordenes;
mod lecturas;
mod perfiles;
mod retroiluminacion;
mod servidor_x;

use http::{Peticion, Respuesta};
use std::fs;
use std::io::Read;
use std::net::{Ipv4Addr, TcpListener};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use std::thread;

const MAX_CONEXIONES_HTTP: usize = 64;
static CONEXIONES_HTTP: AtomicUsize = AtomicUsize::new(0);

struct PermisoHttp;
impl PermisoHttp {
    fn adquirir() -> Option<Self> {
        let mut actual = CONEXIONES_HTTP.load(Ordering::Acquire);
        loop {
            if actual >= MAX_CONEXIONES_HTTP {
                return None;
            }
            match CONEXIONES_HTTP.compare_exchange_weak(
                actual,
                actual + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(Self),
                Err(nuevo) => actual = nuevo,
            }
        }
    }
}
impl Drop for PermisoHttp {
    fn drop(&mut self) {
        CONEXIONES_HTTP.fetch_sub(1, Ordering::AcqRel);
    }
}

struct Config {
    puerto: u16,
    estaticos: PathBuf,
    token: String,
    /// Variables que se pasan a los servicios de complementos al lanzarlos (`SOLH_SIMULAR=1` en `--simular`, para que simulen ellos).
    entorno_complementos: Vec<(String, String)>,
    ordenes: ordenes::Sistema,
    x: servidor_x::X,
    portapapeles: portapapeles::Seleccion,
    energia: perfiles::Energia,
    wifi: wifi::Redes,
    equipo: lecturas::Equipo,
    brillo: retroiluminacion::Brillo,
    /// Dónde avisar que el escritorio terminó de arrancar (`SOLH_ARRANQUE_LISTO`, que pone `solh-sesion`). En simulado, ninguno.
    arranque_listo: Option<PathBuf>,
}

impl Config {
    /// Los servicios de verdad: órdenes, Wayland, D-Bus, NetworkManager, /sys…
    fn real(puerto: u16, estaticos: PathBuf, token: String) -> Self {
        Config {
            puerto,
            estaticos,
            token,
            entorno_complementos: vec![],
            ordenes: Arc::new(ordenes::Reales),
            x: servidor_x::real(),
            portapapeles: Arc::new(portapapeles::PortapapelesWayland),
            energia: Arc::new(perfiles::PerfilesDbus),
            wifi: Arc::new(wifi::WifiNm),
            equipo: Arc::new(lecturas::LecturasReales),
            brillo: Arc::new(retroiluminacion::RetroiluminacionSys),
            arranque_listo: std::env::var_os("SOLH_ARRANQUE_LISTO").map(PathBuf::from),
        }
    }

    /// `--simular` y las pruebas: nada cambia el sistema. Cada servicio tiene su versión simulada aquí, así que uno nuevo no se puede olvidar en uno de los dos
    /// modos. `demora`: lo que tarda cada orden simulada (para ver el progreso en `--simular`; cero en las pruebas). Los complementos simulan ellos.
    fn simulada(
        puerto: u16,
        estaticos: PathBuf,
        token: String,
        demora: std::time::Duration,
    ) -> Self {
        Config {
            puerto,
            estaticos,
            token,
            entorno_complementos: vec![("SOLH_SIMULAR".into(), "1".into())],
            ordenes: Arc::new(ordenes::Simuladas::nuevas(demora)),
            x: Arc::new(servidor_x::XSimulado::default()),
            portapapeles: Arc::new(portapapeles::PortapapelesSimulado::default()),
            energia: Arc::new(perfiles::PerfilesSimulados::default()),
            wifi: Arc::new(wifi::WifiSimulado::default()),
            equipo: Arc::new(lecturas::LecturasSimuladas),
            brillo: Arc::new(retroiluminacion::RetroiluminacionSimulada::default()),
            arranque_listo: None,
        }
    }
}

fn token_aleatorio() -> std::io::Result<String> {
    let mut b = [0u8; 16];
    fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{:02x}", x)).collect())
}

fn iguales(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn host_valido(host: &str, puerto: u16) -> bool {
    host == format!("127.0.0.1:{}", puerto) || host == format!("localhost:{}", puerto)
}

fn origen_valido(origen: &str, puerto: u16) -> bool {
    origen == format!("http://127.0.0.1:{}", puerto)
        || origen == format!("http://localhost:{}", puerto)
}

type EntradaEstatica = (std::time::SystemTime, u64, Arc<Vec<u8>>, &'static str);
static CACHE_ESTATICOS: std::sync::Mutex<
    Option<std::collections::HashMap<PathBuf, EntradaEstatica>>,
> = std::sync::Mutex::new(None);

/// La entrada de la caché de estáticos para `archivo`, leyéndolo si no está o cambió. La lectura (que desde un pendrive puede tardar) se hace **sin** tener el
/// cerrojo de la caché: con él tomado, las primeras cargas del shell (decenas de módulos a la vez) se hacían una por una y bloqueaban hasta a los archivos ya en memoria.
/// Si dos hilos piden el mismo archivo frío a la vez, los dos lo leen y gana el último: es raro y inofensivo.
fn entrada_estatica(
    archivo: &Path,
    modificado: std::time::SystemTime,
    longitud: u64,
    tipo: &'static str,
    leer: &dyn Fn(&Path) -> std::io::Result<Vec<u8>>,
) -> Option<EntradaEstatica> {
    let vigente = |e: &EntradaEstatica| e.0 == modificado && e.1 == longitud;
    {
        let cache = CACHE_ESTATICOS.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = cache
            .as_ref()
            .and_then(|c| c.get(archivo))
            .filter(|e| vigente(e))
        {
            return Some(e.clone());
        }
    }
    let bytes = leer(archivo).ok()?;
    let entrada = (modificado, longitud, Arc::new(bytes), tipo);
    CACHE_ESTATICOS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(std::collections::HashMap::new)
        .insert(archivo.to_path_buf(), entrada.clone());
    Some(entrada)
}

fn estatico(raiz: &Path, ruta: &str, p: &Peticion) -> Respuesta {
    let relativa = if ruta == "/" {
        "index.html"
    } else {
        ruta.trim_start_matches('/')
    };
    let rel = Path::new(relativa);
    if relativa.contains('\0') || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Respuesta::error(404, "No encontrado");
    }
    let archivo = raiz.join(rel);
    let metadata = match fs::metadata(&archivo) {
        Ok(m) if m.is_file() => m,
        _ => return Respuesta::error(404, "No encontrado"),
    };
    let tipo = http::tipo_de(relativa);
    let Some((modificado, longitud, cuerpo, tipo)) = entrada_estatica(
        &archivo,
        metadata.modified().unwrap_or(std::time::UNIX_EPOCH),
        metadata.len(),
        tipo,
        &|a| fs::read(a),
    ) else {
        return Respuesta::error(404, "No encontrado");
    };
    let (modificado, longitud, tipo) = (&modificado, &longitud, &tipo);
    // ETag a partir de mtime + tamaño: recorrer todo el cuerpo en cada petición no aportaba nada, la caché ya
    // comprueba esos dos valores para decidir si hay que volver a leer el archivo.
    let nanos = modificado
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    let etiqueta = format!("\"{:016x}-{:x}\"", nanos, longitud);
    let mut respuesta = if p.cabecera("if-none-match").is_some_and(|v| {
        v.split(',')
            .any(|e| e.trim() == etiqueta || e.trim() == "*")
    }) {
        Respuesta::bytes(304, tipo, Vec::new())
    } else {
        Respuesta::compartido(200, tipo, cuerpo)
    };
    respuesta.extra.push(("ETag", etiqueta));
    respuesta.extra.push(("Cache-Control", "no-cache".into()));
    if relativa == "index.html" {
        respuesta.extra.push((http::FONDOS_EN_LINEA, "1".into()));
    }
    // La interfaz de Winbox (complemento) es una página propia que el shell muestra en un marco: solo esas se pueden enmarcar, y solo desde el mismo origen.
    if ruta.starts_with("/apps/winbox/web/") {
        respuesta.extra.push((http::MARCO_PROPIO, "1".into()));
    }
    respuesta
}

/// Token y origen de una petición a la API.
fn autorizar(config: &Config, p: &Peticion) -> Result<(), (u16, &'static str)> {
    // Los elementos <img>, <audio> y <video> no pueden enviar cabeceras: la vista previa admite el token como parámetro.
    let con_cabecera = p
        .cabecera("x-solh-token")
        .is_some_and(|t| iguales(t, &config.token));
    let con_parametro = (p.ruta == "/api/archivos/ver"
        || ((p.ruta == "/api/oficina/imagen" || p.ruta == "/api/oficina/pdf")
            && p.metodo == "GET"))
        && p.param("t").is_some_and(|t| iguales(t, &config.token));
    // OAuth vuelve a solhd mediante una navegación del proveedor, que no puede llevar cabeceras. Solo
    // se exime esta ruta: el `state` aleatorio generado aquí se comprueba antes de aceptar el código.
    let es_callback_oauth = p.metodo == "GET" && p.ruta == "/api/correo/oauth/callback";
    if !con_cabecera && !con_parametro && !es_callback_oauth {
        return Err((401, "Falta el token de sesión"));
    }
    // Todo lo que no sea una lectura (POST, y PUT o DELETE si alguna ruta o complemento los atiende) exige que, si el navegador manda `Origin`, sea el nuestro.
    if p.metodo != "GET" && p.metodo != "HEAD" {
        if let Some(o) = p.cabecera("origin") {
            if !origen_valido(o, config.puerto) {
                return Err((403, "Origen no permitido"));
            }
        }
    }
    Ok(())
}

/// Antes de leer un cuerpo grande: solo una petición a la API con su token (y su origen) puede mandarlo.
fn autorizar_cuerpo(config: &Config, p: &Peticion) -> Result<(), (u16, &'static str)> {
    if !p
        .cabecera("host")
        .is_some_and(|h| host_valido(h, config.puerto))
    {
        return Err((421, "Host no permitido"));
    }
    if !p.ruta.starts_with("/api/") || p.ruta == "/api/correo/oauth/callback" {
        return Err((413, "Cuerpo demasiado grande"));
    }
    autorizar(config, p)
}

fn enrutar(config: &Config, p: &Peticion) -> Respuesta {
    match p.cabecera("host") {
        Some(h) if host_valido(h, config.puerto) => {}
        _ => return Respuesta::error(421, "Host no permitido"),
    }
    if !p.ruta.starts_with("/api/") {
        return if p.metodo == "GET" || p.metodo == "HEAD" {
            estatico(&config.estaticos, &p.ruta, p)
        } else {
            Respuesta::error(405, "Método no permitido")
        };
    }
    if let Err((estado, mensaje)) = autorizar(config, p) {
        return Respuesta::error(estado, mensaje);
    }
    GRUPOS
        .iter()
        .find_map(|(_, atender)| atender(p, config))
        .unwrap_or_else(|| Respuesta::error(404, "No encontrado"))
}

/// Un grupo de rutas de la API: atiende la petición si es suya (`Some`) o la deja pasar al siguiente (`None`). Recibe la `Config` para tomar lo que necesita.
type Grupo = fn(&Peticion, &Config) -> Option<Respuesta>;

/// Los grupos de rutas, en el orden en que se prueban (ya validados el `Host`, el token y el origen). Un módulo nuevo se agrega aquí y `enrutar` no cambia.
const GRUPOS: &[(&str, Grupo)] = &[
    ("archivos", |p, c| archivos::rutas(p, &c.ordenes, &c.equipo)),
    ("transferencias", |p, c| {
        transferencias::rutas(p, &c.ordenes)
    }),
    ("ia_red", |p, c| ia_red::rutas(p, &c.ordenes)),
    ("editor", |p, _| editor::rutas(p)),
    ("navegador", |p, c| {
        navegador::rutas(p, c.puerto, &c.ordenes)
    }),
    ("ventanas", |p, c| ventanas::rutas(p, c.puerto, &c.x)),
    ("enlace", |p, c| enlace::rutas(p, &c.ordenes)),
    ("ajustes", |p, c| {
        ajustes::rutas(
            p, &c.ordenes, &c.x, &c.energia, &c.wifi, &c.equipo, &c.brillo,
        )
    }),
    ("sesion", |p, c| sesion::rutas(p, &c.ordenes)),
    ("instalador", |p, c| {
        instalador::rutas(p, &c.ordenes, &c.equipo)
    }),
    ("escritorio", |p, c| escritorio::rutas(p, &c.x)),
    ("apps_linux", |p, c| {
        apps_linux::rutas(p, c.puerto, &c.ordenes)
    }),
    ("calendario", |p, _| calendario::rutas(p)),
    ("terminal", |p, _| terminal::rutas(p)),
    ("agentes", |p, c| agentes::rutas(p, &c.ordenes)),
    ("tienda", |p, c| tienda::rutas(p, &c.ordenes, &c.equipo)),
    ("notificaciones", |p, _| notificaciones::rutas(p)),
    ("portapapeles", |p, c| {
        portapapeles::rutas(p, &c.portapapeles)
    }),
    ("procesos", |p, _| procesos::rutas(p)),
    ("diagnostico", |p, c| diagnostico::rutas(p, &c.ordenes)),
    ("basico", |p, c| {
        basico::rutas(p, c.arranque_listo.as_deref())
    }),
    // Los complementos van al final: una ruta del propio solhd nunca puede ser tapada por un paquete instalado.
    ("complementos", |p, c| {
        complementos::rutas(p, c.puerto, &c.entorno_complementos, &c.estaticos)
    }),
];

pub(crate) use error::respuesta_valor;

const PUERTO_PREDETERMINADO: u16 = 7878;

fn uso() -> ! {
    eprintln!("Uso: solhd [--puerto N] [--estaticos DIR] [--archivo-token RUTA] [--simular]");
    std::process::exit(2);
}

/// La sesión gráfica publica sus variables en `$XDG_RUNTIME_DIR/solh-sesion.env`: `WAYLAND_DISPLAY` y el `DISPLAY` (y `XAUTHORITY`) de Xwayland, que heredan los
/// complementos y los programas X11 que se lancen desde aquí. Se cargan al empezar (cuando solo hay un hilo) para que las conexiones directas al servidor gráfico
/// (portapapeles, capturas, ventanas) lo encuentren. Una variable que ya viene en el entorno manda.
fn entorno_grafico() {
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else {
        return;
    };
    let Ok(texto) = fs::read_to_string(Path::new(&dir).join(solh_comun::sesion::ARCHIVO)) else {
        return;
    };
    for l in texto.lines() {
        if let Some((k, v)) = l.split_once('=') {
            if matches!(k, "DISPLAY" | "XAUTHORITY" | "WAYLAND_DISPLAY")
                && !v.is_empty()
                && std::env::var_os(k).is_none()
            {
                std::env::set_var(k, v);
            }
        }
    }
}

pub(crate) use solh_base::bloquear;

fn responder_sin_caer(operacion: impl FnOnce() -> Respuesta + std::panic::UnwindSafe) -> Respuesta {
    std::panic::catch_unwind(operacion).unwrap_or_else(|_| {
        Respuesta::error(500, "Ocurrió un error interno al atender la petición.")
    })
}

/// Un ayudante: el mismo binario hace de proceso aparte para tareas con archivos de terceros (memoria limitada).
/// Recibe sus argumentos y devuelve el código de salida.
type Ayudante = fn(&[String]) -> i32;

/// Los ayudantes por nombre (`solhd --ayudante <nombre>`). Uno nuevo se agrega aquí y `main` no cambia.
const AYUDANTES: &[(&str, Ayudante)] = &[
    ("comprimidos", |args| {
        comprimidos::limitar_memoria();
        comprimidos::ayudante(args)
    }),
    ("captura", captura::ayudante),
    ("transferencias", |args| {
        if args.first().is_some_and(|accion| accion == "listar") {
            comprimidos::limitar_memoria();
        }
        transferencias::ayudante(args)
    }),
];

/// Modo «ayudante»: atiende una sola tarea y termina el proceso.
fn ejecutar_ayudante(argv: &[String]) -> ! {
    // El ayudante solo atiende una tarea. Mantener aquí el aborto inmediato y su diagnóstico.
    let diagnostico = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        diagnostico(info);
        std::process::abort();
    }));
    let ayudante = argv
        .get(2)
        .and_then(|nombre| AYUDANTES.iter().find(|(n, _)| *n == nombre.as_str()));
    std::process::exit(match ayudante {
        Some((_, atender)) => atender(&argv[3..]),
        None => {
            eprintln!("Ayudante desconocido.");
            2
        }
    });
}

/// Lo que se pide por la línea de órdenes al arrancar el servicio.
struct Opciones {
    puerto: u16,
    estaticos: PathBuf,
    archivo_token: Option<PathBuf>,
    simular: bool,
}

fn analizar_opciones(mut args: impl Iterator<Item = String>) -> Opciones {
    let mut o = Opciones {
        puerto: PUERTO_PREDETERMINADO,
        estaticos: PathBuf::from("/usr/share/solh/shell"),
        archivo_token: None,
        simular: false,
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--puerto" => {
                o.puerto = args
                    .next()
                    .and_then(|v| v.parse().ok())
                    .unwrap_or_else(|| uso())
            }
            "--estaticos" => o.estaticos = args.next().map(PathBuf::from).unwrap_or_else(|| uso()),
            "--archivo-token" => {
                o.archivo_token = Some(args.next().map(PathBuf::from).unwrap_or_else(|| uso()))
            }
            "--simular" | "--simular-energia" => o.simular = true, // no ejecuta nada que cambie el sistema
            _ => uso(),
        }
    }
    o
}

/// Publica el token: en el archivo (solo para su dueño) o, sin archivo, en la salida estándar.
fn publicar_token(token: &str, archivo: Option<&Path>) -> Result<(), String> {
    let Some(ruta) = archivo else {
        println!("{}", token);
        return Ok(());
    };
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(ruta)
        .and_then(|mut f| {
            use std::io::Write;
            f.write_all(token.as_bytes())
        })
        .map_err(|e| format!("no se pudo escribir {}: {}", ruta.display(), e))
}

/// Arranca lo que corre en segundo plano junto al servidor.
fn iniciar_servicios(config: &Config, simular: bool) {
    portapapeles::iniciar(&config.portapapeles);
    notificaciones::iniciar();
    sesion::recordar_version_al_arrancar();
    tienda::iniciar_vigilancia(
        config.ordenes.clone(),
        if simular {
            std::time::Duration::ZERO
        } else {
            std::time::Duration::from_secs(90)
        },
    );
    if !simular {
        complementos::iniciar_servicios();
        if let Some(registro) = archivos_ops::registro() {
            archivos_ops::recuperar(&registro);
        }
    } // en `--simular` los servicios arrancan solo cuando se los pide
}

/// Atiende las peticiones de una conexión (con `keep-alive`) hasta que se cierra.
fn atender_conexion(mut flujo: std::net::TcpStream, config: &Config) {
    let mut buffer = Vec::with_capacity(4096);
    loop {
        let peticion =
            match http::leer_peticion(&mut flujo, &mut buffer, &|p| autorizar_cuerpo(config, p)) {
                Ok(Some(p)) => p,
                Ok(None) => break,
                Err((estado, mensaje)) => {
                    http::responder(&mut flujo, &Respuesta::error(estado, mensaje), false);
                    break;
                }
            };
        let conservar = !peticion
            .cabecera("connection")
            .is_some_and(|v| v.eq_ignore_ascii_case("close"));
        let head = peticion.metodo == "HEAD";
        let mut respuesta = responder_sin_caer(|| enrutar(config, &peticion));
        respuesta.mantener = conservar;
        http::responder(&mut flujo, &respuesta, head);
        if !conservar {
            break;
        }
    }
}

/// Acepta conexiones y atiende cada una en su hilo, con un tope de conexiones simultáneas.
fn servir(escucha: TcpListener, config: Arc<Config>) {
    for flujo in escucha.incoming().flatten() {
        let Some(permiso) = PermisoHttp::adquirir() else {
            let mut flujo = flujo;
            http::responder(
                &mut flujo,
                &Respuesta::error(503, "Servidor ocupado. Intenta de nuevo."),
                false,
            );
            continue;
        };
        // Decenas de archivos pequeños del shell: sin el retardo de Nagle cada respuesta sale en su paquete.
        let _ = flujo.set_nodelay(true);
        let config = Arc::clone(&config);
        thread::spawn(move || {
            entorno::Estado::del_entorno().instalar();
            let _permiso = permiso;
            atender_conexion(flujo, &config);
        });
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    // Diagnóstico del equipo (SOLH en USB, etapa 3): `solhd diagnostico [persistencia iniciar|verificar]`. No arranca el servicio.
    if argv.get(1).map(String::as_str) == Some("diagnostico") {
        std::process::exit(diagnostico::cli(&argv[2..]));
    }
    if argv.get(1).map(String::as_str) == Some("--ayudante") {
        ejecutar_ayudante(&argv);
    }
    entorno_grafico();
    // El estado del entorno se captura una vez y se inyecta en este hilo y en cada hilo HTTP.
    entorno::Estado::del_entorno().instalar();
    let Opciones {
        puerto,
        estaticos,
        archivo_token,
        simular,
    } = analizar_opciones(std::env::args().skip(1));
    let token = token_aleatorio().unwrap_or_else(|e| {
        eprintln!("solhd: no se pudo generar el token: {}", e);
        std::process::exit(1)
    });
    let escucha = TcpListener::bind((Ipv4Addr::LOCALHOST, puerto)).unwrap_or_else(|e| {
        eprintln!("solhd: no se pudo abrir 127.0.0.1:{}: {}", puerto, e);
        std::process::exit(1)
    });
    // El token se publica solo cuando el servicio ya escucha: quien lo espera sabe que puede conectarse.
    if let Err(e) = publicar_token(&token, archivo_token.as_deref()) {
        eprintln!("solhd: {}", e);
        std::process::exit(1);
    }
    let config = Arc::new(if simular {
        Config::simulada(
            puerto,
            estaticos,
            token,
            std::time::Duration::from_millis(400),
        )
    } else {
        Config::real(puerto, estaticos, token)
    });
    iniciar_servicios(&config, simular);
    servir(escucha, config);
}

#[cfg(test)]
mod pruebas;
