//! La conexión en curso: arranca `sudo -n solh-vpn ayudante conectar …`, lee lo que escribe openconnect y lo resume en un estado para la interfaz.
use crate::{ayudante, perfiles::Perfil, sso, validar};
use serde_json::{json, Value};
use solh_complemento::error::{Error, Resultado};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::process::ChildStdin;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAX_REGISTRO: usize = 200;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fase {
    Desconectada,
    Conectando,
    Conectada,
    Error,
}

impl Fase {
    fn nombre(self) -> &'static str {
        match self {
            Fase::Desconectada => "desconectada",
            Fase::Conectando => "conectando",
            Fase::Conectada => "conectada",
            Fase::Error => "error",
        }
    }
}

pub struct Estado {
    pub fase: Fase,
    pub perfil: String,
    pub mensaje: String,
    pub ip: String,
    /// Dirección que el usuario debe abrir para iniciar sesión en el navegador (SAML). La interfaz la abre una vez.
    pub url: Option<String>,
    pub desde: u64,
    pub registro: VecDeque<String>,
    /// Lo último que openconnect escribió sin terminar la línea: si se queda quieto, es una pregunta.
    pub parcial: String,
    pub parcial_ms: u128,
    /// La contraseña que se pidió al conectar: se usa solo para la primera pregunta de contraseña y se olvida.
    pub clave: Option<String>,
    /// Conexión que ya estaba al arrancar: ningún hilo espera su fin, se comprueba al preguntar por el estado.
    pub heredada: bool,
}

impl Estado {
    const fn vacio() -> Estado {
        Estado {
            fase: Fase::Desconectada,
            perfil: String::new(),
            mensaje: String::new(),
            ip: String::new(),
            url: None,
            desde: 0,
            registro: VecDeque::new(),
            parcial: String::new(),
            parcial_ms: 0,
            clave: None,
            heredada: false,
        }
    }
}

static ESTADO: Mutex<Estado> = Mutex::new(Estado::vacio());
/// La entrada estándar de openconnect, para contestar lo que pregunte.
static ENTRADA: Mutex<Option<ChildStdin>> = Mutex::new(None);
/// Cada conexión nueva tiene su número: el vigilante de una conexión vieja se detiene solo.
static GENERACION: AtomicU64 = AtomicU64::new(0);
/// Tiempo sin escribir para considerar que una línea sin terminar es una pregunta.
const QUIETO_MS: u128 = 600;

fn estado_lock() -> MutexGuard<'static, Estado> {
    ESTADO.lock().unwrap_or_else(PoisonError::into_inner)
}

fn ahora_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

fn ahora() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// ¿Hay algo que no deba apagarse? (la VPN se está conectando o está conectada)
pub fn ocupado() -> bool {
    let mut e = estado_lock();
    if e.heredada {
        reconciliar(&mut e, ayudante::en_marcha().is_some());
    }
    matches!(e.fase, Fase::Conectando | Fase::Conectada)
}

/// Interpreta una línea de openconnect (o del ayudante) y actualiza el estado. Es la única que decide qué significa cada mensaje.
pub fn interpretar(e: &mut Estado, linea: &str) {
    let linea = linea.trim();
    if linea.is_empty() {
        return;
    }
    if let Some(url) = linea.strip_prefix("SOLH-VPN-URL ") {
        if url.starts_with("https://") && url.len() < 4096 && !url.chars().any(char::is_whitespace)
        {
            e.url = Some(url.to_string());
            e.mensaje = "Inicia sesión en la ventana del navegador.".into();
        }
        return;
    }
    if e.registro.len() >= MAX_REGISTRO {
        e.registro.pop_front();
    }
    e.registro.push_back(linea.chars().take(400).collect());
    if let Some(resto) = linea.split("Connected as ").nth(1) {
        e.fase = Fase::Conectada;
        e.heredada = false;
        e.ip = resto.split([',', ' ']).next().unwrap_or("").to_string();
        e.mensaje.clear();
        e.url = None;
        e.desde = ahora();
        return;
    }
    let motivo = if linea.contains("Failed to complete authentication")
        || linea.contains("Login failed")
        || linea.contains("authentication failed")
    {
        Some("El servidor rechazó el inicio de sesión: revisa usuario y contraseña.")
    } else if linea.contains("Failed to open HTTPS connection")
        || linea.contains("Failed to connect to host")
        || linea.contains("SSL connection failure")
    {
        Some("No se pudo conectar con el servidor. Revisa la dirección y tu conexión a internet.")
    } else if linea.contains("Failed to open tun") || linea.contains("/dev/net/tun") {
        Some("Falta el dispositivo tun del kernel (módulo «tun»).")
    } else if linea.contains("a password is required") {
        Some("Falta el permiso de administrador para la VPN (/etc/sudoers.d/solh-vpn): reinstala el complemento.")
    } else if linea.contains("Falta openconnect") {
        Some("Falta openconnect: instala el paquete «openconnect».")
    } else {
        None
    };
    if let Some(m) = motivo {
        e.mensaje = m.into();
    }
}

/// Recibe lo que openconnect escribió: las líneas completas se interpretan; lo que quede sin terminar es `parcial` (una pregunta, si se detiene).
pub fn alimentar(e: &mut Estado, pendiente: &mut String, datos: &str, ahora_ms: u128) {
    pendiente.push_str(datos);
    while let Some(i) = pendiente.find(['\n', '\r']) {
        let linea: String = pendiente.drain(..=i).collect();
        interpretar(e, &linea);
    }
    if pendiente.len() > 2000 {
        pendiente.clear();
    }
    e.parcial = pendiente.clone();
    e.parcial_ms = ahora_ms;
}

/// ¿Es la pregunta de la contraseña del perfil? («Password:» a secas; el resto, como «Verification Code:», lo contesta el usuario.)
fn es_contrasena(texto: &str) -> bool {
    let t = texto.trim().trim_end_matches(':').trim().to_lowercase();
    t == "password" || t == "contraseña" || t == "contrasena"
}

/// La pregunta pendiente, si openconnect lleva un rato quieto con una línea que termina en «:», «?» o «: » sin salto de línea.
fn pregunta_pendiente(e: &Estado, ahora_ms: u128) -> Option<String> {
    let t = e.parcial.trim();
    if e.fase != Fase::Conectando
        || t.is_empty()
        || ahora_ms.saturating_sub(e.parcial_ms) < QUIETO_MS
    {
        return None;
    }
    t.ends_with([':', '?']).then(|| t.to_string())
}

/// Contesta sola la primera pregunta de contraseña con la que se dio al conectar (y la olvida).
fn contestar_contrasena_sola(ahora_ms: u128) {
    let respuesta = {
        let mut e = estado_lock();
        match pregunta_pendiente(&e, ahora_ms) {
            Some(p) if es_contrasena(&p) && e.clave.is_some() => {
                e.parcial.clear();
                e.clave.take()
            }
            _ => None,
        }
    };
    if let Some(r) = respuesta {
        escribir_linea(&r);
    }
}

fn escribir_linea(texto: &str) {
    let mut g = ENTRADA.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(entrada) = g.as_mut() {
        let _ = writeln!(entrada, "{texto}").and_then(|()| entrada.flush());
    }
}

fn al_terminar(e: &mut Estado, codigo: Option<i32>) {
    e.url = None;
    e.parcial.clear();
    e.clave = None;
    if e.fase == Fase::Conectada {
        e.fase = Fase::Desconectada;
        e.ip.clear();
        e.mensaje = "Desconectada.".into();
    } else if e.fase == Fase::Conectando {
        e.fase = Fase::Error;
        if e.mensaje.is_empty() {
            e.mensaje = format!(
                "No se pudo conectar (código {}). Mira el registro.",
                codigo.map_or("?".into(), |c| c.to_string())
            );
        }
    }
}

/// Pone el estado de acuerdo con que haya, o no, un openconnect en marcha.
fn reconciliar(e: &mut Estado, vivo: bool) {
    if e.heredada && e.fase == Fase::Conectada && !vivo {
        e.heredada = false;
        al_terminar(e, None);
    }
    if e.fase == Fase::Desconectada && vivo {
        e.heredada = true;
        e.fase = Fase::Conectada;
        e.mensaje = "Conexión iniciada antes de abrir esta ventana.".into();
    }
}

pub fn estado() -> Value {
    let mut e = estado_lock();
    // Una sesión de antes (el servicio se apagó y openconnect siguió): se reconoce por el archivo de pid.
    reconciliar(&mut e, ayudante::en_marcha().is_some());
    // La contraseña del perfil se contesta sola; lo demás lo pregunta la interfaz.
    let pregunta = pregunta_pendiente(&e, ahora_ms()).filter(|p| !(es_contrasena(p) && e.clave.is_some())).map(|p| {
        let bajo = p.to_lowercase();
        let secreta = ["pass", "pin", "secret", "token", "contraseña", "clave"].iter().any(|k| bajo.contains(k));
        json!({"texto": p, "secreta": secreta, "contexto": e.registro.iter().rev().take(8).rev().collect::<Vec<_>>()})
    });
    json!({"fase": e.fase.nombre(), "perfil": e.perfil, "mensaje": e.mensaje, "ip": e.ip, "url": e.url, "desde": e.desde, "pregunta": pregunta,
        "registro": e.registro.iter().rev().take(60).rev().collect::<Vec<_>>()})
}

/// La interfaz ya abrió la dirección del navegador: no se la vuelve a pedir.
pub fn url_abierta() {
    estado_lock().url = None;
}

/// La respuesta del usuario a la pregunta de openconnect. Va por la entrada estándar y no se guarda ni se anota en el registro.
pub fn responder(texto: &str, simulado: bool) -> Resultado {
    if texto.chars().count() > 256 || texto.chars().any(char::is_control) {
        return Err(Error::de(400, "La respuesta no es válida."));
    }
    {
        let mut e = estado_lock();
        if pregunta_pendiente(&e, ahora_ms()).is_none() {
            return Err(Error::de(409, "No hay ninguna pregunta pendiente."));
        }
        e.parcial.clear();
    }
    if !simulado {
        escribir_linea(texto);
    }
    Ok(json!({"ok": true}))
}

pub fn conectar(p: &Perfil, clave: &str, simulado: bool) -> Resultado {
    if !p.navegador {
        validar::clave(clave).map_err(|m| Error::de(400, m))?;
    }
    {
        let mut e = estado_lock();
        if matches!(e.fase, Fase::Conectando | Fase::Conectada)
            || (!simulado && ayudante::en_marcha().is_some())
        {
            return Err(Error::de(409, "Ya hay una VPN conectada o conectándose."));
        }
        *e = Estado {
            fase: Fase::Conectando,
            perfil: p.id.clone(),
            desde: ahora(),
            clave: (!p.navegador && !clave.is_empty()).then(|| clave.to_string()),
            ..Estado::vacio()
        };
    }
    if simulado {
        // Simula un servidor con segundo factor: pregunta un código y, al recibirlo, conecta.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(800));
            {
                let mut e = estado_lock();
                e.clave = None;
                e.parcial = "Verification Code:".into();
                e.parcial_ms = ahora_ms();
            }
            loop {
                std::thread::sleep(Duration::from_millis(200));
                let mut e = estado_lock();
                if e.fase != Fase::Conectando {
                    return;
                }
                if e.parcial.is_empty() {
                    interpretar(
                        &mut e,
                        "Connected as 10.8.0.2, using SSL, with DTLS in progress",
                    );
                    return;
                }
            }
        });
        return Ok(json!({"ok": true, "simulado": true}));
    }
    if p.navegador && p.protocolo == "anyconnect" {
        // Cisco con inicio de sesión web (SAML): una ventana de SOLH consigue la cookie; si el servidor no lo usa, sigue el camino de openconnect.
        let (p, intento) = (p.clone(), sso::nuevo_intento());
        {
            estado_lock().mensaje = "Inicia sesión en la ventana que se abrió.".into();
        }
        std::thread::spawn(move || {
            let r = match sso::autenticar(&p.servidor, intento) {
                Ok(sso::Resultado::Cookie(c)) => lanzar(&p, "cookie", Some(&c)),
                Ok(sso::Resultado::SinSso) => lanzar(&p, "navegador", None),
                Err(m) => Err(Error::de(502, m)),
            };
            if let Err(e) = r {
                let mut st = estado_lock();
                if st.fase == Fase::Conectando && sso::intento_vigente(intento) {
                    st.fase = if e.mensaje() == "Cancelada." {
                        Fase::Desconectada
                    } else {
                        Fase::Error
                    };
                    st.mensaje = e.mensaje().to_string();
                }
            }
        });
        return Ok(json!({"ok": true}));
    }
    lanzar(p, if p.navegador { "navegador" } else { "clave" }, None)
}

/// Arranca el ayudante (openconnect como root). `modo`: `clave`, `navegador` o `cookie` (con la cookie de sesión ya conseguida).
fn lanzar(p: &Perfil, modo: &str, cookie: Option<&str>) -> Resultado {
    let guion = |t: &str| {
        if t.is_empty() {
            "-".to_string()
        } else {
            t.to_string()
        }
    };
    let mut hijo = Command::new("sudo")
        .args([
            "-n",
            ayudante::ESTE_PROGRAMA,
            "ayudante",
            "conectar",
            &p.protocolo,
            &p.servidor,
            &guion(&p.usuario),
            &guion(&p.grupo),
            modo,
            &guion(&p.certificado),
            &guion(&p.llave),
            &guion(&p.hostscan),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            estado_lock().fase = Fase::Error;
            Error::de(500, format!("No se pudo iniciar la conexión: {e}"))
        })?;
    // Todo lo que se conteste (la contraseña incluida) viaja por la entrada estándar: nunca en la línea de órdenes (se vería en `ps`).
    let mut entrada = hijo.stdin.take();
    // Con la cookie de sesión (`--cookie-on-stdin`), lo primero que lee openconnect es ella.
    if let (Some(c), Some(e)) = (cookie, entrada.as_mut()) {
        if let Err(err) = writeln!(e, "{c}").and_then(|()| e.flush()) {
            let _ = hijo.kill();
            return Err(Error::de(
                500,
                format!("No se pudo entregar la sesión a openconnect: {err}"),
            ));
        }
    }
    *ENTRADA.lock().unwrap_or_else(PoisonError::into_inner) = entrada;
    let generacion = GENERACION.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        while GENERACION.load(Ordering::SeqCst) == generacion && ocupado() {
            std::thread::sleep(Duration::from_millis(150));
            contestar_contrasena_sola(ahora_ms());
        }
    });
    let flujos: Vec<Box<dyn Read + Send>> = [
        hijo.stdout
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
        hijo.stderr
            .take()
            .map(|s| Box::new(s) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .collect();
    let lectores: Vec<_> = flujos
        .into_iter()
        .map(|flujo| {
            std::thread::spawn(move || {
                let mut flujo = flujo;
                let (mut buf, mut pendiente) = ([0u8; 2048], String::new());
                while let Ok(n) = flujo.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    alimentar(
                        &mut estado_lock(),
                        &mut pendiente,
                        &String::from_utf8_lossy(&buf[..n]),
                        ahora_ms(),
                    );
                }
            })
        })
        .collect();
    std::thread::spawn(move || {
        let codigo = hijo.wait().ok().and_then(|s| s.code());
        for l in lectores {
            let _ = l.join();
        }
        *ENTRADA.lock().unwrap_or_else(PoisonError::into_inner) = None;
        al_terminar(&mut estado_lock(), codigo);
    });
    Ok(json!({"ok": true}))
}

pub fn desconectar(simulado: bool) -> Resultado {
    if simulado {
        let mut e = estado_lock();
        e.fase = Fase::Desconectada;
        e.ip.clear();
        e.mensaje = "Desconectada.".into();
        return Ok(json!({"ok": true, "simulado": true}));
    }
    // Si todavía se está en el inicio de sesión web, no hay openconnect que cortar: se cierra la ventana.
    sso::cancelar();
    {
        let mut e = estado_lock();
        if e.fase == Fase::Conectando
            && ayudante::en_marcha().is_none()
            && ENTRADA
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_none()
        {
            e.fase = Fase::Desconectada;
            e.mensaje = "Cancelada.".into();
            return Ok(json!({"ok": true}));
        }
    }
    let salida = Command::new("sudo")
        .args(["-n", ayudante::ESTE_PROGRAMA, "ayudante", "desconectar"])
        .output()
        .map_err(|e| Error::de(500, format!("No se pudo cortar la VPN: {e}")))?;
    if !salida.status.success() {
        let t = String::from_utf8_lossy(&salida.stderr);
        return Err(Error::de(
            500,
            if t.contains("password is required") {
                "Falta el permiso de administrador para la VPN.".into()
            } else {
                t.trim().to_string()
            },
        ));
    }
    let mut e = estado_lock();
    if e.fase == Fase::Conectando {
        e.mensaje = "Cancelada.".into();
    }
    Ok(json!({"ok": true}))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn una_conexion_heredada_que_termina_queda_desconectada() {
        let mut e = Estado::vacio();
        reconciliar(&mut e, true);
        assert!(e.fase == Fase::Conectada);
        reconciliar(&mut e, false);
        assert!(
            e.fase == Fase::Desconectada,
            "sigue «conectada» sin openconnect"
        );
    }

    #[test]
    fn una_conexion_propia_la_cierra_su_hilo() {
        let mut e = Estado::vacio();
        interpretar(&mut e, "Connected as 10.0.0.2, using SSL");
        reconciliar(&mut e, false);
        assert!(e.fase == Fase::Conectada);
    }
}
