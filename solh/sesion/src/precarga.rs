//! Precarga en la caché de páginas del kernel los archivos que el escritorio va a necesitar (solhd, el visor con WebKitGTK, el shell), mientras la
//! pantalla de contraseña espera. Desde un pendrive la primera lectura es lo más lento del arranque; con esto, cuando se escribe la
//! contraseña casi todo sale de memoria. Es solo una sugerencia al kernel (`posix_fadvise(WILLNEED)`): no copia nada, no cambia ningún
//! archivo y corre con la prioridad más baja de CPU y de disco, así que no compite con lo que se está haciendo.
use crate::util::*;
use std::fs;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

const MIB: u64 = 1 << 20;
/// Tope absoluto de lo que se precarga y fracción de la memoria disponible que puede ocupar.
const TOPE: u64 = 768 * MIB;
const MINIMO_DISPONIBLE: u64 = 768 * MIB;

/// Memoria disponible en bytes (`MemAvailable` de /proc/meminfo).
pub fn memoria_disponible(meminfo: &str) -> Option<u64> {
    meminfo
        .lines()
        .find_map(|l| l.strip_prefix("MemAvailable:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|k| k.parse::<u64>().ok())
        .map(|k| k * 1024)
}

/// Cuánto se puede precargar: un cuarto de la memoria disponible con tope, o nada si hay poca (no se le quita memoria a nadie).
pub fn presupuesto(disponible: u64) -> u64 {
    if disponible < MINIMO_DISPONIBLE {
        0
    } else {
        (disponible / 4).min(TOPE)
    }
}

fn archivos_de(raiz: &Path, salida: &mut Vec<(PathBuf, u64)>, filtro: &dyn Fn(&Path) -> bool) {
    let Ok(entradas) = fs::read_dir(raiz) else {
        return;
    };
    let mut hijos: Vec<_> = entradas.flatten().collect();
    hijos.sort_by_cached_key(|e| e.file_name());
    for e in hijos {
        let ruta = e.path();
        let Ok(tipo) = e.file_type() else { continue };
        if tipo.is_dir() {
            archivos_de(&ruta, salida, filtro);
        } else if tipo.is_file() && filtro(&ruta) {
            if let Ok(m) = e.metadata() {
                salida.push((ruta, m.len()));
            }
        }
    }
}

/// Archivos de WebKitGTK 6.0 que el visor carga siempre: las dos bibliotecas grandes y los procesos auxiliares (`WebKitWebProcess`,
/// `WebKitNetworkProcess`…). Busca en solh-webkit (`<lib>/solh-webkit`, el WebKit de la imagen) y en las carpetas de bibliotecas de Debian de las
/// arquitecturas que soporta SOLH (máquinas de desarrollo); lo que no exista se omite.
///
/// Con CEF (`<lib>/solh-cef`, el motor que reemplaza a WebKitGTK) son `libcef.so`, los datos que lee al arrancar y la traducción al español; los
/// subprocesos de CEF son el mismo `solh-visor`, que ya está en la lista.
pub fn motor_archivos(lib: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    let cef = solh_comun::motor_web::carpeta_cef(lib);
    for n in [
        "libcef.so",
        "icudtl.dat",
        "resources.pak",
        "v8_context_snapshot.bin",
        "chrome_100_percent.pak",
        "locales/es.pak",
    ] {
        if cef.join(n).is_file() {
            v.push(cef.join(n));
        }
    }
    let solh = lib.join("solh-webkit");
    let lugares = [(solh.join("lib"), solh.join("libexec/webkitgtk-6.0"))]
        .into_iter()
        .chain(
            ["x86_64-linux-gnu", "aarch64-linux-gnu"]
                .map(|arq| (lib.join(arq), lib.join(arq).join("webkitgtk-6.0"))),
        );
    for (d, auxiliares) in lugares {
        for so in ["libwebkitgtk-6.0.so.4", "libjavascriptcoregtk-6.0.so.1"] {
            if d.join(so).is_file() {
                v.push(d.join(so));
            }
        }
        let mut aux = Vec::new();
        archivos_de(&auxiliares, &mut aux, &|_| true);
        v.extend(aux.into_iter().map(|(r, _)| r));
    }
    v
}

/// Archivos a precargar, en orden de importancia: lo propio de SOLH (con el visor), el shell y WebKitGTK.
pub fn lista(bin: &Path, estaticos: &Path, webkit: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    let mut v = Vec::new();
    let solo = |_: &Path| true;
    for n in ["solhd", "solh-sesion", "solh-visor"] {
        archivos_de_un_archivo(&bin.join(n), &mut v);
    }
    archivos_de(estaticos, &mut v, &solo);
    for w in webkit {
        archivos_de_un_archivo(w, &mut v);
    }
    v
}

fn archivos_de_un_archivo(ruta: &Path, salida: &mut Vec<(PathBuf, u64)>) {
    if let Ok(m) = fs::metadata(ruta) {
        if m.is_file() {
            salida.push((ruta.to_path_buf(), m.len()));
        }
    }
}

/// Recorta la lista al presupuesto: se queda con los primeros archivos que caben, en orden, sin partir ninguno.
pub fn recortar(lista: Vec<(PathBuf, u64)>, presupuesto: u64) -> Vec<(PathBuf, u64)> {
    let mut usado = 0;
    lista
        .into_iter()
        .filter(|(_, t)| {
            if usado + t <= presupuesto {
                usado += t;
                true
            } else {
                false
            }
        })
        .collect()
}

/// Pide al kernel que lea el archivo entero a la caché. `true` si el archivo se abrió y la sugerencia se aceptó.
pub fn sugerir(ruta: &Path) -> bool {
    let Ok(f) = fs::File::open(ruta) else {
        return false;
    };
    // SAFETY: El descriptor es de `f`, abierto durante la llamada; posix_fadvise solo da una sugerencia.
    unsafe { libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_WILLNEED) == 0 }
}

/// Prioridad mínima de CPU y de disco (clase «idle» de E/S): solo trabaja cuando nadie más lo necesita.
fn bajar_prioridad() {
    // SAFETY: nice y ioprio_set reciben constantes y no acceden a la memoria.
    unsafe {
        libc::nice(19);
        // ioprio_set(IOPRIO_WHO_PROCESS, 0, IOPRIO_CLASS_IDLE << 13)
        libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
    }
}

pub fn ejecutar() -> i32 {
    bajar_prioridad();
    let disponible = fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|t| memoria_disponible(&t))
        .unwrap_or(0);
    let tope = presupuesto(disponible);
    if tope == 0 {
        println!("{} Precarga omitida: hay poca memoria disponible.", hora());
        return 0;
    }
    let estaticos =
        std::env::var("SOLH_ESTATICOS").unwrap_or_else(|_| "/usr/share/solh/shell".into());
    let elegidos = recortar(
        lista(
            &bin_dir(),
            Path::new(&estaticos),
            &motor_archivos(Path::new("/usr/lib")),
        ),
        tope,
    );
    let bytes: u64 = elegidos.iter().map(|(_, t)| t).sum();
    let ok = elegidos.iter().filter(|(r, _)| sugerir(r)).count();
    println!(
        "{} Precarga: {ok} de {} archivos ({} MiB, tope {} MiB).",
        hora(),
        elegidos.len(),
        bytes / MIB,
        tope / MIB
    );
    0
}

