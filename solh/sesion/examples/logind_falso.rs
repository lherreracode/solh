//! Utilidad de prueba (no se instala): se hace pasar por logind en el bus del sistema y emite la señal `Lock` de una sesión.
//! Uso: `logind_falso ID_DE_SESION…` — por cada identificador emite Lock (una vez por segundo) y termina.
use std::time::Duration;

fn main() {
    let ids: Vec<String> = std::env::args().skip(1).collect();
    zbus::block_on(async {
        let c = zbus::connection::Builder::system()
            .name("org.freedesktop.login1")
            .build()
            .await
            .expect("no se pudo ofrecer org.freedesktop.login1");
        for id in ids {
            let ruta = format!(
                "/org/freedesktop/login1/session/{}",
                id.bytes()
                    .enumerate()
                    .map(
                        |(i, b)| if b.is_ascii_alphabetic() || (b.is_ascii_digit() && i > 0) {
                            (b as char).to_string()
                        } else {
                            format!("_{b:02x}")
                        }
                    )
                    .collect::<String>()
            );
            c.emit_signal(
                None::<&str>,
                ruta.as_str(),
                "org.freedesktop.login1.Session",
                "Lock",
                &(),
            )
            .await
            .expect("emit_signal");
            println!("Lock emitida en {ruta}");
            std::thread::sleep(Duration::from_millis(1000));
        }
    });
}
