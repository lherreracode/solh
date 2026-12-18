//! «Exponer puertos»: abre a la red un puerto TCP publicado por un contenedor y lo cierra solo cuando el contenedor se apaga, se reinicia o se borra.
//!
//! Docker no cambia los puertos de un contenedor ya creado. Si el puerto está publicado a la red basta con abrir el cortafuegos; si está publicado
//! solo en `127.0.0.1`, este servicio lo retransmite desde otro puerto. Abrir el cortafuegos lo hace `solh-admin` con la contraseña; cerrarlo, sin ella.
use crate::bloquear;
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

const AYUDANTE: &str = "/usr/local/sbin/solh-admin";
const CONEXIONES: usize = 128;
const REVISION: Duration = Duration::from_secs(2);

// ---------------------------------------------------------------- Relevo TCP

#[derive(Default)]
struct Compartido {
    parar: AtomicBool,
    activas: AtomicUsize,
    /// Las dos puntas de cada conexión abierta, para cortarlas al cerrar.
    abiertas: Mutex<HashMap<u64, [TcpStream; 2]>>,
}

/// Escucha en `escucha` y pasa cada conexión a `destino`. Al soltarlo deja de escuchar y corta las conexiones abiertas.
struct Relevo {
    comun: Arc<Compartido>,
    aceptador: Option<JoinHandle<()>>,
    #[cfg_attr(not(test), allow(dead_code))]
    local: SocketAddr,
}

impl Relevo {
    fn abrir(escucha: SocketAddr, destino: SocketAddr) -> std::io::Result<Relevo> {
        let oyente = TcpListener::bind(escucha)?;
        oyente.set_nonblocking(true)?;
        let local = oyente.local_addr()?;
        let comun = Arc::new(Compartido::default());
        let c = comun.clone();
        let aceptador = std::thread::Builder::new().spawn(move || {
            let mut n = 0u64;
            while !c.parar.load(Ordering::SeqCst) {
                match oyente.accept() {
                    Ok((cliente, _)) => {
                        if c.activas.load(Ordering::SeqCst) >= CONEXIONES {
                            continue;
                        }
                        c.activas.fetch_add(1, Ordering::SeqCst);
                        n += 1;
                        let (c2, id) = (c.clone(), n);
                        let hilo = std::thread::Builder::new().spawn(move || {
                            let _ = atender(&c2, id, cliente, destino);
                            bloquear(&c2.abiertas).remove(&id);
                            c2.activas.fetch_sub(1, Ordering::SeqCst);
                        });
                        if hilo.is_err() {
                            c.activas.fetch_sub(1, Ordering::SeqCst);
                        }
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        })?;
        Ok(Relevo {
            comun,
            aceptador: Some(aceptador),
            local,
        })
    }
}

fn atender(
    c: &Compartido,
    id: u64,
    cliente: TcpStream,
    destino: SocketAddr,
) -> std::io::Result<()> {
    cliente.set_nonblocking(false)?;
    let servidor = TcpStream::connect_timeout(&destino, Duration::from_secs(5))?;
    {
        let mut abiertas = bloquear(&c.abiertas);
        // Con el cerrojo tomado: o `drop` ve esta conexión y la corta, o aquí se ve que ya se está cerrando.
        if c.parar.load(Ordering::SeqCst) {
            return Ok(());
        }
        abiertas.insert(id, [cliente.try_clone()?, servidor.try_clone()?]);
    }
    let (mut de, mut a) = (servidor.try_clone()?, cliente.try_clone()?);
    let vuelta = std::thread::Builder::new().spawn(move || {
        let _ = std::io::copy(&mut de, &mut a);
        let _ = a.shutdown(Shutdown::Write);
    })?;
    let (mut de, mut a) = (cliente, servidor);
    let _ = std::io::copy(&mut de, &mut a);
    let _ = a.shutdown(Shutdown::Write);
    let _ = vuelta.join();
    Ok(())
}

impl Drop for Relevo {
    fn drop(&mut self) {
        self.comun.parar.store(true, Ordering::SeqCst);
        if let Some(h) = self.aceptador.take() {
            let _ = h.join();
        }
        for puntas in bloquear(&self.comun.abiertas).values() {
            for p in puntas {
                let _ = p.shutdown(Shutdown::Both);
            }
        }
    }
}

// ---------------------------------------------------------------- Lo que publica un contenedor

#[derive(Debug, Clone, Copy, PartialEq)]
struct Publicado {
    puerto: u16,
    contenedor: u16,
    /// Publicado a la red: no necesita relevo.
    directo: bool,
}

/// Puertos TCP publicados según `GET /containers/{id}/json`, ordenados por el puerto del equipo.
fn publicados(info: &Value) -> Vec<Publicado> {
    let mut v: BTreeMap<u16, Publicado> = BTreeMap::new();
    for (clave, enlaces) in info["NetworkSettings"]["Ports"]
        .as_object()
        .into_iter()
        .flatten()
    {
        let Some(contenedor) = clave
            .strip_suffix("/tcp")
            .and_then(|p| p.parse::<u16>().ok())
        else {
            continue;
        };
        for e in enlaces.as_array().into_iter().flatten() {
            let directo = match e["HostIp"].as_str().unwrap_or("") {
                "" | "0.0.0.0" | "::" => true,
                "127.0.0.1" => false,
                _ => continue,
            };
            let Some(puerto) = e["HostPort"]
                .as_str()
                .and_then(|p| p.parse::<u16>().ok())
                .filter(|p| *p > 0)
            else {
                continue;
            };
            let p = v.entry(puerto).or_insert(Publicado {
                puerto,
                contenedor,
                directo,
            });
            p.directo |= directo;
        }
    }
    v.into_values().collect()
}

fn en_marcha(info: &Value) -> bool {
    info["State"]["Running"].as_bool() == Some(true)
        && info["State"]["Restarting"].as_bool() != Some(true)
}

fn arranque(info: &Value) -> &str {
    info["State"]["StartedAt"].as_str().unwrap_or("")
}

// ---------------------------------------------------------------- Registro de exposiciones

/// Ejecuta `solh-admin` con esos argumentos; con contraseña o sin ella.
type Admin<'a> = &'a dyn Fn(&[&str], Option<&str>) -> Result<(), Error>;
/// La descripción de un contenedor según el motor.
type Motor<'a> = &'a dyn Fn(&str) -> Resultado;

struct Exposicion {
    id: String,
    arranque: String,
    publicado: u16,
    externo: u16,
    directo: bool,
    relevo: Option<Relevo>,
    /// Ya no vale, pero el cortafuegos todavía no confirmó el cierre: se reintenta.
    cerrando: bool,
}

impl Exposicion {
    fn sigue_valiendo(&self, motor: Motor) -> bool {
        // Sin respuesta del motor no se puede saber: se cierra.
        let Ok(info) = motor(&self.id) else {
            return false;
        };
        en_marcha(&info)
            && arranque(&info) == self.arranque
            && publicados(&info)
                .iter()
                .any(|p| p.puerto == self.publicado && p.directo == self.directo)
    }

    /// Corta el relevo y pide cerrar el cortafuegos. Devuelve si quedó cerrado.
    fn cerrar(&mut self, admin: Admin) -> bool {
        self.cerrando = true;
        self.relevo = None;
        admin(&["puertos", "cerrar", &self.externo.to_string()], None).is_ok()
    }
}

struct Registro(Mutex<Vec<Exposicion>>);

impl Registro {
    const fn nuevo() -> Registro {
        Registro(Mutex::new(Vec::new()))
    }

    #[allow(clippy::too_many_arguments)] // Se le pasan el motor, el ayudante y la interfaz para probarlo sin Docker ni root.
    fn exponer(
        &self,
        id: &str,
        publicado: u16,
        externo: Option<u16>,
        clave: &str,
        motor: Motor,
        admin: Admin,
        interfaz: Ipv4Addr,
    ) -> Resultado {
        let mut lista = bloquear(&self.0);
        let info = motor(id)?;
        if !en_marcha(&info) {
            return Err(Error::Http(409, "El contenedor no está en marcha.".into()));
        }
        let p = publicados(&info)
            .into_iter()
            .find(|p| p.puerto == publicado)
            .ok_or_else(|| Error::Http(409, "El contenedor no publica ese puerto TCP.".into()))?;
        let externo = match (p.directo, externo) {
            (true, _) => p.puerto,
            (false, Some(e)) => e,
            (false, None) => p.puerto.checked_add(10000).unwrap_or(p.puerto - 10000),
        };
        if externo < 1024 || (!p.directo && externo == p.puerto) {
            return Err(Error::Http(400, "El puerto externo tiene que ser 1024 o mayor y distinto del publicado en este equipo.".into()));
        }
        if lista.iter().any(|x| x.externo == externo) {
            return Err(Error::Http(
                409,
                format!("El puerto {externo} ya está expuesto."),
            ));
        }
        // El relevo se abre antes que el cortafuegos: si el puerto está ocupado no se llega a abrir nada.
        let relevo = if p.directo {
            None
        } else {
            let escucha = SocketAddr::from((interfaz, externo));
            let destino = SocketAddr::from((Ipv4Addr::LOCALHOST, p.puerto));
            Some(Relevo::abrir(escucha, destino).map_err(|e| {
                Error::Http(409, format!("No se pudo usar el puerto {externo}: {e}"))
            })?)
        };
        admin(&["puertos", "abrir", &externo.to_string()], Some(clave))?;
        lista.push(Exposicion {
            id: id.into(),
            arranque: arranque(&info).into(),
            publicado,
            externo,
            directo: p.directo,
            relevo,
            cerrando: false,
        });
        Ok(json!({ "ok": true, "externo": externo }))
    }

    /// Cierra las exposiciones cuyo contenedor se apagó, se reinició, se borró o cambió, y reintenta los cierres pendientes.
    fn revisar(&self, motor: Motor, admin: Admin) {
        bloquear(&self.0).retain_mut(|x| {
            if !x.cerrando && x.sigue_valiendo(motor) {
                return true;
            }
            !x.cerrar(admin)
        });
    }

    fn ocultar(&self, externo: u16, admin: Admin) -> Resultado {
        let mut lista = bloquear(&self.0);
        let i = lista
            .iter()
            .position(|x| x.externo == externo)
            .ok_or_else(|| Error::Http(404, "Ese puerto no está expuesto.".into()))?;
        if !lista[i].cerrar(admin) {
            return Err(Error::Http(
                502,
                "No se pudo cerrar el cortafuegos; se va a reintentar.".into(),
            ));
        }
        lista.remove(i);
        Ok(json!({ "ok": true }))
    }

    fn externo_de(&self, id: &str, publicado: u16) -> Option<u16> {
        bloquear(&self.0)
            .iter()
            .find(|x| x.id == id && x.publicado == publicado && !x.cerrando)
            .map(|x| x.externo)
    }

    fn vacio(&self) -> bool {
        bloquear(&self.0).is_empty()
    }
}

static REGISTRO: Registro = Registro::nuevo();
static LIMPIO: Mutex<bool> = Mutex::new(false);
static VIGILANDO: AtomicBool = AtomicBool::new(false);

/// Mientras haya puertos expuestos el servicio no se apaga.
pub(crate) fn activo() -> bool {
    !REGISTRO.vacio()
}

fn inspeccionar(id: &str) -> Resultado {
    crate::docker::pedir_json("GET", &format!("/containers/{id}/json"), None)
}

fn administrar(args: &[&str], clave: Option<&str>) -> Result<(), Error> {
    let mut orden = Command::new("sudo");
    match clave {
        Some(_) => orden.args(["-k", "-S", "-p", ""]),
        None => orden.arg("-n"),
    };
    // En inglés para poder reconocer una contraseña equivocada.
    orden
        .arg(AYUDANTE)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    let falla = |e: std::io::Error| Error::Http(502, format!("No se pudo ejecutar sudo: {e}"));
    let mut hijo = orden.spawn().map_err(falla)?;
    if let Some(mut entrada) = hijo.stdin.take() {
        if let Some(c) = clave {
            let _ = writeln!(entrada, "{c}");
        }
    }
    let salida = hijo.wait_with_output().map_err(falla)?;
    if salida.status.success() {
        return Ok(());
    }
    let errores = String::from_utf8_lossy(&salida.stderr);
    if errores.contains("incorrect password") || errores.contains("try again") {
        return Err(Error::Http(403, "La contraseña no es correcta.".into()));
    }
    Err(Error::Http(
        502,
        errores
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("solh-admin falló")
            .trim()
            .to_string(),
    ))
}

/// Una vez por arranque del servicio: cierra lo que haya quedado abierto de una ejecución anterior (que ya nadie vigila).
fn limpiar_restos() -> Result<(), Error> {
    let mut limpio = bloquear(&LIMPIO);
    if !*limpio {
        administrar(&["puertos", "cerrar", "todos"], None)?;
        *limpio = true;
    }
    Ok(())
}

fn vigilar() {
    if VIGILANDO.swap(true, Ordering::SeqCst) {
        return;
    }
    let hilo = std::thread::Builder::new().spawn(|| loop {
        std::thread::sleep(REVISION);
        if !REGISTRO.vacio() {
            REGISTRO.revisar(&inspeccionar, &administrar);
        }
    });
    if hilo.is_err() {
        VIGILANDO.store(false, Ordering::SeqCst);
    }
}

/// La dirección de este equipo en la red local. «Conectar» un socket UDP solo elige la ruta: no envía nada.
fn direccion_local() -> Option<String> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

fn listar() -> Resultado {
    let mut contenedores = Vec::new();
    for c in crate::docker::pedir_json("GET", "/containers/json", None)?
        .as_array()
        .into_iter()
        .flatten()
    {
        let Some(id) = c["Id"]
            .as_str()
            .filter(|i| i.bytes().all(|b| b.is_ascii_alphanumeric()))
        else {
            continue;
        };
        let Ok(info) = inspeccionar(id) else { continue };
        let puertos: Vec<Value> = publicados(&info).into_iter()
            .map(|p| json!({ "puerto": p.puerto, "contenedor": p.contenedor, "directo": p.directo, "externo": REGISTRO.externo_de(id, p.puerto) }))
            .collect();
        if !puertos.is_empty() {
            let nombre = info["Name"].as_str().unwrap_or(id).trim_start_matches('/');
            contenedores.push(json!({ "id": id, "nombre": nombre, "puertos": puertos }));
        }
    }
    Ok(json!({ "contenedores": contenedores, "direccion": direccion_local() }))
}

fn pedido(cuerpo: &[u8]) -> Result<(String, u16, Option<u16>, String), Error> {
    let malo = || Error::Http(400, "Petición no válida.".to_string());
    let v: Value = serde_json::from_slice(cuerpo).map_err(|_| malo())?;
    let id = v["id"]
        .as_str()
        .filter(|i| !i.is_empty() && i.len() <= 64 && i.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or_else(malo)?;
    let numero = |x: &Value| {
        x.as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .filter(|n| *n > 0)
    };
    let puerto = numero(&v["puerto"]).ok_or_else(malo)?;
    let externo = if v["externo"].is_null() {
        None
    } else {
        Some(numero(&v["externo"]).ok_or_else(malo)?)
    };
    let clave = v["clave"].as_str().unwrap_or("");
    if clave.is_empty() || clave.len() > 512 || clave.contains(['\n', '\0']) {
        return Err(Error::Http(400, "Escribe tu contraseña.".into()));
    }
    Ok((id.into(), puerto, externo, clave.into()))
}

fn manejar(p: &Peticion, sub: &str, simular: bool) -> Resultado {
    match (p.metodo.as_str(), sub) {
        // Precarga del manifiesto: no habla con el motor, para no arrancarlo.
        ("GET", "inicio") => {
            if !simular {
                limpiar_restos()?;
            }
            Ok(json!({ "ok": true }))
        }
        ("GET", "") => listar(),
        ("POST", "") => {
            let (id, puerto, externo, clave) = pedido(&p.cuerpo)?;
            if simular {
                return Err(Error::Http(
                    409,
                    "En el modo simulado no se abren puertos.".into(),
                ));
            }
            limpiar_restos()?;
            vigilar();
            REGISTRO.exponer(
                &id,
                puerto,
                externo,
                &clave,
                &inspeccionar,
                &administrar,
                Ipv4Addr::UNSPECIFIED,
            )
        }
        ("POST", "cerrar") => {
            let externo = p
                .param("puerto")
                .and_then(|t| t.parse::<u16>().ok())
                .ok_or_else(|| Error::Http(400, "Falta el puerto.".to_string()))?;
            REGISTRO.ocultar(externo, &administrar)
        }
        _ => Err(Error::Http(404, "Ruta de Docker desconocida.".into())),
    }
}

pub(crate) fn rutas(p: &Peticion, simular: bool) -> Option<Respuesta> {
    let sub = match p.ruta.strip_prefix("/api/docker/exposiciones")? {
        "" => "",
        r => r.strip_prefix('/')?,
    };
    Some(crate::respuesta_valor(manejar(p, sub, simular)))
}

