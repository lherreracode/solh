//! `solh-sesion carpeta-otro`: usa la carpeta compartida del equipo enlazado (Ajustes → Equipos enlazados → Carpeta compartida → «Usar»).
//! Lo lanza `wsession` y vive lo que dura la sesión.
//!
//! - Con `usa` en `~/.config/solh/equipos.json` (lo escribe `solhd`), monta `solh-compartido@IP:/Compartido` con `sshfs` en `~/Equipos/<nombre>`,
//!   como el usuario. Archivos → Lugares lista esa carpeta (conectada o no).
//! - La contraseña de la cuenta `solh-compartido` entra a `sshfs` por su entrada estándar (`-o password_stdin`): nunca por argumentos ni por el
//!   entorno. La llave de host del otro equipo (cruzada en la unión) va en un `known_hosts` propio, con `StrictHostKeyChecking=yes`: si en esa IP
//!   hay otro equipo, no se conecta.
//! - Sin `reconnect`: si el otro equipo se va, el montaje cae rápido (`ServerAlive*`) en vez de dejar colgado a Archivos. Cuando `sshfs` termina
//!   se desmonta (`fusermount3 -u -z`) y se vuelve a intentar a los 15 s.
//!
//! Nada del archivo llega a una orden sin validar (ver `leer` y `nombre_seguro`).
use crate::lan_mouse::sesion_viva;
use crate::util::*;
use std::fs;
use std::io::Write;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SSHFS: &str = "/usr/bin/sshfs";
const FUSERMOUNT: &str = "/usr/bin/fusermount3";
const VUELTA: Duration = Duration::from_secs(2);
const ESPERA_REINTENTO: Duration = Duration::from_secs(15);
const PREFIJO_LLAVE: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI";

/// Lo que hace falta para montar. Solo datos ya validados.
#[derive(Debug, PartialEq, Clone)]
pub struct Destino {
    /// El nombre del otro equipo tal cual está en el archivo; para la carpeta se usa `nombre_seguro`.
    pub nombre: String,
    pub ip: Ipv4Addr,
    pub clave: String,
    pub llave_host: String,
}

fn clave_valida(c: &str) -> bool {
    (32..=64).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn llave_host_valida(l: &str) -> bool {
    l.strip_prefix(PREFIJO_LLAVE).is_some_and(|resto| {
        resto.len() == 43
            && resto
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
    })
}

/// Lee `equipos.json` (el formato de `solhd/src/enlace/mod.rs`, `guardar`). `None` si no se usa la carpeta o si algo no es válido.
pub fn leer(texto: &str) -> Option<Destino> {
    let v: serde_json::Value = serde_json::from_str(texto).ok()?;
    if v["usa"].as_bool() != Some(true) {
        return None;
    }
    let ip = v["ip"]
        .as_str()?
        .parse::<Ipv4Addr>()
        .ok()
        .filter(Ipv4Addr::is_private)?;
    let clave = v["clave_otro"].as_str().filter(|c| clave_valida(c))?;
    let llave_host = v["llave_host"].as_str().filter(|l| llave_host_valida(l))?;
    let nombre = v["nombre"].as_str()?;
    Some(Destino {
        nombre: nombre.into(),
        ip,
        clave: clave.into(),
        llave_host: llave_host.into(),
    })
}

/// El nombre de la carpeta en `~/Equipos`: letras, números, espacios, «-» y «_»; todo lo demás pasa a «_». Nunca tiene «/» ni es «.» o «..».
pub fn nombre_seguro(nombre: &str) -> String {
    let limpio: String = nombre
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let limpio = limpio.trim();
    if limpio.is_empty() {
        "Equipo".into()
    } else {
        limpio.into()
    }
}

fn punto_de_montaje(d: &Destino) -> PathBuf {
    casa().join("Equipos").join(nombre_seguro(&d.nombre))
}

fn carpeta() -> PathBuf {
    ejecucion_dir().join("solh-carpeta-otro")
}

fn archivo_equipos() -> PathBuf {
    casa().join(".config/solh/equipos.json")
}

/// La única línea de `known_hosts`: la llave de host del otro equipo en su IP.
pub fn linea_known_hosts(d: &Destino) -> String {
    format!("{} {}\n", d.ip, d.llave_host)
}

/// Los argumentos de `sshfs`. La contraseña no va aquí: entra por la entrada estándar (`password_stdin`).
pub fn argumentos(d: &Destino, punto: &Path, known_hosts: &Path) -> Vec<String> {
    let opciones = [
        "password_stdin".to_string(),
        "StrictHostKeyChecking=yes".into(),
        format!("UserKnownHostsFile={}", known_hosts.display()),
        "GlobalKnownHostsFile=/dev/null".into(),
        "PreferredAuthentications=password".into(),
        "PubkeyAuthentication=no".into(),
        "NumberOfPasswordPrompts=1".into(),
        "ConnectTimeout=5".into(),
        "ServerAliveInterval=5".into(),
        "ServerAliveCountMax=2".into(),
        "idmap=user".into(),
        // Por omisión sshfs guarda nombres y atributos 20 s: lo que el otro equipo cambia tardaba hasta ese tiempo en verse.
        "dcache_timeout=2".into(),
    ];
    vec![
        "-f".into(),
        format!("solh-compartido@{}:/Compartido", d.ip),
        punto.display().to_string(),
        "-o".into(),
        opciones.join(","),
    ]
}

fn escribir_known_hosts(d: &Destino) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
    let dir = carpeta();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    let ruta = dir.join("known_hosts");
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&ruta)?;
    let _ = f.set_permissions(fs::Permissions::from_mode(0o600));
    f.write_all(linea_known_hosts(d).as_bytes())?;
    Ok(ruta)
}

fn desmontar(punto: &Path) {
    let _ = Command::new(FUSERMOUNT)
        .arg("-u")
        .arg("-z")
        .arg(punto)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn arrancar(d: &Destino) -> std::io::Result<Child> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let punto = punto_de_montaje(d);
    // Un montaje caído de antes deja la carpeta inaccesible: se suelta primero.
    desmontar(&punto);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&punto)?;
    let _ = fs::set_permissions(&punto, fs::Permissions::from_mode(0o700));
    let known_hosts = escribir_known_hosts(d)?;
    let mut hijo = Command::new(SSHFS)
        .args(argumentos(d, &punto, &known_hosts))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    // La contraseña entra por la entrada estándar y se cierra: ni argumentos ni entorno.
    if let Some(mut entrada) = hijo.stdin.take() {
        if let Err(e) = entrada.write_all(format!("{}\n", d.clave).as_bytes()) {
            let _ = hijo.kill();
            let _ = hijo.wait();
            return Err(e);
        }
    }
    Ok(hijo)
}

fn parar(hijo: &mut Option<Child>) {
    if let Some(mut h) = hijo.take() {
        let _ = h.kill();
        let _ = h.wait();
    }
}

pub fn ejecutar() -> i32 {
    if !Path::new(SSHFS).is_file() {
        eprintln!("{} carpeta-otro: no está instalado sshfs ({SSHFS}); no se puede usar la carpeta del otro equipo.", hora());
        return 1;
    }
    let mut hijo: Option<Child> = None;
    let mut actual: Option<Destino> = None;
    let mut montado: Option<PathBuf> = None;
    let mut reintentar_desde: Option<Instant> = None;
    while sesion_viva() {
        let deseado = fs::read_to_string(archivo_equipos())
            .ok()
            .as_deref()
            .and_then(leer);
        if deseado != actual {
            // Cambió (o ya no hay nada que usar): se suelta lo anterior, también en la carpeta del nombre viejo.
            parar(&mut hijo);
            if let Some(p) = montado.take() {
                desmontar(&p);
            }
            actual = deseado;
            reintentar_desde = None;
        }
        if let Some(h) = hijo.as_mut() {
            if let Ok(Some(estado)) = h.try_wait() {
                eprintln!(
                    "{} carpeta-otro: sshfs terminó ({estado}); se reintenta en {} s.",
                    hora(),
                    ESPERA_REINTENTO.as_secs()
                );
                hijo = None;
                if let Some(p) = montado.take() {
                    desmontar(&p);
                }
                reintentar_desde = Some(Instant::now() + ESPERA_REINTENTO);
            }
        }
        if let Some(d) = actual.as_ref() {
            if hijo.is_none() && reintentar_desde.is_none_or(|t| Instant::now() >= t) {
                match arrancar(d) {
                    Ok(h) => {
                        hijo = Some(h);
                        montado = Some(punto_de_montaje(d));
                    }
                    Err(e) => {
                        eprintln!("{} carpeta-otro: no se pudo montar: {e}", hora());
                        reintentar_desde = Some(Instant::now() + ESPERA_REINTENTO);
                    }
                }
            }
        }
        std::thread::sleep(VUELTA);
    }
    parar(&mut hijo);
    if let Some(p) = montado.take() {
        desmontar(&p);
    }
    0
}

