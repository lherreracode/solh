//! Initramfs rápido del sistema instalado: `MODULES=dep` (solo los módulos de **este** equipo) en lugar de `MODULES=most`. Pasa de decenas de MiB a unos pocos, y
//! GRUB lo lee y el kernel lo descomprime en cada arranque, así que es lo más grande que se puede ganar en el tramo cargador → kernel.
//!
//! **Por qué no lo hace el instalador:** `dep` decide los módulos mirando los montajes del sistema *que está corriendo*. Dentro del chroot del instalador eso es el USB en
//! vivo, no el disco nuevo: saldría un initramfs sin el driver del disco (NVMe, SATA…) y el equipo no arrancaría. Por eso el instalador deja el initramfs completo (el del
//! USB, que sirve en cualquier equipo) y un servicio **de una sola vez**, ya en el equipo real, genera el chico. Antes de darlo por bueno se comprueba que trae el driver
//! de la raíz y el sistema de archivos; si falta algo, se restaura el completo y no queda un equipo que no arranque.
//!
//! **Fuera de `/boot/vmlinuz-*` a propósito:** initramfs-tools trata cada `/boot/vmlinuz-X` como un kernel instalado y, en cada `update-initramfs -k all` (por ejemplo al instalar el driver NVIDIA con DKMS), intentaba regenerar el initrd de un «kernel» llamado `solh-completo` (sin `/lib/modules`): llenaba la pantalla de errores y dejaba sin módulos el initramfs de respaldo. Por eso viven en su propia carpeta.
//! El initramfs completo se conserva como `/boot/solh-completo/initrd.img`, con `/boot/solh-completo/vmlinuz` apuntando al kernel con el que se hizo: el menú que
//! sale con Mayús lo ofrece (y el modo seguro lo usa) por si alguna vez hiciera falta.
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Marca de «falta generar el initramfs rápido»: la crea el instalador y el servicio la borra al terminar (bien o mal: no se reintenta en cada arranque).
pub const PENDIENTE: &str = "/var/lib/solh/initramfs-pendiente";
pub const COMPLETO: &str = "/boot/solh-completo/initrd.img";
pub const KERNEL_COMPLETO: &str = "/boot/solh-completo/vmlinuz";
pub const CONF: &str = "/etc/initramfs-tools/conf.d/solh-rapido";
pub const REGISTRO: &str = "/var/log/solh-initramfs.log";
pub const UNIDAD: &str = "etc/systemd/system/solh-initramfs-rapido.service";

pub const CONTENIDO_CONF: &str = "# Lo escribe SOLH tras el primer arranque desde el disco: solo los módulos de este equipo. Borra este archivo y ejecuta `update-initramfs -u` para volver al completo.\nMODULES=dep\n";

/// La unidad de systemd que lo ejecuta una vez, sin retrasar el arranque (corre después de `multi-user.target`, con la prioridad más baja de CPU y de disco).
pub fn contenido_unidad() -> String {
    format!("[Unit]\nDescription=SOLH: initramfs rápido para este equipo (una sola vez)\nConditionPathExists={PENDIENTE}\nAfter=multi-user.target solh-drivers.service\n\n[Service]\nType=oneshot\nNice=19\nIOSchedulingClass=idle\nExecStart=/usr/local/sbin/solh-admin initramfs-rapido\n\n[Install]\nWantedBy=multi-user.target\n")
}

/// Nombre de módulo normalizado: sin extensión y con `_` en lugar de `-` (el kernel los trata igual).
pub fn normalizar(nombre: &str) -> String {
    let base = nombre.rsplit('/').next().unwrap_or(nombre);
    let sin_comp = ["xz", "zst", "gz", "bz2"]
        .iter()
        .find_map(|c| base.strip_suffix(&format!(".ko.{c}")))
        .or_else(|| base.strip_suffix(".ko"))
        .unwrap_or(base);
    sin_comp.replace('-', "_")
}

/// Los módulos que existen para el kernel (de `modules.dep`): si un controlador no está aquí, está integrado en el kernel y no hay nada que incluir.
pub fn modulos_de_dep(modules_dep: &str) -> HashSet<String> {
    modules_dep
        .lines()
        .filter_map(|l| l.split(':').next())
        .filter(|r| !r.is_empty())
        .map(normalizar)
        .collect()
}

/// Los controladores (nombres de `driver` en sysfs) del dispositivo de bloques `dispositivo` (p. ej. `nvme0n1p2`) y de todos sus padres: el del disco, el del bus (PCI, USB, virtio…).
pub fn controladores_de(sysfs: &Path, dispositivo: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let Ok(mut ruta) = fs::canonicalize(sysfs.join("class/block").join(dispositivo)) else {
        return v;
    };
    loop {
        if let Ok(d) = fs::read_link(ruta.join("driver")) {
            if let Some(n) = d.file_name().and_then(|n| n.to_str()) {
                if !v.iter().any(|x| x == n) {
                    v.push(n.to_string());
                }
            }
        }
        match ruta.parent() {
            Some(p) if p.starts_with(sysfs) && p != sysfs => ruta = p.to_path_buf(),
            _ => break,
        }
    }
    v
}

/// Lo que el initramfs debería traer y no trae: de los `necesarios` (controladores y sistema de archivos de la raíz), los que existen como módulo del kernel pero no están en la
/// lista de archivos del initramfs (`lsinitramfs`). Un controlador integrado en el kernel no cuenta.
pub fn faltantes(
    lsinitramfs: &str,
    necesarios: &[String],
    modulos_del_kernel: &HashSet<String>,
) -> Vec<String> {
    let incluidos: HashSet<String> = lsinitramfs
        .lines()
        .filter(|l| l.contains(".ko"))
        .map(normalizar)
        .collect();
    let mut f: Vec<String> = necesarios
        .iter()
        .map(|n| normalizar(n))
        .filter(|n| modulos_del_kernel.contains(n) && !incluidos.contains(n))
        .collect();
    f.sort();
    f.dedup();
    f
}

/// Dispositivo de bloques (`nvme0n1p2`) de un origen de montaje (`/dev/nvme0n1p2`, o `/dev/disk/by-uuid/…`, que se resuelve).
fn dispositivo_de(origen: &str) -> Option<String> {
    let real = fs::canonicalize(origen).ok()?;
    real.file_name()?.to_str().map(String::from)
}

fn registrar(m: &str) {
    use std::io::Write;
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(REGISTRO)
    {
        let _ = writeln!(f, "{} {m}", crate::util::fecha_hora());
    }
    println!("{m}");
}

fn salida(prog: &str, args: &[&str]) -> Result<String, String> {
    let o = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|x| format!("{prog}: {x}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(format!(
            "{prog} falló: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

fn kernel_en_marcha() -> String {
    // SAFETY: Estructura de enteros: todo en cero es un valor válido.
    let mut u: libc::utsname = unsafe { std::mem::zeroed() };
    // SAFETY: `u` es un utsname válido y propio, vivo durante la llamada.
    unsafe { libc::uname(&mut u) };
    // SAFETY: uname dejó en `release` una cadena C terminada en nulo dentro de `u`, que sigue viva.
    unsafe { std::ffi::CStr::from_ptr(u.release.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

/// Copia atómica: a un temporal junto al destino y renombrado.
fn copiar_atomico(origen: &Path, destino: &Path) -> Result<(), String> {
    let tmp = destino.with_extension("nuevo");
    fs::copy(origen, &tmp).map_err(|x| format!("copiar {}: {x}", origen.display()))?;
    fs::rename(&tmp, destino).map_err(|x| {
        let _ = fs::remove_file(&tmp);
        format!("renombrar: {x}")
    })
}

fn restaurar(initrd: &Path) {
    let _ = fs::remove_file(CONF);
    if Path::new(COMPLETO).is_file() {
        match copiar_atomico(Path::new(COMPLETO), initrd) {
            Ok(()) => registrar("Se restauró el initramfs completo."),
            Err(m) => registrar(&format!("NO se pudo restaurar el initramfs completo: {m}")),
        }
    }
}

/// `solh-admin initramfs-rapido`: genera el initramfs `dep` de este equipo, lo comprueba y, si algo no cuadra, deja el completo. Lo ejecuta la unidad de systemd una sola vez, como root.
pub fn ejecutar() -> i32 {
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("initramfs-rapido necesita permisos de administrador.");
        return 2;
    }
    if !Path::new(PENDIENTE).exists() {
        return 0;
    }
    let _ = fs::remove_file(PENDIENTE); // pase lo que pase, no se reintenta en cada arranque
    let kernel = kernel_en_marcha();
    let initrd = PathBuf::from(format!("/boot/initrd.img-{kernel}"));
    let vmlinuz = PathBuf::from(format!("/boot/vmlinuz-{kernel}"));
    if !initrd.is_file() || !vmlinuz.is_file() {
        registrar(&format!(
            "No se encontró el kernel {kernel} en /boot: se deja el initramfs como está."
        ));
        return 1;
    }
    let antes = fs::metadata(&initrd).map(|m| m.len()).unwrap_or(0);

    // 1. El completo (el que sirve en cualquier equipo) se conserva junto con el kernel con el que se hizo.
    let _ = fs::create_dir_all("/boot/solh-completo");
    if !Path::new(COMPLETO).is_file() {
        if let Err(m) = copiar_atomico(&initrd, Path::new(COMPLETO)) {
            registrar(&format!(
                "No se pudo guardar el initramfs completo ({m}): no se cambia nada."
            ));
            return 1;
        }
    }
    let _ = fs::remove_file(KERNEL_COMPLETO);
    let _ = std::os::unix::fs::symlink(format!("../vmlinuz-{kernel}"), KERNEL_COMPLETO);

    // 2. El rápido.
    if let Some(d) = Path::new(CONF).parent() {
        let _ = fs::create_dir_all(d);
    }
    if let Err(x) = fs::write(CONF, CONTENIDO_CONF) {
        registrar(&format!("No se pudo escribir {CONF}: {x}"));
        return 1;
    }
    if let Err(m) = salida("update-initramfs", &["-u", "-k", &kernel]) {
        registrar(&format!("update-initramfs falló ({m})."));
        restaurar(&initrd);
        return 1;
    }

    // 3. Comprobación: tiene que traer el driver del disco de la raíz, el de su bus y el sistema de archivos.
    let comprobacion = (|| -> Result<Vec<String>, String> {
        let origen = salida("findmnt", &["-no", "SOURCE", "/"])?
            .trim()
            .to_string();
        let tipo = salida("findmnt", &["-no", "FSTYPE", "/"])?
            .trim()
            .to_string();
        let disp = dispositivo_de(&origen)
            .ok_or_else(|| format!("no se pudo resolver el dispositivo de la raíz ({origen})"))?;
        let mut necesarios = controladores_de(Path::new("/sys"), &disp);
        // el disco, no solo la partición: sus padres ya se recorren; el tipo de sistema de archivos es un módulo más
        necesarios.push(tipo);
        let dep = fs::read_to_string(format!("/lib/modules/{kernel}/modules.dep"))
            .map_err(|x| format!("modules.dep: {x}"))?;
        let lista = salida("lsinitramfs", &[&initrd.display().to_string()])?;
        Ok(faltantes(&lista, &necesarios, &modulos_de_dep(&dep)))
    })();
    match comprobacion {
        Ok(f) if f.is_empty() => {
            let despues = fs::metadata(&initrd).map(|m| m.len()).unwrap_or(0);
            registrar(&format!("Initramfs rápido listo para {kernel}: de {} a {} KiB. El completo queda en {COMPLETO}.", antes / 1024, despues / 1024));
            0
        }
        Ok(f) => {
            registrar(&format!(
                "El initramfs rápido no trae {}: se restaura el completo.",
                f.join(", ")
            ));
            restaurar(&initrd);
            1
        }
        Err(m) => {
            registrar(&format!(
                "No se pudo comprobar el initramfs rápido ({m}): se restaura el completo."
            ));
            restaurar(&initrd);
            1
        }
    }
}

