//! Datos del equipo leídos de /proc y /sys. Lo que no se puede leer se devuelve como nulo; nunca se inventa.
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::CString;
use std::fs;
use std::os::raw::{c_char, c_int};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

extern "C" {
    fn statvfs(ruta: *const c_char, buf: *mut u64) -> c_int;
}

type MuestraCpu = (Instant, u64, u64, Option<f64>); // instante, inactivo, total, último valor

#[derive(Debug, PartialEq)]
struct ContadoresDisco {
    sectores_leidos: u64,
    sectores_escritos: u64,
    ocupado_ms: u64,
}

type DiscosIo = BTreeMap<String, ContadoresDisco>;

struct Muestras {
    cpu: Option<MuestraCpu>,
    cpu_por_nucleo: BTreeMap<u32, Option<MuestraCpu>>,
    red: Option<(Instant, String, u64, u64)>, // instante, interfaz, rx, tx
    disco: Option<(Instant, DiscosIo)>,
}
static ESTADO: Mutex<Muestras> = Mutex::new(Muestras {
    cpu: None,
    cpu_por_nucleo: BTreeMap::new(),
    red: None,
    disco: None,
});

fn leer(ruta: &str) -> Option<String> {
    fs::read_to_string(ruta).ok()
}

fn cpu_contadores<'a>(campos: impl Iterator<Item = &'a str>) -> Option<(u64, u64)> {
    let n: Vec<u64> = campos
        .take(8)
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    if n.len() < 5 {
        return None;
    }
    Some((n[3] + n[4], n.iter().sum()))
}

fn porcentaje(inactivo0: u64, total0: u64, inactivo1: u64, total1: u64) -> Option<f64> {
    let dt = total1.checked_sub(total0)?;
    if dt == 0 {
        return None;
    }
    let di = inactivo1.saturating_sub(inactivo0).min(dt);
    Some(((dt - di) as f64 / dt as f64 * 100.0).clamp(0.0, 100.0))
}

/// Porcentaje de CPU desde la última consulta. Con una consulta reciente (< 0,5 s) devuelve el último valor y con una de hace menos de 10 s mide contra ella. Sin una previa,
/// o si es muy vieja, esta lectura queda como punto de partida y el valor llega en la consulta siguiente (el shell muestra «…» mientras tanto): antes se dormía 150 ms dentro de
/// la petición, con el cerrojo de las muestras tomado, y todas las demás consultas de /api/sistema esperaban.
fn cpu_porcentaje(
    estado: &mut Muestras,
    t: &str,
    ahora: Instant,
) -> (Option<f64>, Vec<(u32, Option<f64>)>) {
    let mut total = None;
    let mut nucleos = BTreeMap::new();
    let mut anteriores = std::mem::take(&mut estado.cpu_por_nucleo);
    for linea in t.lines() {
        let mut campos = linea.split_whitespace();
        let Some(etiqueta) = campos.next().and_then(|c| c.strip_prefix("cpu")) else {
            break;
        };
        let Some((inactivo, ticks)) = cpu_contadores(campos) else {
            continue;
        };
        if etiqueta.is_empty() {
            total = cpu_con(&mut estado.cpu, ahora, inactivo, ticks);
        } else if let Ok(id) = etiqueta.parse::<u32>() {
            let mut anterior = anteriores.remove(&id).flatten();
            let valor = cpu_con(&mut anterior, ahora, inactivo, ticks);
            estado.cpu_por_nucleo.insert(id, anterior);
            nucleos.insert(id, valor);
        }
    }
    (total, nucleos.into_iter().collect())
}

/// Agrupa los hilos por la primera CPU lógica del núcleo, según la topología del kernel.
fn cpu_por_nucleo_fisico(
    cpus: &[(u32, Option<f64>)],
    hermanos: impl Fn(u32) -> Option<String>,
) -> Option<Vec<(u32, Option<f64>)>> {
    let mut grupos = BTreeMap::<u32, Vec<Option<f64>>>::new();
    for &(id, uso) in cpus {
        let lista = hermanos(id)?;
        let primero = lista.trim().split([',', '-']).next()?.parse().ok()?;
        grupos.entry(primero).or_default().push(uso);
    }
    Some(
        grupos
            .into_iter()
            .map(|(id, usos)| {
                let promedio = usos
                    .iter()
                    .copied()
                    .sum::<Option<f64>>()
                    .map(|total| total / usos.len() as f64);
                (id, promedio)
            })
            .collect(),
    )
}

fn cpu_con(muestra: &mut Option<MuestraCpu>, ahora: Instant, i1: u64, t1: u64) -> Option<f64> {
    let mut valor = None;
    if let Some((cuando, i0, t0, ultimo)) = *muestra {
        let edad = ahora.duration_since(cuando);
        if edad < Duration::from_millis(500) {
            return ultimo;
        }
        if edad < Duration::from_secs(10) {
            valor = porcentaje(i0, t0, i1, t1);
        }
    }
    *muestra = Some((ahora, i1, t1, valor));
    valor
}

fn memoria() -> Value {
    let t = match leer("/proc/meminfo") {
        Some(t) => t,
        None => return Value::Null,
    };
    let kb = |clave: &str| -> Option<i64> {
        t.lines()
            .find(|l| l.starts_with(clave))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|x| x.parse::<i64>().ok())
            .map(|v| v * 1024)
    };
    let (total, disp) = match (kb("MemTotal:"), kb("MemAvailable:")) {
        (Some(a), Some(b)) => (a, b),
        _ => return Value::Null,
    };
    let (st, sl) = (kb("SwapTotal:").unwrap_or(0), kb("SwapFree:").unwrap_or(0));
    json!({"total": total, "usada": total - disp, "swap_total": st, "swap_usada": st - sl})
}

fn temperatura() -> Value {
    let mut mejor: Option<(u8, f64, String)> = None; // prioridad, grados, origen
    let prioridad = |nombre: &str| -> u8 {
        let n = nombre.to_ascii_lowercase();
        if n.contains("x86_pkg") || n.contains("coretemp") || n.contains("k10temp") {
            3
        } else if n.contains("cpu") || n.contains("soc") {
            2
        } else {
            1
        }
    };
    let mut candidatos: Vec<(String, String)> = Vec::new(); // nombre, ruta del valor
    if let Ok(d) = fs::read_dir("/sys/class/thermal") {
        for e in d.flatten() {
            let p = e.path();
            if p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("thermal_zone"))
            {
                let nombre = leer(&format!("{}/type", p.display()))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                candidatos.push((nombre, format!("{}/temp", p.display())));
            }
        }
    }
    if let Ok(d) = fs::read_dir("/sys/class/hwmon") {
        for e in d.flatten() {
            let p = e.path();
            let nombre = leer(&format!("{}/name", p.display()))
                .unwrap_or_default()
                .trim()
                .to_string();
            candidatos.push((nombre, format!("{}/temp1_input", p.display())));
        }
    }
    candidatos.sort(); // orden estable: el mismo sensor en cada consulta
    for (nombre, ruta) in candidatos {
        if let Some(v) = leer(&ruta).and_then(|t| t.trim().parse::<f64>().ok()) {
            let c = v / 1000.0;
            if !(-50.0..150.0).contains(&c) {
                continue;
            }
            let pr = prioridad(&nombre);
            if mejor.as_ref().is_none_or(|(p, _, _)| pr > *p) {
                mejor = Some((pr, c, nombre));
            }
        }
    }
    match mejor {
        Some((_, c, origen)) => json!({"celsius": (c * 10.0).round() / 10.0, "origen": origen}),
        None => Value::Null,
    }
}

/// Todas las placas de video con datos, en el orden de /sys/class/drm (card0, card1…). Una por placa: un equipo con una integrada y una dedicada muestra las dos.
/// - AMD (`amdgpu`): uso y memoria de vídeo (`mem_info_vram_*`). El uso de una dedicada sale de `gpu_busy_percent`; el de una integrada, de muestrear su registro
///   de actividad (`grbm`), porque en algunas (Raven/Picasso) `gpu_busy_percent` da siempre 0 aunque esté dibujando el escritorio.
/// - Intel (`i915`): solo la frecuencia actual y la máxima (no hay un porcentaje de uso sin perf); se informa como tal, sin convertirla en un uso inventado.
/// - NVIDIA con el driver propietario (`nvidia`): el kernel no da contadores; se leen con NVML (`libnvidia-ml.so.1`, viene con el driver), uso y memoria de vídeo.
///
/// Una placa sin datos (la GPU virtual de QEMU, o NVIDIA sin NVML) no aparece.
fn gpus() -> Vec<Value> {
    gpus_en(Path::new("/sys/class/drm"), nvml::datos)
}

/// `nvidia`: datos de NVML para la placa en ese bus PCI («0000:01:00.0»), si los hay. Aparte para poder probar sin NVIDIA.
fn gpus_en(drm: &Path, nvidia: impl Fn(&str) -> Option<Value>) -> Vec<Value> {
    let Ok(d) = fs::read_dir(drm) else {
        return Vec::new();
    };
    let mut tarjetas: Vec<_> = d
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.strip_prefix("card")
                .is_some_and(|r| !r.is_empty() && r.bytes().all(|c| c.is_ascii_digit()))
        })
        .collect();
    tarjetas.sort_by_key(|e| {
        e.file_name()
            .to_string_lossy()
            .trim_start_matches("card")
            .parse::<u32>()
            .unwrap_or(u32::MAX)
    });
    let numero =
        |ruta: &Path| leer(&ruta.display().to_string()).and_then(|t| t.trim().parse::<u64>().ok());
    let mut lista = Vec::new();
    for t in tarjetas {
        let carpeta = t.path();
        let dev = carpeta.join("device");
        let controlador = fs::read_link(dev.join("driver"))
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_default();
        match controlador.as_str() {
            "amdgpu" => {
                // En una integrada el uso se mide con el registro de actividad (ver `grbm`); si no se puede, o es una dedicada, el de sysfs.
                let uso = match nodo_render(&dev).and_then(|r| grbm::uso(&r)) {
                    Some(medido) => medido,
                    None => numero(&dev.join("gpu_busy_percent")).map(|u| u.min(100)),
                };
                let (usada, total) = (
                    numero(&dev.join("mem_info_vram_used")),
                    numero(&dev.join("mem_info_vram_total")),
                );
                if uso.is_some() || total.is_some() {
                    lista.push(json!({"origen": "amdgpu", "uso": uso, "vram_usada": usada, "vram_total": total}));
                }
            }
            "i915" => {
                if let Some(actual) = numero(&carpeta.join("gt_act_freq_mhz"))
                    .or_else(|| numero(&carpeta.join("gt_cur_freq_mhz")))
                {
                    lista.push(json!({"origen": "i915", "mhz": actual, "mhz_max": numero(&carpeta.join("gt_max_freq_mhz")).or_else(|| numero(&carpeta.join("gt_RP0_freq_mhz")))}));
                }
            }
            "nvidia" => {
                // `device` apunta a la carpeta PCI: su nombre es el bus («0000:01:00.0»).
                let bus = fs::canonicalize(&dev)
                    .ok()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                    .unwrap_or_default();
                if let Some(v) = nvidia(&bus) {
                    lista.push(v);
                }
            }
            _ => {}
        }
    }
    lista
}

/// Nodo de render de la placa («/dev/dri/renderD128»), buscado en `device/drm/` de sysfs.
fn nodo_render(dev: &Path) -> Option<std::path::PathBuf> {
    let mut nombres: Vec<String> = fs::read_dir(dev.join("drm"))
        .ok()?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|n| n.starts_with("renderD"))
        .collect();
    nombres.sort();
    nombres.first().map(|n| Path::new("/dev/dri").join(n))
}

mod grbm;

mod nvml;

pub(crate) fn bateria() -> Value {
    let d = match fs::read_dir("/sys/class/power_supply") {
        Ok(d) => d,
        Err(_) => return Value::Null,
    };
    let (mut suma, mut cuantas, mut cargando, mut descargando) = (0i64, 0i64, false, false);
    for e in d.flatten() {
        let p = e.path().display().to_string();
        if leer(&format!("{}/type", p)).is_none_or(|t| t.trim() != "Battery") {
            continue;
        }
        if leer(&format!("{}/scope", p)).is_some_and(|t| t.trim() == "Device") {
            continue;
        }
        if let Some(c) = leer(&format!("{}/capacity", p)).and_then(|t| t.trim().parse::<i64>().ok())
        {
            suma += c;
            cuantas += 1;
            let estado = leer(&format!("{}/status", p));
            if estado.as_deref().is_some_and(|t| t.trim() == "Charging") {
                cargando = true;
            }
            if estado.as_deref().is_some_and(|t| t.trim() == "Discharging") {
                descargando = true;
            }
        }
    }
    if cuantas == 0 {
        return Value::Null;
    }
    json!({"porcentaje": suma / cuantas, "cargando": cargando, "descargando": descargando && !cargando, "cantidad": cuantas})
}

fn interfaz_por_omision() -> Option<String> {
    let t = leer("/proc/net/route")?;
    t.lines().skip(1).find_map(|l| {
        let c: Vec<&str> = l.split_whitespace().collect();
        (c.len() > 7 && c[1] == "00000000" && c[7] == "00000000").then(|| c[0].to_string())
    })
}

fn contadores_red(linea: &str) -> Option<(u64, u64)> {
    let (_, campos) = linea.split_once(':')?;
    let mut campos = campos.split_whitespace();
    let rx = campos.next()?.parse().ok()?;
    for _ in 1..8 {
        campos.next()?;
    }
    let tx = campos.next()?.parse().ok()?;
    Some((rx, tx))
}

fn red(estado: &mut Muestras) -> Value {
    let nombre = match interfaz_por_omision() {
        Some(n) => n,
        None => {
            estado.red = None;
            return Value::Null;
        }
    };
    let t = match leer("/proc/net/dev") {
        Some(t) => t,
        None => return Value::Null,
    };
    let linea = t
        .lines()
        .find(|l| l.trim_start().starts_with(&format!("{}:", nombre)));
    let (rx, tx) = match linea.and_then(contadores_red) {
        Some(contadores) => contadores,
        None => return Value::Null,
    };
    let ahora = Instant::now();
    let tasas = match &estado.red {
        Some((cuando, n, rx0, tx0)) if *n == nombre => {
            let dt = ahora.duration_since(*cuando).as_secs_f64();
            (dt >= 0.5).then(|| {
                (
                    rx.saturating_sub(*rx0) as f64 / dt,
                    tx.saturating_sub(*tx0) as f64 / dt,
                )
            })
        }
        _ => None,
    };
    if tasas.is_some() || estado.red.is_none() || estado.red.as_ref().is_none_or(|r| r.1 != nombre)
    {
        estado.red = Some((ahora, nombre.clone(), rx, tx));
    }
    json!({"interfaz": nombre, "rx_por_s": tasas.map(|t| t.0), "tx_por_s": tasas.map(|t| t.1)})
}

/// Sectores de 512 bytes y milisegundos en los que el disco tuvo alguna operación en curso (`io_ticks`, lo que usa `iostat` para `%util`).
fn contadores_disco(linea: &str) -> Option<ContadoresDisco> {
    let mut c = linea.split_whitespace();
    Some(ContadoresDisco {
        sectores_leidos: c.nth(2)?.parse().ok()?,
        sectores_escritos: c.nth(3)?.parse().ok()?,
        ocupado_ms: c.nth(2)?.parse().ok()?,
    })
}

/// Discos físicos de `/sys/block`: sin loop, ram, zram, device-mapper, md ni lectoras ópticas (sus bytes ya se cuentan en el disco de abajo o no interesan).
fn disco_fisico(nombre: &str) -> bool {
    !["loop", "ram", "zram", "dm-", "md", "sr", "fd", "nbd"]
        .iter()
        .any(|p| nombre.starts_with(p))
}

fn leer_discos_io(dir: &Path) -> Option<DiscosIo> {
    let mut discos = BTreeMap::new();
    for e in fs::read_dir(dir).ok()?.flatten() {
        let nombre = e.file_name();
        let Some(nombre) = nombre.to_str() else {
            continue;
        };
        if !disco_fisico(nombre) {
            continue;
        }
        let Some(c) = fs::read_to_string(e.path().join("stat"))
            .ok()
            .as_deref()
            .and_then(contadores_disco)
        else {
            continue;
        };
        discos.insert(nombre.to_owned(), c);
    }
    (!discos.is_empty()).then_some(discos)
}

type TasasDisco = (f64, f64, f64);

fn actividad_disco(a: &ContadoresDisco, c: &ContadoresDisco, segundos: f64) -> Option<TasasDisco> {
    let leidos = c.sectores_leidos.checked_sub(a.sectores_leidos)?;
    let escritos = c.sectores_escritos.checked_sub(a.sectores_escritos)?;
    let ms = c.ocupado_ms.checked_sub(a.ocupado_ms)?;
    // El contador y el intervalo se miden por separado: puede pasarse apenas de 100.
    Some((
        leidos as f64 * 512.0 / segundos,
        escritos as f64 * 512.0 / segundos,
        (ms as f64 / (segundos * 10.0)).min(100.0),
    ))
}

/// Suma las tasas de transferencia. Para el porcentaje toma el disco más ocupado.
fn actividad_total(tasas: impl Iterator<Item = TasasDisco>) -> Option<TasasDisco> {
    tasas.reduce(|a, c| (a.0 + c.0, a.1 + c.1, a.2.max(c.2)))
}

fn json_disco_io(tasas: Option<TasasDisco>) -> Value {
    json!({
        "lectura_por_s": tasas.map(|t| t.0),
        "escritura_por_s": tasas.map(|t| t.1),
        "actividad_porcentaje": tasas.map(|t| t.2),
    })
}

fn disco_io(estado: &mut Muestras) -> (Value, BTreeMap<String, TasasDisco>) {
    let Some(actual) = leer_discos_io(Path::new("/sys/block")) else {
        estado.disco = None;
        return (Value::Null, BTreeMap::new());
    };
    let ahora = Instant::now();
    let mut tasas = BTreeMap::new();
    if let Some((cuando, anterior)) = &estado.disco {
        let dt = ahora.duration_since(*cuando).as_secs_f64();
        if dt < 0.5 {
            return (json_disco_io(None), tasas);
        }
        for (nombre, c) in &actual {
            if let Some(tasa) = anterior.get(nombre).and_then(|a| actividad_disco(a, c, dt)) {
                tasas.insert(nombre.clone(), tasa);
            }
        }
    }
    estado.disco = Some((ahora, actual));
    (
        json_disco_io(actividad_total(tasas.values().copied())),
        tasas,
    )
}

fn espacio(montaje: &str) -> Option<(u64, u64)> {
    let c = CString::new(montaje).ok()?;
    let mut buf = [0u64; 32];
    // SAFETY: `buf` es mayor que `struct statvfs` en glibc (112 bytes) y `c` es una cadena C válida.
    let r = unsafe { statvfs(c.as_ptr(), buf.as_mut_ptr()) };
    if r != 0 {
        return None;
    }
    let (frsize, bloques, disponibles) = (buf[1], buf[2], buf[4]);
    Some((
        bloques.saturating_mul(frsize),
        disponibles.saturating_mul(frsize),
    ))
}

// Medir el espacio libre y el margen viven en `solh-base` (los comparten los complementos).
pub(crate) use solh_base::espacio::{espacio_libre, falta_espacio};

/// Chequeo previo a copiar, crear o extraer. Si no se puede medir el espacio se sigue como antes y el
/// error de `ENOSPC` lo dará el kernel; cuando se mide, se avisa antes de escribir nada.
pub(crate) fn comprobar_espacio(ruta: &Path, necesario: u64) -> crate::error::Resultado<()> {
    let Some(libre) = espacio_libre(ruta) else {
        return Ok(());
    };
    if let Some(faltan) = falta_espacio(libre, necesario) {
        return Err(crate::error::Error::de(
            507,
            format!(
                "No hay espacio suficiente en el destino: faltan {} MiB.",
                faltan / (1 << 20) + 1
            ),
        ));
    }
    Ok(())
}

/// En FUSE o Btrfs el número del montaje puede ser virtual. En ese caso usamos el del origen.
fn bloque_montado(sys: &Path, numero: &str, origen: &str) -> Option<PathBuf> {
    fs::canonicalize(sys.join(numero)).ok().or_else(|| {
        let meta = fs::metadata(origen).ok()?;
        if !meta.file_type().is_block_device() {
            return None;
        }
        let dev = meta.rdev();
        fs::canonicalize(sys.join(format!("{}:{}", libc::major(dev), libc::minor(dev)))).ok()
    })
}

fn disco_usb(bloque: &Path) -> Option<&str> {
    let disco = if bloque.join("partition").is_file() {
        bloque.parent()?
    } else {
        bloque
    };
    if !crate::archivos_ops::es_bus_usb(disco) {
        return None;
    }
    disco.file_name()?.to_str()
}

/// Sigue el respaldo de un volumen (cifrado, LVM…) hasta el primer bloque que `busca` reconoce.
fn seguir_respaldo(bloque: &Path, busca: impl Fn(&Path) -> Option<String>) -> Option<String> {
    let mut pendientes = vec![bloque.to_owned()];
    let mut vistos = BTreeSet::new();
    while let Some(bloque) = pendientes.pop() {
        if !vistos.insert(bloque.clone()) {
            continue;
        }
        if let Some(disco) = busca(&bloque) {
            return Some(disco);
        }
        let Ok(esclavos) = fs::read_dir(bloque.join("slaves")) else {
            continue;
        };
        // Solo se atribuye una lectura física si el volumen tiene un único respaldo.
        let mut esclavos = esclavos.flatten();
        if let Some(esclavo) = esclavos.next().filter(|_| esclavos.next().is_none()) {
            pendientes.extend(fs::canonicalize(esclavo.path()).ok());
        }
    }
    None
}

/// Sigue el respaldo de un volumen cifrado hasta su disco USB.
fn disco_usb_montado(bloque: &Path) -> Option<String> {
    seguir_respaldo(bloque, |b| disco_usb(b).map(str::to_owned))
}

/// El disco físico entero al que pertenece un bloque (una partición sube a su disco); los volúmenes virtuales no lo son y se siguen por su respaldo.
fn disco_en_bloque(bloque: &Path) -> Option<String> {
    let disco = if bloque.join("partition").is_file() {
        bloque.parent()?
    } else {
        bloque
    };
    let nombre = disco.file_name()?.to_str()?;
    disco_fisico(nombre).then(|| nombre.to_owned())
}

/// Discos físicos con actividad que no respaldan ningún montaje: un USB que se lee sin montar o un disco de datos. Van aparte de los volúmenes para que
/// su actividad no se le atribuya al disco del sistema. `bloques` es `/sys/block`.
fn discos_sin_montar(
    t: &str,
    sys: &Path,
    bloques: &Path,
    tasas: &BTreeMap<String, TasasDisco>,
) -> Vec<Value> {
    let en_uso: BTreeSet<String> = t
        .lines()
        .filter_map(|l| {
            let (antes, despues) = l.split_once(" - ")?;
            let origen = despues.split_whitespace().nth(1)?;
            let bloque = antes
                .split_whitespace()
                .nth(2)
                .and_then(|n| bloque_montado(sys, n, origen))?;
            seguir_respaldo(&bloque, disco_en_bloque)
        })
        .collect();
    tasas
        .iter()
        .filter(|(nombre, _)| !en_uso.contains(*nombre))
        .map(|(nombre, tasa)| {
            let usb = fs::canonicalize(bloques.join(nombre))
                .ok()
                .is_some_and(|b| disco_usb(&b).is_some());
            json!({"nombre": nombre, "usb": usb, "disco_io": json_disco_io(Some(*tasa))})
        })
        .collect()
}

fn discos_montados(t: &str, sys: &Path, tasas: &BTreeMap<String, TasasDisco>) -> Vec<Value> {
    let validos = [
        "ext2", "ext3", "ext4", "xfs", "btrfs", "vfat", "exfat", "ntfs", "ntfs3", "f2fs", "zfs",
        "fuseblk",
    ];
    let mut vistos = BTreeSet::new();
    let mut lista = Vec::new();
    let mut otros = 0;
    for l in t.lines() {
        let Some((antes, despues)) = l.split_once(" - ") else {
            continue;
        };
        let Some(montaje) = crate::rutas::punto_de_montaje(antes) else {
            continue;
        };
        let mut campos = despues.split_whitespace();
        let (Some(tipo), Some(origen)) = (campos.next(), campos.next()) else {
            continue;
        };
        if vistos.contains(&montaje) || montaje.starts_with("/boot") && montaje != "/boot" {
            continue;
        }
        let bloque = antes
            .split_whitespace()
            .nth(2)
            .and_then(|n| bloque_montado(sys, n, origen));
        let usb = bloque.as_deref().and_then(disco_usb_montado);
        // el disco físico que respalda el volumen: así «Disco del sistema» muestra la actividad de su propio disco y no la del más ocupado de todos
        let fisico = bloque
            .as_deref()
            .and_then(|b| seguir_respaldo(b, disco_en_bloque));
        if usb.is_none() && (!validos.contains(&tipo) || otros >= 8 && montaje != "/") {
            continue;
        }
        if let Some((total, libre)) = espacio(&montaje) {
            if total == 0 {
                continue;
            }
            vistos.insert(montaje.clone());
            let mut datos = json!({"montaje": montaje, "total": total, "libre": libre});
            if let Some(disco) = usb {
                datos["usb"] = json!(true);
                datos["disco_io"] = json_disco_io(tasas.get(&disco).copied());
            } else {
                otros += 1;
                if let Some(tasa) = fisico.as_ref().and_then(|d| tasas.get(d)) {
                    datos["disco_io"] = json_disco_io(Some(*tasa));
                }
            }
            lista.push(datos);
        }
    }
    lista
}

static SNAPSHOT: Mutex<Option<(Instant, Arc<Value>)>> = Mutex::new(None);
const VIGENCIA_SNAPSHOT: Duration = Duration::from_millis(500);

/// El instantáneo se comparte por `Arc`: el panel lo pide cada dos segundos y no hace falta copiar todo el JSON dos veces.
pub fn instantanea() -> Arc<Value> {
    let mut cache = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((cuando, valor)) = cache.as_ref() {
        if cuando.elapsed() < VIGENCIA_SNAPSHOT {
            return Arc::clone(valor);
        }
    }
    let mut estado = ESTADO.lock().unwrap_or_else(|e| e.into_inner());
    let (cpu, por_nucleo) = leer("/proc/stat")
        .map(|t| cpu_porcentaje(&mut estado, &t, Instant::now()))
        .unwrap_or_default();
    let redondear_cpu = |c: f64| (c * 10.0).round() / 10.0;
    let cpu_por_nucleo: Vec<_> = por_nucleo
        .iter()
        .map(|(id, uso)| json!({"id": id, "uso": uso.map(redondear_cpu)}))
        .collect();
    let fisicos = cpu_por_nucleo_fisico(&por_nucleo, |id| {
        let ruta = format!("/sys/devices/system/cpu/cpu{id}/topology");
        leer(&format!("{ruta}/core_cpus_list"))
            .or_else(|| leer(&format!("{ruta}/thread_siblings_list")))
    })
    .unwrap_or_default();
    let cpu_por_nucleo_fisico: Vec<_> = fisicos
        .iter()
        .map(|(id, uso)| json!({"id": id, "uso": uso.map(redondear_cpu)}))
        .collect();
    let r = red(&mut estado);
    let (io, tasas) = disco_io(&mut estado);
    let montajes = leer("/proc/self/mountinfo").unwrap_or_default();
    let anfitrion = leer("/proc/sys/kernel/hostname")
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    let ahora = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let gpus_lista = gpus();
    let instantanea = json!({
        "ahora_ms": ahora,
        "equipo": anfitrion,
        "nucleos": por_nucleo.len().max(1),
        "cpu": cpu.map(redondear_cpu),
        "cpu_por_nucleo": cpu_por_nucleo,
        "cpu_por_nucleo_fisico": cpu_por_nucleo_fisico,
        "memoria": memoria(),
        "temperatura": temperatura(),
        // `gpus`: todas las placas con datos. `gpu` (la primera) queda por compatibilidad con lo que ya lo leía.
        "gpus": gpus_lista.clone(),
        "gpu": gpus_lista.first().cloned().unwrap_or(Value::Null),
        "bateria": bateria(),
        "red": r,
        "discos": discos_montados(&montajes, Path::new("/sys/dev/block"), &tasas),
        "discos_sin_montar": discos_sin_montar(&montajes, Path::new("/sys/dev/block"), Path::new("/sys/block"), &tasas),
        "disco_io": io,
    });
    let instantanea = Arc::new(instantanea);
    *cache = Some((Instant::now(), Arc::clone(&instantanea)));
    instantanea
}

#[cfg(test)]
mod pruebas;
