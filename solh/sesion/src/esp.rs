//! `solh-admin esp sincronizar`: copia el kernel y el initramfs vigentes a la partición EFI del medio (EFI/solh/) (PLAN-USB.md, raíz cifrada).
//!
//! Con la raíz cifrada, GRUB no puede leerla: arranca el kernel desde la EFI. Al actualizar el kernel dentro del sistema, esas copias quedarían
//! viejas. Debian llama a `/etc/kernel/postinst.d/zz-solh-esp` (un enlace a este binario) después de generar el initramfs; ahí se actualizan.
//! Se conserva el par anterior (`*.anterior`), que el menú de arranque ofrece por si el nuevo no arranca. Como gancho de apt no debe fallar nunca.
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

type R<T> = Result<T, String>;
use crate::util::ejecutar_admin as ejecutar;
const ETIQUETA_ESP: &str = "SOLH-EFI";

/// PARTUUID de la raíz según la línea de arranque: `root=PARTUUID=…` (sin cifrar) o `cryptopts=…source=PARTUUID=…` (cifrada).
pub fn partuuid_de_cmdline(cmd: &str) -> Option<String> {
    cmd.split_whitespace().find_map(|t| {
        if let Some(id) = t.strip_prefix("root=PARTUUID=") {
            return Some(id.to_lowercase());
        }
        t.strip_prefix("cryptopts=")?
            .split(',')
            .find_map(|o| o.strip_prefix("source=PARTUUID="))
            .map(str::to_lowercase)
    })
}

/// Nombre de la partición EFI (la 1) del mismo disco que la raíz (la 2): `sdb2` → `sdb1`, `nvme0n1p2` → `nvme0n1p1`.
pub fn esp_hermana(raiz: &str) -> Option<String> {
    let base = raiz.trim_end_matches(|c: char| c.is_ascii_digit());
    (raiz.len() > base.len() && &raiz[base.len()..] == "2" && !base.is_empty())
        .then(|| format!("{base}1"))
}

fn libre_en(dir: &Path) -> R<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(dir.as_os_str().as_bytes())
        .map_err(|_| "Ruta no válida.".to_string())?;
    // SAFETY: Estructura de enteros: todo en cero es un valor válido.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` es una cadena C válida y `s` un statvfs propio y escribible, ambos vivos durante la llamada.
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return Err(format!(
            "No se pudo medir el espacio libre de {}.",
            dir.display()
        ));
    }
    Ok(s.f_bavail as u64 * s.f_frsize as u64)
}

fn iguales(a: &Path, b: &Path) -> R<bool> {
    let (mut fa, mut fb) = (
        File::open(a).map_err(|e| e.to_string())?,
        File::open(b).map_err(|e| e.to_string())?,
    );
    let (mut x, mut y) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let n = fa.read(&mut x).map_err(|e| e.to_string())?;
        let mut m = 0;
        while m < n {
            let k = fb.read(&mut y[m..n]).map_err(|e| e.to_string())?;
            if k == 0 {
                return Ok(false);
            }
            m += k;
        }
        if n == 0 {
            return Ok(fb.read(&mut y[..1]).map_err(|e| e.to_string())? == 0);
        }
        if x[..n] != y[..n] {
            return Ok(false);
        }
    }
}

fn copiar_firme(origen: &Path, destino: &Path) -> R<()> {
    fs::copy(origen, destino)
        .map_err(|e| format!("No se pudo copiar {}: {e}", origen.display()))?;
    File::open(destino)
        .and_then(|f| f.sync_all())
        .map_err(|e| e.to_string())?;
    if !iguales(origen, destino)? {
        return Err(format!(
            "La copia de {} no coincide con el original.",
            origen.display()
        ));
    }
    Ok(())
}

/// Pone el kernel y el initramfs nuevos en `esp/EFI/solh/` y deja el par que había como `*.anterior`. `libre` es el espacio libre de la EFI.
/// Si algo falla, el par vigente no se toca. Si no entra, se descarta primero el par anterior; si aún no entra, error.
pub fn sincronizar_en(esp: &Path, vmlinuz: &Path, initrd: &Path, libre: u64) -> R<()> {
    let dir = esp.join("EFI/solh");
    if !dir.is_dir() {
        return Err(
            "La partición EFI no tiene EFI/solh: esta imagen no arranca con la raíz cifrada."
                .into(),
        );
    }
    let medir = |p: &Path| {
        fs::metadata(p)
            .map(|m| m.len())
            .map_err(|e| format!("{}: {e}", p.display()))
    };
    let (kernel_nuevo, initrd_nuevo) = (dir.join("vmlinuz.nuevo"), dir.join("initrd.img.nuevo"));
    let (k, i) = (dir.join("vmlinuz"), dir.join("initrd.img"));
    let (ka, ia) = (
        dir.join("vmlinuz.anterior"),
        dir.join("initrd.img.anterior"),
    );
    for p in [&kernel_nuevo, &initrd_nuevo] {
        let _ = fs::remove_file(p);
    }
    let necesario = medir(vmlinuz)? + medir(initrd)?;
    if libre < necesario {
        // Sin el par anterior (si existe) puede entrar.
        let recuperable = [&ka, &ia].iter().filter_map(|p| medir(p).ok()).sum::<u64>();
        if libre + recuperable < necesario {
            return Err(format!(
                "No hay espacio en la partición EFI: faltan {} MiB.",
                (necesario - libre - recuperable) / (1 << 20) + 1
            ));
        }
        for p in [&ka, &ia] {
            let _ = fs::remove_file(p);
        }
    }
    let r = copiar_firme(vmlinuz, &kernel_nuevo).and_then(|_| copiar_firme(initrd, &initrd_nuevo));
    if let Err(e) = r {
        for p in [&kernel_nuevo, &initrd_nuevo] {
            let _ = fs::remove_file(p);
        }
        return Err(e);
    }
    // Rotación: lo vigente pasa a «anterior» y lo nuevo a vigente. Primero el initramfs: si se corta entre los dos pasos, el menú sigue
    // teniendo un par completo (el anterior) con el que arrancar.
    for (actual, anterior) in [(&i, &ia), (&k, &ka)] {
        if actual.exists() {
            fs::rename(actual, anterior)
                .map_err(|e| format!("No se pudo guardar el par anterior: {e}"))?;
        }
    }
    fs::rename(&kernel_nuevo, &k)
        .and_then(|_| fs::rename(&initrd_nuevo, &i))
        .map_err(|e| format!("No se pudo activar el par nuevo: {e}"))?;
    File::open(&dir)
        .and_then(|d| d.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Partición EFI del medio desde el que se arrancó, comprobando que es la nuestra (etiqueta de la GPT).
fn partes_del_arranque() -> R<PathBuf> {
    let cmd = fs::read_to_string("/proc/cmdline").map_err(|e| e.to_string())?;
    let id = partuuid_de_cmdline(&cmd).ok_or("No se arrancó desde un medio SOLH en USB (la línea de arranque no trae PARTUUID): no hay nada que sincronizar.")?;
    let raiz = fs::canonicalize(Path::new("/dev/disk/by-partuuid").join(id))
        .map_err(|e| format!("No se encontró la raíz del medio: {e}"))?;
    let esp = esp_hermana(raiz.file_name().and_then(|n| n.to_str()).unwrap_or(""))
        .ok_or("No se pudo deducir la partición EFI.")?;
    let ruta = PathBuf::from("/dev").join(esp);
    let nombre = ejecutar(
        "blkid",
        &[
            "-p",
            "-s",
            "PART_ENTRY_NAME",
            "-o",
            "value",
            ruta.to_str().unwrap_or(""),
        ],
    )
    .unwrap_or_default();
    if nombre != ETIQUETA_ESP {
        return Err(format!(
            "{} no es la partición EFI de SOLH (etiqueta «{nombre}»): no se toca.",
            ruta.display()
        ));
    }
    Ok(ruta)
}

fn sincronizar_real() -> R<()> {
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::geteuid() } != 0 {
        return Err("Hay que ser administrador (sudo).".into());
    }
    let dev = partes_del_arranque()?;
    let (vmlinuz, initrd) = (
        fs::canonicalize("/vmlinuz").map_err(|e| e.to_string())?,
        fs::canonicalize("/initrd.img").map_err(|e| e.to_string())?,
    );
    let dev_s = dev.to_str().ok_or("Ruta no válida.")?;
    let montajes = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let ya = montajes.lines().find_map(|l| {
        let mut c = l.split_whitespace();
        (fs::canonicalize(c.next()?).ok()? == dev)
            .then(|| c.next().map(|p| PathBuf::from(p.replace("\\040", " "))))
            .flatten()
    });
    let (punto, montado_aqui) = match ya {
        Some(p) => (p, false),
        None => {
            let p = PathBuf::from(format!("/run/solh-esp-{}", std::process::id()));
            fs::create_dir_all(&p).map_err(|e| e.to_string())?;
            ejecutar(
                "mount",
                &[
                    "-t",
                    "vfat",
                    "-o",
                    "rw,nodev,nosuid,noexec",
                    dev_s,
                    p.to_str().unwrap_or(""),
                ],
            )?;
            (p, true)
        }
    };
    let r = libre_en(&punto).and_then(|libre| sincronizar_en(&punto, &vmlinuz, &initrd, libre));
    if montado_aqui {
        let _ = ejecutar("umount", &[punto.to_str().unwrap_or("")]);
        let _ = fs::remove_dir(&punto);
    }
    r
}

/// `solh-admin esp sincronizar` (manual): devuelve 1 si falla.
pub fn ejecutar_cli(args: &[String]) -> i32 {
    if args.first().map(String::as_str) != Some("sincronizar") {
        eprintln!("Uso: solh-admin esp sincronizar");
        return 2;
    }
    match sincronizar_real() {
        Ok(()) => {
            eprintln!("Partición EFI al día con el kernel vigente.");
            0
        }
        Err(m) => {
            eprintln!("solh-esp: {m}");
            1
        }
    }
}

/// Como gancho de `/etc/kernel/postinst.d`: nunca hace fallar a apt, solo avisa.
pub fn gancho() -> i32 {
    match sincronizar_real() {
        Ok(()) => eprintln!("solh-esp: partición EFI al día con el kernel nuevo."),
        Err(m) => eprintln!("solh-esp: aviso: no se actualizó la partición EFI ({m}). Con raíz cifrada seguirá arrancando el kernel anterior."),
    }
    0
}

