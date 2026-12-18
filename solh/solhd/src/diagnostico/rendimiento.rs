//! Espacio libre del medio y medición de su rendimiento.
use super::*;

pub(super) fn legible(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{:.1} GiB", b as f64 / (1u64 << 30) as f64)
    } else {
        format!("{} MiB", b >> 20)
    }
}

pub(crate) fn libre_y_total(dir: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: Estructura de enteros: todo en cero es un valor válido.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` es una cadena C válida y `s` un statvfs propio y escribible, ambos vivos durante la llamada.
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| {
        (
            s.f_bavail as u64 * s.f_frsize as u64,
            s.f_blocks as u64 * s.f_frsize as u64,
        )
    })
}

/// Bytes que ocupa una carpeta (solo en su sistema de archivos), con un tope de tiempo. `None` si no existe o no se puede leer.
pub(super) fn ocupado(dir: &Path, sis: &Sistema) -> Option<u64> {
    if !dir.exists() {
        return None;
    }
    // `du` termina con error si alguna subcarpeta no se puede leer, pero el total de lo legible sirve igual.
    let orden = Orden::nueva("du")
        .arg("-sxb")
        .arg(dir.to_string_lossy())
        .plazo(Duration::from_secs(6))
        .cualquier_estado()
        .si_simula(format!("734003200\t{}\n", dir.display()));
    sis.ejecutar(&orden)
        .ok()?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// Espacio libre del medio y qué lo consume (registros, caché de apt, Docker, archivos personales).
pub fn espacio(raiz: &Path, home: &Path, sis: &Sistema) -> Vec<Item> {
    let Some((libre, total)) = libre_y_total(raiz) else {
        return vec![item(
            Estado::Aviso,
            "No se pudo medir el espacio libre del medio.",
        )];
    };
    let pct = (libre * 100).checked_div(total).unwrap_or(0);
    let texto = format!(
        "Libre en {}: {} de {} ({pct} %).",
        raiz.display(),
        legible(libre),
        legible(total)
    );
    let mut v = vec![if pct < 5 {
        item(Estado::Fallo, format!("{texto} Casi lleno: el sistema y los programas empiezan a fallar. Libera espacio ya."))
    } else if pct < 20 || libre < 2 << 30 {
        item(Estado::Aviso, format!("{texto} Poco margen: mantén al menos un 20 % libre en un pendrive (el desgaste y la lentitud crecen al llenarlo)."))
    } else {
        item(Estado::Ok, texto)
    }];
    for (nombre, ruta, umbral) in [
        (
            "Registros del sistema (journal)",
            PathBuf::from("/var/log/journal"),
            500u64 << 20,
        ),
        (
            "Caché de paquetes (apt)",
            PathBuf::from("/var/cache/apt"),
            500 << 20,
        ),
        (
            "Docker (imágenes, volúmenes, registros)",
            PathBuf::from("/var/lib/docker"),
            4 << 30,
        ),
        ("Carpeta personal", home.to_path_buf(), u64::MAX),
    ] {
        if let Some(b) = ocupado(&ruta, sis) {
            v.push(item(
                if b > umbral {
                    Estado::Aviso
                } else {
                    Estado::Info
                },
                format!(
                    "{nombre}: {}{}",
                    legible(b),
                    if b > umbral {
                        " (más de lo razonable para este medio: limpiar)"
                    } else {
                        ""
                    }
                ),
            ));
        }
    }
    v
}

/// Lectura o escritura con E/S directa (sin caché del sistema) cuando el sistema de archivos lo permite: lo que mide es el medio.
pub(super) fn abrir_directo(
    ruta: &Path,
    escribir: bool,
    sincrono: bool,
) -> std::io::Result<(fs::File, bool)> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut o = fs::OpenOptions::new();
    if escribir {
        o.write(true).create(true).read(true);
    } else {
        o.read(true);
    }
    let directo = libc::O_DIRECT | if sincrono { libc::O_DSYNC } else { 0 };
    match o.custom_flags(directo).open(ruta) {
        Ok(f) => Ok((f, true)),
        Err(_) => {
            let mut o = fs::OpenOptions::new();
            if escribir {
                o.write(true).create(true).read(true);
            } else {
                o.read(true);
            }
            Ok((
                o.custom_flags(if sincrono { libc::O_DSYNC } else { 0 })
                    .open(ruta)?,
                false,
            ))
        }
    }
}

/// Buffer alineado a 4096 bytes, como exige O_DIRECT.
pub(super) struct Alineado {
    ptr: *mut u8,
    layout: std::alloc::Layout,
}
impl Alineado {
    fn nuevo(n: usize) -> Alineado {
        let layout = std::alloc::Layout::from_size_align(n, 4096).expect("tamaño");
        // SAFETY: `layout` es válido y de tamaño distinto de cero (el llamador pide un tamaño fijo y positivo).
        let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!ptr.is_null());
        Alineado { ptr, layout }
    }
    fn como_mut(&mut self) -> &mut [u8] {
        // SAFETY: `ptr` apunta a `layout.size()` bytes reservados, inicializados en cero y propios de `self`; el `&mut self` impide otro acceso.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.layout.size()) }
    }
}
impl Drop for Alineado {
    fn drop(&mut self) {
        // SAFETY: `ptr` se reservó en `nuevo` con este mismo `layout` y solo se libera aquí, una vez.
        unsafe { std::alloc::dealloc(self.ptr, self.layout) }
    }
}

pub struct Rendimiento {
    pub escritura_mbs: f64,
    pub lectura_mbs: f64,
    pub lectura_iops: f64,
    pub escritura_iops: f64,
    pub directo: bool,
}

/// Mide en `dir` con un archivo temporal de `mib` MiB (se borra al terminar): escritura y lectura seguidas y 4 KiB al azar durante `segundos`.
pub fn medir_rendimiento(dir: &Path, mib: u64, segundos: f64) -> Result<Rendimiento, String> {
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::time::{Duration, Instant};
    let ruta = dir.join(format!(".solh-rendimiento-{}", std::process::id()));
    struct Borrar(PathBuf);
    impl Drop for Borrar {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let _b = Borrar(ruta.clone());
    let bloque = 1 << 20;
    let mut buf = Alineado::nuevo(bloque);
    for (i, b) in buf.como_mut().iter_mut().enumerate() {
        *b = (i.wrapping_mul(2654435761) >> 7) as u8 | 1;
    }
    let err = |e: std::io::Error| format!("{}: {e}", ruta.display());
    // escritura seguida
    let (mut f, directo) = abrir_directo(&ruta, true, false).map_err(err)?;
    let t = Instant::now();
    for _ in 0..mib {
        f.write_all(buf.como_mut()).map_err(err)?;
    }
    f.sync_all().map_err(err)?;
    let escritura_mbs = mib as f64 / t.elapsed().as_secs_f64().max(1e-6);
    drop(f);
    // lectura seguida (sin caché si es posible)
    let (mut f, _) = abrir_directo(&ruta, false, false).map_err(err)?;
    let t = Instant::now();
    let mut leidos = 0u64;
    loop {
        let n = f.read(buf.como_mut()).map_err(err)?;
        if n == 0 {
            break;
        }
        leidos += n as u64;
    }
    let lectura_mbs = (leidos >> 20) as f64 / t.elapsed().as_secs_f64().max(1e-6);
    // 4 KiB al azar: lectura y escritura (esta última síncrona, como la de una base de datos o un `apt`)
    let bloques4k = (mib << 20) / 4096;
    let mut x = 0x9E3779B97F4A7C15u64 ^ std::process::id() as u64;
    let mut siguiente = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % bloques4k
    };
    let tope = Duration::from_secs_f64(segundos);
    let mut medir = |escribir: bool| -> Result<f64, String> {
        let (mut f, _) = abrir_directo(&ruta, escribir, escribir).map_err(err)?;
        let (mut n, t) = (0u64, Instant::now());
        while t.elapsed() < tope {
            f.seek(SeekFrom::Start(siguiente() * 4096)).map_err(err)?;
            if escribir {
                f.write_all(&buf.como_mut()[..4096]).map_err(err)?;
            } else {
                f.read_exact(&mut buf.como_mut()[..4096]).map_err(err)?;
            }
            n += 1;
        }
        Ok(n as f64 / t.elapsed().as_secs_f64())
    };
    let lectura_iops = medir(false)?;
    let escritura_iops = medir(true)?;
    Ok(Rendimiento {
        escritura_mbs,
        lectura_mbs,
        lectura_iops,
        escritura_iops,
        directo,
    })
}

pub fn rendimiento_a_items(r: &Rendimiento) -> Vec<Item> {
    let mut v = vec![item(Estado::Info, format!("Escritura seguida: {:.0} MB/s · lectura seguida: {:.0} MB/s{}", r.escritura_mbs, r.lectura_mbs, if r.directo { "" } else { " (este sistema de archivos no permite E/S directa: la lectura puede venir de la caché)" })),
        item(Estado::Info, format!("4 KiB al azar: lectura {:.0} operaciones/s · escritura sincronizada {:.0} operaciones/s", r.lectura_iops, r.escritura_iops))];
    v.push(if r.escritura_iops < 50.0 { item(Estado::Aviso, "Escritura al azar muy lenta (< 50 op/s): instalar paquetes, Docker y bases de datos irán muy lentos. Un SSD externo mejora esto muchísimo.") }
        else if r.lectura_mbs < 30.0 { item(Estado::Aviso, "Lectura seguida baja (< 30 MB/s): el arranque y las aplicaciones tardarán. Prueba un puerto USB 3 o un medio más rápido.") }
        else { item(Estado::Ok, "El medio rinde lo suficiente para uso diario.") });
    v
}

pub fn tiempo_de_arranque(sis: &Sistema) -> Option<String> {
    let orden = Orden::nueva("systemd-analyze")
        .env("LC_ALL", "C")
        .plazo(Duration::from_secs(10))
        .si_simula("Startup finished in 3.212s (kernel) + 6.701s (userspace) = 9.913s\n");
    sis.ejecutar(&orden)
        .ok()
        .map(|t| t.lines().next().unwrap_or("").trim().to_string())
        .filter(|t| !t.is_empty())
}
