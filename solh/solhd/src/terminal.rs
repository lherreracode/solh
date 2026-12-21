//! Terminal: una shell real en un pseudoterminal (PTY). El navegador la maneja con xterm.js por sondeo largo:
//! lee los bytes nuevos desde un desplazamiento y escribe teclas por POST. La shell corre como el usuario de SOLH.
//! El shell lee todas sus terminales con una sola espera (`leer-varias`): Chromium abre a lo sumo 6 conexiones con solhd, y con una espera
//! por terminal, cinco terminales y las notificaciones las ocupaban todas y el resto del escritorio quedaba en cola.
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::json;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex};
use std::time::{Duration, Instant};

const MAX_BUFER: usize = 1 << 20;
const MAX_SESIONES: usize = 16;
/// Al llegar salida nueva a un pedido que estaba esperando, se aguarda este tiempo antes de responder para mandar junto lo que siga llegando.
/// Un programa de pantalla completa (un agente de IA, `htop`) escribe en muchos pedazos chicos: sin esto, cada pedazo era una petición HTTP, una
/// decodificación y un dibujo del escritorio. 12 ms es menos que un cuadro de pantalla: al teclear no se nota.
const AGRUPAR: Duration = Duration::from_millis(12);
/// Con esta cantidad de salida pendiente se responde enseguida, sin agrupar más.
const AGRUPAR_HASTA: usize = 64 * 1024;
/// Lo más que espera una lectura sin novedades antes de responder vacía.
const ESPERA_MAXIMA: Duration = Duration::from_secs(20);
/// Lo más que se puede pedir que se demore una terminal en `leer-varias` (las de segundo plano piden 100 o 250 ms).
const PAUSA_MAXIMA: u64 = 1000;

struct Estado {
    datos: Vec<u8>,
    base: usize,
    fin: Option<Instant>,
}
struct Sesion {
    estado: Mutex<Estado>,
    aviso: Condvar,
    maestro: Mutex<File>,
    pid: i32,
    contenedor: bool,
    /// La página del shell que la muestra y el título de su pestaña. Una página nueva (tras recargar o caerse el visor) las recupera.
    duenio: Mutex<(String, String)>,
}
/// `None` en el mapa es una reserva de slot mientras se crea el PTY fuera del lock.
type Registro = Mutex<Option<HashMap<String, Option<Arc<Sesion>>>>>;
static SESIONES: LazyLock<Arc<Registro>> = LazyLock::new(|| Arc::new(Mutex::new(None)));
static CONTADOR: AtomicU64 = AtomicU64::new(0);
use crate::bloquear;

/// Aviso común para `leer-varias`: cada salida nueva, fin o cierre de cualquier terminal sube el número y despierta a quien espera.
static NOVEDADES: (Mutex<u64>, Condvar) = (Mutex::new(0), Condvar::new());
fn avisar_novedad() {
    *bloquear(&NOVEDADES.0) += 1;
    NOVEDADES.1.notify_all();
}

/// Registro de sesiones: en pruebas se sustituye por uno por hilo, sin cerrojos globales.
fn sesiones() -> Arc<Registro> {
    #[cfg(test)]
    if let Some(a) = PRUEBA_SESIONES.with(|s| s.borrow().clone()) {
        return a;
    }
    Arc::clone(&SESIONES)
}

#[cfg(test)]
thread_local! {
    static PRUEBA_SESIONES: std::cell::RefCell<Option<Arc<Registro>>> = const { std::cell::RefCell::new(None) };
    /// Aviso y demora artificiales para comprobar que el registro no queda tomado mientras se crea el PTY.
    static AVISO_DEMORA: std::cell::RefCell<Option<std::sync::mpsc::Sender<()>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn con_sesiones_aisladas<T>(f: impl FnOnce() -> T) -> T {
    PRUEBA_SESIONES.with(|s| {
        let anterior = s.borrow_mut().replace(Arc::new(Mutex::new(None)));
        let resultado = f();
        *s.borrow_mut() = anterior;
        resultado
    })
}

fn tamano(fd: i32, filas: u16, cols: u16) {
    let ws = libc::winsize {
        ws_row: filas.max(1),
        ws_col: cols.max(1),
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: `ws` es un winsize válido durante la llamada. Si `fd` no fuera un terminal, ioctl solo falla.
    unsafe {
        libc::ioctl(fd, libc::TIOCSWINSZ, &ws);
    }
}

/// La orden para entrar a un contenedor Docker en marcha. El nombre se valida: va directo a la línea de órdenes.
fn orden_contenedor(c: &str) -> Result<Vec<String>, Error> {
    if !c.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
        || !c
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
    {
        return Err(Error::Http(400, "Nombre de contenedor no válido.".into()));
    }
    Ok(vec![
        "docker".into(),
        "exec".into(),
        "-it".into(),
        c.into(),
        "sh".into(),
        "-c".into(),
        "command -v bash >/dev/null && exec bash || exec sh".into(),
    ])
}

/// Pide a `agentes` que resuelva la herramienta o el agente a ejecutar; devuelve su respuesta (`linea` y, si cambia, `dir`).
fn resolver_agente(consulta: Vec<(String, String)>) -> Resultado {
    crate::agentes::resolver(&Peticion {
        metodo: "GET".into(),
        ruta: "/api/agentes/resolver".into(),
        consulta,
        cabeceras: vec![],
        cuerpo: vec![],
    })
}

/// La orden para usar una herramienta conocida y volver a la shell al terminar; puede cambiar la carpeta de arranque.
fn orden_herramienta(
    p: &Peticion,
    herramienta: &str,
    shell: String,
    dir: &mut String,
) -> Result<Vec<String>, Error> {
    let consulta = vec![
        ("usar_herramienta".into(), herramienta.into()),
        ("dir".into(), p.param("dir").unwrap_or_default().into()),
    ];
    let r = resolver_agente(consulta)?;
    if let Some(c) = r["dir"].as_str() {
        *dir = c.to_string();
    }
    Ok(vec![
        shell,
        "-c".into(),
        format!("{}; exec \"$SHELL\" -l", r["linea"].as_str().unwrap_or("")),
    ])
}

/// La orden para ejecutar un agente de IA (o instalarlo) y volver a la shell al terminar; puede cambiar la carpeta de arranque.
fn orden_agente(
    p: &Peticion,
    a: &str,
    shell: String,
    dir: &mut String,
) -> Result<Vec<String>, Error> {
    let instalar = p.param("instalar") == Some("1");
    let d = p.param("dir").filter(|d| !d.is_empty()).unwrap_or("");
    let consulta = [
        ("agente", a),
        ("instalar", if instalar { "1" } else { "0" }),
        ("dir", d),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let r = resolver_agente(consulta)?;
    if let Some(c) = r["dir"].as_str() {
        *dir = c.to_string();
    }
    let cierre = if instalar {
        r#"; resultado=$?; echo; if [ "$resultado" -eq 0 ]; then echo '[Instalación completada]'; else echo "[La instalación falló: código $resultado]"; fi; printf '\033]777;solh-instalacion-fin\007'; exec "$SHELL" -l"#
    } else {
        "; exec \"$SHELL\" -l"
    };
    Ok(vec![
        shell,
        "-c".into(),
        format!("{}{}", r["linea"].as_str().unwrap_or(""), cierre),
    ])
}

/// La shell del usuario, que puede empezar en otra carpeta (el Editor la abre en la del proyecto).
fn orden_shell(p: &Peticion, shell: String, dir: &mut String) -> Result<Vec<String>, Error> {
    if let Some(d) = p.param("dir").filter(|d| !d.is_empty()) {
        let r = crate::archivos::normalizar(d)?;
        if !r.is_dir() {
            return Err(Error::Http(400, "No es una carpeta.".into()));
        }
        *dir = r.display().to_string();
    }
    Ok(vec![shell, "-l".into()])
}

/// Qué ejecutar: un contenedor Docker, una herramienta o agente de IA (o su instalador) o la shell del usuario.
/// Devuelve la orden y deja en `dir` la carpeta donde arranca.
fn resolver_orden(p: &Peticion, dir: &mut String) -> Result<Vec<String>, Error> {
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| s.starts_with('/'))
        .unwrap_or_else(|| "/bin/bash".into());
    if let Some(c) = p.param("contenedor").filter(|c| !c.is_empty()) {
        orden_contenedor(c)
    } else if let Some(herramienta) = p.param("usar_herramienta") {
        orden_herramienta(p, herramienta, shell, dir)
    } else if let Some(a) = p.param("agente").filter(|a| !a.is_empty()) {
        orden_agente(p, a, shell, dir)
    } else {
        orden_shell(p, shell, dir)
    }
}

/// Reserva un id de terminal bajo un lock corto (crear el PTY y el proceso queda fuera para no bloquear al resto). Si ya hay
/// demasiadas, desaloja la que terminó hace más tiempo; si ninguna terminó, responde 429.
fn reservar_id(registro_arc: &Registro) -> Result<String, Error> {
    let mut registro = bloquear(registro_arc);
    let sesiones = registro.get_or_insert_with(HashMap::new);
    if sesiones.len() >= MAX_SESIONES {
        let anterior = sesiones
            .iter()
            .filter_map(|(id, sesion)| {
                sesion
                    .as_ref()
                    .and_then(|s| bloquear(&s.estado).fin.map(|fin| (fin, id)))
            })
            .min()
            .map(|(_, id)| id.clone())
            .ok_or(Error::Http(
                429,
                "Hay demasiadas terminales abiertas.".into(),
            ))?;
        sesiones.remove(&anterior);
    }
    let id = format!("p{}", CONTADOR.fetch_add(1, Ordering::SeqCst) + 1);
    sesiones.insert(id.clone(), None);
    Ok(id)
}

/// Crea el PTY y arranca `orden` en `dir` con un hilo que lee su salida; la terminal queda lista en una `Sesion`.
fn lanzar(orden: &[String], dir: &str, filas: u16, cols: u16) -> Result<Arc<Sesion>, Error> {
    let (mut m, mut s) = (0, 0);
    // SAFETY: openpty escribe dos descriptores en `m` y `s`, enteros propios; el resto de argumentos son nulos, que son opcionales.
    if unsafe {
        libc::openpty(
            &mut m,
            &mut s,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
        )
    } != 0
    {
        return Err(Error::Http(500, "No se pudo crear el terminal.".into()));
    }
    // Sin CLOEXEC, cada shell heredaría el maestro de su propio PTY (y de los ya abiertos): el terminal nunca colgaría al cerrar
    // solhd o la sesión, y los programas (claude, codex…) quedarían huérfanos para siempre. El hijo recibe el esclavo por dup2.
    // SAFETY: fcntl sobre los dos descriptores que openpty acaba de abrir y que siguen abiertos.
    unsafe {
        libc::fcntl(m, libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(s, libc::F_SETFD, libc::FD_CLOEXEC);
    }
    tamano(m, filas, cols);
    // SAFETY: `s` y `m` son descriptores recién abiertos por openpty que nadie más posee: cada File pasa a ser su dueño y los cierra.
    let (esclavo, maestro) = unsafe { (File::from_raw_fd(s), File::from_raw_fd(m)) };
    let mut c = Command::new(&orden[0]);
    c.args(&orden[1..])
        .current_dir(dir)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .stdin(Stdio::from(
            esclavo
                .try_clone()
                .map_err(|e| Error::Http(500, e.to_string()))?,
        ))
        .stdout(Stdio::from(
            esclavo
                .try_clone()
                .map_err(|e| Error::Http(500, e.to_string()))?,
        ))
        .stderr(Stdio::from(esclavo));
    // SAFETY: pre_exec corre entre fork y exec: la clausura solo llama a setsid e ioctl, que son seguros en ese punto.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY as _, 0);
            Ok(())
        });
    }
    let lector = maestro
        .try_clone()
        .map_err(|e| Error::Http(500, e.to_string()))?;
    let mut hijo = c
        .spawn()
        .map_err(|e| Error::Http(500, format!("No se pudo iniciar la shell: {}", e)))?;
    let ses = Arc::new(Sesion {
        estado: Mutex::new(Estado {
            datos: Vec::new(),
            base: 0,
            fin: None,
        }),
        aviso: Condvar::new(),
        maestro: Mutex::new(maestro),
        pid: hijo.id() as i32,
        contenedor: orden[0] == "docker",
        duenio: Mutex::default(),
    });
    let s2 = Arc::clone(&ses);
    std::thread::spawn(move || {
        let (mut l, mut b) = (lector, [0u8; 8192]);
        loop {
            match l.read(&mut b) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut e = bloquear(&s2.estado);
                    e.datos.extend_from_slice(&b[..n]);
                    if e.datos.len() > MAX_BUFER {
                        let sobra = e.datos.len() - MAX_BUFER;
                        e.datos.drain(..sobra);
                        e.base += sobra;
                    }
                    s2.aviso.notify_all();
                    drop(e);
                    avisar_novedad();
                }
            }
        }
        let _ = hijo.wait();
        bloquear(&s2.estado).fin = Some(Instant::now());
        s2.aviso.notify_all();
        avisar_novedad();
    });
    Ok(ses)
}

fn abrir(p: &Peticion) -> Resultado {
    let (filas, cols) = (
        p.param("filas")
            .and_then(|x| x.parse().ok())
            .unwrap_or(24u16),
        p.param("cols")
            .and_then(|x| x.parse().ok())
            .unwrap_or(80u16),
    );
    let mut dir = crate::entorno::casa_texto().unwrap_or_else(|| "/".into());
    let orden = resolver_orden(p, &mut dir)?;
    let registro_arc = sesiones();
    let id = reservar_id(&registro_arc)?;
    #[cfg(test)]
    if let Some(ms) = p.param("demora_prueba").and_then(|d| d.parse::<u64>().ok()) {
        if let Some(aviso) = AVISO_DEMORA.with(|a| a.borrow_mut().take()) {
            let _ = aviso.send(());
        }
        std::thread::sleep(Duration::from_millis(ms));
    }
    match lanzar(&orden, &dir, filas, cols) {
        Ok(ses) => {
            let parametro = |n: &str| p.param(n).unwrap_or("").to_string();
            *bloquear(&ses.duenio) = (parametro("pagina"), parametro("titulo"));
            {
                let mut registro = bloquear(&registro_arc);
                if let Some(m) = registro.as_mut() {
                    m.insert(id.clone(), Some(ses));
                }
            }
            Ok(json!({ "id": id }))
        }
        Err(e) => {
            {
                let mut registro = bloquear(&registro_arc);
                if let Some(m) = registro.as_mut() {
                    m.remove(&id);
                }
            }
            Err(e)
        }
    }
}

fn sesion(p: &Peticion) -> Result<Arc<Sesion>, Error> {
    bloquear(&sesiones())
        .as_ref()
        .and_then(|m| m.get(p.param("id").unwrap_or("")).and_then(|s| s.clone()))
        .ok_or(Error::Http(404, "Esa terminal ya no existe.".into()))
}

fn leer(p: &Peticion) -> Resultado {
    let s = sesion(p)?;
    let desde = p
        .param("desde")
        .and_then(|d| d.parse::<usize>().ok())
        .unwrap_or(0);
    let mut e = bloquear(&s.estado);
    if e.base + e.datos.len() <= desde && e.fin.is_none() {
        e = s
            .aviso
            .wait_timeout(e, ESPERA_MAXIMA)
            .unwrap_or_else(|x| x.into_inner())
            .0;
        // Llegó salida nueva: se espera un momento (sin el cerrojo, para que el lector siga guardando) y se manda todo junto.
        let nuevos = (e.base + e.datos.len()).saturating_sub(desde);
        if nuevos > 0 && nuevos < AGRUPAR_HASTA && e.fin.is_none() {
            drop(e);
            std::thread::sleep(AGRUPAR);
            e = bloquear(&s.estado);
        }
    }
    Ok(trozo(&e, desde))
}

/// Lo nuevo desde `desde` (lo que el búfer ya descartó se saltea), el total escrito y si la terminal terminó sin nada más por leer.
fn trozo(e: &Estado, desde: usize) -> serde_json::Value {
    let ini = desde.max(e.base);
    let total = e.base + e.datos.len();
    let trozo = if ini < total {
        &e.datos[ini - e.base..]
    } else {
        &[][..]
    };
    json!({ "datos": STANDARD.encode(trozo), "total": total, "fin": e.fin.is_some() && ini >= total })
}

/// Un pedido de `leer-varias`: terminal, desde dónde y cuánto demorarla.
struct Pedido {
    id: String,
    desde: usize,
    pausa: Duration,
}

/// `ids=id:desde:pausa_ms,…` (la pausa es opcional). A lo sumo [`MAX_SESIONES`]: el registro no guarda más.
fn pedidos(p: &Peticion) -> Result<Vec<Pedido>, Error> {
    let uno = |x: &str| {
        let mut c = x.split(':');
        let id = c.next().filter(|id| !id.is_empty())?.to_string();
        let desde = c.next()?.parse().ok()?;
        let pausa = c.next().map_or(Some(0), |s| s.parse::<u64>().ok())?;
        c.next().is_none().then(|| Pedido {
            id,
            desde,
            pausa: Duration::from_millis(pausa.min(PAUSA_MAXIMA)),
        })
    };
    match p
        .param("ids")
        .unwrap_or("")
        .split(',')
        .filter(|x| !x.is_empty())
        .map(uno)
        .collect::<Option<Vec<_>>>()
    {
        Some(v) if !v.is_empty() && v.len() <= MAX_SESIONES => Ok(v),
        _ => Err(Error::Http(400, "Pedido de terminales no válido.".into())),
    }
}

/// Lo que ya se puede responder: cada terminal con salida nueva (o terminada) cuya pausa pasó, y las que ya no existen. También cuándo
/// se cumple la primera pausa de una terminal que tiene novedades, y cuántos bytes nuevos hay y si alguna terminó (para decidir si agrupar).
fn revisar(
    pedidos: &[Pedido],
    inicio: Instant,
    ahora: Instant,
) -> (
    serde_json::Map<String, serde_json::Value>,
    Option<Instant>,
    usize,
    bool,
) {
    let registro = sesiones();
    let abiertas: Vec<Option<Arc<Sesion>>> = {
        let r = bloquear(&registro);
        pedidos
            .iter()
            .map(|x| {
                r.as_ref()
                    .and_then(|m| m.get(&x.id))
                    .and_then(|s| s.clone())
            })
            .collect()
    };
    let (mut listos, mut proxima, mut nuevos, mut terminada) =
        (serde_json::Map::new(), None::<Instant>, 0, false);
    for (x, s) in pedidos.iter().zip(abiertas) {
        let Some(s) = s else {
            listos.insert(x.id.clone(), json!({ "no_existe": true }));
            terminada = true;
            continue;
        };
        let e = bloquear(&s.estado);
        let total = e.base + e.datos.len();
        if total <= x.desde && e.fin.is_none() {
            continue;
        }
        let cuando = inicio + x.pausa;
        if ahora < cuando {
            proxima = Some(proxima.map_or(cuando, |p| p.min(cuando)));
            continue;
        }
        nuevos += total.saturating_sub(x.desde);
        terminada |= e.fin.is_some();
        listos.insert(x.id.clone(), trozo(&e, x.desde));
    }
    (listos, proxima, nuevos, terminada)
}

/// Lee varias terminales con una sola espera: responde apenas alguna tiene salida nueva (pasada su pausa), con todas las que la tengan;
/// vacío a los [`ESPERA_MAXIMA`]. La pausa demora a las terminales en segundo plano sin hacer esperar a las demás.
fn leer_varias(p: &Peticion) -> Resultado {
    let pedidos = pedidos(p)?;
    let inicio = Instant::now();
    let limite = inicio + ESPERA_MAXIMA;
    let mut espero = false;
    loop {
        // El número se lee antes de revisar: una novedad posterior lo cambia y la espera de abajo no se la pierde.
        let vuelta = *bloquear(&NOVEDADES.0);
        let ahora = Instant::now();
        let (listos, proxima, nuevos, terminada) = revisar(&pedidos, inicio, ahora);
        if !listos.is_empty() {
            // Como en `leer`: si se estaba esperando y llegó poco, se aguarda un momento para mandar junto lo que siga llegando.
            if espero && nuevos < AGRUPAR_HASTA && !terminada {
                std::thread::sleep(AGRUPAR);
                return Ok(serde_json::Value::Object(
                    revisar(&pedidos, inicio, Instant::now()).0,
                ));
            }
            return Ok(serde_json::Value::Object(listos));
        }
        if ahora >= limite {
            return Ok(json!({}));
        }
        let hasta = proxima.map_or(limite, |p| p.min(limite));
        let n = bloquear(&NOVEDADES.0);
        drop(
            NOVEDADES
                .1
                .wait_timeout_while(n, hasta.saturating_duration_since(ahora), |n| *n == vuelta)
                .unwrap_or_else(|x| x.into_inner()),
        );
        espero = true;
    }
}

fn escribir(p: &Peticion) -> Resultado {
    let s = sesion(p)?;
    if p.cuerpo.len() > 1 << 20 {
        return Err(Error::Http(413, "Demasiado texto de una vez.".into()));
    }
    bloquear(&s.maestro)
        .write_all(&p.cuerpo)
        .map_err(|e| Error::Http(410, format!("La terminal se cerró: {}", e)))?;
    Ok(json!({ "ok": true }))
}

fn cambiar_tamano(p: &Peticion) -> Resultado {
    let s = sesion(p)?;
    let (f, c) = (
        p.param("filas")
            .and_then(|x| x.parse().ok())
            .unwrap_or(24u16),
        p.param("cols")
            .and_then(|x| x.parse().ok())
            .unwrap_or(80u16),
    );
    tamano(bloquear(&s.maestro).as_raw_fd(), f, c);
    Ok(json!({ "ok": true }))
}

/// `(pid, ppid, sesión, inicio)` de cada proceso, con el lector común de `/proc/<pid>/stat`.
fn tabla_procesos() -> Vec<(i32, i32, i32, u64)> {
    solh_comun::procesos::listar()
        .into_iter()
        .map(|p| (p.pid as i32, p.ppid as i32, p.sesion as i32, p.inicio))
        .collect()
}

/// Procesos de la sesión `sid` (la que abrió `setsid` en el hijo de la terminal) y todos sus descendientes, aunque hayan abierto
/// su propia sesión: un navegador que lanza un agente (Playwright, servidores MCP) usa `setsid` y se escaparía.
fn procesos_de_sesion(sid: i32) -> Vec<(i32, u64)> {
    let tabla = tabla_procesos();
    let mut elegidos: Vec<(i32, u64)> = tabla
        .iter()
        .filter(|x| x.2 == sid)
        .map(|x| (x.0, x.3))
        .collect();
    let mut i = 0;
    while i < elegidos.len() {
        let padre = elegidos[i].0;
        for x in tabla.iter().filter(|x| x.1 == padre) {
            if !elegidos.iter().any(|e| e.0 == x.0) {
                elegidos.push((x.0, x.3));
            }
        }
        i += 1;
    }
    elegidos
}

/// Cierra todo lo que corre en la terminal, no solo su grupo: una shell interactiva pone cada orden (claude, codex…) en su
/// propio grupo de procesos, y esos programas lanzan otros (rust-analyzer, servidores MCP, navegadores de prueba) que también quedarían vivos.
/// Primero SIGHUP para que terminen bien; a los 3 s, SIGKILL a lo que siga (los mismos procesos, comprobando que el PID no se reutilizó,
/// y lo que haya aparecido en la sesión mientras tanto).
fn terminar_sesion(sid: i32) {
    if sid <= 1 {
        return;
    }
    let antes = procesos_de_sesion(sid);
    for &(pid, _) in &antes {
        // SAFETY: kill solo envía una señal: no accede a la memoria del proceso. Los pids se acaban de leer de /proc; el SIGKILL de abajo vuelve a comprobar la hora de inicio por si se reutilizó alguno.
        unsafe {
            libc::kill(pid, libc::SIGHUP);
            libc::kill(pid, libc::SIGCONT);
        }
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        let nuevos = procesos_de_sesion(sid);
        let vivos: std::collections::HashMap<i32, u64> =
            tabla_procesos().into_iter().map(|x| (x.0, x.3)).collect();
        for (pid, inicio) in antes.into_iter().chain(nuevos) {
            if pid > 1 && vivos.get(&pid) == Some(&inicio) {
                // SAFETY: kill solo envía una señal: no accede a la memoria del proceso. Se comprobó justo antes que el pid sigue siendo el mismo proceso (misma hora de inicio).
                unsafe {
                    libc::kill(pid, libc::SIGKILL);
                }
            }
        }
    });
}

fn cerrar(p: &Peticion) -> Resultado {
    let id = p.param("id").unwrap_or("");
    if let Some(s) = bloquear(&sesiones())
        .as_mut()
        .and_then(|m| m.remove(id))
        .flatten()
    {
        terminar_sesion(s.pid);
        avisar_novedad();
    }
    Ok(json!({ "ok": true }))
}

/// Las terminales en marcha que abrió otra página y que, por lo tanto, nadie muestra: pasan a ser de la que pregunta. Así un agente con
/// horas de trabajo sigue al alcance aunque el shell se recargue.
fn recuperar(p: &Peticion) -> Resultado {
    let pagina = p
        .param("pagina")
        .filter(|x| !x.is_empty())
        .ok_or(Error::Http(400, "Falta la página.".into()))?;
    let registro = sesiones();
    let registro = bloquear(&registro);
    let mut huerfanas = Vec::new();
    for (id, s) in registro.iter().flatten() {
        let Some(s) = s else { continue };
        let escrito = {
            let e = bloquear(&s.estado);
            if e.fin.is_some() {
                continue;
            }
            e.base + e.datos.len()
        };
        let mut duenio = bloquear(&s.duenio);
        if duenio.0.is_empty() || duenio.0 == pagina {
            continue;
        }
        duenio.0 = pagina.to_string();
        huerfanas.push((
            id[1..].parse::<u64>().unwrap_or(0),
            json!({ "id": id, "titulo": duenio.1, "contenedor": s.contenedor, "escrito": escrito }),
        ));
    }
    huerfanas.sort_by_key(|x| x.0);
    let lista: Vec<_> = huerfanas.into_iter().map(|x| x.1).collect();
    Ok(json!({ "terminales": lista }))
}

pub fn manejar(p: &Peticion, sub: &str) -> Resultado {
    match (p.metodo.as_str(), sub) {
        ("POST", "abrir") => abrir(p),
        ("GET", "leer") => leer(p),
        ("GET", "leer-varias") => leer_varias(p),
        ("POST", "escribir") => escribir(p),
        ("POST", "tamano") => cambiar_tamano(p),
        ("POST", "cerrar") => cerrar(p),
        ("POST", "recuperar") => recuperar(p),
        _ => Err(Error::Http(404, "Ruta de terminal desconocida.".into())),
    }
}

pub(crate) fn rutas(p: &Peticion) -> Option<crate::http::Respuesta> {
    let ruta = p.ruta.strip_prefix("/api/terminal/")?;
    Some(crate::respuesta_valor(manejar(p, ruta)))
}

#[cfg(test)]
mod pruebas;
