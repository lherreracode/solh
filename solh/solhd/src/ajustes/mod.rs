//! Ajustes del sistema: hora, teclado, pantalla y red. Cada función valida sus datos, no usa shell y, si falta una
//! herramienta del sistema, responde "no disponible" con el motivo en vez de fallar o inventar datos.
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::ordenes::{Fallo, Orden, Sistema};
use crate::perfiles::Energia;
use crate::retroiluminacion::Brillo;
use crate::servidor_x::X;
use crate::wifi::Redes;
use crate::{respuesta_valor, sesion, wifi};
use serde_json::{json, Value};
use std::fs;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub(crate) fn rutas(
    p: &Peticion,
    sis: &Sistema,
    x: &X,
    energia: &Energia,
    w: &Redes,
    equipo: &crate::lecturas::Equipo,
    b: &Brillo,
) -> Option<Respuesta> {
    Some(match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/ajustes/hora") => Respuesta::json(200, hora().to_string()),
        ("GET", "/api/ajustes/hora/zonas") => Respuesta::json(200, lista_zonas().to_string()),
        (
            "POST",
            "/api/ajustes/hora/zona" | "/api/ajustes/hora/ntp" | "/api/ajustes/hora/fecha",
        ) => respuesta_valor(cambiar_hora(p, sis)),
        ("GET", "/api/ajustes/bloqueo") => Respuesta::json(200, bloqueo_estado().to_string()),
        ("POST", "/api/ajustes/bloqueo") => {
            respuesta_valor(fijar_bloqueo(p.param("minutos").unwrap_or(""), x))
        }
        ("GET", "/api/ajustes/avatar") => respuesta_valor(avatar::imagen()),
        ("GET", "/api/ajustes/avatar/estado") => Respuesta::json(200, avatar::estado().to_string()),
        ("POST", "/api/ajustes/avatar") => respuesta_valor(avatar::cambiar(&p.cuerpo, sis)),
        ("POST", "/api/ajustes/avatar/quitar") => respuesta_valor(avatar::quitar(sis)),
        ("POST", "/api/ajustes/clave") => respuesta_valor(cambiar_clave(&p.cuerpo, sis)),
        ("GET", "/api/ajustes/ssh") => Respuesta::json(200, ssh_estado(sis).to_string()),
        ("POST", "/api/ajustes/ssh") => respuesta_valor(cambiar_ssh(&p.cuerpo, sis)),
        ("GET", "/api/ajustes/teclado") => {
            Respuesta::json(200, teclado(p.param("layout")).to_string())
        }
        ("POST", "/api/ajustes/teclado") => {
            let layout = p.param("layout").unwrap_or("");
            let variante = p.param("variante").unwrap_or("");
            respuesta_valor(validar_teclado(layout, variante).and_then(|()| {
                guardar_teclado(layout, variante)?;
                Ok(json!({"ok": true, "simulado": sis.simulado()}))
            }))
        }
        ("GET", "/api/ajustes/pantalla") => Respuesta::json(200, pantalla(x, b, sis).to_string()),
        ("POST", "/api/ajustes/pantalla") => {
            let n = |k: &str| p.param(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            respuesta_valor(fijar_pantalla(
                p.param("salida").unwrap_or(""),
                n("ancho"),
                n("alto"),
                p.param("frecuencia").unwrap_or(""),
                p.param("rotacion").unwrap_or("normal"),
                x,
            ))
        }
        ("GET", "/api/ajustes/monitores") => Respuesta::json(200, monitores(x).to_string()),
        ("POST", "/api/ajustes/monitores/distribucion") => {
            respuesta_valor(pantalla_red::fijar_distribucion(
                p.param("posiciones").unwrap_or(""),
                p.param("guardar") == Some("1"),
                x,
            ))
        }
        ("POST", "/api/ajustes/monitores/principal") => {
            respuesta_valor(fijar_principal(p.param("salida").unwrap_or(""), x))
        }
        ("POST", "/api/ajustes/pantalla/brillo") => respuesta_valor(fijar_brillo(
            p.param("valor")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1000),
            b,
        )),
        ("GET", "/api/ajustes/sonido") => respuesta_valor(Ok(sesion::sonido(sis))),
        ("POST", "/api/ajustes/sonido") => {
            let direccion = p.param("direccion").unwrap_or("");
            let accion = p.param("accion").unwrap_or("");
            let valor = p.param("valor").unwrap_or("");
            respuesta_valor(
                validar_sonido(direccion, accion, valor)
                    .and_then(|()| sesion::cambiar_sonido(direccion, accion, valor, sis)),
            )
        }
        ("GET", "/api/ajustes/energia") => respuesta_valor(Ok(sesion::energia(energia))),
        ("POST", "/api/ajustes/energia/perfil") => respuesta_valor(sesion::fijar_perfil(
            p.param("perfil").unwrap_or(""),
            energia,
        )),
        ("GET", "/api/ajustes/wifi") => respuesta_valor(wifi::manejar("estado", &[], w)),
        ("POST", "/api/ajustes/wifi") => match p.param("accion").unwrap_or("") {
            accion @ ("estado" | "scan" | "radio" | "conectar" | "desconectar" | "olvidar"
            | "perfil") => respuesta_valor(wifi::manejar(accion, &p.cuerpo, w)),
            _ => Respuesta::error(400, "Acción Wi-Fi no válida."),
        },
        ("GET", "/api/ajustes/drivers") => {
            Respuesta::json(200, drivers::drivers(sis, equipo).to_string())
        }
        ("POST", "/api/ajustes/drivers/instalar") => {
            respuesta_valor(drivers::instalar(p.param("id").unwrap_or(""), sis))
        }
        ("GET", "/api/ajustes/impresoras") => {
            Respuesta::json(200, impresoras::estado(sis).to_string())
        }
        ("GET", "/api/ajustes/impresoras/dispositivos") => {
            respuesta_valor(impresoras::dispositivos(sis))
        }
        ("POST", "/api/ajustes/impresoras/agregar") => respuesta_valor(impresoras::agregar(
            p.param("uri").unwrap_or(""),
            p.param("driver").unwrap_or(""),
            p.param("descripcion").unwrap_or(""),
            sis,
        )),
        ("POST", "/api/ajustes/impresoras/accion") => respuesta_valor(impresoras::accion(
            p.param("accion").unwrap_or(""),
            p.param("nombre").unwrap_or(""),
            sis,
        )),
        ("GET", "/api/ajustes/bluetooth") => {
            Respuesta::json(200, bluetooth::estado(sis).to_string())
        }
        ("POST", "/api/ajustes/bluetooth/radio") => {
            respuesta_valor(bluetooth::encender(p.param("activo") == Some("1"), sis))
        }
        ("POST", "/api/ajustes/bluetooth/buscar") => respuesta_valor(bluetooth::buscar(sis)),
        ("POST", "/api/ajustes/bluetooth/emparejar") => respuesta_valor(bluetooth::emparejar(
            p.param("direccion").unwrap_or(""),
            sis,
        )),
        ("POST", "/api/ajustes/bluetooth/accion") => respuesta_valor(bluetooth::accion(
            p.param("accion").unwrap_or(""),
            p.param("direccion").unwrap_or(""),
            sis,
        )),
        ("GET", "/api/ajustes/red") => Respuesta::json(200, red().to_string()),
        ("GET", "/api/ajustes/red/internet") => {
            Respuesta::json(200, comprobar_internet().to_string())
        }
        _ => return None,
    })
}

fn validar_sonido(direccion: &str, accion: &str, valor: &str) -> Result<(), Error> {
    if !matches!(direccion, "salida" | "entrada") {
        return Err(Error::Http(400, "Dirección de audio no válida.".into()));
    }
    match accion {
        "volumen" if valor.parse::<u8>().is_ok_and(|v| v <= 100) => Ok(()),
        "silencio" if matches!(valor, "0" | "1") => Ok(()),
        "dispositivo"
            if !valor.is_empty()
                && valor.len() <= 255
                && !valor.starts_with('-')
                && valor
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b)) =>
        {
            Ok(())
        }
        "volumen" => Err(Error::Http(
            400,
            "El volumen debe estar entre 0 y 100.".into(),
        )),
        "silencio" | "dispositivo" => Err(Error::Http(400, "Acción de sonido no válida.".into())),
        _ => Err(Error::Http(400, "Acción de sonido no válida.".into())),
    }
}

fn no_disponible(motivo: impl Into<String>) -> Value {
    json!({"disponible": false, "motivo": motivo.into()})
}

fn leer(ruta: &str) -> Option<String> {
    fs::read_to_string(ruta).ok()
}

/// Las variables para lanzar un cliente de la sesión gráfica (el bloqueador): `WAYLAND_DISPLAY`, que es obligatoria, y si están `XDG_RUNTIME_DIR` y el `DISPLAY` y
/// `XAUTHORITY` de Xwayland. `main` las importa al arrancar desde `solh-sesion.env`. `None` sin sesión Wayland.
pub(crate) fn entorno_grafico() -> Option<Vec<(String, String)>> {
    let v: Vec<(String, String)> = [
        "WAYLAND_DISPLAY",
        "XDG_RUNTIME_DIR",
        "DISPLAY",
        "XAUTHORITY",
    ]
    .iter()
    .filter_map(|k| {
        crate::entorno::var(k)
            .filter(|v| !v.is_empty())
            .map(|v| (k.to_string(), v))
    })
    .collect();
    v.iter().any(|(k, _)| k == "WAYLAND_DISPLAY").then_some(v)
}

// ---------------------------------------------------------------- Hora

// División P1-4: cada bloque conserva su API pública.
mod avatar;
mod bloqueo_clave;
mod bluetooth;
mod drivers;
mod hora;
mod impresoras;
mod pantalla_red;
mod ssh;
mod teclado;
#[cfg(test)]
pub(crate) use bloqueo_clave::clave_cambiada;
pub(crate) use bloqueo_clave::{
    bloquear, bloqueo_estado, cambiar_clave, clave_valida, fijar_bloqueo,
};
#[cfg(test)]
pub(crate) use hora::validar_fecha_hora;
pub(crate) use hora::{cambiar_hora, hora, lista_zonas, zonas};
#[cfg(test)]
pub(crate) use pantalla_red::{agrupar_modos, brillo, hex_a_ip, ipv4_de};
pub(crate) use pantalla_red::{
    comprobar_internet, fecha_iso_local, fijar_brillo, fijar_pantalla, fijar_principal, monitores,
    pantalla, red, usuario_actual,
};
pub(crate) use ssh::{cambiar_ssh, ssh_estado};
pub(crate) use teclado::{guardar_teclado, teclado, validar_teclado};
#[cfg(test)]
pub(crate) use teclado::{parsear_base_lst, parsear_teclado_guardado};

#[cfg(test)]
mod pruebas;
