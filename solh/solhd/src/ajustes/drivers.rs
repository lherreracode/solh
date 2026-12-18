//! Ajustes → Drivers: qué controladores y firmware necesita este equipo (según su hardware) y cuáles faltan. La tabla y la detección son de `solh_comun::drivers`;
//! aquí solo se consulta dpkg (sin privilegios) y, al pulsar «Instalar», se llama a `sudo -n solh-admin driver-instalar ID`, que vuelve a comprobar que el equipo
//! lo necesita y es quien ejecuta apt. Comparte el «ocupado» de la Tienda (apt toma un cerrojo) y el registro de trabajos para mostrar el avance.
use super::*;
use crate::lecturas::Equipo;
use solh_comun::drivers as d;
use std::sync::atomic::Ordering;

/// ¿Está instalado el paquete? En simulado responde el estado de ejemplo (`simulacion::instalado_de_ejemplo`).
fn instalado(paquete: &str, sis: &Sistema) -> bool {
    let de_ejemplo = crate::simulacion::instalado(paquete);
    let orden = Orden::nueva("dpkg-query")
        .args(["-W", "-f", "${Status}", paquete])
        .plazo(Duration::from_secs(5))
        .si_simula("install ok installed")
        .falla_si_simula(!de_ejemplo);
    sis.ejecutar(&orden)
        .is_ok_and(|s| s.contains("install ok installed"))
}

/// Nombre legible de un dispositivo PCI (`lspci -mm`), o sus ids si no está `lspci`.
fn nombre_pci(x: &d::Dispositivo, sis: &Sistema) -> String {
    let predeterminado = format!("Dispositivo {:04x}:{:04x}", x.vendor, x.device);
    let ejemplo = format!(
        "{} \"SMBus\" \"Intel Corporation\" \"Controlador SMBus (simulado)\" -r00 \"\" \"\"",
        x.ranura
    );
    let orden = Orden::nueva("lspci")
        .args(["-s", &x.ranura, "-mm"])
        .plazo(Duration::from_secs(3))
        .si_simula(ejemplo);
    sis.ejecutar(&orden)
        .ok()
        .and_then(|t| {
            let c: Vec<&str> = t.lines().next()?.split('"').skip(1).step_by(2).collect();
            Some(format!("{} {}", c.get(1)?, c.get(2)?))
        })
        .unwrap_or(predeterminado)
}

pub fn drivers(sis: &Sistema, equipo: &Equipo) -> Value {
    let h = equipo.hardware();
    let items: Vec<Value> = d::necesarios(&h.pci, &h.usb, &h.cpuinfo).into_iter().map(|(r, motivo)| json!({
        "id": r.id, "nombre": r.nombre, "detalle": r.detalle, "motivo": motivo, "paquetes": r.paquetes, "instalado": r.paquetes.iter().all(|p| instalado(p, sis)), "reinicio": r.reinicio,
    })).collect();
    // Without a driver: what the computer needs (`sin_controlador`, shown as a problem) apart from chipset parts that never use one (`no_necesitan`).
    let (sin, no_necesitan): (Vec<_>, Vec<_>) = d::sin_controlador(&h.pci)
        .into_iter()
        .partition(|x| d::importante(x.clase));
    let nombres = |v: Vec<&d::Dispositivo>| -> Vec<String> {
        v.into_iter().map(|x| nombre_pci(x, sis)).collect()
    };
    json!({"disponible": true, "simulado": sis.simulado(), "ocupado": crate::tienda::OCUPADO.load(Ordering::SeqCst), "items": items,
        "sin_controlador": nombres(sin), "no_necesitan": nombres(no_necesitan)})
}

/// Lo que escribe el ayudante en `--simular` (con el mismo formato que apt).
const INSTALACION_SIMULADA: &str = "[simulado] Leyendo la lista de paquetes…\n[simulado] Descargando…\n[simulado] Configurando…\n[simulado] Listo.";

pub fn instalar(id: &str, sis: &Sistema) -> Resultado {
    let Some(regla) = d::regla(id) else {
        return Err(Error::Http(400, "Ese driver no existe.".into()));
    };
    if crate::tienda::OCUPADO.swap(true, Ordering::SeqCst) {
        return Err(Error::Http(
            409,
            "Ya hay una instalación en curso: esperá a que termine.".into(),
        ));
    }
    let (trabajo, t) = crate::trabajos::nuevo_trabajo();
    let ayudante =
        std::env::var("SOLH_AYUDANTE").unwrap_or_else(|_| "/usr/local/sbin/solh-admin".into());
    // El ayudante vuelve a comprobar que el equipo necesita ese driver y es quien ejecuta apt. Sin plazo práctico: apt tarda lo que tarda.
    let orden = Orden::sudo([ayudante.as_str(), "driver-instalar", id])
        .plazo(Duration::from_secs(6 * 3600))
        .si_simula(INSTALACION_SIMULADA)
        .al_simular(move || {
            crate::simulacion::instalado_de_ejemplo()
                .extend(regla.paquetes.iter().map(|p| p.to_string()))
        });
    let sis = sis.clone();
    std::thread::spawn(move || {
        let libera = crate::tienda::Libera;
        // `seguir` termina cuando termina el ayudante, aunque apt deje un proceso con la tubería abierta (antes el botón se quedaba en «Instalando…»).
        let ok = match sis.seguir(&orden, &mut |_, l| {
            crate::trabajos::linea(&t, l.to_string())
        }) {
            Ok(()) => true,
            Err(Fallo::NoArranco(e)) => {
                crate::trabajos::linea(&t, format!("No se pudo ejecutar el ayudante: {e}"));
                false
            }
            Err(_) => {
                crate::trabajos::linea(&t, "La instalación no se pudo completar.".into());
                false
            }
        };
        drop(libera);
        crate::trabajos::terminar(&t, ok);
    });
    Ok(json!({ "trabajo": trabajo }))
}

