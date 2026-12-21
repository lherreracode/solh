//! solh-visor: la ventana del escritorio de SOLH sobre CEF (Chromium embebido).
//!
//! Modos: el escritorio (por omisión), `--archivo-local`, `--imprimir-pdf` y `--alt-tab`. Los subprocesos de CEF (dibujo, GPU,
//! red) son este mismo ejecutable con `--type=…`: se atienden antes de mirar el modo.
mod alt_tab;
#[cfg(feature = "gui")]
mod archivo_local;
mod captura;
#[cfg(feature = "gui")]
mod dialogo_archivos;
mod dialogo_clave;
#[cfg(feature = "gui")]
mod dialogo_salir;
mod gpu;
#[cfg(feature = "gui")]
mod imprimir;
#[cfg(feature = "gui")]
mod imprimir_pdf;
#[cfg(feature = "gui")]
mod motor;
#[cfg(feature = "gui")]
mod navegador;
mod pantalla_compartida;
mod politica;
#[cfg(feature = "gui")]
mod soltar;
#[cfg(feature = "gui")]
mod sso_vpn;
#[cfg(feature = "gui")]
mod visor;
#[cfg(feature = "gui")]
mod vistas;
#[cfg(feature = "gui")]
mod webapps;

/// Manda la señal de Alt+Tab al escritorio, sin tocar los subprocesos de CEF (dibujo, GPU, red): son este mismo programa (`comm` = `solh-visor`) con `--type=…` y SIGUSR1 los
/// mataría. Solo recibe la señal el proceso principal del escritorio.
fn avisar(senal: libc::c_int, orden: &str) -> i32 {
    let proc_ = std::path::Path::new("/proc");
    // SAFETY: `getuid` no recibe argumentos y no puede fallar.
    let uid = unsafe { libc::getuid() };
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_default();
    let pids: Vec<u32> = alt_tab::visores(proc_, uid, &display, std::process::id())
        .into_iter()
        .filter(|pid| {
            std::fs::read(proc_.join(pid.to_string()).join("cmdline"))
                .is_ok_and(|c| !c.split(|b| *b == 0).any(|a| a.starts_with(b"--type=")))
        })
        .collect();
    if pids.is_empty() {
        eprintln!("solh-visor {orden}: no hay un escritorio abierto.");
        return 1;
    }
    for pid in pids {
        // SAFETY: `kill` no toca memoria; `visores` solo devuelve visores del mismo usuario (y del mismo WAYLAND_DISPLAY si se puede leer), nunca este proceso.
        unsafe { libc::kill(pid as libc::pid_t, senal) };
    }
    0
}

fn main() {
    // `solh-visor --alt-tab [atras]`: lo ejecuta labwc con Alt+Tab. No abre ninguna ventana ni carga CEF: solo avisa al visor que ya corre.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--alt-tab") {
        let atras = args.get(1).map(String::as_str) == Some("atras");
        let senal = if atras { libc::SIGUSR2 } else { libc::SIGUSR1 };
        std::process::exit(avisar(senal, "--alt-tab"));
    }
    if args.first().map(String::as_str) == Some("--cerrar-ventana") {
        std::process::exit(avisar(libc::SIGURG, "--cerrar-ventana"));
    }
    #[cfg(feature = "gui")]
    {
        if let Some(codigo) = motor::subproceso() {
            std::process::exit(codigo);
        }
        let mut resto = std::env::args_os().skip(1);
        let codigo = match resto.next().as_deref() {
            Some(a) if a == "--archivo-local" => {
                archivo_local::ejecutar(&resto.collect::<Vec<_>>())
            }
            Some(a) if a == "--sso-vpn" => sso_vpn::ejecutar(&resto.collect::<Vec<_>>()),
            Some(a) if a == "--imprimir-pdf" => imprimir_pdf::ejecutar(&resto.collect::<Vec<_>>()),
            _ => visor::ejecutar(),
        };
        std::process::exit(codigo);
    }
    #[cfg(not(feature = "gui"))]
    {
        eprintln!("solh-visor se compiló sin la función «gui»: no hay ventana que mostrar.");
        std::process::exit(2);
    }
}

#[cfg(all(test, not(feature = "gui")))]
#[path = "navegador/orden.rs"]
mod navegador_orden;
