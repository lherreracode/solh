//! `solh-admin instalar`: instala SOLH, desde el USB en vivo, en un disco interno del equipo. Lo llama `solhd` con `sudo -n` (reglas exactas en
//! /etc/sudoers.d/solh-admin); solo funciona cuando el sistema que corre es el USB en vivo (marca `/etc/solh/usb` y raíz en el bus USB).
//!
//!   solh-admin instalar discos       JSON con los discos donde se puede instalar (nunca el USB en vivo ni uno montado)
//!   solh-admin instalar ejecutar     lee de la entrada estándar la configuración (JSON, así la contraseña no viaja en argv) y escribe líneas
//!                                     JSON de avance: {"etapa","pct","mensaje"} y al final {"fin":true,"ok":true} o {"fin":true,"ok":false,"error"}
//!
//! Qué hace: GPT nueva (EFI FAT32 de 512 MiB + raíz ext4 con el resto), copia el sistema en vivo con rsync, copia el cargador (shim + GRUB firmado)
//! de la partición EFI del USB con un grub.cfg nuevo, y deja el sistema instalado listo: sin el modo USB, sin pantalla de acceso (arranca directo
//! al escritorio), con el nombre de equipo, usuario, zona horaria, teclado y contraseña elegidos. El disco instalado no va cifrado. Del firmware solo se deja
//! el del hardware detectado en este equipo (ver `hardware.rs`).
use serde_json::{json, Value};
use std::fs;
use std::io::{BufReader, Read, Write};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type R<T> = Result<T, String>;

const MARCA_USB: &str = "/etc/solh/usb";
const REGLA_UDEV_USB: &str = "etc/udev/rules.d/80-solh-usb.rules";
const ESP_MIB: u64 = 512;
const MARGEN_BYTES: u64 = 2 << 30;
const TRABAJO: &str = "/run/solh-instalador";
use solh_comun::usuario;

mod discos;
pub use discos::*;
mod destino;
pub use destino::*;
/// The account of the live USB; on the disk it gets the name chosen in the installer ([`renombrar_usuario`]).
const USUARIO: &str = usuario::DE_FABRICA;

// ------------------------------------------------------------------ petición y validaciones

#[derive(Debug, Clone, PartialEq)]
pub struct Peticion {
    pub disco: String,
    pub confirmar: String,
    pub tamano: u64,
    pub equipo: String,
    pub zona: String,
    pub layout: String,
    pub variante: String,
    pub usuario: String,
    pub clave: String,
}

pub fn equipo_valido(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn zona_valida(zona: &str, base: &Path) -> bool {
    !zona.is_empty()
        && zona.len() <= 64
        && !zona.contains("..")
        && zona
            .split('/')
            .all(|c| !c.is_empty() && !c.starts_with('.'))
        && zona
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+-/".contains(&b))
        && base.join(zona).is_file()
}

pub fn id_teclado_valido(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 24
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

pub use solh_comun::clave::valida as clave_valida;

/// `sistema`: the root of the running system (the live USB), whose users and groups are the ones copied to the disk; the chosen account name must not be
/// one of them. It is checked here, before the disk is touched.
pub fn leer_peticion(v: &Value, zonas: &Path, sistema: &Path) -> R<Peticion> {
    let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let p = Peticion {
        disco: t("disco"),
        confirmar: t("confirmar"),
        tamano: v["tamano"].as_u64().unwrap_or(0),
        equipo: t("equipo"),
        zona: t("zona"),
        layout: t("layout"),
        variante: t("variante"),
        usuario: t("usuario"),
        clave: t("clave"),
    };
    let ruta_ok = p
        .disco
        .strip_prefix("/dev/")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric()));
    if !ruta_ok {
        return Err("El disco no es válido.".into());
    }
    if !equipo_valido(&p.equipo) {
        return Err(
            "El nombre del equipo no es válido (letras minúsculas, números y guiones).".into(),
        );
    }
    if !zona_valida(&p.zona, zonas) {
        return Err("La zona horaria no es válida.".into());
    }
    if !id_teclado_valido(&p.layout) || (!p.variante.is_empty() && !id_teclado_valido(&p.variante))
    {
        return Err("La distribución de teclado no es válida.".into());
    }
    if !usuario::valido(&p.usuario) {
        return Err(usuario::motivo());
    }
    if usuario::ocupado(sistema, &p.usuario) {
        return Err(format!(
            "Ya existe un usuario o grupo «{}» en el sistema: elegí otro nombre.",
            p.usuario
        ));
    }
    if !clave_valida(&p.clave) {
        return Err(solh_comun::clave::motivo());
    }
    Ok(p)
}

// ------------------------------------------------------------------ configuración que se genera

/// Número aleatorio con forma de UUID v4 (de /dev/urandom): identifica la raíz y las particiones nuevas.
pub fn uuid_v4() -> R<String> {
    let mut b = [0u8; 16];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(|e| format!("No se pudo generar un identificador: {e}"))?;
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    ))
}

/// Tabla de particiones para `sfdisk`: EFI de 512 MiB y raíz con todo lo demás.
pub fn tabla_sfdisk(partuuid_esp: &str, partuuid_raiz: &str) -> String {
    format!("label: gpt\nunit: sectors\nfirst-lba: 2048\n\nstart=2048, size={}, type=C12A7328-F81F-11D2-BA4B-00A0C93EC93B, uuid={partuuid_esp}, name=\"SOLH-EFI\"\ntype=0FC63DAF-8483-4772-8E79-3D69D8477DE4, uuid={partuuid_raiz}, name=\"SOLH-RAIZ\"\n", ESP_MIB * 2048)
}

/// grub.cfg de la raíz instalada (el mismo que arma `scripts/empaquetar-usb.sh`): kernel e initramfs por los enlaces /vmlinuz e /initrd.img.
pub fn grub_cfg_raiz(uuid: &str, partuuid: &str) -> String {
    // Arranque directo y silencioso: sin menú ni el aviso «Booting …» de GRUB (se imprime al arrancar una entrada de menú) y con `loglevel=0` el kernel no escribe
    // nada en pantalla (con `quiet` todavía muestra los errores, p. ej. los de la ACPI de la BIOS) y con `systemd.show_status=false` systemd no escribe sus líneas «[ OK ] …» ni al arrancar ni al apagar. Con Mayús pulsada al arrancar aparece el menú y el modo seguro.
    // Lo más rápido posible desde el disco: sin menú ni espera (`timeout=0` y `timeout_style=hidden`), `gfxpayload=keep` (el kernel hereda el modo de video de la
    // BIOS en vez de que GRUB lo cambie y lo vuelva a cambiar), la raíz se busca **una sola vez** (si la partición EFI ya la encontró, `$raiz` viene puesta y no se
    // recorren los discos de nuevo) y `rootfstype=ext4` (el instalador crea siempre ext4: el initramfs no prueba otros tipos).
    let silencio = "quiet splash loglevel=0 systemd.show_status=false rd.systemd.show_status=false vt.global_cursor_default=0";
    format!("# Generado por el instalador de SOLH. Cambia las opciones aquí; la partición EFI no se toca.\nset timeout=0\nset timeout_style=hidden\nset default=0\nset gfxpayload=keep\ninsmod all_video\nterminal_output console\n\
if [ -n \"$raiz\" ]; then\n    set root=$raiz\nelse\n    search --no-floppy --fs-uuid --set=root {uuid}\nfi\n\
if keystatus --shift; then\n    set timeout=-1\n    menuentry 'SOLH' {{\n        linux /vmlinuz root=PARTUUID={partuuid} rw rootfstype=ext4 rootflags=noatime rootwait {silencio} noresume systemd.gpt_auto=0\n        initrd /initrd.img\n    }}\n\
    # El initramfs completo (el que sirve en cualquier equipo) lo guarda el servicio de la primera vez junto con el kernel con el que se hizo; con él, el modo seguro no depende del rápido.\n\
    if [ -f /boot/solh-completo/initrd.img ]; then\n        menuentry 'SOLH (initramfs completo)' {{\n            linux /boot/solh-completo/vmlinuz root=PARTUUID={partuuid} rw rootfstype=ext4 rootflags=noatime rootwait {silencio} noresume systemd.gpt_auto=0\n            initrd /boot/solh-completo/initrd.img\n        }}\n\
        menuentry 'SOLH (modo seguro, sin splash)' {{\n            linux /boot/solh-completo/vmlinuz root=PARTUUID={partuuid} rw rootflags=noatime rootwait noresume systemd.gpt_auto=0 nomodeset\n            initrd /boot/solh-completo/initrd.img\n        }}\n\
    else\n        menuentry 'SOLH (modo seguro, sin splash)' {{\n            linux /vmlinuz root=PARTUUID={partuuid} rw rootflags=noatime rootwait noresume systemd.gpt_auto=0 nomodeset\n            initrd /initrd.img\n        }}\n    fi\n\
else\n    linux /vmlinuz root=PARTUUID={partuuid} rw rootfstype=ext4 rootflags=noatime rootwait {silencio} noresume systemd.gpt_auto=0\n    initrd /initrd.img\n    boot\nfi\n")
}

/// grub.cfg de la partición EFI: encuentra la raíz por UUID y sigue con su grub.cfg.
pub fn grub_cfg_esp(uuid: &str) -> String {
    // Sin espera ni menú: la raíz se busca una vez y se salta a su configuración (que recibe `$raiz` —se exporta: `configfile` solo hereda las variables exportadas— y no vuelve a buscar).
    format!("set timeout=0\nset timeout_style=hidden\nset default=0\nif search --no-floppy --fs-uuid --set=raiz {uuid}; then\n    set root=$raiz\n    set prefix=($raiz)/boot/grub\n    export raiz\n    configfile ($raiz)/boot/grub/grub.cfg\nfi\n")
}

/// Porcentaje que muestra `rsync --info=progress2` en una línea («1,234,567  45%  12.3MB/s  0:00:10 …»).
pub fn porcentaje_de_rsync(linea: &str) -> Option<u8> {
    linea
        .split_whitespace()
        .find_map(|t| t.strip_suffix('%'))
        .and_then(|n| n.parse::<u8>().ok())
        .filter(|n| *n <= 100)
}

// ------------------------------------------------------------------ ejecución (necesita root y discos reales)

fn emitir(etapa: &str, pct: u8, mensaje: &str) {
    println!(
        "{}",
        json!({ "etapa": etapa, "pct": pct, "mensaje": mensaje })
    );
    let _ = std::io::stdout().flush();
}

/// Las órdenes del sistema que usa el instalador. En producción las ejecuta `Real`; una prueba pone las suyas y comprueba
/// los pasos y su orden sin tocar un disco. Quedan fuera `rsync` (se lee su avance mientras corre) y el `umount` de `Montajes`
/// (se ejecuta al soltarse, sin acceso a esto).
trait Sistema {
    /// Ejecuta y devuelve la salida estándar; si falla, un error legible con lo que dijo el programa.
    fn orden(&mut self, prog: &str, args: &[&str]) -> R<String>;
    /// Como `orden`, pero con `entrada` en la entrada estándar (la tabla de particiones, la contraseña).
    fn orden_con_entrada(&mut self, prog: &str, args: &[&str], entrada: &str) -> R<()>;
    /// Ejecuta sin mirar su salida y dice si terminó bien (los pasos que no son imprescindibles).
    fn termina_bien(&mut self, prog: &str, args: &[&str]) -> bool;
}

/// Ejecuta las órdenes de verdad.
struct Real;

impl Sistema for Real {
    fn orden(&mut self, prog: &str, args: &[&str]) -> R<String> {
        let o = Command::new(prog)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|x| format!("No se pudo ejecutar {prog}: {x}"))?;
        if o.status.success() {
            Ok(String::from_utf8_lossy(&o.stdout).into_owned())
        } else {
            Err(format!(
                "{prog} falló: {}",
                String::from_utf8_lossy(&o.stderr).trim()
            ))
        }
    }

    fn orden_con_entrada(&mut self, prog: &str, args: &[&str], entrada: &str) -> R<()> {
        let mut hijo = Command::new(prog)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|x| format!("No se pudo ejecutar {prog}: {x}"))?;
        hijo.stdin
            .take()
            .unwrap()
            .write_all(entrada.as_bytes())
            .map_err(e)?;
        let r = hijo.wait_with_output().map_err(e)?;
        if r.status.success() {
            Ok(())
        } else {
            Err(format!(
                "{prog} falló: {}",
                String::from_utf8_lossy(&r.stderr).trim()
            ))
        }
    }

    fn termina_bien(&mut self, prog: &str, args: &[&str]) -> bool {
        Command::new(prog)
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

fn particion(disco: &str, n: u8) -> String {
    // nvme0n1 → nvme0n1p1; sda → sda1
    if disco.chars().last().is_some_and(|c| c.is_ascii_digit()) {
        format!("{disco}p{n}")
    } else {
        format!("{disco}{n}")
    }
}

fn crear_particiones(s: &mut dyn Sistema, disco: &str, tabla: &str) -> R<()> {
    s.orden_con_entrada("sfdisk", &["--quiet", "--wipe", "always", disco], tabla)
}

struct Montajes(Vec<PathBuf>);
impl Drop for Montajes {
    fn drop(&mut self) {
        for m in self.0.iter().rev() {
            let _ = Command::new("umount").arg(m).status();
        }
    }
}

fn montar(
    s: &mut dyn Sistema,
    tipo: &str,
    dispositivo: &str,
    destino: &Path,
    solo_lectura: bool,
    m: &mut Montajes,
) -> R<()> {
    fs::create_dir_all(destino).map_err(e)?;
    let opciones = if solo_lectura { "ro" } else { "rw" };
    s.orden(
        "mount",
        &[
            "-t",
            tipo,
            "-o",
            opciones,
            dispositivo,
            &destino.display().to_string(),
        ],
    )?;
    m.0.push(destino.to_path_buf());
    Ok(())
}

/// What the copy of the live system leaves behind. The `Singleton*` files are the lock of the running desktop profile: it names the live computer,
/// and CEF does not start the desktop on the installed one (with another host name) while it is there.
const EXCLUIR: &[&str] = &[
    "/proc/*",
    "/sys/*",
    "/dev/*",
    "/run/*",
    "/tmp/*",
    "/var/tmp/*",
    "/mnt/*",
    "/media/*",
    "/lost+found",
    "/var/log/journal/*",
    "/var/cache/apt/archives/*",
    "/home/*/.cache/*",
    "/var/lib/solh-instalador/*",
    "/home/*/.local/share/solh/Singleton*",
];

/// Copia el sistema en vivo a `destino` con rsync, informando el avance entre `desde` y `hasta` por ciento.
fn copiar_sistema(destino: &Path, desde: u8, hasta: u8) -> R<()> {
    let mut args: Vec<String> = vec![
        "-aAXH".into(),
        "--numeric-ids".into(),
        "-x".into(),
        "--info=progress2".into(),
        "--no-inc-recursive".into(),
    ];
    for x in EXCLUIR {
        args.push(format!("--exclude={x}"));
    }
    args.push("/".into());
    args.push(format!("{}/", destino.display()));
    let mut orden = Command::new("rsync");
    orden.args(&args);
    correr_con_avance(orden, |p| {
        emitir(
            "copiando",
            desde + ((hasta - desde) as u16 * p as u16 / 100) as u8,
            &format!("Copiando el sistema… {p} %"),
        );
    })
}

/// Corre `rsync` y avisa cada porcentaje nuevo que escribe.
fn correr_con_avance(mut orden: Command, mut avance: impl FnMut(u8)) -> R<()> {
    let mut hijo = orden
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|x| format!("No se pudo ejecutar rsync: {x}"))?;
    // Los avisos se leen a la par: si nadie vacía esa tubería, rsync se frena al llenarla y la copia no termina.
    let mut errores = hijo.stderr.take().unwrap();
    let avisos = std::thread::spawn(move || {
        let mut todo = Vec::new();
        let _ = errores.read_to_end(&mut todo);
        todo
    });
    // rsync separa el avance con retornos de carro, no con saltos de línea.
    let mut salida = hijo.stdout.take().unwrap();
    let (mut buf, mut linea, mut ultimo) = ([0u8; 4096], Vec::<u8>::new(), 0u8);
    loop {
        let n = salida.read(&mut buf).map_err(e)?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            if b == b'\r' || b == b'\n' {
                if let Some(p) = porcentaje_de_rsync(&String::from_utf8_lossy(&linea)) {
                    if p != ultimo {
                        ultimo = p;
                        avance(p);
                    }
                }
                linea.clear();
            } else {
                linea.push(b);
            }
        }
    }
    let estado = hijo.wait().map_err(e)?;
    let avisos = avisos.join().unwrap_or_default();
    // 24 = algunos archivos desaparecieron mientras se copiaban (normal en un sistema en marcha).
    match estado.code() {
        Some(0) | Some(24) => Ok(()),
        _ => Err(format!(
            "rsync falló: {}",
            String::from_utf8_lossy(&avisos).trim()
        )),
    }
}

/// Solo la variante con Secure Boot (shim + GRUB firmado) tiene su configuración en un archivo que se puede reescribir.
fn comprobar_cargador(esp_origen: &Path) -> R<()> {
    if !esp_origen.join("EFI/BOOT/BOOTX64.EFI").is_file() || !esp_origen.join("EFI/debian").is_dir()
    {
        return Err("La partición EFI del USB no tiene el cargador con Secure Boot (EFI/debian): esta imagen no se puede instalar.".into());
    }
    Ok(())
}

fn copiar_cargador(esp_origen: &Path, esp_destino: &Path, uuid_raiz: &str) -> R<()> {
    comprobar_cargador(esp_origen)?;
    for d in ["EFI/BOOT", "EFI/debian"] {
        fs::create_dir_all(esp_destino.join(d)).map_err(e)?;
        for f in fs::read_dir(esp_origen.join(d)).map_err(e)?.flatten() {
            if f.file_type().map_err(e)?.is_file() {
                fs::copy(f.path(), esp_destino.join(d).join(f.file_name())).map_err(e)?;
            }
        }
    }
    fs::write(
        esp_destino.join("EFI/debian/grub.cfg"),
        grub_cfg_esp(uuid_raiz),
    )
    .map_err(e)
}

fn fijar_clave(s: &mut dyn Sistema, destino: &Path, usuario: &str, clave: &str) -> R<()> {
    s.orden_con_entrada(
        "chpasswd",
        &["-R", &destino.display().to_string()],
        &format!("{usuario}:{clave}\n"),
    )
}

/// Comprueba el pedido antes de tocar nada: que se arrancó del USB en vivo, que el disco elegido esté disponible y que la
/// confirmación y el tamaño coincidan. Devuelve el `lsblk`, el disco del USB en vivo y el disco elegido.
fn validar_pedido(s: &mut dyn Sistema, p: &Peticion) -> R<(Value, String, Disco)> {
    let lsb = lsblk(s)?;
    let vivo = disco_de_la_raiz(&lsb).ok_or("No se pudo saber de qué disco arrancó el sistema.")?;
    if !es_vivo(
        Path::new(MARCA_USB).exists(),
        bus_del_disco(&lsb, &vivo).as_deref(),
    ) {
        return Err("Solo se puede instalar desde el USB en vivo de SOLH.".into());
    }
    let minimo = tamano_minimo()?;
    let nombre = p.disco.trim_start_matches("/dev/");
    let disco = candidatos(&lsb, &vivo, minimo).into_iter().find(|d| d.ruta == p.disco)
        .ok_or("Ese disco no está disponible: es el del USB en vivo, tiene algo montado, es de solo lectura o es muy chico.")?;
    if p.confirmar != nombre {
        return Err("La confirmación no coincide con el nombre del disco.".into());
    }
    if p.tamano != disco.tamano {
        return Err("El tamaño del disco cambió desde que lo elegiste: vuelve a elegirlo.".into());
    }

    Ok((lsb, vivo, disco))
}

/// Parte el disco y espera a que aparezcan las dos particiones nuevas. Desde `wipefs` el disco ya no se puede recuperar.
fn particionar(s: &mut dyn Sistema, disco: &str, tabla: &str, esp: &str, raiz: &str) -> R<()> {
    // `wipefs` borra las firmas viejas: si falla, hay que abortar antes de `sfdisk`, no seguir con un disco a medio limpiar.
    s.orden("wipefs", &["-a", disco])
        .map_err(|m| format!("No se pudo limpiar el disco antes de particionar: {m}"))?;
    contexto("crear las particiones", crear_particiones(s, disco, tabla))?;
    let _ = s.orden("udevadm", &["settle", "--timeout=15"]);
    for _ in 0..30 {
        if Path::new(esp).exists() && Path::new(raiz).exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    if !Path::new(esp).exists() || !Path::new(raiz).exists() {
        return Err(contexto_err(
            "crear las particiones",
            "no aparecieron las particiones nuevas".into(),
        ));
    }

    Ok(())
}

/// Formatea la partición EFI (FAT32) y la raíz (ext4, con el UUID que ya usa el cargador).
fn formatear(s: &mut dyn Sistema, esp: &str, raiz: &str, uuid_raiz: &str) -> R<()> {
    contexto(
        "formatear la partición EFI",
        s.orden("mkfs.vfat", &["-F", "32", "-n", "SOLH-EFI", esp]),
    )?;
    contexto(
        "formatear la partición raíz",
        s.orden(
            "mke2fs",
            &[
                "-q",
                "-t",
                "ext4",
                "-L",
                "solh-raiz",
                "-U",
                uuid_raiz,
                "-m",
                "1",
                "-E",
                "lazy_itable_init=0",
                raiz,
            ],
        ),
    )?;
    Ok(())
}

/// Quita del sistema instalado el firmware de hardware que este equipo no tiene; si no se puede detectar, lo deja todo.
fn podar_firmware(destino: &Path) {
    match crate::hardware::podar_segun_hardware(destino) {
        Ok((n, bytes)) => emitir("hardware", 83, &format!("Se quitaron {n} archivos de firmware de hardware que este equipo no tiene ({} MB).", bytes >> 20)),
        Err(m) => emitir("hardware", 83, &format!("No se quitó firmware ({m}); se instala completo.")),
    }
}

/// Ajusta el sistema ya copiado: equipo, usuario, zona y teclado; la configuración del cargador y la contraseña.
fn configurar_destino(
    s: &mut dyn Sistema,
    p: &Peticion,
    destino: &Path,
    uuid_raiz: &str,
    pu_raiz: &str,
) -> R<()> {
    contexto(
        "configurar el sistema instalado",
        ajustar_destino(
            destino,
            &Ajustes {
                equipo: &p.equipo,
                usuario: &p.usuario,
                zona: &p.zona,
                layout: &p.layout,
                variante: &p.variante,
            },
        ),
    )?;
    contexto(
        "preparar el cargador",
        fs::create_dir_all(destino.join("boot/grub")).map_err(e),
    )?;
    contexto(
        "escribir la configuración del cargador",
        fs::write(
            destino.join("boot/grub/grub.cfg"),
            grub_cfg_raiz(uuid_raiz, pu_raiz),
        )
        .map_err(e),
    )?;
    contexto(
        "fijar la contraseña",
        fijar_clave(s, destino, &p.usuario, &p.clave),
    )?;

    Ok(())
}

/// Registra SOLH en la NVRAM del equipo y quita la espera del menú de arranque. Ninguno de los dos pasos es imprescindible.
fn registrar_en_firmware(s: &mut dyn Sistema, disco: &str) {
    // Entrada de arranque en la NVRAM del equipo, para que arranque del disco aunque el USB siga puesto (si efibootmgr está; no es imprescindible).
    let entrada = [
        "-c",
        "-d",
        disco,
        "-p",
        "1",
        "-L",
        "SOLH",
        "-l",
        "\\EFI\\BOOT\\BOOTX64.EFI",
    ];
    if !s.termina_bien("efibootmgr", &entrada) {
        emitir("cargador", 92, "No se pudo agregar la entrada de arranque del firmware; si el equipo no arranca solo, elegí el disco desde el menú de arranque.");
    }
    // Sin espera en el administrador de arranque del firmware (`BootTimeout=0`): arranca la entrada de SOLH de inmediato. Se sigue pudiendo elegir otro disco con la tecla del menú de arranque del equipo.
    let _ = s.termina_bien("efibootmgr", &["-t", "0"]);
}

/// Borra las carpetas de trabajo ya desmontadas. Solo `remove_dir`: si un `umount` falló, en la carpeta sigue el disco montado y un
/// borrado recursivo se llevaría el sistema recién copiado.
fn limpiar(trabajo: &Path) {
    for carpeta in ["raiz", "esp", "esp-usb"] {
        let _ = fs::remove_dir(trabajo.join(carpeta));
    }
    let _ = fs::remove_dir(trabajo);
}

fn instalar(s: &mut dyn Sistema, p: &Peticion) -> R<()> {
    let (lsb, vivo, disco) = validar_pedido(s, p)?;

    let (uuid_raiz, pu_esp, pu_raiz) = (uuid_v4()?, uuid_v4()?, uuid_v4()?);
    let (esp, raiz) = (particion(&disco.ruta, 1), particion(&disco.ruta, 2));
    let trabajo = Path::new(TRABAJO);
    let mut montajes = Montajes(Vec::new());

    // Antes de tocar el disco: la partición EFI del USB (la del disco de arranque) y su cargador deben estar. Si algo falla aquí, no se borró nada.
    emitir("preparando", 2, "Comprobando el USB…");
    let esp_vivo =
        esp_del_disco(&lsb, &vivo).ok_or("No se encontró la partición EFI del USB (SOLH-EFI).")?;
    let origen = trabajo.join("esp-usb");
    montar(s, "vfat", &esp_vivo, &origen, true, &mut montajes)?;
    comprobar_cargador(&origen)?;

    emitir("particionando", 3, "Creando las particiones…");
    particionar(
        s,
        &disco.ruta,
        &tabla_sfdisk(&pu_esp, &pu_raiz),
        &esp,
        &raiz,
    )?;

    emitir("formateando", 8, "Formateando…");
    formatear(s, &esp, &raiz, &uuid_raiz)?;
    let destino = trabajo.join("raiz");
    contexto(
        "montar la raíz nueva",
        montar(s, "ext4", &raiz, &destino, false, &mut montajes),
    )?;

    emitir("copiando", 12, "Copiando el sistema…");
    contexto("copiar el sistema", copiar_sistema(&destino, 12, 80))?;

    // Solo el firmware del hardware de este equipo (si no se puede detectar, se deja todo: más pesado pero seguro).
    emitir("hardware", 81, "Detectando el hardware de este equipo…");
    podar_firmware(&destino);
    emitir("configurando", 85, "Configurando el sistema instalado…");
    configurar_destino(s, p, &destino, &uuid_raiz, &pu_raiz)?;

    emitir("cargador", 90, "Instalando el cargador de arranque…");
    let esp_nuevo = trabajo.join("esp");
    contexto(
        "montar la partición EFI nueva",
        montar(s, "vfat", &esp, &esp_nuevo, false, &mut montajes),
    )?;
    contexto(
        "copiar el cargador",
        copiar_cargador(&origen, &esp_nuevo, &uuid_raiz),
    )?;
    registrar_en_firmware(s, &disco.ruta);

    emitir("terminando", 95, "Guardando todo en el disco…");
    let _ = s.orden("sync", &[]);
    drop(montajes);
    limpiar(trabajo);
    emitir("terminando", 100, "Listo.");
    Ok(())
}

fn fin(r: R<()>) -> i32 {
    match r {
        Ok(()) => {
            println!("{}", json!({ "fin": true, "ok": true }));
            0
        }
        Err(m) => {
            println!("{}", json!({ "fin": true, "ok": false, "error": m }));
            1
        }
    }
}

pub fn ejecutar_cli(args: &[String]) -> i32 {
    // modprobe, modinfo, sfdisk, mkfs… viven en sbin, que no siempre está en el PATH heredado.
    std::env::set_var(
        "PATH",
        "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
    );
    // Solo lectura y sin permisos especiales: muestra qué firmware se quitaría de /usr/lib/firmware con el hardware de este equipo.
    if args.first().map(String::as_str) == Some("hardware") {
        return match crate::hardware::simular(Path::new("/")) {
            Ok(s) => {
                print!("{s}");
                0
            }
            Err(m) => {
                eprintln!("{m}");
                1
            }
        };
    }
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("solh-admin instalar necesita permisos de administrador.");
        return 2;
    }
    match args.first().map(String::as_str) {
        Some("discos") => {
            let r = lsblk(&mut Real).and_then(|l| {
                let vivo = disco_de_la_raiz(&l)
                    .ok_or("No se pudo saber de qué disco arrancó el sistema.")?;
                let es = es_vivo(
                    Path::new(MARCA_USB).exists(),
                    bus_del_disco(&l, &vivo).as_deref(),
                );
                let discos: Vec<Value> = if es {
                    candidatos(&l, &vivo, tamano_minimo()?)
                        .iter()
                        .map(Disco::json)
                        .collect()
                } else {
                    Vec::new()
                };
                Ok(json!({ "vivo": es, "discos": discos, "minimo": tamano_minimo().unwrap_or(0) }))
            });
            match r {
                Ok(v) => {
                    println!("{v}");
                    0
                }
                Err(m) => {
                    eprintln!("{m}");
                    1
                }
            }
        }
        Some("ejecutar") => {
            let mut t = String::new();
            let _ = BufReader::new(std::io::stdin().take(64 << 10)).read_to_string(&mut t);
            let r = serde_json::from_str::<Value>(&t)
                .map_err(|_| "Petición no válida.".to_string())
                .and_then(|v| leer_peticion(&v, Path::new("/usr/share/zoneinfo"), Path::new("/")))
                .and_then(|p| instalar(&mut Real, &p));
            fin(r)
        }
        _ => {
            eprintln!("Uso: solh-admin instalar discos | ejecutar");
            2
        }
    }
}

#[cfg(test)]
mod pruebas_de_limpieza {
    use super::*;

    #[test]
    fn limpiar_no_borra_lo_que_quedo_montado() {
        let trabajo = std::env::temp_dir().join(format!("solh-limpiar-{}", std::process::id()));
        // Como si `umount` de «raiz» hubiera fallado: en la carpeta sigue el sistema recién copiado.
        let copiado = trabajo.join("raiz/etc/fstab");
        fs::create_dir_all(copiado.parent().unwrap()).unwrap();
        fs::create_dir_all(trabajo.join("esp")).unwrap();
        fs::write(&copiado, "sistema nuevo").unwrap();
        limpiar(&trabajo);
        let quedo = copiado.exists();
        let vacia_borrada = !trabajo.join("esp").exists();
        let _ = fs::remove_dir_all(&trabajo);
        assert!(quedo, "se borró el sistema copiado al disco");
        assert!(vacia_borrada);
    }
}

#[cfg(test)]
mod pruebas_de_copia {
    use super::*;

    #[test]
    fn muchos_avisos_por_stderr_no_traban_la_copia() {
        let (avisar, fin) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut orden = Command::new("sh");
            // 300 KiB de avisos (la tubería guarda 64) antes de escribir el avance.
            orden.args(["-c", "head -c 300000 /dev/zero >&2; echo ' 50%'; exit 0"]);
            let mut vistos = Vec::new();
            let r = correr_con_avance(orden, |p| vistos.push(p));
            let _ = avisar.send((r, vistos));
        });
        let (r, vistos) = fin
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("la copia se trabó");
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(vistos, [50]);
    }
}
