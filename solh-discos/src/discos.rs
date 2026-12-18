//! Discos: formatear dispositivos (pendrives, tarjetas SD, discos USB e internos) desde SOLH.
//!
//! El formateo lo hace `udisks2` por D-Bus (con `polkit`: un disco que no es extraíble pide una autorización de administrador que el escritorio no
//! tiene; la regla `polkit/50-solh-discos.rules` se la da solo a este servicio). Además se aplican barreras propias, que no dependen de la interfaz y se
//! vuelven a comprobar al ejecutar:
//! - cualquier disco, USB o interno, salvo el del sistema (el que tiene `/`, `/boot`, `/usr`, `/var`, `/home` o swap, aunque sea un USB: SOLH en USB) y
//!   los de solo lectura;
//! - el pedido debe traer el **nombre del dispositivo** escrito (`sdb`), su tamaño y su número de serie, y deben coincidir con lo que hay ahora: un
//!   disco distinto que ocupe el mismo nombre no se formatea;
//! - nada pasa por una shell; los parámetros se validan (sistema de archivos, etiqueta, tabla, clave de cifrado) y las claves no se registran;
//! - un solo trabajo de formateo a la vez.
//!
//! Modo simulado: `main.rs` elige una sola vez las piezas (las órdenes externas de `solh_complemento::ordenes` y el [`Udisks`] real o
//! [`UdisksSimulado`]). Aquí nada pregunta por el modo: en simulado corren las mismas validaciones sobre un equipo de ejemplo (un disco del
//! sistema y un pendrive) que cambia al montar, desmontar o formatear.
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::{bloquear, respuesta_valor};
use serde_json::{json, Value};
use solh_complemento::ordenes::{Fallo, Orden, Sistema};
use solh_complemento::servicio::Contexto;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAX_CLAVE: usize = 256;
const MIN_CLAVE: usize = 8;
const MAX_TRABAJOS_GUARDADOS: usize = 10;
/// Puntos de montaje que delatan al disco del sistema en marcha.
const MONTAJES_DEL_SISTEMA: [&str; 8] = [
    "/",
    "/boot",
    "/boot/efi",
    "/efi",
    "/usr",
    "/var",
    "/home",
    "/etc",
];

mod listado;
pub use listado::*;
mod plan;
pub use plan::*;
mod trabajos;
pub use trabajos::*;
mod udisks;
pub use udisks::*;
mod herramientas;
use herramientas::*;
mod imagen;
pub use imagen::*;
mod grabar;
pub use grabar::*;
mod recuperacion;
pub use recuperacion::*;
mod superficie;

// ---------------------------------------------------------------- estado

/// El pendrive de ejemplo: lo que cambian montar, desmontar y formatear en simulado.
pub struct Ejemplo {
    fs: &'static str,
    etiqueta: String,
    montado: bool,
    tabla: Option<&'static str>,
    particion: bool,
    /// Sectores ilegibles del pendrive (revisión de superficie simulada).
    ilegibles: Vec<u64>,
}

impl Default for Ejemplo {
    fn default() -> Self {
        Ejemplo {
            fs: "vfat",
            etiqueta: String::new(),
            montado: true,
            tabla: Some("gpt"),
            particion: true,
            ilegibles: superficie::ilegibles_de_ejemplo(),
        }
    }
}

/// El estado del servicio: los formateos (uno a la vez, y los últimos terminados para consultarlos), la caché de herramientas
/// disponibles y el pendrive de ejemplo del modo simulado (lo comparten el `lsblk` de ejemplo y [`UdisksSimulado`]). Lo arma `main.rs`
/// una sola vez y viaja a las rutas: nada de esto es global.
#[derive(Default)]
pub struct Estado {
    trabajos: Mutex<Vec<(String, Arc<Mutex<EstadoTrabajo>>)>>,
    herramientas: Mutex<Option<(Instant, Value)>>,
    operaciones: Mutex<()>,
    /// Recuperación de archivos: planes por confirmar y los últimos análisis (el resto queda en disco, ver `recuperacion.rs`).
    planes: Mutex<Vec<PlanRecuperacion>>,
    recuperaciones: Mutex<Vec<(String, Arc<Recup>)>>,
    /// Revisiones de superficie (la en curso y las últimas terminadas).
    escaneos: Mutex<Vec<(String, Arc<superficie::Escaneo>)>>,
    pub ejemplo: Arc<Mutex<Ejemplo>>,
}

impl Estado {
    /// ¿Hay un formateo en curso? (Lo pregunta el servicio antes de apagarse.)
    pub fn hay_trabajo_activo(&self) -> bool {
        bloquear(&self.trabajos)
            .iter()
            .any(|(_, e)| !matches!(bloquear(e).fase, Fase::Terminado | Fase::Fallido))
            || bloquear(&self.recuperaciones)
                .iter()
                .any(|(_, r)| r.activo())
            || bloquear(&self.escaneos).iter().any(|(_, e)| e.activo())
    }
}

/// `lsblk --json` del equipo de ejemplo: el disco del sistema (Discos nunca lo ofrece) y un pendrive SanDisk de 16 GB con una partición.
fn lsblk_de_ejemplo(ejemplo: &Mutex<Ejemplo>) -> Value {
    let e = bloquear(ejemplo);
    let etiqueta = if e.etiqueta.is_empty() {
        "DATOS"
    } else {
        e.etiqueta.as_str()
    };
    let montaje = if e.montado {
        json!(format!("/run/media/solh/{etiqueta}"))
    } else {
        Value::Null
    };
    let particiones = if e.particion {
        vec![json!({
            "name": "sda1", "path": "/dev/sda1", "size": 15_990_000_000u64, "type": "part", "fstype": e.fs, "label": etiqueta,
            "uuid": "1234-ABCD", "partuuid": "68fa1cf0-225c-4719-a6aa-671744218c84",
            "mountpoints": [montaje], "fsavail": 9_000_000_000u64, "fsused": 6_000_000_000u64, "rm": true
        })]
    } else {
        Vec::new()
    };
    json!({ "blockdevices": [
        { "name": "vda", "path": "/dev/vda", "size": 64_000_000_000u64, "type": "disk", "rm": false, "hotplug": false, "tran": null, "ro": false, "model": "Disco del sistema",
          "serial": null, "pttype": "gpt", "mountpoints": [null], "children": [
            { "name": "vda1", "path": "/dev/vda1", "size": 63_000_000_000u64, "type": "part", "fstype": "ext4", "mountpoints": ["/"], "rm": false } ] },
        { "name": "sda", "path": "/dev/sda", "size": 16_000_000_000u64, "type": "disk", "rm": true, "hotplug": true, "tran": "usb", "ro": false, "model": "Cruzer",
          "vendor": "SanDisk ", "serial": "SIMULADO1", "pttype": e.tabla, "children": particiones,
          "fstype": e.tabla.is_none().then_some(e.fs), "label": e.tabla.is_none().then_some(etiqueta),
          "mountpoints": [if e.tabla.is_none() { montaje } else { Value::Null }] },
    ] })
}

/// `lsblk -nrpo NAME,MOUNTPOINT|NAME,FSTYPE DISCO` del equipo de ejemplo (lo que mira «expulsar» antes de apagar el disco).
fn listado_de_ejemplo(columna: &str, ejemplo: &Mutex<Ejemplo>) -> String {
    let e = bloquear(ejemplo);
    let segunda = if columna.ends_with("FSTYPE") {
        e.fs.to_string()
    } else if e.montado {
        "/run/media/solh/DATOS".into()
    } else {
        String::new()
    };
    if e.particion {
        format!("/dev/sda \n/dev/sda1 {segunda}\n")
    } else if e.tabla.is_none() {
        format!("/dev/sda {segunda}\n")
    } else {
        "/dev/sda \n".into()
    }
}

fn json_disco(d: &Disco) -> Value {
    json!({
        "nombre": d.nombre, "ruta": d.ruta, "modelo": d.modelo, "fabricante": d.fabricante, "serie": d.serie, "bus": d.bus, "tamano": d.tamano,
        "tabla": d.tabla, "fs": d.fs, "etiqueta": d.etiqueta, "montajes": d.montajes,
        "particiones": d.particiones.iter().map(|p| json!({
            "nombre": p.nombre, "ruta": p.ruta, "tamano": p.tamano, "fs": p.fs, "etiqueta": p.etiqueta, "uuid": p.uuid, "partuuid": p.partuuid, "montajes": p.montajes, "libre": p.libre, "usado": p.usado,
        })).collect::<Vec<_>>(),
    })
}

// ---------------------------------------------------------------- entrada
/// `solhd` ya validó el token y el origen de la petición antes de pasármela por el socket privado: aquí solo se comprueban método y forma.
pub(crate) fn rutas(
    p: &Peticion,
    ctx: &Contexto,
    u: &Arc<dyn Udisks>,
    est: &Estado,
) -> Option<Respuesta> {
    if let Some(r) = recuperacion::rutas(p, &ctx.ordenes, u.as_ref(), est) {
        return Some(r);
    }
    let ruta = p.ruta.as_str();
    let lectura = matches!(
        ruta,
        "/api/discos"
            | "/api/discos/trabajo"
            | "/api/discos/imagenes"
            | "/api/discos/analizar"
            | "/api/discos/smart"
            | "/api/discos/superficie/estado"
    );
    if !matches!(
        ruta,
        "/api/discos"
            | "/api/discos/trabajo"
            | "/api/discos/accion"
            | "/api/discos/formatear"
            | "/api/discos/eliminar-particion"
            | "/api/discos/tomar-posesion"
            | "/api/discos/imagenes"
            | "/api/discos/analizar"
            | "/api/discos/grabar"
            | "/api/discos/smart"
            | "/api/discos/superficie"
            | "/api/discos/superficie/estado"
            | "/api/discos/superficie/cancelar"
            | "/api/discos/superficie/reparar"
    ) {
        return None;
    }
    if p.metodo != if lectura { "GET" } else { "POST" } {
        return Some(Respuesta::error(405, "Método no permitido"));
    }
    let renovar = p.param("renovar") == Some("1");
    let sis = &ctx.ordenes;
    Some(respuesta_valor(match ruta {
        "/api/discos" => listar(renovar, sis, u.as_ref(), est),
        "/api/discos/trabajo" => trabajo(p, est),
        "/api/discos/accion" => accion(p, sis, est),
        "/api/discos/eliminar-particion" => eliminar_particion(p, sis, u.as_ref(), est),
        "/api/discos/tomar-posesion" => tomar_posesion(p, sis, u.as_ref(), est),
        "/api/discos/imagenes" => Ok(json!({ "imagenes": imagenes_en(&carpetas_de_imagenes()) })),
        "/api/discos/analizar" => analizar_imagen(p, sis, u.as_ref(), est),
        "/api/discos/grabar" => grabar_imagen_en(p, sis, u, est),
        "/api/discos/smart" => superficie::smart(p, sis, u.as_ref(), est),
        "/api/discos/superficie" => superficie::empezar(p, sis, u, est),
        "/api/discos/superficie/estado" => superficie::estado(p, est),
        "/api/discos/superficie/cancelar" => superficie::cancelar(p, est),
        "/api/discos/superficie/reparar" => superficie::reparar_pedido(p, sis, u, est),
        _ => formatear(p, sis, u, est),
    }))
}

fn listar(renovar: bool, sis: &Sistema, u: &dyn Udisks, est: &Estado) -> Resultado {
    let discos = discos_de(&lsblk(sis, est)?);
    let (permitidos, ocultos): (Vec<_>, Vec<_>) =
        discos.iter().partition(|d| d.permitido().is_ok());
    Ok(
        json!({ "dispositivos": permitidos.iter().map(|d| json_disco(d)).collect::<Vec<_>>(), "ocultos": ocultos.len(), "disponibles": disponibles(renovar, u, est), "simulado": sis.simulado() }),
    )
}

fn accion_valida(p: &Peticion) -> Result<(String, &'static str), Error> {
    let accion = match p.param("accion") {
        Some("montar") => "montar",
        Some("desmontar") => "desmontar",
        Some("expulsar") => "expulsar",
        _ => return Err(Error::Http(400, "Acción no válida.".into())),
    };
    let ruta = p.param("ruta").unwrap_or("");
    if nombre_de_ruta(ruta).is_err() || ruta.len() > 64 {
        return Err(Error::Http(400, "Dispositivo no válido.".into()));
    }
    Ok((ruta.to_string(), accion))
}

/// Montar, desmontar o expulsar: solo sobre dispositivos que hoy se ofrecen (no del sistema ni de solo lectura).
/// Ruta de dispositivo sin nada raro (`/dev/sda1`, `/dev/mapper/luks-…`) para pasarla a udisksctl como argumento.
fn ruta_segura(r: &str) -> bool {
    r.starts_with("/dev/")
        && !r.contains("..")
        && r.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/-_.".contains(c))
}

/// Desmonta todo lo montado bajo `disco` y cierra los volúmenes LUKS abiertos, para que udisks pueda apagarlo.
fn soltar_antes_de_expulsar(disco: &str, sis: &Sistema, est: &Estado) {
    if !ruta_segura(disco) {
        return;
    }
    let listado = |args: &[&str]| {
        sis.ejecutar(
            &Orden::nueva("lsblk")
                .args(args)
                .arg(disco)
                .si_simula(listado_de_ejemplo(args[1], &est.ejemplo)),
        )
        .unwrap_or_default()
    };
    // de lo más profundo a lo más superficial: primero lo de dentro del cifrado
    let mut montados: Vec<String> = listado(&["-nrpo", "NAME,MOUNTPOINT"])
        .lines()
        .filter_map(|l| {
            let mut c = l.split(' ');
            let n = c.next()?;
            (!c.next()?.is_empty()).then(|| n.to_string())
        })
        .collect();
    montados.reverse();
    for d in montados.iter().filter(|d| ruta_segura(d)) {
        let _ = sis.ejecutar(&udisksctl("unmount", d, Some(&est.ejemplo)));
    }
    let cifrados: Vec<String> = listado(&["-nrpo", "NAME,FSTYPE"])
        .lines()
        .filter_map(|l| {
            let mut c = l.split(' ');
            let n = c.next()?;
            (c.next()? == "crypto_LUKS").then(|| n.to_string())
        })
        .collect();
    for d in cifrados.iter().filter(|d| ruta_segura(d)) {
        let _ = sis.ejecutar(&udisksctl("lock", d, Some(&est.ejemplo)));
    }
}

/// `udisksctl ORDEN -b DISPOSITIVO --no-user-interaction`. En simulado, montar y desmontar cambian el pendrive de ejemplo (si se pasa).
fn udisksctl(orden: &str, dispositivo: &str, ejemplo: Option<&Arc<Mutex<Ejemplo>>>) -> Orden {
    let montar = match orden {
        "mount" => Some(true),
        "unmount" | "power-off" => Some(false),
        _ => None,
    };
    let o = Orden::nueva("udisksctl").args([orden, "-b", dispositivo, "--no-user-interaction"]);
    match (montar, ejemplo) {
        (Some(m), Some(e)) => {
            let e = e.clone();
            o.al_simular(move || bloquear(&e).montado = m)
        }
        _ => o,
    }
}

fn accion(p: &Peticion, sis: &Sistema, est: &Estado) -> Resultado {
    let (ruta, accion) = accion_valida(p)?;
    let _operacion = bloquear(&est.operaciones);
    let discos = discos_de(&lsblk(sis, est)?);
    let disco = discos
        .iter()
        .find(|d| d.ruta == ruta || d.particiones.iter().any(|x| x.ruta == ruta))
        .ok_or(Error::Http(404, "No se encontró ese dispositivo.".into()))?;
    disco
        .permitido()
        .map_err(|m| Error::Http(403, format!("No se puede operar este dispositivo: {m}")))?;
    let (orden, destino) = match accion {
        "montar" => ("mount", ruta.clone()),
        "desmontar" => ("unmount", ruta.clone()),
        _ => ("power-off", disco.ruta.clone()),
    };
    if accion == "expulsar" {
        // antes de apagarlo se sueltan sus montajes (también los de un volumen cifrado ya abierto) y se cierran los cifrados
        soltar_antes_de_expulsar(&disco.ruta, sis, est);
    }
    sis.ejecutar(&udisksctl(orden, &destino, Some(&est.ejemplo)))
        .map_err(|f| match f {
            Fallo::NoArranco(e) => Error::Http(503, format!("No se pudo ejecutar udisksctl: {e}")),
            f => Error::Http(
                409,
                f.texto("udisksctl").chars().take(300).collect::<String>(),
            ),
        })?;
    Ok(json!({ "ok": true, "simulado": sis.simulado() }))
}

fn eliminar_particion(p: &Peticion, sis: &Sistema, u: &dyn Udisks, est: &Estado) -> Resultado {
    let pedido = pedido_de(&p.cuerpo)?;
    let _operacion = bloquear(&est.operaciones);
    if est.hay_trabajo_activo() {
        return Err(Error::Http(
            409,
            "Espera a que termine el formateo en curso.".into(),
        ));
    }
    let discos = discos_de(&lsblk(sis, est)?);
    let (disco, particion) = discos
        .iter()
        .find_map(|d| {
            d.particiones
                .iter()
                .find(|x| x.ruta == pedido.ruta)
                .map(|x| (d, x))
        })
        .ok_or(Error::Http(404, "No se encontró esa partición.".into()))?;
    disco
        .permitido()
        .map_err(|m| Error::Http(403, format!("No se puede eliminar esta partición: {m}")))?;
    confirmar_destino(&pedido, disco, &particion.nombre, particion.tamano)?;
    if pedido.partuuid != particion.partuuid {
        return Err(Error::Http(
            409,
            "La partición cambió desde que la elegiste; vuelve a elegirla.".into(),
        ));
    }
    if particion.solo_lectura {
        return Err(Error::Http(
            403,
            "La partición está protegida contra escritura.".into(),
        ));
    }
    if !particion.montajes.is_empty() || particion.tiene_hijos {
        return Err(Error::Http(
            409,
            "Desmonta la partición y cierra los volúmenes que contiene antes de eliminarla.".into(),
        ));
    }
    u.eliminar_particion(&particion.ruta)
        .map_err(|m| Error::Http(409, m))?;
    Ok(json!({ "ok": true }))
}

/// Sistemas de archivos con dueños por archivo, en los que udisks2 sabe cambiarlos (`Filesystem.TakeOwnership`). FAT, exFAT y NTFS no
/// tienen dueños: se montan ya a nombre del usuario.
const CON_DUENOS: [&str; 4] = ["ext2", "ext3", "ext4", "xfs"];

/// Deja todos los archivos de una partición a nombre del usuario (recursivo), para poder borrar su contenido aunque sean de otro. Mismas
/// barreras que eliminar: nunca el disco del sistema ni uno protegido contra escritura.
fn tomar_posesion(p: &Peticion, sis: &Sistema, u: &dyn Udisks, est: &Estado) -> Resultado {
    let pedido = pedido_de(&p.cuerpo)?;
    let _operacion = bloquear(&est.operaciones);
    if est.hay_trabajo_activo() {
        return Err(Error::Http(
            409,
            "Espera a que termine el formateo en curso.".into(),
        ));
    }
    let discos = discos_de(&lsblk(sis, est)?);
    let (disco, particion) = discos
        .iter()
        .find_map(|d| {
            d.particiones
                .iter()
                .find(|x| x.ruta == pedido.ruta)
                .map(|x| (d, x))
        })
        .ok_or(Error::Http(404, "No se encontró esa partición.".into()))?;
    disco.permitido().map_err(|m| {
        Error::Http(
            403,
            format!("No se puede tomar posesión de esta partición: {m}"),
        )
    })?;
    if particion.solo_lectura {
        return Err(Error::Http(
            403,
            "La partición está protegida contra escritura.".into(),
        ));
    }
    let fs = particion.fs.as_deref().unwrap_or("sin formato");
    if !CON_DUENOS.contains(&fs) {
        return Err(Error::Http(
            409,
            format!("{fs} no guarda dueños por archivo: al montarla ya es tuya."),
        ));
    }
    u.tomar_posesion(&particion.ruta)
        .map_err(|m| Error::Http(409, m))?;
    Ok(json!({ "ok": true }))
}

fn formatear(p: &Peticion, sis: &Sistema, u: &Arc<dyn Udisks>, est: &Estado) -> Resultado {
    let pedido = pedido_de(&p.cuerpo)?;
    let _operacion = bloquear(&est.operaciones);
    let discos = discos_de(&lsblk(sis, est)?);
    let plan = planificar(&pedido, &discos)?;
    // Antes de tocar nada: la herramienta del sistema de archivos tiene que estar en la imagen (si no, un fallo a mitad dejaba el disco con una tabla vacía).
    let hay = u.herramientas();
    if hay[plan.fs.clave()] != true {
        return Err(Error::Http(
            409,
            format!(
                "Este sistema de archivos no está instalado en la imagen (falta {}). Elige otro.",
                plan.fs.herramientas()[0]
            ),
        ));
    }
    if plan.clave.is_some() && hay["cifrado"] != true {
        return Err(Error::Http(
            409,
            "El cifrado no está disponible en esta imagen (falta libcryptsetup).".into(),
        ));
    }
    if est.hay_trabajo_activo() {
        return Err(Error::Http(
            409,
            "Ya hay un trabajo en curso; espera a que termine.".into(),
        ));
    }
    let id = lanzar(plan, u.clone(), est)?;
    Ok(json!({ "trabajo": id }))
}

/// Qué es la imagen elegida y qué hace falta para grabarla.
fn analizar_imagen(p: &Peticion, sis: &Sistema, u: &dyn Udisks, est: &Estado) -> Resultado {
    let a = analizar(p.param("ruta").unwrap_or(""))?;
    let mut v = a.json();
    v["tamano_datos"] = json!(tamano_de_los_datos(&a, sis));
    v["falta"] = json!(herramienta_que_falta(&a, &disponibles(false, u, est)));
    Ok(v)
}

/// El programa que hace falta para leer esta imagen y no está instalado, si lo hay.
fn herramienta_que_falta(a: &Analisis, hay: &Value) -> Option<&'static str> {
    let programa = a.deteccion.formato.descompresor()?;
    let clave = if programa == "dmg2img" {
        "dmg2img"
    } else {
        programa
    };
    (hay[clave] != true).then_some(programa)
}

fn grabar_imagen_en(p: &Peticion, sis: &Sistema, u: &Arc<dyn Udisks>, est: &Estado) -> Resultado {
    let pedido = pedido_de(&p.cuerpo)?;
    let v: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".into()))?;
    let imagen = match v.get("imagen") {
        Some(Value::String(s)) => s.clone(),
        _ => return Err(Error::Http(400, "Elige una imagen.".into())),
    };
    let verificar = v.get("verificar").and_then(Value::as_bool).unwrap_or(true);
    let _operacion = bloquear(&est.operaciones);
    let a = analizar(&imagen)?;
    let discos = discos_de(&lsblk(sis, est)?);
    let g = planificar_grabacion(
        &pedido,
        &a,
        tamano_de_los_datos(&a, sis),
        verificar,
        &discos,
    )?;
    if let Some(programa) = herramienta_que_falta(&a, &u.herramientas()) {
        return Err(Error::Http(
            409,
            format!("Para leer esta imagen falta {programa} en el sistema."),
        ));
    }
    if est.hay_trabajo_activo() {
        return Err(Error::Http(
            409,
            "Ya hay un trabajo en curso; espera a que termine.".into(),
        ));
    }
    let listo = if g.modo == Modo::Windows {
        "Listo: el USB de Windows está preparado."
    } else {
        "Listo: la imagen se grabó en el dispositivo."
    };
    let sis = sis.clone();
    let id = lanzar_trabajo(
        g.nombre.clone(),
        u.clone(),
        est,
        listo,
        Box::new(move |u, avisar| grabar(&g, u, &sis, avisar)),
    )?;
    Ok(json!({ "trabajo": id }))
}

fn trabajo(p: &Peticion, est: &Estado) -> Resultado {
    let id = p.param("id").unwrap_or("");
    if id.len() > 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Http(400, "Identificador no válido.".into()));
    }
    let g = bloquear(&est.trabajos);
    let (_, e) = g
        .iter()
        .find(|(i, _)| i == id)
        .ok_or(Error::Http(404, "No existe ese trabajo.".into()))?;
    let resultado = bloquear(e).json(id);
    Ok(resultado)
}

