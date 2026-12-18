//! Cliente de labwc (`labwc -S "solh-sesion wsession"`): la sesión gráfica. Primero la pantalla de contraseña (si corresponde), que tapa todo
//! con `ext-session-lock`; mientras tanto la precarga y `solhd`; y solo con la contraseña correcta corre `solh-sesion app` hasta que termina. Al salir, labwc se
//! cierra solo (opción `-S`), así que el supervisor (`kiosk`) reintenta.
use crate::util::*;
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub fn ejecutar() -> i32 {
    // Lo primero: el bloqueo. Con contraseña, el escritorio nace ya tapado: la pantalla de acceso sale sobre el fondo de SOLH y el resto del arranque (solhd, ajustes)
    // sigue en paralelo; el escritorio no se abre hasta que se escribe la contraseña correcta.
    let mut acceso = if crate::acceso::necesario() {
        println!("{} Pidiendo la contraseña antes del escritorio.", hora());
        match Command::new(yo())
            .arg("acceso")
            .stdin(Stdio::null())
            .spawn()
        {
            Ok(h) => Some(h),
            // Si debía pedirse la contraseña y no se puede, no se deja pasar.
            Err(error) => {
                eprintln!("No se pudo iniciar la pantalla de acceso: {error}");
                return 1;
            }
        }
    } else {
        None
    };
    // Mientras tanto (y con prioridad mínima), los archivos del escritorio pasan a la caché de memoria: desde un USB es lo más lento.
    let _ = en_segundo_plano(Command::new(yo()).arg("precargar").stdin(Stdio::null()));
    if acceso.is_none() && std::env::var_os("SOLH_ARRANQUE_LISTO").is_some() {
        println!("{} labwc listo; iniciando splash de transición.", hora());
        let _ = en_segundo_plano(Command::new(yo()).arg("splash").stdin(Stdio::null()));
    }
    let bin = bin_dir();
    // La sesión y las variables gráficas que importan solhd y el resto (labwc las exporta a sus hijos: WAYLAND_DISPLAY y, para los programas de X, DISPLAY).
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let _ = solh_comun::sesion::escribir(
        &ejecucion_dir(),
        &[
            ("WAYLAND_DISPLAY", &env("WAYLAND_DISPLAY")),
            ("DISPLAY", &env("DISPLAY")),
        ],
    );
    // Portals are D-Bus activated: import the compositor's environment before any web view.
    // Never mark capture ready if the interactive selector or activation environment is missing.
    std::env::remove_var("SOLH_SCREENCAST_PORTAL");
    let portal_files = [
        "/usr/bin/slurp",
        "/usr/lib/solh/solh-screen-chooser",
        "/etc/xdg/xdg-desktop-portal-wlr/SOLH",
        "/usr/share/xdg-desktop-portal/solh-portals.conf",
    ];
    if portal_files.iter().all(|p| Path::new(p).is_file())
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
    {
        match Command::new("dbus-update-activation-environment")
            .args([
                "--systemd",
                "WAYLAND_DISPLAY",
                "DISPLAY",
                "XDG_CURRENT_DESKTOP",
                "XDG_SESSION_TYPE",
            ])
            .status()
        {
            Ok(status) if status.success() => std::env::set_var("SOLH_SCREENCAST_PORTAL", "1"),
            result => eprintln!(
                "Screen sharing unavailable: portal environment import failed: {result:?}"
            ),
        }
    }
    let mut solhd = match iniciar_solhd(&bin, &ejecucion_dir()) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("No se pudo iniciar solhd: {e}");
            return 1;
        }
    };
    // Varios monitores: se acomodan según lo que dejó Ajustes (`pantalla-distribucion` y `pantalla-principal`) antes de que se escriba la contraseña. Con uno solo no hace nada.
    if let Ok(c) = solh_wayland::Conn::abrir() {
        crate::pantalla::acomodar_monitores(&c);
    }
    // Bloqueo por inactividad y por `loginctl lock-session`, y apagado de los monitores.
    let _ = en_segundo_plano(
        Command::new(bin.join("solh-sesion"))
            .arg("vigia-bloqueo")
            .stdin(Stdio::null()),
    );
    // Equipos enlazados: mouse y teclado compartidos. Sin equipo enlazado no deja nada corriendo (ver lan_mouse.rs).
    let _ = en_segundo_plano(
        Command::new(bin.join("solh-sesion"))
            .arg("lan-mouse")
            .stdin(Stdio::null()),
    );
    // Equipos enlazados: monta la carpeta compartida del otro equipo en ~/Equipos/<nombre> si se usa (ver carpeta_otro.rs).
    let _ = en_segundo_plano(
        Command::new(bin.join("solh-sesion"))
            .arg("carpeta-otro")
            .stdin(Stdio::null()),
    );
    // Sin contraseña correcta no hay escritorio. Si la pantalla de acceso falla, se cierra la sesión (no se deja pasar).
    if let Some(mut hijo) = acceso.take() {
        let ok = hijo.wait().is_ok_and(|s| s.success());
        if !ok {
            eprintln!(
                "{} La pantalla de acceso terminó sin autenticar; se cierra la sesión.",
                hora()
            );
            parar(&mut solhd);
            return 1;
        }
        println!("{} Contraseña correcta.", hora());
        // Con dos GPU, el monitor de la NVIDIA podía quedar en negro al cerrarse la pantalla de acceso. Volver a aplicar la configuración de
        // las salidas lo recupera; se espera un momento para que el escritorio ya esté a la vista.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(2));
            match solh_wayland::Conn::abrir().and_then(|c| crate::pantalla::reactivar_salidas(&c)) {
                Ok(()) => println!("{} Salidas reactivadas tras el acceso.", hora()),
                Err(e) => eprintln!("{} No se pudieron reactivar las salidas: {e}", hora()),
            }
        });
        if std::env::var_os("SOLH_ARRANQUE_LISTO").is_some() {
            let _ = en_segundo_plano(Command::new(yo()).arg("splash").stdin(Stdio::null()));
        }
    }
    let codigo = match Command::new(bin.join("solh-sesion")).arg("app").status() {
        Ok(estado) => codigo(estado),
        Err(e) => {
            eprintln!("No se pudo iniciar la aplicación: {e}");
            127
        }
    };
    parar(&mut solhd);
    codigo
}

/// Arranca `solhd` borrando antes el token viejo; `solh-sesion app` espera el token nuevo en `ejecucion/solh.token`.
pub fn iniciar_solhd(bin: &Path, ejecucion: &Path) -> std::io::Result<Child> {
    let token = ejecucion.join("solh.token");
    let _ = std::fs::remove_file(&token);
    let estaticos =
        std::env::var("SOLH_ESTATICOS").unwrap_or_else(|_| "/usr/share/solh/shell".into());
    let mut o = Command::new(bin.join("solhd"));
    o.arg("--archivo-token")
        .arg(&token)
        .arg("--estaticos")
        .arg(&estaticos)
        .stdin(Stdio::null());
    if let Ok(l) = registro(&estado_dir().join("solhd.log")) {
        o.stdout(l.try_clone().unwrap()).stderr(l);
    }
    o.spawn()
}

pub fn parar(h: &mut Child) {
    // SAFETY: kill solo envía una señal: no accede a la memoria del proceso. El pid es el de un hijo propio que aún no se esperó, así que no se pudo reutilizar.
    unsafe { libc::kill(h.id() as i32, libc::SIGTERM) };
    let _ = h.wait();
}
