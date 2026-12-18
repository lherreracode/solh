use super::*;

// ---------------------------------------------------------------- herramientas

pub(super) fn herramienta_instalada(nombre: &str) -> bool {
    ["/usr/sbin", "/sbin", "/usr/bin", "/bin"]
        .iter()
        .any(|d| std::path::Path::new(d).join(nombre).is_file())
}

/// ¿Hay una biblioteca `<prefijo>*` en las carpetas habituales (también las multiarquitectura, `/usr/lib/x86_64-linux-gnu`)?
pub(super) fn biblioteca_instalada(prefijo: &str) -> bool {
    let mut carpetas = vec![
        std::path::PathBuf::from("/usr/lib"),
        std::path::PathBuf::from("/lib"),
    ];
    for base in ["/usr/lib", "/lib"] {
        if let Ok(l) = std::fs::read_dir(base) {
            carpetas.extend(l.flatten().map(|e| e.path()).filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.ends_with("-linux-gnu"))
            }));
        }
    }
    carpetas.iter().any(|c| {
        std::fs::read_dir(c).is_ok_and(|l| {
            l.flatten().any(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.starts_with(prefijo))
            })
        })
    })
}

pub(super) fn detectar_herramientas() -> Value {
    let hay = |f: Fs| f.herramientas().iter().any(|h| herramienta_instalada(h));
    // el cifrado lo hace udisks2 con libcryptsetup (por libblockdev): no hace falta el programa `cryptsetup`
    // para grabar imágenes: los descompresores y, en el modo Windows, wimlib-imagex para partir un install.wim de más de 4 GB
    json!({ "fat32": hay(Fs::Fat32), "exfat": hay(Fs::Exfat), "ntfs": hay(Fs::Ntfs), "ext4": hay(Fs::Ext4), "cifrado": biblioteca_instalada("libcryptsetup.so"),
        "xz": herramienta_instalada("xz"), "gzip": herramienta_instalada("gzip"), "zstd": herramienta_instalada("zstd"), "dmg2img": herramienta_instalada("dmg2img"),
        "wimlib": herramienta_instalada("wimlib-imagex"),
        // recuperar archivos: PhotoRec (paquete testdisk), y prlimit y env para acotar su proceso
        "photorec": herramienta_instalada("photorec") && herramienta_instalada("prlimit") && herramienta_instalada("env"),
        // recuperar con nombres y carpetas: Sleuth Kit (paquete sleuthkit: mmls y tsk_recover), con los mismos prlimit y env
        "sleuthkit": herramienta_instalada("tsk_recover") && herramienta_instalada("mmls") && herramienta_instalada("prlimit") && herramienta_instalada("env") })
}

pub(super) fn disponibilidad(
    cache: &mut Option<(Instant, Value)>,
    ahora: Instant,
    renovar: bool,
    detectar: impl FnOnce() -> Value,
) -> Value {
    if let Some((desde, valor)) = cache {
        if !renovar && ahora.duration_since(*desde) < Duration::from_secs(60) {
            return valor.clone();
        }
    }
    let valor = detectar();
    *cache = Some((ahora, valor.clone()));
    valor
}

pub(super) fn disponibles(renovar: bool, u: &dyn Udisks, est: &Estado) -> Value {
    let mut cache = bloquear(&est.herramientas);
    disponibilidad(&mut cache, Instant::now(), renovar, || u.herramientas())
}
