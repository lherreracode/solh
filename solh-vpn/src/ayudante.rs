//! El lado con privilegios: `sudo /usr/bin/solh-vpn ayudante conectar|desconectar …` (regla en `/etc/sudoers.d/solh-vpn`).
//! Valida todo otra vez y arma él mismo la orden de `openconnect`: quien lo llama no puede pasarle opciones, scripts ni rutas.
use crate::validar;
use std::os::unix::process::CommandExt;
use std::process::Command;

/// Dónde puede estar openconnect: Debian lo instala en `/usr/sbin`. Rutas fijas, nunca el PATH de quien llama (esto corre como root).
const OPENCONNECT: [&str; 2] = ["/usr/bin/openconnect", "/usr/sbin/openconnect"];

pub fn openconnect() -> Option<&'static str> {
    OPENCONNECT
        .into_iter()
        .find(|r| std::path::Path::new(r).is_file())
}
const PID: &str = "/run/solh-vpn.pid";
/// El navegador de OpenConnect para SAML: este mismo programa, que solo anota la dirección en su salida para que el servicio la lea.
pub const ESTE_PROGRAMA: &str = "/usr/bin/solh-vpn";

fn salir(codigo: i32, mensaje: &str) -> ! {
    eprintln!("{mensaje}");
    std::process::exit(codigo)
}

/// El pid de la VPN en marcha, si el archivo apunta de verdad a un `openconnect`.
pub fn en_marcha() -> Option<i32> {
    let pid: i32 = std::fs::read_to_string(PID).ok()?.trim().parse().ok()?;
    // `comm` lo puede leer cualquier usuario (el enlace `exe` de un proceso de root, no).
    let nombre = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    nombre.trim().starts_with("openconnect").then_some(pid)
}

pub fn ejecutar(args: &[String]) -> ! {
    // SAFETY: geteuid no tiene precondiciones.
    if unsafe { libc::geteuid() } != 0 {
        salir(1, "El ayudante solo se usa con sudo.");
    }
    match args.first().map(String::as_str) {
        Some("conectar") => conectar(&args[1..]),
        Some("desconectar") => desconectar(),
        _ => salir(2, "Uso: ayudante conectar|desconectar"),
    }
}

/// El usuario que llamó a `sudo` (`SUDO_UID`) y su carpeta personal.
fn quien_llama() -> Option<(u32, std::path::PathBuf)> {
    let uid: u32 = std::env::var("SUDO_UID").ok()?.parse().ok()?;
    // SAFETY: getpwuid devuelve un puntero a memoria estática de libc (o nulo); se copia el directorio enseguida y no hay otros hilos.
    let casa = unsafe {
        let pw = libc::getpwuid(uid);
        if pw.is_null() {
            return None;
        }
        std::ffi::CStr::from_ptr((*pw).pw_dir)
            .to_string_lossy()
            .into_owned()
    };
    Some((uid, std::path::PathBuf::from(casa)))
}

/// Un archivo del usuario que llamó (certificado o llave): regular, suyo y dentro de su carpeta personal. Así quien llama no puede
/// hacer que root lea archivos ajenos (`/etc/shadow`, llaves de otros).
pub fn archivo_del_usuario(
    ruta: &str,
    uid: u32,
    casa: &std::path::Path,
) -> Result<std::path::PathBuf, String> {
    use std::os::unix::fs::MetadataExt;
    let real = std::fs::canonicalize(ruta).map_err(|_| format!("No existe el archivo {ruta}."))?;
    let casa = std::fs::canonicalize(casa)
        .map_err(|_| "No se encontró la carpeta personal.".to_string())?;
    let meta = std::fs::metadata(&real).map_err(|e| e.to_string())?;
    if !real.starts_with(&casa) || !meta.is_file() || meta.uid() != uid {
        return Err(format!(
            "El archivo {ruta} debe ser tuyo y estar en tu carpeta personal."
        ));
    }
    Ok(real)
}

/// El script de verificación del equipo (HostScan): lo instala el administrador, así que tiene que ser de root, ejecutable, no modificable por otros
/// y estar en `/usr` u `/opt`. Si no, un usuario haría ejecutar como root lo que quiera.
pub fn csd_valido(ruta: &str) -> Result<std::path::PathBuf, String> {
    use std::os::unix::fs::MetadataExt;
    let real = std::fs::canonicalize(ruta)
        .map_err(|_| format!("No existe el script de verificación {ruta}."))?;
    let meta = std::fs::metadata(&real).map_err(|e| e.to_string())?;
    let en_sitio = real.starts_with("/usr/") || real.starts_with("/opt/");
    if !en_sitio
        || !meta.is_file()
        || meta.uid() != 0
        || meta.mode() & 0o022 != 0
        || meta.mode() & 0o111 == 0
    {
        return Err("El script de verificación debe estar en /usr u /opt, ser de root, ejecutable y no modificable por otros.".into());
    }
    Ok(real)
}

/// `conectar PROTOCOLO SERVIDOR USUARIO GRUPO MODO CERTIFICADO LLAVE HOSTSCAN` (`-` = vacío; MODO: `clave`, `navegador` o `cookie`).
/// openconnect queda interactivo: lo que pregunte (contraseña, código de verificación, confirmar el certificado del servidor) sale por su salida y se
/// contesta por la entrada estándar, que el servicio mantiene abierta.
fn conectar(a: &[String]) -> ! {
    let [protocolo, servidor, usuario, grupo, modo, certificado, llave, hostscan] = a else {
        salir(2, "Faltan argumentos.")
    };
    let vacio = |t: &String| if t == "-" { String::new() } else { t.clone() };
    let (usuario, grupo, certificado, llave, hostscan) = (
        vacio(usuario),
        vacio(grupo),
        vacio(certificado),
        vacio(llave),
        vacio(hostscan),
    );
    let opcional =
        |t: &str, f: &dyn Fn(&str) -> Result<(), String>| if t.is_empty() { Ok(()) } else { f(t) };
    let revisado = validar::protocolo(protocolo)
        .and_then(|()| validar::servidor(servidor))
        .and_then(|()| opcional(&usuario, &|t| validar::texto_corto(t, "El usuario")))
        .and_then(|()| opcional(&grupo, &|t| validar::texto_corto(t, "El grupo")))
        .and_then(|()| opcional(&certificado, &|t| validar::ruta(t, "El certificado")))
        .and_then(|()| opcional(&llave, &|t| validar::ruta(t, "La llave")))
        .and_then(|()| {
            opcional(&hostscan, &|t| {
                validar::ruta(t, "El script de verificación")
            })
        })
        .and_then(|()| {
            if modo == "clave" || modo == "navegador" || modo == "cookie" {
                Ok(())
            } else {
                Err("Modo desconocido.".into())
            }
        });
    if let Err(m) = revisado {
        salir(2, &m);
    }
    let mut rutas_cert = Vec::new();
    if !certificado.is_empty() {
        let Some((uid, casa)) = quien_llama() else {
            salir(2, "No se sabe quién llama (falta SUDO_UID).")
        };
        for (opcion, r) in [("--certificate", &certificado), ("--sslkey", &llave)] {
            if !r.is_empty() {
                match archivo_del_usuario(r, uid, &casa) {
                    Ok(real) => rutas_cert.push(format!("{opcion}={}", real.display())),
                    Err(m) => salir(2, &m),
                }
            }
        }
    }
    let csd = if hostscan.is_empty() {
        None
    } else {
        match csd_valido(&hostscan) {
            Ok(r) => Some(r),
            Err(m) => salir(2, &m),
        }
    };
    if en_marcha().is_some() {
        salir(3, "Ya hay una VPN conectada.");
    }
    let Some(openconnect) = openconnect() else {
        salir(4, "Falta openconnect: instala el paquete «openconnect».");
    };
    // El pid no cambia con `exec`: el archivo queda apuntando al propio openconnect.
    if let Err(e) = std::fs::write(PID, std::process::id().to_string()) {
        salir(5, &format!("No se pudo anotar el proceso: {e}"));
    }
    let mut orden = Command::new(openconnect);
    orden
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C");
    orden.arg(format!("--protocol={protocolo}"));
    // Sin la cookie, la contraseña va por la entrada; con ella, la entrada trae la cookie y después las preguntas que haya.
    if modo != "cookie" {
        orden.arg("--passwd-on-stdin");
    }
    if protocolo == "anyconnect" && modo != "clave" {
        orden.arg(format!("--useragent={}", crate::sso::AGENTE));
    }
    if !usuario.is_empty() {
        orden.arg(format!("--user={usuario}"));
    }
    if !grupo.is_empty() {
        orden.arg(format!("--authgroup={grupo}"));
    }
    orden.args(&rutas_cert);
    if let Some(c) = csd {
        orden.arg(format!("--csd-wrapper={}", c.display()));
    }
    if modo == "navegador" {
        orden.arg(format!("--external-browser={ESTE_PROGRAMA}"));
    }
    // Sesión ya iniciada en la ventana web de SOLH: la cookie es la primera línea de la entrada estándar.
    if modo == "cookie" {
        orden.arg("--cookie-on-stdin");
    }
    orden.arg(servidor);
    let e = orden.exec();
    salir(6, &format!("No se pudo iniciar openconnect: {e}"))
}

fn desconectar() -> ! {
    let Some(pid) = en_marcha() else {
        salir(0, "No hay VPN conectada.")
    };
    // SAFETY: kill con un pid comprobado arriba (es un openconnect) y una señal válida.
    if unsafe { libc::kill(pid, libc::SIGTERM) } != 0 {
        salir(1, "No se pudo cortar la VPN.");
    }
    std::process::exit(0)
}

