//! Revisión de superficie y reparación de sectores ilegibles, y el diagnóstico SMART.
//!
//! - **Revisar** lee el disco entero de solo lectura (`Block.OpenDevice("r")`, uso exclusivo) por trozos de 1 MiB. Un trozo que falla se relee
//!   de a sector (4 KiB) para ubicar los ilegibles, y la revisión sigue. Cada celda del mapa resume un tramo del disco: pendiente, bien, lenta,
//!   reparada o rota.
//! - **Reparar** (opcional, con confirmación) escribe ceros **solo** en los sectores ilegibles: sus datos ya no se pueden leer, y al escribirlos
//!   el disco los reemplaza por sectores de reserva. Después los relee: los que se leen quedaron reparados; los demás siguen rotos.
//! - Ningún programa repara un sector físicamente: si los sectores reasignados siguen subiendo, el disco se está deteriorando.
//!
//! Nunca sobre el disco del sistema, ni con algo montado (la apertura es exclusiva). Un solo trabajo a la vez en todo Discos.

use super::*;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};

/// Cuántas celdas tiene el mapa (como máximo): cada una resume un tramo del disco.
pub const CELDAS: u64 = 2000;
/// Lo que se lee de una vez.
const TROZO: u64 = 1 << 20;
/// Lo que se relee (y se reescribe) cuando un trozo falla: el sector físico de los discos actuales.
pub const SECTOR: u64 = 4096;
/// Un trozo que tarda más que esto en leerse se marca como lento (el disco reintentó).
const LENTO: Duration = Duration::from_millis(300);
/// Tope de sectores ilegibles que se anotan: un disco con más ya no tiene arreglo.
const MAX_ILEGIBLES: usize = 100_000;
/// Revisiones terminadas que se guardan para consultarlas.
const MAX_GUARDADAS: usize = 4;

/// El disco abierto para revisarlo o repararlo.
pub trait Superficie: Send {
    fn tamano(&mut self) -> io::Result<u64>;
    fn leer(&mut self, desde: u64, buf: &mut [u8]) -> io::Result<()>;
    fn escribir(&mut self, desde: u64, datos: &[u8]) -> io::Result<()>;
    /// Lleva lo escrito al disco y descarta la caché, para que la relectura vaya al disco.
    fn sincronizar(&mut self) -> io::Result<()>;
}

impl Superficie for std::fs::File {
    fn tamano(&mut self) -> io::Result<u64> {
        use std::io::Seek;
        self.seek(io::SeekFrom::End(0))
    }
    fn leer(&mut self, desde: u64, buf: &mut [u8]) -> io::Result<()> {
        std::os::unix::fs::FileExt::read_exact_at(self, buf, desde)
    }
    fn escribir(&mut self, desde: u64, datos: &[u8]) -> io::Result<()> {
        std::os::unix::fs::FileExt::write_all_at(self, datos, desde)
    }
    fn sincronizar(&mut self) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        self.sync_all()?;
        // SAFETY: el descriptor es de este archivo y sigue abierto; posix_fadvise no toca memoria de Rust.
        unsafe { libc::posix_fadvise(self.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
        Ok(())
    }
}

/// Estado de una celda del mapa. El orden importa: una celda muestra lo peor de su tramo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Celda {
    Pendiente = 0,
    Bien = 1,
    Lenta = 2,
    Reparada = 3,
    Rota = 4,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FaseEsc {
    Leyendo,
    Reparando,
    Terminado,
    Cancelado,
    Fallido,
}

impl FaseEsc {
    fn texto(self) -> &'static str {
        match self {
            FaseEsc::Leyendo => "leyendo",
            FaseEsc::Reparando => "reparando",
            FaseEsc::Terminado => "terminado",
            FaseEsc::Cancelado => "cancelado",
            FaseEsc::Fallido => "fallido",
        }
    }
}

pub struct EstadoEsc {
    pub ruta: String,
    pub nombre: String,
    pub tamano: u64,
    pub serie: Option<String>,
    /// Bytes por celda (múltiplo de [`TROZO`], así un trozo cae entero en una celda).
    pub celda: u64,
    pub celdas: Vec<Celda>,
    /// Sectores ilegibles (desplazamiento en bytes) que siguen sin leerse.
    pub ilegibles: Vec<u64>,
    pub reparados: Vec<u64>,
    pub lentos: u64,
    pub leido: u64,
    /// Avance de la reparación (0 a 1).
    pub avance: f64,
    pub fase: FaseEsc,
    pub mensaje: String,
    inicio: Instant,
    fin: Option<Instant>,
}

pub struct Escaneo {
    pub estado: Mutex<EstadoEsc>,
    pub cancelar: AtomicBool,
}

impl Escaneo {
    pub fn nuevo(d: &Disco) -> Escaneo {
        let celda = celda_para(d.tamano);
        Escaneo {
            estado: Mutex::new(EstadoEsc {
                ruta: d.ruta.clone(),
                nombre: d.nombre.clone(),
                tamano: d.tamano,
                serie: d.serie.clone(),
                celda,
                celdas: vec![Celda::Pendiente; d.tamano.div_ceil(celda) as usize],
                ilegibles: Vec::new(),
                reparados: Vec::new(),
                lentos: 0,
                leido: 0,
                avance: 0.0,
                fase: FaseEsc::Leyendo,
                mensaje: "Leyendo el disco…".into(),
                inicio: Instant::now(),
                fin: None,
            }),
            cancelar: AtomicBool::new(false),
        }
    }

    pub fn activo(&self) -> bool {
        matches!(
            bloquear(&self.estado).fase,
            FaseEsc::Leyendo | FaseEsc::Reparando
        )
    }

    pub fn json(&self, id: &str) -> Value {
        let e = bloquear(&self.estado);
        let progreso = match e.fase {
            FaseEsc::Leyendo if e.tamano > 0 => Some(e.leido as f64 / e.tamano as f64),
            FaseEsc::Reparando => Some(e.avance),
            _ => None,
        };
        json!({
            "id": id, "fase": e.fase.texto(), "activo": matches!(e.fase, FaseEsc::Leyendo | FaseEsc::Reparando),
            "mensaje": e.mensaje, "dispositivo": e.nombre, "ruta": e.ruta, "tamano": e.tamano, "leido": e.leido,
            "progreso": progreso, "celda": e.celda,
            "celdas": e.celdas.iter().map(|c| char::from(b'0' + *c as u8)).collect::<String>(),
            "ilegibles": e.ilegibles.len(), "reparados": e.reparados.len(), "lentos": e.lentos,
            "segundos": e.fin.unwrap_or_else(Instant::now).duration_since(e.inicio).as_secs(),
        })
    }

    fn terminar(&self, fase: FaseEsc, mensaje: String) {
        let mut e = bloquear(&self.estado);
        e.fase = fase;
        e.mensaje = mensaje;
        e.fin = Some(Instant::now());
    }
}

/// Bytes por celda: el disco repartido en [`CELDAS`], redondeado hacia arriba a un múltiplo de [`TROZO`].
pub fn celda_para(tamano: u64) -> u64 {
    tamano.div_ceil(CELDAS).div_ceil(TROZO).max(1) * TROZO
}

/// Lee todo el disco. Un trozo que falla se relee de a sector para ubicar los ilegibles, y se sigue.
pub fn revisar(s: &mut dyn Superficie, esc: &Escaneo) {
    let (tamano, celda) = {
        let e = bloquear(&esc.estado);
        (e.tamano, e.celda)
    };
    let mut buf = vec![0u8; TROZO as usize];
    let mut desde = 0u64;
    while desde < tamano {
        if esc.cancelar.load(Ordering::Relaxed) {
            esc.terminar(FaseEsc::Cancelado, "Revisión cancelada.".into());
            return;
        }
        let n = (tamano - desde).min(TROZO);
        let t = Instant::now();
        let leido = s.leer(desde, &mut buf[..n as usize]);
        let (estado, malos) = match leido {
            Ok(()) if t.elapsed() > LENTO => (Celda::Lenta, Vec::new()),
            Ok(()) => (Celda::Bien, Vec::new()),
            Err(_) => {
                let malos = ilegibles_en(s, desde, n, &mut buf, &esc.cancelar);
                let estado = if malos.is_empty() {
                    Celda::Lenta
                } else {
                    Celda::Rota
                };
                (estado, malos)
            }
        };
        let mut e = bloquear(&esc.estado);
        let i = (desde / celda) as usize;
        e.celdas[i] = e.celdas[i].max(estado);
        if estado == Celda::Lenta {
            e.lentos += 1;
        }
        let lugar = MAX_ILEGIBLES.saturating_sub(e.ilegibles.len());
        e.ilegibles.extend(malos.into_iter().take(lugar));
        e.leido = desde + n;
        let cuantos = e.ilegibles.len();
        e.mensaje = if cuantos == 0 {
            "Leyendo el disco…".into()
        } else {
            format!("Leyendo el disco… {cuantos} sectores ilegibles hasta ahora.")
        };
        drop(e);
        desde += n;
    }
    let cuantos = bloquear(&esc.estado).ilegibles.len();
    let mensaje = match cuantos {
        0 => "Revisión terminada: todos los sectores se leen bien.".to_string(),
        1 => "Revisión terminada: hay 1 sector ilegible.".to_string(),
        n => format!("Revisión terminada: hay {n} sectores ilegibles."),
    };
    esc.terminar(FaseEsc::Terminado, mensaje);
}

/// Relee un trozo que falló, de a sector: los que no se leen son los ilegibles.
fn ilegibles_en(
    s: &mut dyn Superficie,
    desde: u64,
    n: u64,
    buf: &mut [u8],
    cancelar: &AtomicBool,
) -> Vec<u64> {
    let mut malos = Vec::new();
    let mut d = desde;
    while d < desde + n && !cancelar.load(Ordering::Relaxed) {
        let m = (desde + n - d).min(SECTOR);
        if s.leer(d, &mut buf[..m as usize]).is_err() {
            malos.push(d);
        }
        d += m;
    }
    malos
}

/// Escribe ceros en cada sector ilegible (el disco lo reasigna al escribirlo) y lo relee.
pub fn reparar(s: &mut dyn Superficie, esc: &Escaneo) {
    let (malos, tamano) = {
        let e = bloquear(&esc.estado);
        (e.ilegibles.clone(), e.tamano)
    };
    let ceros = vec![0u8; SECTOR as usize];
    let mut escritos = Vec::new();
    let mut fallidos = Vec::new();
    for (k, &d) in malos.iter().enumerate() {
        if esc.cancelar.load(Ordering::Relaxed) {
            fallidos.extend_from_slice(&malos[k..]);
            break;
        }
        let m = (tamano - d).min(SECTOR) as usize;
        if s.escribir(d, &ceros[..m]).is_ok() {
            escritos.push(d);
        } else {
            fallidos.push(d);
        }
        let mut e = bloquear(&esc.estado);
        e.avance = (k + 1) as f64 / malos.len() as f64 * 0.9;
        e.mensaje = format!("Reescribiendo sector {} de {}…", k + 1, malos.len());
    }
    let sincronizado = s.sincronizar().is_ok();
    let mut buf = vec![0u8; SECTOR as usize];
    let mut reparados = Vec::new();
    for d in escritos {
        let m = (tamano - d).min(SECTOR) as usize;
        if sincronizado && s.leer(d, &mut buf[..m]).is_ok() {
            reparados.push(d);
        } else {
            fallidos.push(d);
        }
    }
    fallidos.sort_unstable();
    let mut e = bloquear(&esc.estado);
    let celda = e.celda;
    for &d in &reparados {
        let i = (d / celda) as usize;
        e.celdas[i] = Celda::Reparada;
    }
    for &d in &fallidos {
        let i = (d / celda) as usize;
        e.celdas[i] = Celda::Rota;
    }
    let (r, f) = (reparados.len(), fallidos.len());
    e.reparados.extend(reparados);
    e.ilegibles = fallidos;
    e.avance = 1.0;
    drop(e);
    let cancelado = esc.cancelar.load(Ordering::Relaxed);
    let mensaje = match (r, f) {
        (_, 0) => format!("Listo: el disco reasignó los {r} sectores y ahora se leen bien. Sus datos anteriores se perdieron."),
        (0, _) => format!("No se pudo reparar ningún sector: {f} siguen ilegibles. El disco no tiene cómo reasignarlos: copia tus datos y reemplázalo."),
        _ => format!("Se repararon {r} sectores; {f} siguen ilegibles. Copia tus datos y reemplaza el disco."),
    };
    if cancelado {
        esc.terminar(
            FaseEsc::Cancelado,
            format!("Reparación cancelada. {mensaje}"),
        );
    } else {
        esc.terminar(FaseEsc::Terminado, mensaje);
    }
}

/// Qué dice SMART del disco, en palabras: `("bien" | "atencion" | "cambiar", resumen)`.
pub fn veredicto(
    falla: bool,
    reasignados: Option<i64>,
    pendientes: Option<i64>,
    incorregibles: Option<i64>,
) -> (&'static str, String) {
    let ilegibles = pendientes.unwrap_or(0).max(0) + incorregibles.unwrap_or(0).max(0);
    let reasignados = reasignados.unwrap_or(0).max(0);
    if falla {
        (
            "cambiar",
            "El propio disco avisa que va a fallar. Copia tus datos cuanto antes y reemplázalo."
                .into(),
        )
    } else if reasignados >= 100 {
        ("cambiar", format!("El disco ya reemplazó {reasignados} sectores por otros de reserva: se está deteriorando. Copia tus datos y reemplázalo."))
    } else if ilegibles > 0 {
        ("atencion", format!("Hay {ilegibles} sectores ilegibles esperando reasignación. Revisa la superficie y repáralos; si el número vuelve a subir, reemplaza el disco."))
    } else if reasignados > 0 {
        ("atencion", format!("El disco reemplazó {reasignados} sectores por otros de reserva. Si este número sube con el tiempo, el disco se está deteriorando."))
    } else {
        ("bien", "SMART no muestra problemas.".into())
    }
}

/// La respuesta de SMART cuando el disco no lo informa.
pub fn sin_smart(motivo: &str) -> Value {
    json!({ "disponible": false, "motivo": motivo })
}

/// La respuesta de SMART con los valores leídos.
pub fn con_smart(
    falla: bool,
    temperatura_kelvin: f64,
    horas: u64,
    reasignados: Option<i64>,
    pendientes: Option<i64>,
    incorregibles: Option<i64>,
) -> Value {
    let (estado, resumen) = veredicto(falla, reasignados, pendientes, incorregibles);
    json!({
        "disponible": true, "estado": estado, "resumen": resumen,
        "temperatura": (temperatura_kelvin > 0.0).then_some((temperatura_kelvin - 273.15).round()),
        "horas": horas, "reasignados": reasignados, "pendientes": pendientes, "incorregibles": incorregibles,
    })
}

// ---------------------------------------------------------------- rutas

fn cuerpo_json(p: &Peticion) -> Result<Value, Error> {
    serde_json::from_slice::<Value>(&p.cuerpo)
        .ok()
        .filter(Value::is_object)
        .ok_or(Error::Http(400, "Pedido no válido.".into()))
}

fn id_valido(id: &str) -> Result<&str, Error> {
    if id.is_empty() || id.len() > 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Http(400, "Revisión no válida.".into()));
    }
    Ok(id)
}

fn escaneo(est: &Estado, id: &str) -> Result<Arc<Escaneo>, Error> {
    let id = id_valido(id)?;
    bloquear(&est.escaneos)
        .iter()
        .find(|(i, _)| i == id)
        .map(|(_, e)| e.clone())
        .ok_or(Error::Http(404, "No se encontró esa revisión.".into()))
}

/// El disco entero pedido, si se puede revisar: no del sistema, con medio, del tamaño y la serie que viste, y sin nada montado.
fn disco_revisable<'a>(
    discos: &'a [Disco],
    ruta: &str,
    tamano: u64,
    serie: Option<&str>,
) -> Result<&'a Disco, Error> {
    let d = discos.iter().find(|d| d.ruta == ruta).ok_or_else(|| {
        if discos
            .iter()
            .any(|d| d.particiones.iter().any(|p| p.ruta == ruta))
        {
            Error::Http(400, "Elige el disco entero, no una partición.".into())
        } else {
            Error::Http(404, "No se encontró ese disco.".into())
        }
    })?;
    if d.sistema {
        return Err(Error::Http(
            403,
            "Es el disco del sistema en marcha.".into(),
        ));
    }
    if d.tamano == 0 {
        return Err(Error::Http(403, "No tiene medio (tamaño 0).".into()));
    }
    if d.tamano != tamano || d.serie.as_deref() != serie {
        return Err(Error::Http(
            409,
            "El disco cambió desde que lo elegiste; vuelve a elegirlo.".into(),
        ));
    }
    if !d.montajes.is_empty()
        || d.particiones
            .iter()
            .any(|p| !p.montajes.is_empty() || p.tiene_hijos)
    {
        return Err(Error::Http(
            409,
            "Desmonta el disco (todas sus particiones) y cierra sus volúmenes cifrados antes de revisarlo.".into(),
        ));
    }
    Ok(d)
}

/// `GET /api/discos/smart?ruta=/dev/sda`
pub fn smart(p: &Peticion, sis: &Sistema, u: &dyn Udisks, est: &Estado) -> Resultado {
    let ruta = p.param("ruta").unwrap_or("");
    let discos = discos_de(&lsblk(sis, est)?);
    let d = discos
        .iter()
        .find(|d| d.ruta == ruta)
        .ok_or(Error::Http(404, "No se encontró ese disco.".into()))?;
    if d.sistema {
        return Err(Error::Http(
            403,
            "Es el disco del sistema en marcha.".into(),
        ));
    }
    Ok(u.smart(&d.ruta).unwrap_or_else(|m| sin_smart(&m)))
}

/// `POST /api/discos/superficie` `{ruta, tamano, serie}`: arranca la revisión de solo lectura.
pub fn empezar(p: &Peticion, sis: &Sistema, u: &Arc<dyn Udisks>, est: &Estado) -> Resultado {
    let c = cuerpo_json(p)?;
    let ruta = c["ruta"].as_str().unwrap_or("");
    let tamano = c["tamano"].as_u64().unwrap_or(0);
    let serie = c["serie"].as_str();
    let _operacion = bloquear(&est.operaciones);
    if est.hay_trabajo_activo() {
        return Err(Error::Http(
            409,
            "Espera a que termine el trabajo en curso.".into(),
        ));
    }
    let discos = discos_de(&lsblk(sis, est)?);
    let d = disco_revisable(&discos, ruta, tamano, serie)?;
    let id = id_nuevo()?;
    let esc = Arc::new(Escaneo::nuevo(d));
    guardar(est, &id, esc.clone());
    let u = u.clone();
    let ruta = d.ruta.clone();
    std::thread::spawn(move || match abrir(u.as_ref(), &ruta, false, &esc) {
        Ok(mut s) => revisar(s.as_mut(), &esc),
        Err(m) => esc.terminar(FaseEsc::Fallido, m),
    });
    Ok(json!({ "id": id }))
}

/// Abre el disco y comprueba que siga siendo del tamaño que se revisa.
fn abrir(
    u: &dyn Udisks,
    ruta: &str,
    escribir: bool,
    esc: &Escaneo,
) -> Result<Box<dyn Superficie>, String> {
    let mut s = u
        .abrir_superficie(ruta, escribir)
        .map_err(|m| format!("No se pudo abrir el disco: {m}"))?;
    let esperado = bloquear(&esc.estado).tamano;
    match s.tamano() {
        Ok(t) if t == esperado => Ok(s),
        _ => Err("El tamaño del disco no coincide con el que elegiste; vuelve a elegirlo.".into()),
    }
}

fn guardar(est: &Estado, id: &str, esc: Arc<Escaneo>) {
    let mut lista = bloquear(&est.escaneos);
    lista.push((id.to_string(), esc));
    while lista.len() > MAX_GUARDADAS {
        match lista.iter().position(|(_, e)| !e.activo()) {
            Some(i) => {
                lista.remove(i);
            }
            None => break,
        }
    }
}

/// `GET /api/discos/superficie/estado?id=`
pub fn estado(p: &Peticion, est: &Estado) -> Resultado {
    let id = p.param("id").unwrap_or("");
    Ok(escaneo(est, id)?.json(id))
}

/// `POST /api/discos/superficie/cancelar` `{id}`
pub fn cancelar(p: &Peticion, est: &Estado) -> Resultado {
    let c = cuerpo_json(p)?;
    let esc = escaneo(est, c["id"].as_str().unwrap_or(""))?;
    if esc.activo() {
        esc.cancelar.store(true, Ordering::Relaxed);
        bloquear(&esc.estado).mensaje = "Cancelando…".into();
    }
    Ok(json!({ "ok": true }))
}

/// `POST /api/discos/superficie/reparar` `{id, confirmar}`: reescribe los sectores ilegibles que encontró esa revisión.
pub fn reparar_pedido(p: &Peticion, sis: &Sistema, u: &Arc<dyn Udisks>, est: &Estado) -> Resultado {
    let c = cuerpo_json(p)?;
    let esc = escaneo(est, c["id"].as_str().unwrap_or(""))?;
    let _operacion = bloquear(&est.operaciones);
    if est.hay_trabajo_activo() {
        return Err(Error::Http(
            409,
            "Espera a que termine el trabajo en curso.".into(),
        ));
    }
    let (ruta, nombre, tamano, serie) = {
        let e = bloquear(&esc.estado);
        if e.fase != FaseEsc::Terminado || e.ilegibles.is_empty() {
            return Err(Error::Http(
                409,
                "Esta revisión no tiene sectores ilegibles para reparar.".into(),
            ));
        }
        (e.ruta.clone(), e.nombre.clone(), e.tamano, e.serie.clone())
    };
    if c["confirmar"].as_str() != Some(nombre.as_str()) {
        return Err(Error::Http(
            403,
            format!("Para confirmar, escribe {nombre}."),
        ));
    }
    let discos = discos_de(&lsblk(sis, est)?);
    disco_revisable(&discos, &ruta, tamano, serie.as_deref())?;
    {
        let mut e = bloquear(&esc.estado);
        e.fase = FaseEsc::Reparando;
        e.avance = 0.0;
        e.mensaje = "Abriendo el disco para escribir…".into();
        e.fin = None;
    }
    esc.cancelar.store(false, Ordering::Relaxed);
    let u = u.clone();
    std::thread::spawn(move || match abrir(u.as_ref(), &ruta, true, &esc) {
        Ok(mut s) => reparar(s.as_mut(), &esc),
        Err(m) => esc.terminar(FaseEsc::Fallido, m),
    });
    Ok(json!({ "ok": true }))
}

// ---------------------------------------------------------------- simulado

/// Sectores ilegibles del pendrive de ejemplo; el último no se deja reparar (como un disco sin sectores de reserva).
pub fn ilegibles_de_ejemplo() -> Vec<u64> {
    vec![
        976_563 * SECTOR,
        2_343_750 * SECTOR,
        2_343_751 * SECTOR,
        2_929_688 * SECTOR,
    ]
}

/// El pendrive de ejemplo como superficie: lee sin datos, falla en sus sectores ilegibles y tarda un poco para que el mapa se vea avanzar.
pub struct SuperficieSimulada {
    pub pausa: Duration,
    pub ejemplo: Arc<Mutex<Ejemplo>>,
}

impl Superficie for SuperficieSimulada {
    fn tamano(&mut self) -> io::Result<u64> {
        Ok(16_000_000_000)
    }
    fn leer(&mut self, desde: u64, buf: &mut [u8]) -> io::Result<()> {
        if !self.pausa.is_zero() {
            std::thread::sleep(self.pausa / 1000);
        }
        let hasta = desde + buf.len() as u64;
        if bloquear(&self.ejemplo)
            .ilegibles
            .iter()
            .any(|&d| d >= desde && d < hasta)
        {
            return Err(io::Error::other("sector ilegible (simulado)"));
        }
        Ok(())
    }
    fn escribir(&mut self, desde: u64, _datos: &[u8]) -> io::Result<()> {
        let permanente = *ilegibles_de_ejemplo().last().unwrap_or(&0);
        if desde != permanente {
            bloquear(&self.ejemplo).ilegibles.retain(|&d| d != desde);
        }
        Ok(())
    }
    fn sincronizar(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// SMART del pendrive de ejemplo: unos sectores pendientes, para ver el aviso.
pub fn smart_de_ejemplo(ejemplo: &Mutex<Ejemplo>) -> Value {
    let pendientes = bloquear(ejemplo).ilegibles.len() as i64;
    con_smart(false, 309.15, 4321, Some(2), Some(pendientes), Some(0))
}

