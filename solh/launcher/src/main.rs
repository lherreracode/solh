//! Lanzador de consola de SOLH. Arranca una imagen ya construida con QEMU. Los valores salen de solh.json; las opciones de la
//! línea de comandos los sustituyen. Nunca construye ni instala nada de la imagen.
mod config;
#[cfg(target_os = "linux")]
mod luks;
mod manifiesto;
mod opciones;
mod portable;
mod qemu;
mod sistema;
#[cfg(target_os = "linux")]
mod usb;

use std::process::exit;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // Subcomando interno del proceso de construcción: solh --manifiesto SALIDA ARQ PERFIL
    if args.first().map(String::as_str) == Some("--manifiesto") {
        match args.as_slice() {
            [_, salida, arq, perfil] => {
                match manifiesto::escribir(std::path::Path::new(salida), arq, perfil) {
                    Ok(()) => return,
                    Err(m) => {
                        eprintln!("SOLH: {m}");
                        exit(1)
                    }
                }
            }
            _ => {
                eprintln!("Uso: solh --manifiesto SALIDA ARQ PERFIL");
                exit(2)
            }
        }
    }
    // Preparar un medio USB arrancable: solh usb listar | solh usb grabar IMAGEN /dev/sdX (solo Linux).
    if args.first().map(String::as_str) == Some("usb") {
        #[cfg(target_os = "linux")]
        match usb::principal(&args[1..]) {
            Ok(c) => exit(c),
            Err(m) => {
                eprintln!("SOLH: {m}");
                exit(1)
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            eprintln!("SOLH: preparar un USB arrancable solo está disponible en Linux.");
            exit(1)
        }
    }
    let mut s = sistema::Real;
    let paquete = std::env::current_exe()
        .ok()
        .and_then(|ruta| portable::Paquete::detectar(&ruta));
    match qemu::principal_con_paquete(&args, &mut s, paquete.as_ref()) {
        Ok(c) => exit(c),
        Err(m) => {
            eprintln!("SOLH: {m}");
            exit(1)
        }
    }
}
