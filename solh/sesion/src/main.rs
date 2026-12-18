//! solh-sesion: la sesión gráfica de SOLH en un solo binario (sin shell ni Python). Corre como el usuario; lo que necesita root está en
//! `solh-admin` (ver src/admin.rs).
//!   kiosk      supervisor: labwc (Wayland) + visor (WebKitGTK) en tty1 (lo llama el perfil de inicio de sesión)
//!   wsession   cliente de labwc: acceso, solhd y la aplicación
//!   acceso     pantalla de contraseña (PAM) al iniciar la sesión, antes del escritorio
//!   app        la aplicación del kiosk: solhd + el visor (solh-visor, GTK 4 + WebKitGTK 6.0) a pantalla completa
//!   pantalla   la resolución sigue al tamaño de la ventana del anfitrión
//!   monitores [aplicar|quitar]  estado y acomodo de varios monitores
//!   precargar  lee por adelantado a la caché del kernel lo que el escritorio va a usar (con prioridad mínima)
//!   navegador  Pide al escritorio que abra el Navegador SOLH (una ventana del shell) y, si se da, una dirección: `navegador navegador [URL http/https]`
//!   bloquear   bloqueo de sesión (ext-session-lock + PAM)
//!   splash     fondo de transición hasta que el shell dibuja su primer cuadro
//!   vigia-bloqueo  bloquea por inactividad y con `loginctl lock-session`
use solh_sesion::*;

/// Dónde está el binario de root.
const ADMIN: &str = "/usr/local/sbin/solh-admin";
/// Subcomandos que antes estaban aquí y ahora son de `solh-admin`.
const DE_ADMIN: [&str; 7] = [
    "tienda",
    "driver-instalar",
    "impresora",
    "instalar",
    "initramfs-rapido",
    "drivers",
    "esp",
];

/// Compatibilidad con equipos instalados antes de separar los binarios: unidades de systemd de una sola vez (`solh-sesion drivers`,
/// `solh-sesion initramfs-rapido`) y el gancho de kernel (`zz-solh-esp`, un enlace a este binario). Solo si ya se es root: así no da
/// privilegios a nadie (sudoers ya no permite este binario). Devuelve el código de salida si no pudo pasar la orden.
fn pasar_a_admin(nombre: &str, args: &[String]) -> i32 {
    use std::os::unix::process::CommandExt;
    // SAFETY: getuid y geteuid no tienen precondiciones ni pueden fallar.
    if unsafe { libc::geteuid() } != 0 {
        let que = if nombre == "zz-solh-esp" {
            nombre
        } else {
            args.first().map_or("", String::as_str)
        };
        eprintln!(
            "«{que}» ahora es de solh-admin y necesita permisos de administrador: sudo {ADMIN} {}",
            args.join(" ")
        );
        return 2;
    }
    let error = std::process::Command::new(ADMIN)
        .arg0(nombre)
        .args(args)
        .exec();
    eprintln!("No se pudo ejecutar {ADMIN}: {error}");
    1
}

fn main() {
    let mut todos = std::env::args();
    let nombre = todos.next().unwrap_or_default();
    let args: Vec<String> = todos.collect();
    if nombre.rsplit('/').next() == Some("zz-solh-esp") {
        std::process::exit(pasar_a_admin("zz-solh-esp", &args));
    }
    let resto = &args.get(1..).unwrap_or(&[]).to_vec();
    let codigo = match args.first().map(String::as_str) {
        Some("kiosk") => kiosk::ejecutar(),
        Some("wsession") => wsession::ejecutar(),
        Some("acceso") => acceso::ejecutar(),
        Some("app") => app::ejecutar(),
        Some("volumen-osd") if resto.is_empty() => volumen::ejecutar(),
        Some("pantalla") => pantalla::ejecutar(),
        Some("precargar") => precarga::ejecutar(),
        Some("navegador") => navegador::ejecutar(resto),
        Some("bloquear") => bloquear::ejecutar(),
        Some("splash") => splash::ejecutar(),
        Some("vigia-bloqueo") => vigia::ejecutar(resto),
        Some("lan-mouse") => lan_mouse::ejecutar(),
        Some("carpeta-otro") => carpeta_otro::ejecutar(),
        Some("monitores") => pantalla::monitores_cli(resto),
        Some(otro) if DE_ADMIN.contains(&otro) => pasar_a_admin("solh-admin", &args),
        _ => {
            eprintln!("Uso: solh-sesion kiosk|wsession|acceso|app|pantalla|monitores|precargar|navegador APP|bloquear|splash|vigia-bloqueo|lan-mouse|carpeta-otro|volumen-osd");
            2
        }
    };
    std::process::exit(codigo);
}
