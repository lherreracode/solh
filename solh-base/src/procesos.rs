//! Procesos hijos: esperar, vigilar y matar con todo su grupo. Es la única copia: `solh/comun` (`solh_comun::procesos`) y `solh-complemento` la reexportan.
//!
//! Regla: quien lanza un proceso lo espera o lo mata con estas funciones, nunca con `kill()`/`wait()` sueltos.
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

/// Pone el hijo en un grupo de procesos propio: al matarlo con [`matar`] caen también sus descendientes (renderers, ayudantes…).
pub fn en_grupo(orden: &mut Command) -> &mut Command {
    orden.process_group(0)
}

/// Mata el hijo (y su grupo, si lo encabeza: ver [`en_grupo`]) y lo cosecha para que no quede zombi.
pub fn matar(hijo: &mut Child) {
    let pid = hijo.id() as libc::pid_t;
    // SAFETY: getpgid y kill solo reciben números; si el proceso ya no existe devuelven -1 sin efectos.
    if pid > 1 && unsafe { libc::getpgid(pid) } == pid {
        // SAFETY: `kill` no toca memoria. El hijo todavía no se cosechó (el `wait` va después), así que su PID y su grupo no pueden ser de otro.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = hijo.kill();
    let _ = hijo.wait();
}

/// Igual que [`matar`], pero la cosecha va en otro hilo: para quien no puede quedarse esperando (una petición HTTP).
pub fn matar_sin_esperar(mut hijo: Child) {
    let pid = hijo.id() as libc::pid_t;
    // SAFETY: ver `matar`.
    if pid > 1 && unsafe { libc::getpgid(pid) } == pid {
        // SAFETY: ver `matar` (la cosecha va después, en otro hilo).
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = hijo.kill();
    std::thread::spawn(move || {
        let _ = hijo.wait();
    });
}

/// Espera a que el hijo termine, como mucho `plazo`. `None` si no terminó a tiempo (el hijo sigue vivo: decide quien llama).
/// Un pidfd de Linux se vuelve legible cuando termina el hijo, incluso si ya terminó antes de entrar en poll; si el núcleo no lo
/// ofrece, se sondea.
pub fn esperar(hijo: &mut Child, plazo: Duration) -> std::io::Result<Option<ExitStatus>> {
    let inicio = Instant::now();
    // SAFETY: pidfd_open recibe el PID del hijo y devuelve un descriptor propio o -1.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, hijo.id() as libc::pid_t, 0u32) };
    // SAFETY: solo se toma posesión de un descriptor devuelto con éxito.
    let pidfd = (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd as i32) });
    loop {
        if let Some(estado) = hijo.try_wait()? {
            return Ok(Some(estado));
        }
        let restante = plazo.saturating_sub(inicio.elapsed());
        if restante.is_zero() {
            return Ok(None);
        }
        if let Some(fd) = &pidfd {
            let mut evento = libc::pollfd {
                fd: fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let ms = restante
                .as_nanos()
                .div_ceil(1_000_000)
                .min(i32::MAX as u128) as i32;
            // SAFETY: `evento` vive durante la llamada y contiene un descriptor abierto.
            if unsafe { libc::poll(&mut evento, 1, ms) } < 0 {
                let e = std::io::Error::last_os_error();
                if e.kind() != std::io::ErrorKind::Interrupted {
                    return Err(e);
                }
            }
        } else {
            std::thread::sleep(restante.min(Duration::from_millis(15)));
        }
    }
}

/// Cómo terminó una espera vigilada con [`vigilar`].
#[derive(Debug)]
pub enum Fin<E> {
    /// El hijo terminó solo.
    Termino(ExitStatus),
    /// Se venció el plazo: el hijo ya fue matado.
    Vencio,
    /// El paso pidió cortar (tarea cancelada, sin avance…): el hijo ya fue matado.
    Cortado(E),
}

/// Espera al hijo con un plazo total, llamando a `paso` cada `intervalo` (para informar progreso o cancelar). Si se vence el plazo o
/// `paso` devuelve error, mata al hijo antes de volver: nunca queda vivo. Un error al consultar el hijo también lo mata.
pub fn vigilar<E>(
    hijo: &mut Child,
    plazo: Duration,
    intervalo: Duration,
    mut paso: impl FnMut() -> Result<(), E>,
) -> std::io::Result<Fin<E>> {
    let inicio = Instant::now();
    loop {
        if let Err(e) = paso() {
            matar(hijo);
            return Ok(Fin::Cortado(e));
        }
        let restante = plazo.saturating_sub(inicio.elapsed());
        match esperar(hijo, intervalo.min(restante)) {
            Ok(Some(estado)) => return Ok(Fin::Termino(estado)),
            Ok(None) if restante.is_zero() || inicio.elapsed() >= plazo => {
                matar(hijo);
                return Ok(Fin::Vencio);
            }
            Ok(None) => {}
            Err(e) => {
                matar(hijo);
                return Err(e);
            }
        }
    }
}
