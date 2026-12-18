//! `empaquetar-shell RUTA_AL_SHELL`: ver `solh_comun::empaquetado`.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [ruta] = args.as_slice() else {
        eprintln!("Uso: empaquetar-shell RUTA_AL_SHELL");
        std::process::exit(2);
    };
    match solh_comun::empaquetado::empaquetar(std::path::Path::new(ruta)) {
        Ok(mensaje) => println!("{mensaje}"),
        Err(e) => {
            eprintln!("empaquetar-shell: {e}");
            std::process::exit(1);
        }
    }
}
