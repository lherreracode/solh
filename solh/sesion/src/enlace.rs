//! `solh-admin enlace …`: el cortafuegos de «Equipos enlazados» (Ajustes). Nada se abre hasta que se usa un token de unión.
//!
//! - `esperar RED` (pide la contraseña): el equipo que generó el token abre el puerto de unión (TCP 4243) solo para su red local y deja la unión
//!   pendiente. Se cierra sola a los 10 minutos.
//! - `confirmar IP` (sin contraseña): solo si hay una unión pendiente de hace menos de 10 minutos y la IP es de esa red. Cierra el puerto de unión y
//!   abre el de mouse y teclado (UDP 4242) solo para esa IP. La contraseña ya se pidió en `esperar`; esto solo puede usar lo que ella autorizó.
//! - `unir IP` (pide la contraseña): el equipo que pegó el token abre el puerto de mouse y teclado para el que lo generó.
//! - `carpeta IP` (pide la contraseña de `solh`; después, por la entrada, la clave de la carpeta): ofrece la carpeta compartida al equipo enlazado
//!   (solo esa IP: la del equipo enlazado, que `unir` y `confirmar` anotan en `enlace-equipo.ip`). Le pone a la cuenta `solh-compartido` la clave que se acordó en la unión, activa SSH si estaba
//!   apagado, agrega un bloque `Match` en `/etc/ssh/sshd_config.d/` (esa cuenta solo desde esa IP, solo con clave, solo SFTP y encerrada en
//!   `/srv/solh-compartido`) y abre TCP 22 solo para esa IP.
//! - `mouse IP` (pide la contraseña) y `mouse-cerrar` (sin contraseña): encienden y apagan el mouse y teclado compartidos del equipo ya enlazado: abren
//!   o cierran el puerto UDP 4242 para esa IP, sin tocar el enlace ni la carpeta.
//! - `cancelar`, `carpeta-cerrar` y `olvidar` (sin contraseña): cierran el puerto de unión, la carpeta, y `olvidar` todo, mouse y teclado incluidos.
//!   Al cerrar la carpeta se bloquea `solh-compartido`, y SSH se apaga solo si lo había activado `carpeta` y no lo abrió Ajustes → Bloqueo (`ssh.nft`).
//!
//! La unión pendiente vive en `/run` (se vacía al reiniciar); el equipo enlazado (`enlace-equipo.ip`) y los puertos, en `/etc/solh/nftables.d`
//! (siguen así al reiniciar; `nft` solo incluye los `*.nft`).
use std::fs;
use std::io::{BufRead, Read, Write};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

pub const PUERTO_UNION: u16 = 4243;
pub const PUERTO_MOUSE: u16 = 4242;
/// Lo que vale un token: pasado este plazo, la unión pendiente ya no se puede confirmar.
pub const VIGENCIA: Duration = Duration::from_secs(600);
const TEMPORALES: &str = "/run/solh-puertos";
const FIJAS: &str = "/etc/solh/nftables.d";
const UNION: &str = "enlace-union.nft";
const MOUSE: &str = "enlace-mouse.nft";
/// La IP del equipo enlazado, aparte del puerto de mouse: con el mouse apagado, la carpeta igual sabe a quién ofrecerse.
const EQUIPO: &str = "enlace-equipo.ip";
const CARPETA: &str = "enlace-carpeta.nft";
/// El puerto de SSH abierto para todos desde Ajustes → Bloqueo (`ssh.rs`).
const SSH_ABIERTO: &str = "ssh.nft";
const SSHD_CONF: &str = "/etc/ssh/sshd_config.d";
const SSHD_ENLACE: &str = "solh-enlace.conf";
/// Primera línea del bloque de sshd cuando fue `carpeta` quien activó SSH: al cerrar la carpeta se lo vuelve a apagar.
const MARCA_SSH: &str = "# ssh-activado-por-solh-enlace";
/// La cuenta con la que entra el otro equipo (la crea el postinst de solh-base, sin consola) y su encierro: `/srv/solh-compartido` es de root y
/// adentro está `Compartido`, del grupo `solh-compartido` (al que también pertenece `solh`).
pub const USUARIO_CARPETA: &str = "solh-compartido";
pub const ENCIERRO: &str = "/srv/solh-compartido";
/// La unidad de systemd que cierra la unión al vencer. Nombre fijo: así se la puede quitar al cancelar o al generar otro token.
const CIERRE: &str = "solh-enlace-cierre";
const USO: &str = "Uso: solh-admin enlace esperar RED/PREFIJO | confirmar IP | unir IP | mouse IP | mouse-cerrar | carpeta IP | carpeta-cerrar | cancelar | olvidar";

#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Red {
    pub base: Ipv4Addr,
    pub prefijo: u8,
}

impl Red {
    pub fn contiene(&self, ip: Ipv4Addr) -> bool {
        let mascara = u32::MAX.checked_shl(32 - self.prefijo as u32).unwrap_or(0);
        u32::from(ip) & mascara == u32::from(self.base) & mascara
    }
}

impl std::fmt::Display for Red {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}/{}", self.base, self.prefijo)
    }
}

/// Una IPv4 de red local (10/8, 172.16/12, 192.168/16) escrita solo con dígitos y puntos.
pub fn ip_local(texto: &str) -> Option<Ipv4Addr> {
    if texto.is_empty() || !texto.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    texto.parse::<Ipv4Addr>().ok().filter(Ipv4Addr::is_private)
}

/// Una red local con prefijo de 16 a 32: nunca más grande que una red de casa u oficina.
pub fn red_local(texto: &str) -> Option<Red> {
    let (ip, prefijo) = texto.split_once('/')?;
    if prefijo.is_empty() || !prefijo.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let prefijo = prefijo
        .parse::<u8>()
        .ok()
        .filter(|p| (16..=32).contains(p))?;
    let base = ip_local(ip)?;
    let red = Red { base, prefijo };
    // La red tiene que ser privada entera, no solo su primera dirección.
    let ultima =
        Ipv4Addr::from(u32::from(base) | u32::MAX.checked_shr(prefijo as u32).unwrap_or(0));
    ultima.is_private().then_some(red)
}

#[derive(Debug, PartialEq)]
enum Pedido {
    Esperar(Red),
    Confirmar(Ipv4Addr),
    Unir(Ipv4Addr),
    /// Enciende el mouse y teclado del equipo ya enlazado (pide la contraseña).
    Mouse(Ipv4Addr),
    CerrarMouse,
    /// La IP y la clave de la carpeta (la clave llega por la entrada, nunca como argumento: se vería en la lista de procesos).
    Carpeta(Ipv4Addr, String),
    CerrarCarpeta,
    Cancelar,
    Olvidar,
}

fn interpretar(args: &[String]) -> Option<Pedido> {
    match args {
        [a, r] if a == "esperar" => red_local(r).map(Pedido::Esperar),
        [a, ip] if a == "confirmar" => ip_local(ip).map(Pedido::Confirmar),
        [a, ip] if a == "unir" => ip_local(ip).map(Pedido::Unir),
        [a, ip] if a == "mouse" => ip_local(ip).map(Pedido::Mouse),
        [a] if a == "mouse-cerrar" => Some(Pedido::CerrarMouse),
        [a, ip] if a == "carpeta" => ip_local(ip).map(|ip| Pedido::Carpeta(ip, String::new())),
        [a] if a == "carpeta-cerrar" => Some(Pedido::CerrarCarpeta),
        [a] if a == "cancelar" => Some(Pedido::Cancelar),
        [a] if a == "olvidar" => Some(Pedido::Olvidar),
        _ => None,
    }
}

fn regla_union(red: Red) -> String {
    format!("ip saddr {red} tcp dport {PUERTO_UNION} accept\n")
}

fn regla_mouse(ip: Ipv4Addr) -> String {
    format!("ip saddr {ip} udp dport {PUERTO_MOUSE} accept\n")
}

fn regla_carpeta(ip: Ipv4Addr) -> String {
    format!("ip saddr {ip} tcp dport 22 accept\n")
}

/// La clave de la carpeta: la genera `solhd` al azar en la unión (letras y números, sin nada que el shell o chpasswd interpreten).
pub fn clave_valida(c: &str) -> bool {
    (32..=64).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Lo que sshd le permite a `solh-compartido`: desde cualquier otra dirección, nada; desde el equipo enlazado, entrar con su clave, sin consola ni
/// túneles, solo SFTP y encerrado en `ENCIERRO` (los archivos nuevos quedan con permiso de grupo, para que `solh` los pueda editar). Los `Match`
/// terminan con el archivo: sshd no los arrastra fuera de un `Include`. Si SSH lo encendió la carpeta (`activado`), desde esa IP no entra ninguna
/// otra cuenta (tampoco `solh`, que puede usar sudo): el puerto 22 se abrió solo para la carpeta.
fn bloque_sshd(ip: Ipv4Addr, activado: bool) -> String {
    let (marca, otras) = if activado {
        (
            format!("{MARCA_SSH}\n"),
            format!("Match Address {ip} User *,!{USUARIO_CARPETA}\n\tDenyUsers *\n"),
        )
    } else {
        (String::new(), String::new())
    };
    format!("{marca}# SOLH, Equipos enlazados: carpeta compartida con {ip} (solh-admin enlace carpeta). No editar: se borra al cerrarla.\n{otras}\
        Match User {USUARIO_CARPETA} Address !{ip},*\n\tDenyUsers {USUARIO_CARPETA}\n\
        Match User {USUARIO_CARPETA} Address {ip}\n\tPasswordAuthentication yes\n\tAuthenticationMethods password\n\
        \tChrootDirectory {ENCIERRO}\n\tForceCommand internal-sftp -d /Compartido -u 0002\n\tPermitTTY no\n\tDisableForwarding yes\n")
}

/// La red de la unión pendiente, leída de su propia regla. `None` si no hay unión pendiente o si venció.
fn union_pendiente(archivo: &Path, ahora: SystemTime) -> Option<Red> {
    let escrito = fs::metadata(archivo).and_then(|m| m.modified()).ok()?;
    if !ahora
        .duration_since(escrito)
        .is_ok_and(|edad| edad <= VIGENCIA)
    {
        return None;
    }
    let texto = fs::read_to_string(archivo).ok()?;
    let red = red_local(texto.strip_prefix("ip saddr ")?.split_whitespace().next()?)?;
    (texto == regla_union(red)).then_some(red)
}

fn quitar(ruta: &Path) -> Result<(), String> {
    match fs::remove_file(ruta) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("No se pudo cerrar el puerto: {e}"))
        }
        _ => Ok(()),
    }
}

fn escribir(ruta: &Path, texto: &str) -> Result<(), String> {
    ruta.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(ruta, texto))
        .map_err(|e| format!("No se pudo abrir el puerto: {e}"))
}

/// Dónde van las reglas y cómo se corren las órdenes (systemctl y systemd-run); las pruebas lo reemplazan.
struct Entorno<'a> {
    temporales: PathBuf,
    fijas: PathBuf,
    sshd: PathBuf,
    ahora: SystemTime,
    correr: &'a mut dyn FnMut(&[&str]) -> bool,
    /// Le pone a `solh-compartido` la clave dada (chpasswd, por la entrada). Al hacerlo, la cuenta queda desbloqueada.
    fijar_clave: &'a mut dyn FnMut(&str) -> bool,
}

impl Entorno<'_> {
    /// Aplica el cortafuegos. Si no está en marcha no hay nada que recargar: el equipo no filtra la entrada.
    fn recargar(&mut self) -> bool {
        !(self.correr)(&["systemctl", "is-active", "--quiet", "nftables.service"])
            || (self.correr)(&["systemctl", "reload", "nftables.service"])
    }

    /// Escribe la regla y recarga; si la recarga falla, la regla no queda escrita.
    fn abrir(&mut self, ruta: &Path, texto: &str) -> Result<(), String> {
        escribir(ruta, texto)?;
        if self.recargar() {
            return Ok(());
        }
        let _ = fs::remove_file(ruta);
        Err("No se pudo recargar el cortafuegos: el puerto no se abrió.".into())
    }

    /// Quita el cierre programado de la unión (si no hay ninguno, systemctl falla y no importa).
    fn parar_cierre(&mut self) {
        let timer = format!("{CIERRE}.timer");
        (self.correr)(&["systemctl", "stop", &timer]);
    }

    fn cerrar(&mut self, rutas: &[PathBuf]) -> Result<(), String> {
        for ruta in rutas {
            quitar(ruta)?;
        }
        // Se recarga aunque los archivos ya no estuvieran: así reintentar completa un cierre que quedó a medias.
        if self.recargar() {
            Ok(())
        } else {
            Err("No se pudo recargar el cortafuegos: el puerto puede seguir abierto.".into())
        }
    }

    /// El equipo enlazado: el que anotaron `unir` o `confirmar`.
    fn enlazado(&self) -> Option<Ipv4Addr> {
        ip_local(fs::read_to_string(self.fijas.join(EQUIPO)).ok()?.trim())
    }

    /// Anota el equipo enlazado y abre el puerto de mouse para él. Si algo falla, no queda ni lo uno ni lo otro.
    fn enlazar(&mut self, ip: Ipv4Addr) -> Result<(), String> {
        let mouse = self.fijas.join(MOUSE);
        self.abrir(&mouse, &regla_mouse(ip))?;
        if let Err(e) = escribir(&self.fijas.join(EQUIPO), &format!("{ip}\n")) {
            let _ = self.cerrar(&[mouse]);
            return Err(e);
        }
        Ok(())
    }

    fn apagar_ssh(&mut self) -> bool {
        (self.correr)(&["systemctl", "disable", "--now", "ssh.socket"]);
        (self.correr)(&["systemctl", "disable", "--now", "ssh.service"])
    }

    /// Ofrece la carpeta a `ip`, que tiene que ser el equipo enlazado (el del puerto de mouse y teclado). Si algo falla, deshace lo hecho.
    fn abrir_carpeta(&mut self, ip: Ipv4Addr, clave: &str) -> Result<(), String> {
        if self.enlazado() != Some(ip) {
            return Err(format!("{ip} no es el equipo enlazado."));
        }
        if !clave_valida(clave) {
            return Err("La clave de la carpeta no es válida.".into());
        }
        let bloque = self.sshd.join(SSHD_ENLACE);
        let ya_activado = fs::read_to_string(&bloque).is_ok_and(|t| t.starts_with(MARCA_SSH));
        let activado =
            ya_activado || !(self.correr)(&["systemctl", "is-active", "--quiet", "ssh.service"]);
        // El bloque va antes de que la cuenta tenga clave, de que sshd escuche y de que se abra el puerto: la cuenta nunca queda sin encierro.
        escribir(&bloque, &bloque_sshd(ip, activado))
            .map_err(|_| "No se pudo escribir la configuración de SSH.".to_string())?;
        let mut listo = (self.correr)(&["sshd", "-t"]);
        if listo && activado {
            listo = (self.correr)(&["systemctl", "enable", "--now", "ssh.service"]);
        }
        // Con SSH ya en marcha, el bloque nuevo vale recién al recargar.
        listo = listo
            && (self.correr)(&["systemctl", "reload", "ssh.service"])
            && (self.fijar_clave)(clave);
        let carpeta = self.fijas.join(CARPETA);
        let resultado = if listo {
            self.abrir(&carpeta, &regla_carpeta(ip))
        } else {
            Err("No se pudo preparar SSH para la carpeta compartida.".into())
        };
        // Falle donde falle, se deshace todo como al cerrarla: cuenta bloqueada, sin bloque, sin puerto y SSH apagado si lo encendió la carpeta
        // (el bloque escrito lleva la marca, así que también en un segundo intento).
        if resultado.is_err() {
            let _ = self.cerrar_carpeta();
        }
        resultado
    }

    /// Cierra el puerto de la carpeta, quita el bloque de sshd y apaga SSH si lo había activado `carpeta` y Bloqueo no lo usa.
    fn cerrar_carpeta(&mut self) -> Result<(), String> {
        // Primero la cuenta: sin clave válida no entra nadie, esté como esté lo demás. Si no existe, no hay nada que bloquear. Después se sigue
        // con todo aunque algo falle, y se informa el primer problema.
        let bloqueada = (self.correr)(&["passwd", "--quiet", "-l", USUARIO_CARPETA])
            || !(self.correr)(&["id", "-u", USUARIO_CARPETA]);
        let carpeta = self.fijas.join(CARPETA);
        let puerto = self.cerrar(&[carpeta]);
        let bloque = self.sshd.join(SSHD_ENLACE);
        let activado = fs::read_to_string(&bloque).is_ok_and(|t| t.starts_with(MARCA_SSH));
        let quitado = quitar(&bloque)
            .map_err(|_| "No se pudo quitar la configuración de SSH de la carpeta.".to_string());
        let ok = if activado && !self.fijas.join(SSH_ABIERTO).exists() {
            self.apagar_ssh()
        } else {
            // Si SSH no está en marcha no hay nada que recargar.
            !(self.correr)(&["systemctl", "is-active", "--quiet", "ssh.service"])
                || (self.correr)(&["systemctl", "reload", "ssh.service"])
        };
        if !bloqueada {
            return Err(format!("No se pudo bloquear la cuenta {USUARIO_CARPETA}."));
        }
        puerto.and(quitado)?;
        if ok {
            Ok(())
        } else {
            Err("La carpeta se cerró, pero no se pudo actualizar SSH.".into())
        }
    }
}

fn aplicar(pedido: Pedido, e: &mut Entorno) -> Result<(), String> {
    let union = e.temporales.join(UNION);
    let mouse = e.fijas.join(MOUSE);
    match pedido {
        Pedido::Esperar(red) => {
            // Una unión nueva empieza sin carpeta: si quedó ofrecida de un enlace anterior (con la clave que conocía el otro), se cierra.
            e.cerrar_carpeta()?;
            // Un token nuevo reemplaza al anterior: su cierre programado no debe cerrar el puerto del nuevo.
            e.parar_cierre();
            e.abrir(&union, &regla_union(red))?;
            // Por si nadie la cancela (solhd se cerró, se apagó la sesión): systemd la cierra al vencer. Si no se puede programar, `confirmar`
            // igual rechaza una unión vencida.
            let plazo = format!("--on-active={}", VIGENCIA.as_secs());
            let unidad = format!("--unit={CIERRE}");
            if !(e.correr)(&[
                "systemd-run",
                "--quiet",
                "--collect",
                &unidad,
                &plazo,
                "/usr/local/sbin/solh-admin",
                "enlace",
                "cancelar",
            ]) {
                eprintln!("No se pudo programar el cierre automático del puerto de unión.");
            }
            Ok(())
        }
        Pedido::Confirmar(ip) => {
            let Some(red) = union_pendiente(&union, e.ahora) else {
                let _ = e.cerrar(&[union]);
                return Err("No hay una unión pendiente o el token venció.".into());
            };
            if !red.contiene(ip) {
                return Err(format!("{ip} no es de la red de la unión ({red})."));
            }
            e.enlazar(ip)?;
            e.parar_cierre();
            e.cerrar(&[union])
        }
        Pedido::Unir(ip) => {
            e.cerrar_carpeta()?;
            e.enlazar(ip)
        }
        Pedido::Mouse(ip) => {
            if e.enlazado() != Some(ip) {
                return Err(format!("{ip} no es el equipo enlazado."));
            }
            e.abrir(&mouse, &regla_mouse(ip))
        }
        Pedido::CerrarMouse => e.cerrar(&[mouse]),
        Pedido::Carpeta(ip, clave) => e.abrir_carpeta(ip, &clave),
        Pedido::CerrarCarpeta => e.cerrar_carpeta(),
        Pedido::Cancelar => {
            e.parar_cierre();
            e.cerrar(&[union])
        }
        Pedido::Olvidar => {
            e.parar_cierre();
            // La carpeta primero: con el puerto de mouse cerrado, ya no habría equipo enlazado al que ofrecérsela.
            let carpeta = e.cerrar_carpeta();
            let equipo = e.fijas.join(EQUIPO);
            e.cerrar(&[union, mouse, equipo]).and(carpeta)
        }
    }
}

/// La clave de la carpeta llega en la primera línea de la entrada (la que sigue a la contraseña que leyó `sudo -S`).
fn leer_clave() -> String {
    let mut linea = String::new();
    let _ = std::io::stdin().lock().take(128).read_line(&mut linea);
    linea.trim_end_matches(['\r', '\n']).to_string()
}

/// `chpasswd` lee `usuario:clave` de la entrada; la clave ya pasó por `clave_valida` (sin `:` ni saltos de línea).
fn chpasswd(clave: &str) -> bool {
    let Ok(mut hijo) = Command::new("/usr/sbin/chpasswd")
        .stdin(std::process::Stdio::piped())
        .spawn()
    else {
        return false;
    };
    let escrito = hijo
        .stdin
        .take()
        .is_some_and(|mut e| writeln!(e, "{USUARIO_CARPETA}:{clave}").is_ok());
    hijo.wait().is_ok_and(|s| s.success()) && escrito
}

pub fn ejecutar_cli(args: &[String]) -> i32 {
    let Some(mut pedido) = interpretar(args) else {
        eprintln!("{USO}");
        return 2;
    };
    if let Pedido::Carpeta(_, clave) = &mut pedido {
        *clave = leer_clave();
    }
    let mut correr = |a: &[&str]| {
        let programa = match a[0] {
            "systemctl" => "/usr/bin/systemctl",
            "systemd-run" => "/usr/bin/systemd-run",
            "sshd" => "/usr/sbin/sshd",
            "passwd" => "/usr/bin/passwd",
            "id" => "/usr/bin/id",
            _ => return false,
        };
        Command::new(programa)
            .args(&a[1..])
            .stdout(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    let mut fijar = chpasswd;
    let mut entorno = Entorno {
        temporales: TEMPORALES.into(),
        fijas: FIJAS.into(),
        sshd: SSHD_CONF.into(),
        ahora: SystemTime::now(),
        correr: &mut correr,
        fijar_clave: &mut fijar,
    };
    match aplicar(pedido, &mut entorno) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_redes_y_direcciones_locales() {
        for mala in [
            "8.8.8.8/24",
            "192.168.1.0/8",
            "192.168.1.0/33",
            "172.31.0.0/11",
            "192.168.1.0",
            "192.168.1.0/+24",
        ] {
            assert!(red_local(mala).is_none(), "{mala}");
        }
        for mala in ["8.8.8.8", "127.0.0.1", "192.168.1.5;id", "::1", ""] {
            assert!(ip_local(mala).is_none(), "{mala}");
        }
        let red = red_local("192.168.1.0/24").unwrap();
        assert!(red.contiene("192.168.1.200".parse().unwrap()));
        assert!(!red.contiene("192.168.2.1".parse().unwrap()));
    }

    #[test]
    fn la_union_pendiente_vence_y_no_admite_reglas_tocadas() {
        let archivo = std::env::temp_dir().join(format!("solh-union-{}", std::process::id()));
        let red = red_local("10.0.0.0/24").unwrap();
        fs::write(&archivo, regla_union(red)).unwrap();
        let ahora = SystemTime::now();
        assert_eq!(union_pendiente(&archivo, ahora), Some(red));
        assert_eq!(
            union_pendiente(&archivo, ahora + VIGENCIA + Duration::from_secs(5)),
            None
        );
        fs::write(
            &archivo,
            format!("{}tcp dport 22 accept\n", regla_union(red)),
        )
        .unwrap();
        assert_eq!(union_pendiente(&archivo, SystemTime::now()), None);
        let _ = fs::remove_file(&archivo);
    }
}
