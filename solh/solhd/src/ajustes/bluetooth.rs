//! Ajustes → Bluetooth y el interruptor del centro de control. Todo pasa por `bluetoothctl`, que habla con `bluetoothd` por D-Bus como el usuario de la sesión
//! (sin privilegios). Encender y apagar además bloquea o desbloquea la radio con `rfkill`, si hay permiso, para que el apagado sobreviva un reinicio.
//! Emparejar va como trabajo: al emparejar un teclado, BlueZ muestra un código que hay que escribir en él, y el escritorio lo lee del registro mientras tanto.
//! La única entrada del usuario es la dirección del dispositivo, que se valida antes de usarla.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

/// Un adaptador atiende una sola búsqueda o emparejamiento a la vez.
static OCUPADO: AtomicBool = AtomicBool::new(false);

struct Libera;
impl Drop for Libera {
    fn drop(&mut self) {
        OCUPADO.store(false, Ordering::SeqCst);
    }
}

fn ocupar() -> Result<Libera, Error> {
    if OCUPADO.swap(true, Ordering::SeqCst) {
        return Err(Error::Http(
            409,
            "Bluetooth está ocupado: esperá a que termine.".into(),
        ));
    }
    Ok(Libera)
}

/// Máximo de dispositivos que se consultan de una vez (en un lugar concurrido aparecen cientos).
const MAX_DISPOSITIVOS: usize = 40;

// Lo que responde `bluetoothctl` en `--simular`: unos auriculares conectados y un teclado sin emparejar.
const SHOW_SIMULADO: &str = "Controller 00:11:22:33:44:55 (public)\n\tPowered: yes\n";
const DEVICES_SIMULADO: &str = "Device AA:BB:CC:DD:EE:01 Auriculares de ejemplo\nDevice AA:BB:CC:DD:EE:02 Teclado de ejemplo\n";

fn info_simulada(mac: &str) -> &'static str {
    if mac.ends_with("01") {
        "\tAlias: Auriculares de ejemplo\n\tIcon: audio-headset\n\tPaired: yes\n\tConnected: yes\n"
    } else {
        "\tAlias: Teclado de ejemplo\n\tIcon: input-keyboard\n\tPaired: no\n\tConnected: no\n"
    }
}

/// `AA:BB:CC:DD:EE:FF`.
fn direccion_valida(d: &str) -> bool {
    d.len() == 17
        && d.bytes().enumerate().all(|(i, b)| {
            if i % 3 == 2 {
                b == b':'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

/// Quita los colores y los caracteres de control que `bluetoothctl` mezcla en su salida.
fn limpiar_linea(l: &str) -> String {
    let mut r = String::new();
    let mut c = l.chars();
    while let Some(x) = c.next() {
        if x == '\u{1b}' {
            for y in c.by_ref() {
                if y.is_ascii_alphabetic() {
                    break;
                }
            }
        } else if !x.is_control() || x == '\t' {
            r.push(x);
        }
    }
    r
}

fn orden(args: &[&str], plazo: u64, simulada: &str) -> Orden {
    Orden::nueva("bluetoothctl")
        .args(args)
        .env("LC_ALL", "C")
        .plazo(Duration::from_secs(plazo))
        .si_simula(simulada)
}

fn consultar(sis: &Sistema, args: &[&str], simulada: &str) -> Result<String, Fallo> {
    sis.ejecutar(&orden(args, 6, simulada))
        .map(|t| t.lines().map(limpiar_linea).collect::<Vec<_>>().join("\n"))
}

/// El valor de `Clave: valor` en la salida de `show` o `info`.
fn campo<'a>(t: &'a str, clave: &str) -> Option<&'a str> {
    t.lines()
        .find_map(|l| l.trim().strip_prefix(clave)?.strip_prefix(':'))
        .map(str::trim)
}

/// Encendido o no, o «no disponible» si falta BlueZ, no está en marcha o no hay adaptador.
fn adaptador(sis: &Sistema) -> Result<bool, Value> {
    match consultar(sis, &["show"], SHOW_SIMULADO) {
        Err(Fallo::NoArranco(e)) if e.starts_with("Falta") => {
            Err(json!({"disponible": false, "falta_bluez": true,
            "motivo": "falta el servicio Bluetooth. Instalalo desde Ajustes → Drivers: aparece si el equipo tiene adaptador."}))
        }
        Ok(t) => campo(&t, "Powered")
            .map(|v| v == "yes")
            .ok_or_else(|| no_disponible("no se detectó ningún adaptador Bluetooth.")),
        Err(_) => Err(no_disponible(
            "el servicio Bluetooth no responde o no hay adaptador.",
        )),
    }
}

/// Las líneas `Device <dirección> <nombre>`.
fn leer_dispositivos(t: &str) -> Vec<(String, String)> {
    t.lines()
        .filter_map(|l| l.trim().strip_prefix("Device ")?.split_once(' '))
        .filter(|(mac, _)| direccion_valida(mac))
        .map(|(mac, nombre)| (mac.to_string(), nombre.trim().to_string()))
        .collect()
}

fn dispositivos(sis: &Sistema) -> Vec<Value> {
    let Ok(t) = consultar(sis, &["devices"], DEVICES_SIMULADO) else {
        return Vec::new();
    };
    let mut lista = leer_dispositivos(&t);
    // Los que no dan nombre (se muestran con su dirección y guiones) no le dicen nada a nadie: van al final, y si no están emparejados no se muestran.
    lista.sort_by_key(|(mac, nombre)| *nombre == mac.replace(':', "-"));
    let mut v: Vec<Value> = lista
        .into_iter()
        .take(MAX_DISPOSITIVOS)
        .filter_map(|(mac, nombre)| {
            let info = consultar(sis, &["info", &mac], info_simulada(&mac)).ok()?;
            let es = |k: &str| campo(&info, k) == Some("yes");
            let emparejado = es("Paired");
            if !emparejado && nombre == mac.replace(':', "-") {
                return None;
            }
            Some(json!({"direccion": mac, "nombre": campo(&info, "Alias").unwrap_or(&nombre), "tipo": campo(&info, "Icon").unwrap_or(""),
                "emparejado": emparejado, "conectado": es("Connected")}))
        })
        .collect();
    v.sort_by_key(|d| (d["conectado"] != true, d["emparejado"] != true));
    v
}

pub fn estado(sis: &Sistema) -> Value {
    match adaptador(sis) {
        Ok(encendido) => {
            json!({"disponible": true, "simulado": sis.simulado(), "encendido": encendido,
            "dispositivos": if encendido { dispositivos(sis) } else { Vec::new() }})
        }
        Err(e) => e,
    }
}

fn exigir(sis: &Sistema) -> Result<(), Error> {
    adaptador(sis).map(|_| ()).map_err(|e| {
        Error::Http(
            503,
            format!(
                "Bluetooth no disponible: {}",
                e["motivo"].as_str().unwrap_or("")
            ),
        )
    })
}

/// Corre una orden que cambia algo. `bluetoothctl` cuenta sus errores por la salida normal, así que se leen las líneas a medida que llegan.
fn hacer(sis: &Sistema, o: &Orden, anotar: &mut dyn FnMut(&str)) -> Result<(), String> {
    let mut falla = None;
    let r = sis.seguir(o, &mut |_, l| {
        let l = limpiar_linea(l);
        if l.contains("Failed to") || l.contains("not available") {
            falla = Some(explicar(&l));
        }
        anotar(&l);
    });
    match (falla, r) {
        (Some(f), _) => Err(f),
        (None, Ok(())) => Ok(()),
        (None, Err(Fallo::NoArranco(e))) => Err(e),
        (None, Err(_)) => {
            Err("El dispositivo no respondió. Comprobá que esté encendido y cerca.".into())
        }
    }
}

/// El error de BlueZ en palabras.
fn explicar(l: &str) -> String {
    let causas = [
        ("not available", "Ya no se ve el dispositivo: ponelo en modo de emparejamiento y volvé a buscar."),
        ("Authentication", "El dispositivo rechazó el emparejamiento. Ponelo de nuevo en modo de emparejamiento."),
        ("page-timeout", "El dispositivo no respondió. Comprobá que esté encendido y cerca."),
        ("profile-unavailable", "No hay quién atienda este dispositivo. Si es de audio, reiniciá el equipo después de instalar Bluetooth."),
        ("rfkill", "La radio está bloqueada (modo avión o tecla del equipo)."),
    ];
    causas
        .iter()
        .find(|(patron, _)| l.contains(patron))
        .map_or_else(|| l.trim().to_string(), |(_, texto)| texto.to_string())
}

pub fn encender(activo: bool, sis: &Sistema) -> Resultado {
    exigir(sis)?;
    // Sin permiso sobre /dev/rfkill (o sin el programa) se sigue igual: `power` basta hasta el próximo arranque.
    let rfkill = |que: &str| {
        let _ = sis.ejecutar(
            &Orden::nueva("rfkill")
                .args([que, "bluetooth"])
                .plazo(Duration::from_secs(5)),
        );
    };
    if activo {
        rfkill("unblock");
    }
    hacer(
        sis,
        &orden(&["power", if activo { "on" } else { "off" }], 10, ""),
        &mut |_| {},
    )
    .map_err(|e| Error::Http(500, e))?;
    if !activo {
        rfkill("block");
    }
    Ok(json!({"ok": true, "simulado": sis.simulado()}))
}

pub fn buscar(sis: &Sistema) -> Resultado {
    exigir(sis)?;
    let _libera = ocupar()?;
    // Termina con error al vencer su propio `--timeout` en algunas versiones: lo que importa es lo que quedó visto. BlueZ olvida los no emparejados a los 30 s,
    // así que se listan enseguida.
    let _ = sis.ejecutar(&orden(&["--timeout", "10", "scan", "on"], 20, ""));
    Ok(json!({"dispositivos": dispositivos(sis), "simulado": sis.simulado()}))
}

pub fn accion(accion: &str, direccion: &str, sis: &Sistema) -> Resultado {
    if !direccion_valida(direccion) {
        return Err(Error::Http(400, "Dirección Bluetooth no válida.".into()));
    }
    let verbo = match accion {
        "conectar" => "connect",
        "desconectar" => "disconnect",
        "olvidar" => "remove",
        _ => return Err(Error::Http(400, "Acción de Bluetooth no válida.".into())),
    };
    exigir(sis)?;
    hacer(sis, &orden(&[verbo, direccion], 30, ""), &mut |_| {})
        .map_err(|e| Error::Http(500, e))?;
    Ok(json!({"ok": true, "simulado": sis.simulado()}))
}

/// `bluetoothctl … pair`, con la salida línea a línea (`stdbuf`): el código de un teclado tiene que verse antes de que la orden termine.
fn orden_emparejar(direccion: &str) -> Orden {
    Orden::nueva("stdbuf")
        .args([
            "-oL",
            "bluetoothctl",
            "--agent",
            "DisplayOnly",
            "pair",
            direccion,
        ])
        .env("LC_ALL", "C")
        .plazo(Duration::from_secs(60))
        .si_simula("[agent] Passkey: 123456\nPairing successful")
}

/// Empareja, confía (para que se reconecte solo) y conecta.
fn emparejar_y_conectar(
    direccion: &str,
    sis: &Sistema,
    anotar: &mut dyn FnMut(&str),
) -> Result<(), String> {
    // Si BlueZ ya lo olvidó (pasaron más de 30 s desde la búsqueda), se vuelve a buscar.
    if consultar(sis, &["info", direccion], info_simulada(direccion)).is_err() {
        let _ = sis.ejecutar(&orden(&["--timeout", "8", "scan", "on"], 20, ""));
    }
    hacer(sis, &orden_emparejar(direccion), anotar)?;
    hacer(sis, &orden(&["trust", direccion], 10, ""), anotar)?;
    hacer(sis, &orden(&["connect", direccion], 30, ""), anotar)
}

pub fn emparejar(direccion: &str, sis: &Sistema) -> Resultado {
    if !direccion_valida(direccion) {
        return Err(Error::Http(400, "Dirección Bluetooth no válida.".into()));
    }
    exigir(sis)?;
    let libera = ocupar()?;
    let simulado = sis.simulado();
    let (trabajo, t) = crate::trabajos::nuevo_trabajo();
    let (sis, direccion) = (sis.clone(), direccion.to_string());
    std::thread::spawn(move || {
        let r = emparejar_y_conectar(&direccion, &sis, &mut |l| {
            crate::trabajos::linea(&t, l.to_string())
        });
        if let Err(e) = &r {
            // La última línea de un trabajo fallido es el motivo que se muestra.
            crate::trabajos::linea(&t, e.clone());
        }
        drop(libera);
        crate::trabajos::terminar(&t, r.is_ok());
    });
    Ok(json!({"trabajo": trabajo, "simulado": simulado}))
}

