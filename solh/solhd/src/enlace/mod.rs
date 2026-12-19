//! Ajustes → Equipos enlazados: unir dos equipos SOLH de la misma red con un código de 5 cifras (`/api/enlace/*`).
//!
//! - El equipo A genera el código (`POST /api/enlace/token`, con la contraseña): `solh-admin enlace esperar` abre el puerto de unión solo para la
//!   red local y aquí se escucha hasta que alguien lo use bien, se equivoque 3 veces o venza (10 min). Mientras tanto, A se anuncia a quien se
//!   conecte a ese puerto (nombre; nunca el código).
//! - El equipo B busca equipos (`POST /api/enlace/buscar`: se conecta al puerto de unión de cada equipo de su red y lee el anuncio), elige uno y
//!   escribe el código (`POST /api/enlace/unir`, con la contraseña): A comprueba el código (3 errores y se cierra) y le entrega el secreto del
//!   token (sin cifrar: ver el límite en `protocolo`). Desde ahí `solh-admin enlace unir` abre el puerto de mouse y teclado para A, se
//!   cruzan las fichas firmadas (ver `protocolo`) y A confirma (`solh-admin enlace confirmar`, que cierra el de unión y abre el de mouse para B).
//! - Cada equipo guarda al otro en `~/.config/solh/equipos.json` (0600). Por ahora, un solo equipo enlazado.
//! - En la unión cada equipo genera la clave de su carpeta compartida y se la manda al otro cifrada (`protocolo`). `equipos.json` guarda las dos:
//!   la propia, para ofrecer la carpeta (`POST /api/enlace/carpeta`, con la contraseña: `solh-admin enlace carpeta` se la pone a la cuenta
//!   `solh-compartido`), y la del otro, para montar la suya. Ninguna sale por la API.
pub mod protocolo;

use crate::entorno;
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::ordenes::{Fallo, Orden, Sistema};
use crate::respuesta_valor;
use protocolo::{Ficha, Lado, Token, PUERTO};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

mod equipo;
pub(crate) use equipo::*;
mod propio;
pub(crate) use propio::*;

const ADMIN: &str = "/usr/local/sbin/solh-admin";
/// Lo mismo que `VIGENCIA` de `sesion/src/enlace.rs`: después, `solh-admin` ya no confirma la unión.
const VIGENCIA: Duration = Duration::from_secs(600);
const PLAZO_RED: Duration = Duration::from_secs(5);
const MAX_MENSAJE: u64 = 4096;

/// El código de 5 cifras de una espera y sus errores. Se prueba de a uno (bajo candado): aunque lleguen muchas conexiones a la vez, nunca se
/// comparan más de `MAX_FALLOS` códigos equivocados. Es de un solo uso: mientras un saludo acertó y sigue en curso, ningún otro lo prueba y la
/// espera no se cierra por errores (si ese saludo se cae, cuenta como un error más).
struct Codigo {
    valor: String,
    estado: Mutex<EstadoCodigo>,
}

#[derive(Default)]
struct EstadoCodigo {
    fallos: usize,
    /// Alguien acertó y su saludo todavía no terminó.
    aceptado: bool,
}

enum Prueba {
    Bien,
    /// Equivocado: cuántos intentos quedan.
    Mal(usize),
    /// Ya se equivocaron demasiadas veces, o ya lo usó alguien: no se compara más.
    Agotado,
}

impl Codigo {
    fn nuevo() -> Codigo {
        Codigo {
            valor: protocolo::codigo_nuevo(),
            estado: Mutex::new(EstadoCodigo::default()),
        }
    }

    fn estado(&self) -> std::sync::MutexGuard<'_, EstadoCodigo> {
        self.estado.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn probar(&self, intento: &str) -> Prueba {
        let mut e = self.estado();
        if e.aceptado || e.fallos >= protocolo::MAX_FALLOS {
            return Prueba::Agotado;
        }
        if protocolo::codigos_iguales(&self.valor, intento) {
            e.aceptado = true;
            return Prueba::Bien;
        }
        e.fallos += 1;
        Prueba::Mal(protocolo::MAX_FALLOS - e.fallos)
    }

    /// El saludo del que acertó se cayó antes de terminar: el código vuelve a estar disponible, pero ese intento cuenta como un error.
    fn fallo_el_saludo(&self) {
        let mut e = self.estado();
        e.aceptado = false;
        e.fallos += 1;
    }

    /// Se acabaron los intentos y nadie está a mitad de un saludo: ya no hay nada que esperar.
    fn agotado(&self) -> bool {
        let e = self.estado();
        !e.aceptado && e.fallos >= protocolo::MAX_FALLOS
    }
}

struct Espera {
    codigo: Arc<Codigo>,
    vence: Instant,
}

#[derive(Default)]
struct Estado {
    espera: Option<Espera>,
    /// Sube con cada token y cada cancelación: el hilo que escucha se va si ya no es el suyo.
    turno: u64,
    /// El último problema de una unión que terminó sola (sin que nadie esperara la respuesta HTTP).
    aviso: Option<String>,
}

static ESTADO: Mutex<Estado> = Mutex::new(Estado {
    espera: None,
    turno: 0,
    aviso: None,
});
static UNO_A_LA_VEZ: Mutex<()> = Mutex::new(());

fn estado() -> std::sync::MutexGuard<'static, Estado> {
    ESTADO.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn rutas(p: &Peticion, sis: &Sistema) -> Option<Respuesta> {
    Some(match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/enlace") => Respuesta::json(200, resumen(sis).to_string()),
        ("POST", "/api/enlace/token") => respuesta_valor(generar(&p.cuerpo, sis)),
        ("POST", "/api/enlace/buscar") => respuesta_valor(buscar(sis)),
        ("POST", "/api/enlace/unir") => respuesta_valor(unir(&p.cuerpo, sis)),
        ("POST", "/api/enlace/cancelar") => respuesta_valor(cancelar(sis)),
        ("POST", "/api/enlace/olvidar") => respuesta_valor(olvidar(sis)),
        ("POST", "/api/enlace/carpeta") => respuesta_valor(carpeta(&p.cuerpo, sis)),
        ("POST", "/api/enlace/usar") => respuesta_valor(usar(&p.cuerpo, sis)),
        ("POST", "/api/enlace/mouse") => respuesta_valor(mouse(&p.cuerpo, sis)),
        _ => return None,
    })
}

fn invalida() -> Error {
    Error::Http(400, "Petición no válida.".into())
}

// ---------------------------------------------------------------- rutas

fn resumen(sis: &Sistema) -> Value {
    let mut est = estado();
    if est
        .espera
        .as_ref()
        .is_some_and(|e| Instant::now() >= e.vence)
    {
        est.espera = None;
    }
    let esperando = est.espera.as_ref().map(|e| json!({"codigo": e.codigo.valor, "vence_en": e.vence.saturating_duration_since(Instant::now()).as_secs()}));
    json!({
        "equipo": equipo_enlazado().as_ref().map(json_equipo),
        "esperando": esperando,
        "aviso": est.aviso,
        "huella": huella_propia(),
        "simulado": sis.simulado(),
    })
}

/// Equipo A: genera el token, abre el puerto de unión y escucha hasta que alguien lo use o venza.
fn generar(cuerpo: &[u8], sis: &Sistema) -> Resultado {
    let (_, clave) = leer_cuerpo(cuerpo)?;
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    ya_enlazado()?;
    let ficha = ficha_propia()?;
    let (ip, prefijo) = local(sis)?;
    sudo_con_clave(sis, &["enlace", "esperar", &red_de(ip, prefijo)], &clave)?;
    let token = Token::nuevo(ip);
    let codigo = Arc::new(Codigo::nuevo());
    let turno = {
        let mut est = estado();
        est.turno += 1;
        est.aviso = None;
        est.espera = Some(Espera {
            codigo: codigo.clone(),
            vence: Instant::now() + VIGENCIA,
        });
        est.turno
    };
    // Simulado no se abre ningún puerto de verdad: el token queda a la vista hasta que venza o se cancele.
    if !sis.simulado() {
        let (sis, token, codigo) = (sis.clone(), token.clone(), codigo.clone());
        std::thread::Builder::new()
            .name("solhd-enlace".into())
            .spawn(move || escuchar(&sis, &token, &codigo, &ficha, turno))
            .map_err(|e| Error::Http(500, format!("No se pudo esperar al otro equipo: {e}")))?;
    }
    Ok(
        json!({"ok": true, "codigo": codigo.valor, "vence_en": VIGENCIA.as_secs(), "simulado": sis.simulado()}),
    )
}

fn turno_vigente(turno: u64) -> bool {
    let est = estado();
    est.turno == turno
        && est
            .espera
            .as_ref()
            .is_some_and(|e| Instant::now() < e.vence)
}

fn terminar(turno: u64, aviso: Option<String>) {
    let mut est = estado();
    if est.turno == turno {
        est.espera = None;
        est.aviso = aviso;
    }
}

/// Conexiones que se atienden a la vez mientras se espera. Cada una tiene su hilo y un plazo total: una PC de la red que abre conexiones mudas o
/// manda de a un byte no puede tapar a la que tiene el token.
const MAX_CONEXIONES: usize = 16;

fn escuchar(sis: &Sistema, token: &Token, codigo: &Arc<Codigo>, ficha: &Ficha, turno: u64) {
    let oyente = match TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], PUERTO)))
        .and_then(|o| o.set_nonblocking(true).map(|()| o))
    {
        Ok(o) => o,
        Err(e) => {
            let _ = sudo_sin_clave(sis, &["enlace", "cancelar"]);
            return terminar(
                turno,
                Some(format!(
                    "No se pudo esperar al otro equipo en el puerto {PUERTO}: {e}"
                )),
            );
        }
    };
    let activas = Arc::new(AtomicUsize::new(0));
    let (unido, llegada) = mpsc::channel::<(Ficha, Lado, Ipv4Addr)>();
    while turno_vigente(turno) {
        if let Ok((otro, lado_mio, ip)) = llegada.try_recv() {
            return cerrar_union(
                sis,
                turno,
                &Equipo {
                    ficha: otro,
                    ip,
                    lado: lado_mio.opuesto(),
                    clave_propia: ficha.clave.clone(),
                    ofrece: false,
                    usa: false,
                    mouse: true,
                },
            );
        }
        // Demasiados errores de código: se cierra la espera (hay que generar otro). Quien acertó a tiempo ya llegó por `llegada`.
        if codigo.agotado() {
            // Free the port first: a new code may be waiting to bind it while it holds the lock.
            drop(oyente);
            let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
            if estado().turno == turno {
                let _ = sudo_sin_clave(sis, &["enlace", "cancelar"]);
                terminar(
                    turno,
                    Some(format!(
                        "Se ingresó mal el código {} veces: se cerró la espera. Genera un código nuevo.",
                        protocolo::MAX_FALLOS
                    )),
                );
            }
            return;
        }
        match oyente.accept() {
            Ok((conexion, SocketAddr::V4(desde)))
                if activas.load(Ordering::SeqCst) < MAX_CONEXIONES =>
            {
                activas.fetch_add(1, Ordering::SeqCst);
                let (token, codigo, ficha, cuenta, unido, ip) = (
                    token.clone(),
                    codigo.clone(),
                    ficha.clone(),
                    activas.clone(),
                    unido.clone(),
                    *desde.ip(),
                );
                let hilo = std::thread::Builder::new()
                    .name("solhd-enlace-c".into())
                    .spawn(move || {
                        let mut conexion = conexion;
                        let _ = conexion.set_nonblocking(false);
                        let _ = conexion.set_read_timeout(Some(Duration::from_secs(1)));
                        let _ = conexion.set_write_timeout(Some(PLAZO_RED));
                        // Un saludo mal firmado no gasta el token: sigue esperando al que lo tiene. Un código malo sí cuenta como error.
                        if let Some((otro, lado)) = atender_con_codigo(
                            &mut conexion,
                            &token,
                            &codigo,
                            &ficha,
                            ip,
                            Instant::now() + PLAZO_RED,
                        ) {
                            let _ = unido.send((otro, lado, ip));
                        }
                        cuenta.fetch_sub(1, Ordering::SeqCst);
                    });
                if hilo.is_err() {
                    activas.fetch_sub(1, Ordering::SeqCst);
                }
            }
            // Demasiadas a la vez (o IPv6): se corta sin responder.
            Ok(_) => {}
            // Sin conexiones nuevas, o un error al aceptar (por ejemplo, sin descriptores libres): se reintenta sin girar en vacío.
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    // Venció o se canceló: si fue por tiempo, se cierra aquí (si se canceló, ya lo cerró quien canceló).
    drop(oyente);
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    if estado().turno == turno {
        let _ = sudo_sin_clave(sis, &["enlace", "cancelar"]);
        terminar(turno, None);
    }
}

/// A, cuando B se unió: abre el puerto de mouse para B y lo guarda. Si mientras tanto se canceló o se desenlazó, no hace nada. Si algo falla,
/// no deja ningún puerto abierto.
fn cerrar_union(sis: &Sistema, turno: u64, equipo: &Equipo) {
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    if estado().turno != turno {
        return;
    }
    let aviso = match sudo_sin_clave(sis, &["enlace", "confirmar", &equipo.ip.to_string()]) {
        Err(e) => {
            // `olvidar` y no solo `cancelar`: si `confirmar` llegó a abrir el puerto de mouse antes de fallar, tampoco queda abierto.
            let _ = sudo_sin_clave(sis, &["enlace", "olvidar"]);
            Some(format!(
                "El otro equipo se unió, pero no se pudo abrir el cortafuegos: {e}"
            ))
        }
        Ok(()) => match guardar(equipo) {
            Ok(()) => None,
            Err(e) => {
                let _ = sudo_sin_clave(sis, &["enlace", "olvidar"]);
                Some(e.mensaje().to_string())
            }
        },
    };
    terminar(turno, aviso);
}

/// Lee de `r` sin pasarse del límite total (cada lectura además tiene su propio plazo en el socket).
struct ConLimite<'a, R> {
    r: &'a mut R,
    limite: Instant,
}

impl<R: Read> Read for ConLimite<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if Instant::now() >= self.limite {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "se acabó el tiempo",
            ));
        }
        self.r.read(buf)
    }
}

fn leer_linea(conexion: &mut impl Read, limite: Instant) -> std::io::Result<String> {
    let mut linea = String::new();
    BufReader::new(
        ConLimite {
            r: conexion,
            limite,
        }
        .take(MAX_MENSAJE),
    )
    .read_line(&mut linea)?;
    Ok(linea)
}

fn escribir_linea(conexion: &mut impl Write, v: &Value) -> std::io::Result<()> {
    let mut texto = v.to_string();
    texto.push('\n');
    conexion.write_all(texto.as_bytes())
}

/// A: se anuncia, espera el código de B y, si es el bueno, le entrega el secreto del token y sigue con el saludo firmado (`atender`). Quien solo
/// busca equipos lee el anuncio y corta: aquí eso termina sin gastar ningún intento. Un código malo cuenta como error (ver `Codigo`).
fn atender_con_codigo(
    conexion: &mut (impl Read + Write),
    token: &Token,
    codigo: &Codigo,
    ficha: &Ficha,
    desde: Ipv4Addr,
    limite: Instant,
) -> Option<(Ficha, Lado)> {
    escribir_linea(conexion, &protocolo::anuncio(&ficha.nombre)).ok()?;
    let linea = leer_linea(conexion, limite).ok()?;
    let intento = protocolo::leer_pedido_codigo(&serde_json::from_str(linea.trim()).ok()?)?;
    match codigo.probar(&intento) {
        Prueba::Bien => {}
        Prueba::Mal(restan) => {
            let _ = escribir_linea(conexion, &protocolo::rechazo(restan));
            return None;
        }
        Prueba::Agotado => {
            let _ = escribir_linea(conexion, &protocolo::rechazo(0));
            return None;
        }
    }
    let unido = (|| {
        escribir_linea(conexion, &protocolo::entrega(token)).ok()?;
        // Hasta que B no confirme no se manda el desafío: pegado a la entrega, B podría leer las dos líneas juntas y perder la segunda.
        let linea = leer_linea(conexion, limite).ok()?;
        if !protocolo::es_listo(&serde_json::from_str(linea.trim()).ok()?) {
            return None;
        }
        atender(conexion, token, ficha, desde, limite)
    })();
    // Si el saludo termina bien, `escuchar` cierra la espera al recibirlo; si se cae, el código se libera (y cuenta como un error).
    if unido.is_none() {
        codigo.fallo_el_saludo();
    }
    unido
}

/// B: lee el anuncio de A, le muestra el código y, si lo acepta, sigue con el saludo firmado (`saludar`) con el secreto que A le entregó.
fn saludar_con_codigo(
    conexion: &mut (impl Read + Write),
    ip_a: Ipv4Addr,
    codigo: &str,
    ficha: &Ficha,
    lado: Lado,
    mi_ip: Ipv4Addr,
) -> Result<Ficha, String> {
    let limite = Instant::now() + PLAZO_RED;
    let sin_respuesta = |e: std::io::Error| format!("El otro equipo no respondió: {e}");
    let linea = leer_linea(conexion, limite).map_err(sin_respuesta)?;
    serde_json::from_str::<Value>(linea.trim())
        .ok()
        .and_then(|v| protocolo::leer_anuncio(&v))
        .ok_or("Ese equipo no está esperando una unión de SOLH (o es de otra versión).")?;
    escribir_linea(conexion, &protocolo::pedido_codigo(codigo))
        .map_err(|e| format!("No se pudo hablar con el otro equipo: {e}"))?;
    let linea = leer_linea(conexion, limite).map_err(sin_respuesta)?;
    let v: Value = serde_json::from_str(linea.trim()).map_err(|_| {
        "El otro equipo cortó la conexión: el código no es correcto o se cerró la espera."
            .to_string()
    })?;
    if let Some(restan) = protocolo::leer_rechazo(&v) {
        return Err(match restan {
            0 => "El código no es correcto y el otro equipo cerró la espera: pídele que genere uno nuevo.".into(),
            1 => "El código no es correcto. Te queda 1 intento.".into(),
            n => format!("El código no es correcto. Te quedan {n} intentos."),
        });
    }
    let token =
        protocolo::leer_entrega(&v, ip_a).ok_or("La respuesta del otro equipo no es válida.")?;
    escribir_linea(conexion, &protocolo::listo())
        .map_err(|e| format!("No se pudo hablar con el otro equipo: {e}"))?;
    saludar(conexion, &token, ficha, lado, mi_ip)
}

/// A: manda un desafío nuevo, lee el saludo de B y, si lo firmó quien tiene el token (para este desafío), responde. Devuelve la ficha de B y dónde
/// está A visto desde B. `limite`: hasta cuándo se espera el saludo.
pub fn atender(
    conexion: &mut (impl Read + Write),
    token: &Token,
    ficha: &Ficha,
    desde: Ipv4Addr,
    limite: Instant,
) -> Option<(Ficha, Lado)> {
    let reto = protocolo::nonce();
    escribir_linea(conexion, &protocolo::desafio(&reto)).ok()?;
    let linea = leer_linea(conexion, limite).ok()?;
    let (otro, lado, nonce) = protocolo::leer_hola(
        token,
        &serde_json::from_str(linea.trim()).ok()?,
        &reto,
        desde,
    )?;
    escribir_linea(conexion, &protocolo::respuesta(token, ficha, &nonce)).ok()?;
    Some((otro, lado))
}

/// B: lee el desafío de A, saluda firmándolo y comprueba que la respuesta la firmó quien generó el token.
pub fn saludar(
    conexion: &mut (impl Read + Write),
    token: &Token,
    ficha: &Ficha,
    lado: Lado,
    mi_ip: Ipv4Addr,
) -> Result<Ficha, String> {
    let limite = Instant::now() + PLAZO_RED;
    let no_acepto =
        || "El otro equipo no aceptó el token (ya se usó, venció o es de otro equipo).".to_string();
    let linea =
        leer_linea(conexion, limite).map_err(|e| format!("El otro equipo no respondió: {e}"))?;
    let reto = serde_json::from_str::<Value>(linea.trim())
        .ok()
        .and_then(|v| protocolo::leer_desafio(&v))
        .ok_or_else(no_acepto)?;
    let nonce = protocolo::nonce();
    escribir_linea(
        conexion,
        &protocolo::hola(token, ficha, lado, &nonce, &reto, mi_ip),
    )
    .map_err(|e| format!("No se pudo hablar con el otro equipo: {e}"))?;
    let linea =
        leer_linea(conexion, limite).map_err(|e| format!("El otro equipo no respondió: {e}"))?;
    let v: Value = serde_json::from_str(linea.trim()).map_err(|_| no_acepto())?;
    protocolo::leer_respuesta(token, &v, &nonce)
        .ok_or_else(|| "La respuesta no viene del equipo que generó el token.".to_string())
}

/// Las direcciones a revisar en una búsqueda: los equipos de la red de `ip`, sin ella. Una red más grande que /22 (1022 equipos) se recorta al
/// bloque /22 que contiene a `ip`: más no vale el tiempo de la búsqueda.
pub fn candidatas(ip: Ipv4Addr, prefijo: u8) -> Vec<Ipv4Addr> {
    let prefijo = prefijo.clamp(22, 30);
    let mascara = u32::MAX << (32 - u32::from(prefijo));
    let base = u32::from(ip) & mascara;
    let tamano = !mascara;
    (1..tamano)
        .map(|i| Ipv4Addr::from(base + i))
        .filter(|c| *c != ip)
        .collect()
}

const HILOS_BUSQUEDA: usize = 128;
const PLAZO_BUSQUEDA: Duration = Duration::from_millis(400);
static BUSCANDO: Mutex<()> = Mutex::new(());

/// Equipo B: busca en su red los equipos que están esperando una unión. Se conecta al puerto de unión de cada dirección (solo está abierto en quien
/// generó un código), lee su anuncio (nombre) y corta: no se manda ningún código ni se gasta ningún intento.
fn buscar(sis: &Sistema) -> Resultado {
    if sis.simulado() {
        return Ok(
            json!({"ok": true, "equipos": [{"nombre": "Equipo simulado", "ip": "192.168.1.60"}], "simulado": true}),
        );
    }
    let (ip, prefijo) = local(sis)?;
    // Un candado envenenado (un hilo de una búsqueda anterior cayó) no bloquea las búsquedas siguientes: solo «ocupado» da 409.
    let _una = match BUSCANDO.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            return Err(Error::Http(409, "Ya hay una búsqueda en curso.".into()))
        }
    };
    let direcciones = candidatas(ip, prefijo);
    let hallados: Mutex<Vec<(Ipv4Addr, String)>> = Mutex::new(Vec::new());
    std::thread::scope(|alcance| {
        for hilo in 0..HILOS_BUSQUEDA {
            let (direcciones, hallados) = (&direcciones, &hallados);
            alcance.spawn(move || {
                for destino in direcciones.iter().skip(hilo).step_by(HILOS_BUSQUEDA) {
                    if let Some(nombre) = preguntar(SocketAddr::from((*destino, PUERTO))) {
                        hallados
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .push((*destino, nombre));
                    }
                }
            });
        }
    });
    let mut hallados = hallados.into_inner().unwrap_or_else(|e| e.into_inner());
    hallados.sort();
    Ok(json!({
        "ok": true,
        "equipos": hallados.iter().map(|(ip, nombre)| json!({"nombre": nombre, "ip": ip.to_string()})).collect::<Vec<_>>(),
        "simulado": false,
    }))
}

/// Se conecta a `destino` y lee su anuncio. `None` si no hay nadie, no responde a tiempo o no es un equipo SOLH esperando.
fn preguntar(destino: SocketAddr) -> Option<String> {
    let mut c = TcpStream::connect_timeout(&destino, PLAZO_BUSQUEDA).ok()?;
    c.set_read_timeout(Some(PLAZO_BUSQUEDA)).ok()?;
    let linea = leer_linea(&mut c, Instant::now() + PLAZO_BUSQUEDA * 2).ok()?;
    protocolo::leer_anuncio(&serde_json::from_str(linea.trim()).ok()?)
}

/// Equipo B: usa el código de A.
fn unir(cuerpo: &[u8], sis: &Sistema) -> Resultado {
    let (v, clave) = leer_cuerpo(cuerpo)?;
    let ip = v["ip"]
        .as_str()
        .and_then(|t| t.parse::<Ipv4Addr>().ok())
        .filter(Ipv4Addr::is_private)
        .ok_or_else(|| Error::Http(400, "Elige uno de los equipos encontrados.".into()))?;
    let codigo = v["codigo"]
        .as_str()
        .filter(|c| protocolo::codigo_valido(c))
        .ok_or_else(|| {
            Error::Http(
                400,
                format!("El código tiene {} cifras.", protocolo::CIFRAS_CODIGO),
            )
        })?
        .to_string();
    let lado = v["lado"]
        .as_str()
        .and_then(Lado::leer)
        .ok_or_else(invalida)?;
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    ya_enlazado()?;
    let ficha = ficha_propia()?;
    // Primero el cortafuegos: así la contraseña se comprueba antes de gastar el token de A.
    sudo_con_clave(sis, &["enlace", "unir", &ip.to_string()], &clave)?;
    let otro = if sis.simulado() {
        Ok(Ficha {
            nombre: "Equipo simulado".into(),
            huella: protocolo::huella_de(b"simulado"),
            clave: protocolo::clave_nueva(),
            llave_host: String::new(),
        })
    } else {
        TcpStream::connect_timeout(&SocketAddr::from((ip, PUERTO)), PLAZO_RED)
            .map_err(|e| format!("No se pudo llegar a {ip} (¿el código sigue vigente y los dos equipos están en la misma red?): {e}"))
            .and_then(|mut c| {
                let _ = c.set_read_timeout(Some(PLAZO_RED));
                let _ = c.set_write_timeout(Some(PLAZO_RED));
                // La IP de este equipo es la de origen de la conexión (la que A va a ver), no una que se lea de otro lado.
                let Ok(SocketAddr::V4(mia)) = c.local_addr() else { return Err("No se pudo saber la dirección de este equipo.".to_string()) };
                saludar_con_codigo(&mut c, ip, &codigo, &ficha, lado, *mia.ip())
            })
    };
    // Si la unión o el guardado fallan, no queda el puerto abierto para un equipo que no figura como enlazado.
    let resultado = otro.map_err(|m| Error::Http(502, m)).and_then(|otro| {
        let equipo = Equipo {
            ficha: otro,
            ip,
            lado,
            clave_propia: ficha.clave.clone(),
            ofrece: false,
            usa: false,
            mouse: true,
        };
        guardar(&equipo).map(|()| equipo)
    });
    match resultado {
        Ok(equipo) => {
            Ok(json!({"ok": true, "equipo": json_equipo(&equipo), "simulado": sis.simulado()}))
        }
        Err(e) => {
            let _ = sudo_sin_clave(sis, &["enlace", "olvidar"]);
            Err(e)
        }
    }
}

fn cancelar(sis: &Sistema) -> Resultado {
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut est = estado();
        est.turno += 1;
        est.espera = None;
    }
    sudo_sin_clave(sis, &["enlace", "cancelar"])
        .map_err(|m| Error::Http(500, format!("No se pudo cerrar el puerto de unión: {m}")))?;
    Ok(json!({"ok": true}))
}

/// Desenlaza este equipo: cierra sus puertos y olvida al otro. El otro equipo se desenlaza desde su propio Ajustes.
fn olvidar(sis: &Sistema) -> Resultado {
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut est = estado();
        est.turno += 1;
        est.espera = None;
        est.aviso = None;
    }
    sudo_sin_clave(sis, &["enlace", "olvidar"])
        .map_err(|m| Error::Http(500, format!("No se pudieron cerrar los puertos: {m}")))?;
    if let Some(ruta) = archivo_equipos() {
        match std::fs::remove_file(ruta) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(Error::Http(
                    500,
                    format!("No se pudo olvidar el equipo: {e}"),
                ))
            }
            _ => {}
        }
    }
    Ok(json!({"ok": true}))
}

/// Ofrece o deja de ofrecer la carpeta compartida al equipo enlazado. Ofrecer pide la contraseña; dejar de ofrecer, no (solo cierra).
fn carpeta(cuerpo: &[u8], sis: &Sistema) -> Resultado {
    let v: Value = serde_json::from_slice(cuerpo).map_err(|_| invalida())?;
    let ofrecer = v["ofrecer"].as_bool().ok_or_else(invalida)?;
    let clave = if ofrecer {
        Some(leer_cuerpo(cuerpo)?.1)
    } else {
        None
    };
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut equipo =
        equipo_enlazado().ok_or_else(|| Error::Http(409, "No hay un equipo enlazado.".into()))?;
    match &clave {
        Some(clave) => {
            if !protocolo::clave_valida(&equipo.clave_propia) {
                return Err(Error::Http(409, "Este enlace es anterior a la carpeta compartida: desenlaza los equipos y vuelve a enlazarlos.".into()));
            }
            let entrada = format!("{clave}\n{}\n", equipo.clave_propia);
            sudo_con_entrada(sis, &["enlace", "carpeta", &equipo.ip.to_string()], entrada)?;
        }
        None => sudo_sin_clave(sis, &["enlace", "carpeta-cerrar"])
            .map_err(|m| Error::Http(500, format!("No se pudo cerrar la carpeta: {m}")))?,
    }
    equipo.ofrece = ofrecer;
    if let Err(e) = guardar(&equipo) {
        // Lo guardado manda: si no se pudo anotar que se ofrece, no queda abierta.
        if ofrecer {
            let _ = sudo_sin_clave(sis, &["enlace", "carpeta-cerrar"]);
        }
        return Err(e);
    }
    Ok(json!({"ok": true, "equipo": json_equipo(&equipo), "simulado": sis.simulado()}))
}

/// Usa o deja de usar la carpeta del otro equipo. No pide contraseña ni toca el sistema: solo anota `usa` en `equipos.json`; el montaje hacia
/// afuera, como el usuario, lo hace `solh-sesion carpeta-otro`.
fn usar(cuerpo: &[u8], sis: &Sistema) -> Resultado {
    let v: Value = serde_json::from_slice(cuerpo).map_err(|_| invalida())?;
    let usar = v["usar"].as_bool().ok_or_else(invalida)?;
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut equipo =
        equipo_enlazado().ok_or_else(|| Error::Http(409, "No hay un equipo enlazado.".into()))?;
    if usar
        && !(protocolo::clave_valida(&equipo.ficha.clave)
            && protocolo::llave_host_valida(&equipo.ficha.llave_host))
    {
        return Err(Error::Http(409, "Este enlace no trae lo necesario para usar la carpeta del otro equipo: desenlaza los equipos y vuelve a enlazarlos.".into()));
    }
    equipo.usa = usar;
    guardar(&equipo)?;
    Ok(json!({"ok": true, "equipo": json_equipo(&equipo), "simulado": sis.simulado()}))
}

/// Enciende o apaga el mouse y teclado compartidos con el equipo enlazado. Encender pide la contraseña (abre el puerto 4242 para su IP); apagar,
/// no (solo cierra). `solh-sesion lan-mouse` lee `mouse` de `equipos.json` y arranca o detiene Lan Mouse.
fn mouse(cuerpo: &[u8], sis: &Sistema) -> Resultado {
    let v: Value = serde_json::from_slice(cuerpo).map_err(|_| invalida())?;
    let activar = v["activar"].as_bool().ok_or_else(invalida)?;
    let clave = if activar {
        Some(leer_cuerpo(cuerpo)?.1)
    } else {
        None
    };
    let _guardia = UNO_A_LA_VEZ.lock().unwrap_or_else(|e| e.into_inner());
    let mut equipo =
        equipo_enlazado().ok_or_else(|| Error::Http(409, "No hay un equipo enlazado.".into()))?;
    match &clave {
        Some(clave) => sudo_con_clave(sis, &["enlace", "mouse", &equipo.ip.to_string()], clave)?,
        None => sudo_sin_clave(sis, &["enlace", "mouse-cerrar"]).map_err(|m| {
            Error::Http(
                500,
                format!("No se pudo cerrar el puerto de mouse y teclado: {m}"),
            )
        })?,
    }
    equipo.mouse = activar;
    if let Err(e) = guardar(&equipo) {
        // Lo guardado manda: si no se pudo anotar que se enciende, el puerto no queda abierto.
        if activar {
            let _ = sudo_sin_clave(sis, &["enlace", "mouse-cerrar"]);
        }
        return Err(e);
    }
    Ok(json!({"ok": true, "equipo": json_equipo(&equipo), "simulado": sis.simulado()}))
}

#[cfg(test)]
mod pruebas;
