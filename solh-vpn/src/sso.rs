//! Inicio de sesión SAML de Cisco AnyConnect / Secure Client (`sso-v2-login`). El servidor no acepta el «navegador externo» de OpenConnect: pide una ventana web que
//! deje una ficha en una cookie. Aquí se hace lo que hace esa ventana: se pide la dirección de inicio de sesión, `solh-visor --sso-vpn` la abre y devuelve la
//! ficha, y con ella se pide la cookie de sesión, que openconnect recibe por la entrada (`--cookie-on-stdin`). El servicio no guarda nada de esto en disco.
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Lo que se presenta como cliente: los servidores solo ofrecen SAML a un AnyConnect.
pub const AGENTE: &str = "AnyConnect Linux_64 4.10.07061";
const VERSION: &str = "4.10.07061";
const ESPERA_MAX: Duration = Duration::from_secs(600);
const VISORES: [&str; 2] = ["/usr/local/bin/solh-visor", "/usr/bin/solh-visor"];

static ID: AtomicU64 = AtomicU64::new(0);
static VISOR: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, PartialEq)]
pub enum Resultado {
    /// La cookie de sesión para `--cookie-on-stdin`.
    Cookie(String),
    /// El servidor no usa este tipo de inicio de sesión: sigue el camino de siempre.
    SinSso,
}

/// Empieza un intento nuevo y devuelve su número; `cancelar` lo invalida.
pub fn nuevo_intento() -> u64 {
    ID.fetch_add(1, Ordering::SeqCst) + 1
}

/// ¿Sigue siendo este el intento en curso?
pub fn intento_vigente(n: u64) -> bool {
    ID.load(Ordering::SeqCst) == n
}

/// Corta el intento en curso y cierra la ventana de inicio de sesión si está abierta.
pub fn cancelar() {
    ID.fetch_add(1, Ordering::SeqCst);
    let pid = VISOR.swap(0, Ordering::SeqCst);
    if pid > 1 {
        // SAFETY: `kill` no toca memoria; el pid es el de la ventana que lanzó este mismo servicio.
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    }
}

/// Contenido (sin etiquetas) de la primera `<etiqueta>`, con las entidades XML deshechas.
pub fn etiqueta(xml: &str, nombre: &str) -> Option<String> {
    let ini = xml.find(&format!("<{nombre}>"))? + nombre.len() + 2;
    let fin = xml[ini..].find(&format!("</{nombre}>"))? + ini;
    Some(sin_entidades(xml[ini..fin].trim()))
}

fn sin_entidades(t: &str) -> String {
    t.replace("&#x26;", "&")
        .replace("&#38;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn con_entidades(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// El bloque `<opaque …>…</opaque>` tal cual lo mandó el servidor (hay que devolvérselo).
fn opaco(xml: &str) -> String {
    let Some(ini) = xml.find("<opaque") else {
        return String::new();
    };
    let Some(fin) = xml[ini..].find("</opaque>") else {
        return String::new();
    };
    xml[ini..ini + fin + "</opaque>".len()].to_string()
}

fn pedir(url: &str, cuerpo: &str) -> Result<String, String> {
    let mut hijo = Command::new("curl")
        .args(["-sS", "--max-time", "30", "-A", AGENTE])
        .args([
            "-H",
            "X-Transcend-Version: 1",
            "-H",
            "X-Aggregate-Auth: 1",
            "-H",
            "X-AnyConnect-Platform: linux-64",
        ])
        .args([
            "-H",
            "Content-Type: application/xml; charset=utf-8",
            "--data-binary",
            "@-",
            "--",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if let Some(mut s) = hijo.stdin.take() {
        s.write_all(cuerpo.as_bytes()).map_err(|e| e.to_string())?;
    }
    let sal = hijo.wait_with_output().map_err(|e| e.to_string())?;
    if !sal.status.success() {
        let t = String::from_utf8_lossy(&sal.stderr);
        return Err(format!(
            "No se pudo hablar con el servidor: {}",
            t.trim().chars().take(200).collect::<String>()
        ));
    }
    Ok(String::from_utf8_lossy(&sal.stdout).into_owned())
}

fn visor() -> Option<&'static str> {
    VISORES
        .iter()
        .copied()
        .find(|r| std::path::Path::new(r).is_file())
}

/// Abre la ventana y espera la ficha. `Err` con el motivo si se cerró sin ella o se canceló.
fn ficha(inicio: &str, final_: &str, cookie: &str, intento: u64) -> Result<String, String> {
    let Some(visor) = visor() else {
        return Err("Falta solh-visor para abrir el inicio de sesión.".into());
    };
    let mut hijo = Command::new(visor)
        .args(["--sso-vpn", final_, cookie, inicio])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo abrir la ventana de inicio de sesión: {e}"))?;
    VISOR.store(hijo.id(), Ordering::SeqCst);
    let fin = Instant::now() + ESPERA_MAX;
    loop {
        if ID.load(Ordering::SeqCst) != intento {
            let _ = hijo.kill();
            let _ = hijo.wait();
            return Err("Cancelada.".into());
        }
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < fin => std::thread::sleep(Duration::from_millis(200)),
            _ => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return Err("Se agotó el tiempo del inicio de sesión.".into());
            }
        }
    }
    VISOR.store(0, Ordering::SeqCst);
    let mut salida = String::new();
    if let Some(mut o) = hijo.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut o, &mut salida);
    }
    let t = salida.trim();
    if ID.load(Ordering::SeqCst) != intento {
        return Err("Cancelada.".into());
    }
    if t.is_empty() || t.chars().any(char::is_control) || t.len() > 8192 {
        return Err("Se cerró la ventana sin iniciar sesión.".into());
    }
    Ok(t.to_string())
}

pub fn autenticar(servidor: &str, intento: u64) -> Result<Resultado, String> {
    let url = format!("https://{servidor}");
    let raiz = if url.ends_with('/') {
        url.clone()
    } else {
        format!("{url}/")
    };
    let inicio = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><config-auth client=\"vpn\" type=\"init\" aggregate-auth-version=\"2\"><version who=\"vpn\">{VERSION}</version><device-id>linux-64</device-id><capabilities><auth-method>single-sign-on-v2</auth-method></capabilities><group-access>{}</group-access></config-auth>",
        con_entidades(&raiz)
    );
    let r = pedir(&raiz, &inicio)?;
    let (Some(login), Some(final_)) = (
        etiqueta(&r, "sso-v2-login"),
        etiqueta(&r, "sso-v2-login-final"),
    ) else {
        return Ok(Resultado::SinSso);
    };
    let nombre = etiqueta(&r, "sso-v2-token-cookie-name").unwrap_or_else(|| "acSamlv2Token".into());
    let token = ficha(&login, &final_, &nombre, intento)?;
    let respuesta = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><config-auth client=\"vpn\" type=\"auth-reply\" aggregate-auth-version=\"2\"><version who=\"vpn\">{VERSION}</version><device-id>linux-64</device-id><session-token/><session-id/>{}<auth><sso-token>{}</sso-token></auth></config-auth>",
        opaco(&r),
        con_entidades(&token)
    );
    let r2 = pedir(&raiz, &respuesta)?;
    match etiqueta(&r2, "session-token") {
        Some(c) if !c.is_empty() && !c.chars().any(char::is_whitespace) => Ok(Resultado::Cookie(c)),
        _ => Err(etiqueta(&r2, "message")
            .unwrap_or_else(|| "El servidor no aceptó el inicio de sesión.".into())),
    }
}

