//! El sistema ya copiado al disco nuevo: nombre del equipo, usuario, zona horaria, teclado y los ajustes que dependen del usuario elegido.
use super::*;

pub struct Ajustes<'a> {
    pub equipo: &'a str,
    pub usuario: &'a str,
    pub zona: &'a str,
    pub layout: &'a str,
    pub variante: &'a str,
}

pub(super) fn e<T: std::fmt::Display>(x: T) -> String {
    x.to_string()
}

pub(super) fn contexto_err(paso: &str, m: String) -> String {
    format!("La instalación quedó incompleta en «{paso}»: {m}. Reintentá la instalación o reinstalá SOLH.")
}

/// Envuelve un error ocurrido después del punto de no retorno: el disco ya se tocó y el usuario necesita saberlo.
pub(super) fn contexto<T>(paso: &str, r: R<T>) -> R<T> {
    r.map_err(|m| contexto_err(paso, m))
}

/// uid y gid de un usuario del sistema destino (de su /etc/passwd).
pub(super) fn ids_de(raiz: &Path, usuario: &str) -> Option<(u32, u32)> {
    fs::read_to_string(raiz.join("etc/passwd"))
        .ok()?
        .lines()
        .find_map(|l| {
            let c: Vec<&str> = l.split(':').collect();
            (c.first() == Some(&usuario))
                .then(|| Some((c.get(2)?.parse().ok()?, c.get(3)?.parse().ok()?)))?
        })
}

pub(super) fn chown(ruta: &Path, uid: u32, gid: u32) {
    use std::os::unix::ffi::OsStrExt;
    if let Ok(c) = std::ffi::CString::new(ruta.as_os_str().as_bytes()) {
        // SAFETY: `c` es una cadena C válida durante la llamada.
        unsafe { libc::chown(c.as_ptr(), uid, gid) };
    }
}

/// Systemd's name for the mount unit of the host's folder of `usuario` (`/home/<usuario>/Anfitrion`): a valid user name only needs `-` escaped.
pub(super) fn unidad_anfitrion(usuario: &str) -> String {
    format!("home-{}-Anfitrion.mount", usuario.replace('-', "\\x2d"))
}

/// Renames the account `viejo` of `texto` (a passwd, shadow, group, gshadow, subuid or subgid file) to `nuevo`: the first field of its lines, the user
/// lists in the fields `listas` (members and administrators of the groups) and, in field `casa`, its home folder.
pub(super) fn renombrar_en(
    texto: &str,
    viejo: &str,
    nuevo: &str,
    listas: &[usize],
    casa: Option<usize>,
) -> String {
    let (casa_vieja, casa_nueva) = (format!("/home/{viejo}"), format!("/home/{nuevo}"));
    let mut salida: String = texto
        .lines()
        .map(|l| {
            let mut c: Vec<String> = l.split(':').map(str::to_string).collect();
            let suya = c[0] == viejo;
            if suya {
                c[0] = nuevo.to_string();
            }
            for &i in listas {
                if let Some(lista) = c.get_mut(i) {
                    *lista = lista
                        .split(',')
                        .map(|u| if u == viejo { nuevo } else { u })
                        .collect::<Vec<_>>()
                        .join(",");
                }
            }
            if let Some(i) = casa.filter(|_| suya) {
                if c.get(i) == Some(&casa_vieja) {
                    c[i] = casa_nueva.clone();
                }
            }
            c.join(":")
        })
        .collect::<Vec<_>>()
        .join("\n");
    if texto.ends_with('\n') {
        salida.push('\n');
    }
    salida
}

/// Gives the account `viejo` of the copied system the name `nuevo` (already validated and free, see [`leer_peticion`]) by editing its files, without running
/// anything: its line in passwd, shadow, subuid and subgid, its own group and its memberships (group, gshadow), its home folder, the automatic login of tty1
/// and the mount of the host's folder (VMs). The rest of SOLH does not name the account: sudo and polkit rules go by the `sudo` group, the code by `$USER`.
pub(super) fn renombrar_usuario(raiz: &Path, viejo: &str, nuevo: &str) -> R<()> {
    let passwd = fs::read_to_string(raiz.join("etc/passwd")).map_err(e)?;
    if !passwd.lines().any(|l| l.split(':').next() == Some(viejo)) {
        return Err(format!("El sistema copiado no tiene la cuenta {viejo}."));
    }
    for (archivo, listas, casa) in [
        ("etc/passwd", &[][..], Some(5)),
        ("etc/shadow", &[][..], None),
        ("etc/group", &[3][..], None),
        ("etc/gshadow", &[2, 3][..], None),
        ("etc/subuid", &[][..], None),
        ("etc/subgid", &[][..], None),
    ] {
        let ruta = raiz.join(archivo);
        // Writing in place keeps the mode and owner of shadow and gshadow.
        if let Ok(texto) = fs::read_to_string(&ruta) {
            fs::write(&ruta, renombrar_en(&texto, viejo, nuevo, listas, casa)).map_err(e)?;
        }
    }
    let casa = raiz.join("home").join(viejo);
    if casa.is_dir() {
        fs::rename(&casa, raiz.join("home").join(nuevo)).map_err(e)?;
    }
    // Without the new name in `login -f`, the installed system would not reach the desktop.
    let autologin = raiz.join("etc/systemd/system/getty@tty1.service.d/solh.conf");
    if let Ok(texto) = fs::read_to_string(&autologin) {
        let linea = format!("ExecStart=-/bin/login -f {viejo}");
        if !texto.lines().any(|l| l.trim() == linea) {
            return Err("No se encontró el inicio de sesión automático de tty1.".into());
        }
        let nuevo_texto: Vec<String> = texto
            .lines()
            .map(|l| {
                if l.trim() == linea {
                    format!("ExecStart=-/bin/login -f {nuevo}")
                } else {
                    l.to_string()
                }
            })
            .collect();
        fs::write(&autologin, nuevo_texto.join("\n") + "\n").map_err(e)?;
    }
    // The unit's name comes from its path, so the host's folder gets a new unit (and its activation).
    let sistema = raiz.join("etc/systemd/system");
    let (vieja, nueva) = (unidad_anfitrion(viejo), unidad_anfitrion(nuevo));
    if let Ok(texto) = fs::read_to_string(sistema.join(&vieja)) {
        let texto = texto.replace(
            &format!("Where=/home/{viejo}/Anfitrion"),
            &format!("Where=/home/{nuevo}/Anfitrion"),
        );
        fs::write(sistema.join(&nueva), texto).map_err(e)?;
        fs::remove_file(sistema.join(&vieja)).map_err(e)?;
        let quiere = sistema.join("multi-user.target.wants");
        if fs::symlink_metadata(quiere.join(&vieja)).is_ok() {
            fs::remove_file(quiere.join(&vieja)).map_err(e)?;
            symlink(
                Path::new("/etc/systemd/system").join(&nueva),
                quiere.join(&nueva),
            )
            .map_err(e)?;
        }
    }
    Ok(())
}

/// Deja el sistema copiado listo para el disco: sin el modo USB, sin pantalla de acceso, y con el equipo, la zona y el teclado elegidos.
/// No toca nada fuera de `raiz`, así que se prueba con una carpeta cualquiera.
pub fn ajustar_destino(raiz: &Path, a: &Ajustes) -> R<()> {
    if a.usuario != USUARIO {
        renombrar_usuario(raiz, USUARIO, a.usuario)?;
    }
    // Ya no es un USB: se pueden montar los discos internos y se ofrecen todos a udisks.
    for f in [
        Path::new(MARCA_USB).strip_prefix("/").unwrap(),
        Path::new(REGLA_UDEV_USB),
    ] {
        let ruta = raiz.join(f);
        if ruta.exists() {
            fs::remove_file(&ruta).map_err(e)?;
        }
    }
    fs::write(raiz.join("etc/hostname"), format!("{}\n", a.equipo)).map_err(e)?;
    fs::write(
        raiz.join("etc/hosts"),
        format!(
            "127.0.0.1 localhost\n127.0.1.1 {}\n::1 localhost ip6-localhost\n",
            a.equipo
        ),
    )
    .map_err(e)?;
    // Zona horaria: enlace y /etc/timezone, como lo deja `timedatectl set-timezone`.
    let lt = raiz.join("etc/localtime");
    let _ = fs::remove_file(&lt);
    symlink(format!("/usr/share/zoneinfo/{}", a.zona), &lt).map_err(e)?;
    fs::write(
        raiz.join("etc/timezone"),
        format!("{}\\n", a.zona).replace("\\n", "\n"),
    )
    .map_err(e)?;
    // Sistema instalado: al arrancar pide la contraseña (pantalla de acceso). El USB en vivo trae `SOLH_ACCESO=0` para arrancar directo; la copia lo pierde y deja
    // `SOLH_ACCESO=1` explícito (el resto de kiosk.conf se conserva).
    let conf = raiz.join("etc/solh/kiosk.conf");
    let previo = fs::read_to_string(&conf).unwrap_or_default();
    let mut nuevo: String = previo
        .lines()
        .filter(|l| !l.trim_start().starts_with("SOLH_ACCESO="))
        .map(|l| format!("{l}\n"))
        .collect();
    nuevo.push_str("# Sistema instalado en el disco: pide la contraseña al arrancar. Para entrar directo al escritorio, cambia el 1 por 0.\nSOLH_ACCESO=1\n");
    if let Some(d) = conf.parent() {
        fs::create_dir_all(d).map_err(e)?;
    }
    fs::write(&conf, nuevo).map_err(e)?;
    // Initramfs rápido: el instalador deja el completo (el del USB, que sirve en cualquier equipo) y una unidad de una sola vez que, ya en el equipo real, genera el de
    // `MODULES=dep`, lo comprueba y, si algo falta, restaura el completo (ver `initramfs.rs`: dentro del chroot del instalador `dep` miraría el USB y no el disco nuevo).
    fs::create_dir_all(raiz.join("var/lib/solh")).map_err(e)?;
    fs::write(
        raiz.join(crate::initramfs::PENDIENTE.trim_start_matches('/')),
        "",
    )
    .map_err(e)?;
    let unidad = raiz.join(crate::initramfs::UNIDAD);
    if let Some(d) = unidad.parent() {
        fs::create_dir_all(d).map_err(e)?;
    }
    fs::write(&unidad, crate::initramfs::contenido_unidad()).map_err(e)?;
    let activada =
        raiz.join("etc/systemd/system/multi-user.target.wants/solh-initramfs-rapido.service");
    if let Some(d) = activada.parent() {
        fs::create_dir_all(d).map_err(e)?;
    }
    let _ = fs::remove_file(&activada);
    symlink(
        "/etc/systemd/system/solh-initramfs-rapido.service",
        &activada,
    )
    .map_err(e)?;
    // Drivers del equipo (NVIDIA propietario, si hay una placa): servicio de una sola vez con red; ver `drivers.rs`.
    fs::write(
        raiz.join(crate::drivers::PENDIENTE.trim_start_matches('/')),
        "",
    )
    .map_err(e)?;
    fs::write(
        raiz.join(crate::drivers::UNIDAD),
        crate::drivers::contenido_unidad(),
    )
    .map_err(e)?;
    let activada_d = raiz.join("etc/systemd/system/multi-user.target.wants/solh-drivers.service");
    let _ = fs::remove_file(&activada_d);
    symlink("/etc/systemd/system/solh-drivers.service", &activada_d).map_err(e)?;
    // Cada instalación es una máquina distinta: systemd genera su machine-id en el primer arranque.
    fs::write(raiz.join("etc/machine-id"), "").map_err(e)?;
    // Teclado elegido (lo lee solh-sesion al iniciar la sesión).
    let casa = raiz.join("home").join(a.usuario);
    if casa.is_dir() {
        let dir = casa.join(".config/solh");
        fs::create_dir_all(&dir).map_err(e)?;
        fs::write(
            dir.join("teclado"),
            format!("{} {}\n", a.layout, a.variante),
        )
        .map_err(e)?;
        // La contraseña la eligió quien instaló: la marca que usa Ajustes para saber que ya no es la de fábrica (solhd, ajustes/bloqueo_clave.rs). Sin ella, el
        // sistema instalado avisaría «Cambia la contraseña de fábrica» aunque ya se haya puesto otra.
        fs::write(dir.join("clave-cambiada"), "").map_err(e)?;
        if let Some((uid, gid)) = ids_de(raiz, a.usuario) {
            for r in [
                casa.join(".config"),
                dir.clone(),
                dir.join("teclado"),
                dir.join("clave-cambiada"),
            ] {
                chown(&r, uid, gid);
            }
        }
    }
    Ok(())
}
