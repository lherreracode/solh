//! Drivers que el equipo necesita y la imagen no puede traer: hoy, **NVIDIA propietario**. nouveau (el libre) no inicia algunas placas modernas (p. ej. una RTX 3070:
//! «nvc0_screen_create failed» y luego «ZINK: vkCreateInstance failed»); el visor ya dibuja por software para que el escritorio aparezca igual, pero sin driver la placa no se usa.
//!
//! Cómo funciona: el instalador deja `solh-drivers.service` y la marca `PENDIENTE`. En el primer arranque desde el disco, con red, `solh-admin drivers` (como root):
//!   1. Detecta placas de video NVIDIA en el bus PCI (`/sys/bus/pci/devices`). Si no hay, borra la marca y termina: **no instala nada que el equipo no use**.
//!   2. Comprueba que haya internet (`apt-get update`). Si no, conserva la marca y reintenta en el próximo arranque (hasta `MAX_INTENTOS`).
//!   3. Habilita el componente `non-free` de Debian (el driver propietario no está en `main` ni en `non-free-firmware`), instala `nvidia-driver`, su GBM (`libnvidia-egl-gbm1` y `libnvidia-allocator1`, siempre), su ICD de Vulkan (`nvidia-vulkan-icd`) y los encabezados del kernel
//!      (se compila con DKMS) y **comprueba** que el módulo quedó compilado para el kernel en marcha.
//!   4. Si algo falla, **vuelve atrás**: desinstala el driver y restaura `sources.list`, así el equipo queda como estaba (con nouveau).
//!
//! El driver se activa en el siguiente reinicio; el registro está en `/var/log/solh-drivers.log`.
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

pub const PENDIENTE: &str = "/var/lib/solh/drivers-pendiente";
pub const INTENTOS: &str = "/var/lib/solh/drivers-intentos";
pub const REGISTRO: &str = "/var/log/solh-drivers.log";
pub const UNIDAD: &str = "etc/systemd/system/solh-drivers.service";
pub const MAX_INTENTOS: u32 = 5;
const SOURCES: &str = "/etc/apt/sources.list";
/// Opción del módulo `nvidia-drm` que se instala con el driver: sin `modeset=1` labwc (wlroots) no puede usarlo. Es lo mismo que
/// poner `nvidia-drm.modeset=1` en la línea del kernel, pero no depende del cargador de arranque.
pub const CONF_MODPROBE_NVIDIA: &str = "options nvidia-drm modeset=1\n";

const COPIA_SOURCES: &str = "/var/lib/solh/sources.list.antes-de-drivers";

/// La unidad de systemd: una vez, con red, sin retrasar el arranque (después de `multi-user.target`), con la prioridad más baja.
pub fn contenido_unidad() -> String {
    format!("[Unit]\nDescription=SOLH: instalar los drivers que este equipo necesita (una sola vez)\nConditionPathExists={PENDIENTE}\nWants=network-online.target\nAfter=multi-user.target network-online.target\n\n[Service]\nType=oneshot\nTimeoutStartSec=3600\nNice=19\nIOSchedulingClass=idle\nExecStart=/usr/local/sbin/solh-admin drivers\n\n[Install]\nWantedBy=multi-user.target\n")
}

/// Placas de video NVIDIA como «10de:2484» (vendor:device), leídas de un sysfs. Solo dispositivos de clase 0x03xxxx (video): una tarjeta de sonido HDMI de NVIDIA no cuenta.
pub fn nvidia_en(sysfs: &Path) -> Vec<String> {
    let mut v = Vec::new();
    let Ok(d) = fs::read_dir(sysfs.join("bus/pci/devices")) else {
        return v;
    };
    for e in d.flatten() {
        let leer = |n: &str| {
            fs::read_to_string(e.path().join(n))
                .unwrap_or_default()
                .trim()
                .to_lowercase()
        };
        if leer("vendor") == "0x10de" && leer("class").starts_with("0x03") {
            v.push(format!("10de:{}", leer("device").trim_start_matches("0x")));
        }
    }
    v.sort();
    v
}

/// `sources.list` con el componente `non-free` agregado a las líneas `deb` que no lo tienen. `None` si no hace falta cambiar nada. Respeta comentarios y líneas ajenas.
#[cfg(test)]
pub fn con_non_free(sources: &str) -> Option<String> {
    con_componente(sources, "non-free")
}

/// Agrega varios componentes de una vez; `None` si ya estaban todos.
pub fn con_componentes(sources: &str, componentes: &[&str]) -> Option<String> {
    let mut actual = sources.to_string();
    let mut cambio = false;
    for c in componentes {
        if let Some(n) = con_componente(&actual, c) {
            actual = n;
            cambio = true;
        }
    }
    cambio.then_some(actual)
}

/// Igual que `con_non_free` para cualquier componente de apt (`non-free-firmware`, `non-free`).
pub fn con_componente(sources: &str, componente: &str) -> Option<String> {
    let mut cambio = false;
    let salida: Vec<String> = sources
        .lines()
        .map(|l| {
            let t = l.trim_start();
            if t.starts_with("deb ")
                && !t.split_whitespace().any(|p| p == componente)
                && t.split_whitespace()
                    .any(|p| p == "main" || p == "non-free-firmware")
            {
                cambio = true;
                format!("{} {componente}", l.trim_end())
            } else {
                l.to_string()
            }
        })
        .collect();
    cambio.then(|| salida.join("\n") + "\n")
}

/// ¿`dkms status` dice que el módulo de NVIDIA quedó instalado para este kernel? En Debian el módulo se llama **`nvidia-current`**
/// («nvidia-current/550.163.01, 6.12.118+deb13-amd64, x86_64: installed»); antes solo se aceptaba «nvidia/…» y un driver bien compilado se daba por fallido y se desinstalaba.
pub fn dkms_instalado(salida: &str, kernel: &str) -> bool {
    salida.lines().any(|l| {
        let modulo = l.trim_start().split('/').next().unwrap_or("");
        (modulo == "nvidia" || modulo == "nvidia-current")
            && l.contains(&format!(", {kernel},"))
            && l.trim_end().ends_with(": installed")
    })
}

/// `dkms` vive en /usr/sbin, que no siempre está en el PATH: sin esto la comprobación veía una salida vacía y también daba el driver por fallido.
fn estado_dkms(s: &mut dyn Sistema) -> String {
    let ruta = if Path::new("/usr/sbin/dkms").is_file() {
        "/usr/sbin/dkms"
    } else {
        "dkms"
    };
    s.salida(ruta, &["status"])
}

/// ¿El error de apt es por otra instalación en curso (cerrojo de apt/dpkg)? apt corre con `LC_ALL=C`, así que los mensajes salen en inglés.
pub fn es_cerrojo(m: &str) -> bool {
    m.contains("Could not get lock") || m.contains("Unable to acquire")
}

/// ¿El error de apt es porque los repositorios no se pudieron leer (sin red o red a medias)? `apt-get update` sin red termina con éxito y solo avisa,
/// y después `install` dice «Unable to locate package»: no es un fallo del driver y hay que reintentar, no rendirse.
pub fn es_sin_repositorios(m: &str) -> bool {
    [
        "Unable to locate package",
        "has no installation candidate",
        "Failed to fetch",
        "Temporary failure resolving",
        "Some index files failed to download",
    ]
    .iter()
    .any(|t| m.contains(t))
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

/// Las órdenes del sistema que usa el módulo. En producción las ejecuta `Real`; una prueba pone las suyas y comprueba los pasos
/// y su orden sin tocar apt ni dpkg.
trait Sistema {
    /// Ejecuta apt-get mostrando su salida **mientras trabaja** (el panel de Ajustes y la consola ven el avance) y devuelve el texto
    /// completo, o las últimas líneas si falló.
    fn apt(&mut self, args: &[&str]) -> Result<String, String>;
    /// La salida estándar de un programa (vacía si no se pudo ejecutar).
    fn salida(&mut self, prog: &str, args: &[&str]) -> String;
    /// Ejecuta un programa sin mirar su salida y dice si terminó bien.
    fn ejecutar(&mut self, prog: &str, args: &[&str], entorno: &[(&str, &str)]) -> bool;
}

/// Ejecuta las órdenes de verdad.
struct Real;

impl Sistema for Real {
    fn apt(&mut self, args: &[&str]) -> Result<String, String> {
        use std::io::{BufRead, BufReader};
        println!("$ apt-get {}", args.join(" "));
        let mut hijo = Command::new("apt-get")
            .args(["-o", "DPkg::Lock::Timeout=600"])
            .args(args)
            .env("DEBIAN_FRONTEND", "noninteractive")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|x| format!("apt-get: {x}"))?;
        let (so, se) = (hijo.stdout.take(), hijo.stderr.take());
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        for flujo in [
            so.map(|f| Box::new(f) as Box<dyn std::io::Read + Send>),
            se.map(|f| Box::new(f) as Box<dyn std::io::Read + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for l in BufReader::new(flujo).lines().map_while(Result::ok) {
                    if tx.send(l).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        let mut lineas = Vec::new();
        for l in rx {
            println!("{l}");
            lineas.push(l);
        }
        let ok = hijo.wait().map(|s| s.success()).unwrap_or(false);
        if ok {
            Ok(lineas.join("\n"))
        } else {
            Err(lineas
                .iter()
                .rev()
                .take(6)
                .rev()
                .cloned()
                .collect::<Vec<_>>()
                .join(" | "))
        }
    }

    fn salida(&mut self, prog: &str, args: &[&str]) -> String {
        Command::new(prog)
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    }

    fn ejecutar(&mut self, prog: &str, args: &[&str], entorno: &[(&str, &str)]) -> bool {
        Command::new(prog)
            .args(args)
            .envs(entorno.iter().copied())
            .stdin(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

fn instalado(s: &mut dyn Sistema, paquete: &str) -> bool {
    s.salida("dpkg-query", &["-W", "-f", "${Status}", paquete])
        .contains("install ok installed")
}

/// Últimas líneas del registro de compilación de DKMS (dónde dice por qué no compiló el módulo).
fn mostrar_registro_dkms() {
    for v in ["nvidia-current", "nvidia"] {
        let Ok(vs) = fs::read_dir(format!("/var/lib/dkms/{v}")) else {
            continue;
        };
        for e in vs.flatten() {
            let Ok(t) = fs::read_to_string(e.path().join("build/make.log")) else {
                continue;
            };
            registrar(&format!("Registro de DKMS ({}):", e.path().display()));
            for l in t
                .lines()
                .rev()
                .take(25)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
            {
                println!("{l}");
            }
            return;
        }
    }
}

fn terminar() {
    let _ = fs::remove_file(PENDIENTE);
    let _ = fs::remove_file(INTENTOS);
}

/// `fuentes_cambiadas`: solo se restaura la lista de repositorios si esta ejecución la modificó; si no, la copia puede ser de otra vez y pisaría cambios del usuario.
fn volver_atras(s: &mut dyn Sistema, fuentes_cambiadas: bool) {
    registrar("Se vuelve atrás: se desinstala el driver y se restaura la lista de repositorios.");
    let _ = s.apt(&[
        "purge",
        "-y",
        "nvidia-driver",
        "nvidia-kernel-dkms",
        "libnvidia-egl-gbm1",
        "libnvidia-allocator1",
        "nvidia-vulkan-icd",
    ]);
    if fuentes_cambiadas {
        restaurar_fuentes();
    }
    let _ = s.apt(&["update"]);
}

/// `solh-admin drivers`: ver el comentario del módulo.
pub fn ejecutar() -> i32 {
    ejecutar_con(&mut Real)
}

fn ejecutar_con(s: &mut dyn Sistema) -> i32 {
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("drivers necesita permisos de administrador.");
        return 2;
    }
    if !Path::new(PENDIENTE).exists() {
        return 0;
    }
    let placas = nvidia_en(Path::new("/sys"));
    if placas.is_empty() {
        registrar("No hay una placa de video NVIDIA: no hay drivers que instalar.");
        terminar();
        return 0;
    }
    // Completo = el driver y su GBM (ver `instalar_nvidia`): con el driver solo, el escritorio queda azul en equipos con dos placas.
    if solh_comun::drivers::regla("nvidia")
        .is_some_and(|r| r.paquetes.iter().all(|p| instalado(&mut *s, p)))
    {
        registrar("El driver NVIDIA ya está instalado.");
        terminar();
        return 0;
    }
    let intentos = fs::read_to_string(INTENTOS)
        .ok()
        .and_then(|t| t.trim().parse::<u32>().ok())
        .unwrap_or(0)
        + 1;
    let _ = fs::write(INTENTOS, intentos.to_string());
    registrar(&format!(
        "Placa NVIDIA detectada ({}). Intento {intentos} de {MAX_INTENTOS}.",
        placas.join(", ")
    ));

    instalar_nvidia(s, true, intentos)
}

/// Los repositorios no respondieron en medio de la instalación: no se instaló nada, así que no hay que volver atrás. En el primer arranque se conserva
/// la marca para reintentar en el siguiente (hasta `MAX_INTENTOS`).
fn sin_repositorios(primer_arranque: bool, intentos: u32) -> i32 {
    registrar("No se pudieron leer los repositorios (¿sin internet?). No se instaló nada; se reintenta en el próximo arranque.");
    if primer_arranque && intentos >= MAX_INTENTOS {
        registrar("Se agotaron los intentos: el driver se puede instalar a mano (ver el README).");
        terminar();
    }
    1
}

/// Restaura `sources` desde `copia` si el respaldo existe. Devuelve si lo logró y deja registro del fallo.
fn restaurar_fuentes_desde(copia: &Path, sources: &Path) -> bool {
    if !copia.is_file() {
        return false;
    }
    match fs::copy(copia, sources) {
        Ok(_) => {
            registrar(&format!(
                "Se restauró la lista de repositorios ({}).",
                sources.display()
            ));
            true
        }
        Err(x) => {
            registrar(&format!("No se pudo restaurar {}: {x}", sources.display()));
            false
        }
    }
}

fn restaurar_fuentes() -> bool {
    restaurar_fuentes_desde(Path::new(COPIA_SOURCES), Path::new(SOURCES))
}

/// Respalda `previo` en `copia`, escribe `nuevo` en `sources` y ejecuta `aplicar`. Si el respaldo o la escritura fallan, `sources` no
/// queda a medias; si `aplicar` falla, `sources` se restaura antes de devolver el error.
fn con_fuentes_modificadas<T>(
    previo: &str,
    nuevo: &str,
    copia: &Path,
    sources: &Path,
    aplicar: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    fs::write(copia, previo)
        .map_err(|x| format!("No se pudo respaldar {}: {x}", sources.display()))?;
    if let Err(x) = fs::write(sources, nuevo) {
        restaurar_fuentes_desde(copia, sources);
        return Err(format!("No se pudo escribir {}: {x}", sources.display()));
    }
    match aplicar() {
        Ok(v) => Ok(v),
        Err(x) => {
            restaurar_fuentes_desde(copia, sources);
            Err(x)
        }
    }
}

/// `apt-get update` + `install` con los mensajes que ya conoce el resto del módulo.
fn instalar_paquetes(s: &mut dyn Sistema, paquetes: &[&str]) -> Result<(), String> {
    s.apt(&["update"]).map_err(|m| {
        format!("Sin acceso a los repositorios ({m}). Comprobá la conexión a internet.")
    })?;
    let mut orden = vec!["install", "-y", "--no-install-recommends"];
    orden.extend(paquetes.iter().copied());
    s.apt(&orden)
        .map(|_| ())
        .map_err(|m| format!("La instalación falló: {m}"))
}

/// Instala el driver NVIDIA con vuelta atrás si algo falla (lo usan el primer arranque y el botón «Instalar» de Ajustes). `reintentos`: en el primer arranque, sin red
/// se conserva la marca y se reintenta en el siguiente; desde Ajustes solo se informa.
fn instalar_nvidia(s: &mut dyn Sistema, primer_arranque: bool, intentos: u32) -> i32 {
    registrar("Actualizando la lista de paquetes…");
    // Sin internet no se hace nada y se reintenta en el próximo arranque.
    // `--error-on=any`: sin esto, sin red `apt-get update` termina bien y el fallo aparecía recién en `install` («Unable to locate package»).
    if let Err(m) = s.apt(&["update", "--error-on=any"]) {
        registrar(&format!(
            "Sin acceso a los repositorios ({m}). Se reintenta en el próximo arranque."
        ));
        if primer_arranque && intentos >= MAX_INTENTOS {
            registrar(
                "Se agotaron los intentos: el driver se puede instalar a mano (ver el README).",
            );
            terminar();
        }
        return 1;
    }
    let previo = fs::read_to_string(SOURCES).unwrap_or_default();
    let mut fuentes_cambiadas = false;
    // `nvidia-driver` está en non-free, pero su dependencia previa `nvidia-installer-cleanup` está en contrib: hacen falta los dos componentes.
    if let Some(nuevo) = con_componentes(&previo, &["non-free", "contrib"]) {
        if let Err(m) = con_fuentes_modificadas(
            &previo,
            &nuevo,
            Path::new(COPIA_SOURCES),
            Path::new(SOURCES),
            || s.apt(&["update", "--error-on=any"]),
        ) {
            registrar(&format!("No se pudo habilitar non-free y contrib ({m})."));
            if es_sin_repositorios(&m) {
                return sin_repositorios(primer_arranque, intentos);
            }
            if primer_arranque {
                terminar();
            }
            return 1;
        }
        fuentes_cambiadas = true;
    }
    let arq = s
        .salida("dpkg", &["--print-architecture"])
        .trim()
        .to_string();
    let cabeceras = format!("linux-headers-{arq}");
    // Un intento anterior fallido deja dpkg a medias: se termina primero.
    let _ = s.ejecutar(
        "dpkg",
        &["--configure", "-a"],
        &[("DEBIAN_FRONTEND", "noninteractive")],
    );
    registrar("Instalando nvidia-driver (se compila con DKMS: puede tardar varios minutos)…");
    // Sin --install-recommends no llega el compilador: DKMS necesita gcc y make para construir el módulo.
    // Tampoco llega el GBM de NVIDIA (son «Recommends»): sin `libnvidia-allocator1` (`gbm/nvidia-drm_gbm.so`) y `libnvidia-egl-gbm1`, Mesa atiende el GBM de la
    // NVIDIA con kms_swrast, que pide búferes «dumb» a un nodo de render y el kernel lo rechaza («DRM_IOCTL_MODE_CREATE_DUMB failed: Permiso denegado»,
    // «Failed to create GBM buffer»): WebKit no dibuja y el escritorio queda en el azul del arranque. El ICD de Vulkan también es «Recommends»: sin
    // `nvidia-vulkan-icd`, Vulkan solo ve la integrada y llvmpipe (IA LH y cualquier programa Vulkan no encuentran la placa). Si el driver ya estaba, apt solo agrega lo que falta.
    if let Err(m) = s.apt(&[
        "install",
        "-y",
        "--no-install-recommends",
        "nvidia-driver",
        "libnvidia-egl-gbm1",
        "libnvidia-allocator1",
        "nvidia-vulkan-icd",
        &cabeceras,
        "dkms",
        "build-essential",
    ]) {
        registrar(&format!("La instalación falló ({m})."));
        if es_cerrojo(&m) {
            registrar("Hay otra instalación en curso (apt/dpkg). No se toca nada: esperá a que termine y volvé a intentarlo.");
            if fuentes_cambiadas {
                restaurar_fuentes();
            }
            return 1;
        }
        if es_sin_repositorios(&m) {
            if fuentes_cambiadas {
                restaurar_fuentes();
            }
            return sin_repositorios(primer_arranque, intentos);
        }
        mostrar_registro_dkms();
        volver_atras(s, fuentes_cambiadas);
        if primer_arranque {
            terminar();
        }
        return 1;
    }
    let kernel = s.salida("uname", &["-r"]).trim().to_string();
    if !dkms_instalado(&estado_dkms(s), &kernel) {
        registrar(&format!(
            "El módulo de NVIDIA no quedó compilado para el kernel {kernel}."
        ));
        mostrar_registro_dkms();
        volver_atras(s, fuentes_cambiadas);
        if primer_arranque {
            terminar();
        }
        return 1;
    }
    // nvidia-drm con modeset: la placa crea sus conectores en /sys/class/drm y puede dibujar para las salidas de otra placa (monitores en la placa madre y en la NVIDIA
    // a la vez, «PRIME inverso»). Sin esto el escritorio con dos monitores en placas distintas queda a medias, y wlroots no puede usar la placa.
    match fs::write("/etc/modprobe.d/solh-nvidia.conf", CONF_MODPROBE_NVIDIA) {
        Ok(()) => registrar("Se activó nvidia-drm modeset=1 (varios monitores y placas)."),
        Err(x) => registrar(&format!(
            "No se pudo escribir /etc/modprobe.d/solh-nvidia.conf: {x}"
        )),
    }
    registrar("Driver NVIDIA instalado y compilado. Se activa al reiniciar.");
    if primer_arranque {
        terminar();
    }
    0
}

/// `solh-admin driver-instalar ID`: lo llama `solhd` (con sudo) desde Ajustes → Drivers. Solo instala un driver de la tabla compartida (`solh_comun::drivers`) y solo si
/// este equipo de verdad lo necesita; `solhd` no elige paquetes.
pub fn instalar_id(args: &[String]) -> i32 {
    instalar_id_con(&mut Real, args)
}

fn instalar_id_con(s: &mut dyn Sistema, args: &[String]) -> i32 {
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::geteuid() } != 0 {
        eprintln!("driver-instalar necesita permisos de administrador.");
        return 2;
    }
    let Some(id) = args.first() else {
        eprintln!("Uso: solh-admin driver-instalar ID");
        return 2;
    };
    let Some(regla) = solh_comun::drivers::regla(id) else {
        eprintln!("Ese driver no existe.");
        return 2;
    };
    let pci = solh_comun::drivers::dispositivos_pci(Path::new("/sys"));
    let usb = solh_comun::drivers::dispositivos_usb(Path::new("/sys"));
    let cpu = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    if !solh_comun::drivers::necesarios(&pci, &usb, &cpu)
        .iter()
        .any(|(r, _)| r.id == regla.id)
    {
        eprintln!("Este equipo no necesita {}.", regla.nombre);
        return 3;
    }
    if regla.paquetes.iter().all(|p| instalado(&mut *s, p)) {
        println!("{} ya está instalado.", regla.nombre);
        return 0;
    }
    if regla.id == "nvidia" {
        return instalar_nvidia(s, false, 0);
    }
    println!("Instalando {}…", regla.nombre);
    let previo = fs::read_to_string(SOURCES).unwrap_or_default();
    let resultado = match con_componente(&previo, regla.componente) {
        Some(nuevo) => con_fuentes_modificadas(
            &previo,
            &nuevo,
            Path::new(COPIA_SOURCES),
            Path::new(SOURCES),
            || instalar_paquetes(s, regla.paquetes),
        ),
        None => instalar_paquetes(s, regla.paquetes),
    };
    match resultado {
        Ok(()) if !regla.reinicio => {
            // CUPS ya quedó en marcha (lo arranca el paquete). ipp-usb lo arranca udev al enchufar la impresora; como ya estaba enchufada, se lo arranca a mano
            // para que una impresora IPP por USB aparezca sin desenchufarla.
            if regla.id == "impresion" {
                let _ = s.ejecutar(
                    "systemctl",
                    &["--no-block", "start", "ipp-usb.service"],
                    &[],
                );
            }
            println!("{} instalado.", regla.nombre);
            0
        }
        Ok(()) => {
            println!("{} instalado. Reiniciá para usarlo.", regla.nombre);
            0
        }
        Err(m) => {
            eprintln!("{m}");
            1
        }
    }
}

