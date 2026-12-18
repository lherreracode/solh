//! `solh-admin ssh activar|apagar` (Ajustes → Bloqueo). No está en sudoers sin contraseña: solhd lo llama con `sudo -k -S`, así que
//! abrir el equipo a la red siempre exige la contraseña. El puerto se abre y se cierra con un fragmento que incluye `/etc/nftables.conf`.
use std::fs;
use std::path::Path;
use std::process::Command;

const REGLAS: &str = "/etc/solh/nftables.d";

fn aplicar(
    activar: bool,
    reglas: &Path,
    correr: &mut dyn FnMut(&[&str]) -> bool,
) -> Result<(), String> {
    let regla = reglas.join("ssh.nft");
    if activar {
        if !correr(&["enable", "--now", "ssh.service"]) {
            return Err("No se pudo activar SSH.".into());
        }
        fs::create_dir_all(reglas)
            .and_then(|()| fs::write(&regla, "tcp dport 22 accept\n"))
            .map_err(|e| format!("No se pudo abrir el puerto 22: {e}"))?;
    } else {
        // El socket primero, para que no vuelva a levantar el servicio. Puede no existir: lo que cuenta es que no quede escuchando.
        correr(&["disable", "--now", "ssh.socket"]);
        if !correr(&["disable", "--now", "ssh.service"]) {
            return Err("No se pudo apagar SSH.".into());
        }
        if correr(&["is-active", "--quiet", "ssh.socket"]) {
            return Err("El socket de SSH sigue activo.".into());
        }
        match fs::remove_file(&regla) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("No se pudo cerrar el puerto 22: {e}"))
            }
            _ => {}
        }
    }
    if correr(&["is-active", "--quiet", "nftables.service"])
        && !correr(&["reload", "nftables.service"])
    {
        return Err("SSH cambió, pero no se pudo recargar el firewall.".into());
    }
    Ok(())
}

pub fn ejecutar_cli(args: &[String]) -> i32 {
    let activar = match args {
        [a] if a == "activar" => true,
        [a] if a == "apagar" => false,
        _ => {
            eprintln!("Uso: solh-admin ssh activar|apagar");
            return 2;
        }
    };
    let mut systemctl = |a: &[&str]| {
        Command::new("/usr/bin/systemctl")
            .args(a)
            .status()
            .is_ok_and(|s| s.success())
    };
    match aplicar(activar, Path::new(REGLAS), &mut systemctl) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

