//! Wi-Fi: gestiona únicamente interfaces y perfiles Wi-Fi del NetworkManager del equipo, por D-Bus (bus del sistema).
//! Todo lo que llega del usuario se valida aquí antes de construir el perfil; las contraseñas nunca se registran.
use crate::error::{Error, Resultado};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zbus::{Connection, Proxy, Variant};

type Ajustes = HashMap<String, HashMap<String, Variant<'static>>>;
type Dic = HashMap<String, zbus::OwnedVariant>;
type R<T> = Result<T, String>;

const NM: &str = "org.freedesktop.NetworkManager";
const RAIZ: &str = "/org/freedesktop/NetworkManager";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const AP: &str = "org.freedesktop.NetworkManager.AccessPoint";
const CONEXION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const PROPS: &str = "org.freedesktop.DBus.Properties";

/// Tipo de seguridad según las banderas del punto de acceso.
pub fn seguridad(privacidad: u32, banderas: u32) -> &'static str {
    if banderas & (0x200 | 0x2000) != 0 {
        "empresa"
    } else if banderas & 0x400 != 0 {
        "sae"
    } else if banderas & 0x100 != 0 {
        "psk"
    } else if banderas & (0x800 | 0x1000) != 0 {
        "owe"
    } else if privacidad != 0 {
        "wep"
    } else {
        "abierta"
    }
}

fn es_hex(t: &str, largos: &[usize]) -> bool {
    largos.contains(&t.len()) && t.bytes().all(|b| b.is_ascii_hexdigit())
}

fn dominio_valido(d: &str) -> bool {
    let partes: Vec<&str> = d.split('.').collect();
    partes.len() >= 2
        && partes
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
}

fn usuario_actual() -> String {
    // SAFETY: getuid no tiene precondiciones ni puede fallar.
    let uid = unsafe { libc::getuid() };
    std::fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|t| {
            t.lines().find_map(|l| {
                let c: Vec<&str> = l.split(':').collect();
                (c.get(2)?.parse::<u32>().ok()? == uid).then(|| c[0].to_string())
            })
        })
        .or_else(|| std::env::var("USER").ok())
        .unwrap_or_else(|| uid.to_string())
}

fn v<T: Into<Variant<'static>>>(x: T) -> Variant<'static> {
    x.into()
}

/// Perfil de conexión para NetworkManager (`a{sa{sv}}`).
pub fn configuracion(ssid: &[u8], tipo: &str, datos: &Value, oculto: bool) -> R<Ajustes> {
    if !(1..=32).contains(&ssid.len()) {
        return Err("El nombre de la red debe tener entre 1 y 32 bytes.".into());
    }
    let nombre = String::from_utf8_lossy(ssid).into_owned();
    let mut c: Ajustes = HashMap::new();
    let mut poner = |seccion: &str, pares: Vec<(&str, Variant<'static>)>| {
        c.entry(seccion.to_string())
            .or_default()
            .extend(pares.into_iter().map(|(k, x)| (k.to_string(), x)));
    };
    poner(
        "connection",
        vec![
            ("id", v(nombre)),
            ("type", v("802-11-wireless".to_string())),
            ("autoconnect", v(true)),
            (
                "permissions",
                v(vec![format!("user:{}:", usuario_actual())]),
            ),
        ],
    );
    poner(
        "802-11-wireless",
        vec![
            ("ssid", v(ssid.to_vec())),
            ("mode", v("infrastructure".to_string())),
            ("hidden", v(oculto)),
        ],
    );
    poner("ipv4", vec![("method", v("auto".to_string()))]);
    poner("ipv6", vec![("method", v("auto".to_string()))]);
    if tipo == "abierta" {
        return Ok(c);
    }
    let clave = datos.get("clave").and_then(Value::as_str).unwrap_or("");
    if clave.chars().count() > 256 || clave.contains('\0') {
        return Err("La contraseña no es válida.".into());
    }
    let s = |x: &str| v(x.to_string());
    let seguro: Vec<(&str, Variant<'static>)> = match tipo {
        "psk" => {
            if !((8..=63).contains(&clave.len()) || es_hex(clave, &[64])) {
                return Err(
                    "Usa entre 8 y 63 bytes de contraseña o una clave hexadecimal de 64 dígitos."
                        .into(),
                );
            }
            vec![("key-mgmt", s("wpa-psk")), ("psk", s(clave))]
        }
        "sae" => {
            if !(1..=63).contains(&clave.len()) {
                return Err("Ingresa la contraseña WPA3 de la red.".into());
            }
            vec![("key-mgmt", s("sae")), ("psk", s(clave))]
        }
        "owe" => vec![("key-mgmt", s("owe"))],
        "empresa" => {
            let usuario = datos.get("identidad").and_then(Value::as_str).unwrap_or("");
            let dominio = datos
                .get("dominio")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if usuario.is_empty() || clave.is_empty() || !dominio_valido(dominio) {
                return Err("Para PEAP ingresa usuario, contraseña y dominio del certificado de tu organización.".into());
            }
            poner(
                "802-1x",
                vec![
                    ("eap", v(vec!["peap".to_string()])),
                    ("identity", s(usuario)),
                    ("password", s(clave)),
                    ("phase2-auth", s("mschapv2")),
                    ("system-ca-certs", v(true)),
                    ("domain-suffix-match", s(dominio)),
                ],
            );
            vec![("key-mgmt", s("wpa-eap"))]
        }
        "wep" => {
            if !(clave.len() == 5 || clave.len() == 13 || es_hex(clave, &[10, 26])) {
                return Err("La clave WEP no tiene un formato válido.".into());
            }
            vec![
                ("key-mgmt", s("none")),
                ("wep-key0", s(clave)),
                ("wep-key-type", v(1u32)),
            ]
        }
        _ => return Err("Tipo de seguridad Wi-Fi desconocido.".into()),
    };
    poner("802-11-wireless-security", seguro);
    Ok(c)
}

// ---------------------------------------------------------------- D-Bus
fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

async fn conectar() -> R<Connection> {
    zbus::connection::Builder::system()
        .method_timeout(Duration::from_millis(3500))
        .build()
        .await
        .map_err(e)
}

async fn proxy<'a>(c: &Connection, ruta: &'a str, interfaz: &'a str) -> R<Proxy<'a>> {
    Proxy::new(c, NM, ruta, interfaz).await.map_err(e)
}

async fn props(c: &Connection, ruta: &str, interfaz: &str) -> R<Dic> {
    proxy(c, ruta, PROPS)
        .await?
        .call("GetAll", &(interfaz,))
        .await
        .map_err(e)
}

async fn rutas(c: &Connection, ruta: &str, interfaz: &str, metodo: &str) -> R<Vec<String>> {
    let r: Vec<zbus::OwnedObjectPath> = proxy(c, ruta, interfaz)
        .await?
        .call(metodo, &())
        .await
        .map_err(e)?;
    Ok(r.into_iter().map(|p| p.to_string()).collect())
}

fn u32_de(m: &Dic, k: &str) -> u32 {
    m.get(k).and_then(|x| u32::try_from(x).ok()).unwrap_or(0)
}
fn u8_de(m: &Dic, k: &str) -> u8 {
    m.get(k).and_then(|x| u8::try_from(x).ok()).unwrap_or(0)
}
fn bool_de(m: &Dic, k: &str) -> bool {
    m.get(k)
        .and_then(|x| bool::try_from(x).ok())
        .unwrap_or(false)
}
fn texto_de(m: &Dic, k: &str) -> String {
    m.get(k)
        .and_then(|x| String::try_from(x.try_clone().ok()?).ok())
        .unwrap_or_default()
}
fn bytes_de(m: &Dic, k: &str) -> Vec<u8> {
    m.get(k)
        .and_then(|x| Vec::<u8>::try_from(x.try_clone().ok()?).ok())
        .unwrap_or_default()
}
fn ruta_de(m: &Dic, k: &str) -> String {
    m.get(k)
        .and_then(|x| zbus::OwnedObjectPath::try_from(x.try_clone().ok()?).ok())
        .map(|p| p.to_string())
        .unwrap_or_default()
}
fn rutas_de(m: &Dic, k: &str) -> Vec<String> {
    m.get(k)
        .and_then(|x| Vec::<zbus::OwnedObjectPath>::try_from(x.try_clone().ok()?).ok())
        .map(|v| v.into_iter().map(|p| p.to_string()).collect())
        .unwrap_or_default()
}

struct Perfil {
    ruta: String,
    ssid: Vec<u8>,
    uuid: String,
    posible: bool,
}

async fn adaptadores(c: &Connection) -> R<Vec<(String, Dic)>> {
    let mut lista = Vec::new();
    for ruta in rutas(c, RAIZ, NM, "GetDevices").await? {
        let d = props(c, &ruta, DEVICE).await?;
        if u32_de(&d, "DeviceType") == 2 {
            lista.push((ruta, d));
        }
    }
    Ok(lista)
}

async fn redes(c: &Connection, adaptador: &str) -> R<Vec<(String, Vec<u8>, Dic)>> {
    let mut salida = Vec::new();
    for ruta in rutas(c, adaptador, WIFI, "GetAllAccessPoints").await? {
        let Ok(d) = props(c, &ruta, AP).await else {
            continue;
        };
        let ssid = bytes_de(&d, "Ssid");
        if !ssid.is_empty() {
            salida.push((ruta, ssid, d));
        }
    }
    Ok(salida)
}

async fn perfiles(c: &Connection, adaptador: &str) -> R<Vec<Perfil>> {
    let permitidos = rutas_de(&props(c, adaptador, DEVICE).await?, "AvailableConnections");
    let mut respuesta = Vec::new();
    for ruta in rutas(
        c,
        SETTINGS,
        "org.freedesktop.NetworkManager.Settings",
        "ListConnections",
    )
    .await?
    {
        let Ok(p) = proxy(c, &ruta, CONEXION).await else {
            continue;
        };
        let Ok(d): Result<HashMap<String, Dic>, _> = p.call("GetSettings", &()).await else {
            continue;
        };
        let (Some(perfil), Some(wifi)) = (d.get("connection"), d.get("802-11-wireless")) else {
            continue;
        };
        let ssid = bytes_de(wifi, "ssid");
        if texto_de(perfil, "type") == "802-11-wireless" && !ssid.is_empty() {
            let posible = permitidos.contains(&ruta) || bool_de(wifi, "hidden");
            respuesta.push(Perfil {
                ruta,
                ssid,
                uuid: texto_de(perfil, "uuid"),
                posible,
            });
        }
    }
    Ok(respuesta)
}

fn tipo_de(ap: &Dic) -> &'static str {
    seguridad(
        u32_de(ap, "Flags") & 1,
        u32_de(ap, "RsnFlags") | u32_de(ap, "WpaFlags"),
    )
}

async fn estado_async() -> R<Value> {
    let c = conectar().await?;
    let d = props(&c, RAIZ, NM).await?;
    let mut dispositivos = Vec::new();
    for (ruta, info) in adaptadores(&c).await? {
        let wifi = props(&c, &ruta, WIFI).await?;
        let lista_perfiles = perfiles(&c, &ruta).await?;
        let activo = ruta_de(&wifi, "ActiveAccessPoint");
        let mut vistos: Vec<Value> = Vec::new();
        let mut indices: HashMap<(Vec<u8>, &'static str), usize> = HashMap::new();
        for (punto, ssid, ap) in redes(&c, &ruta).await? {
            let cifrado = tipo_de(&ap);
            let guardada = lista_perfiles
                .iter()
                .find(|p| p.ssid == ssid && p.posible)
                .map(|p| p.uuid.clone());
            let actual = activo == punto && u32_de(&info, "State") == 100;
            let senal = u8_de(&ap, "Strength") as i64;
            let candidato = json!({ "ap": punto, "nombre": String::from_utf8_lossy(&ssid), "seguridad": cifrado, "senal": senal, "frecuencia": u32_de(&ap, "Frequency"), "guardada": guardada, "actual": actual });
            let clave = (ssid, cifrado);
            if let Some(&i) = indices.get(&clave) {
                let reemplazar = actual
                    || (vistos[i]["actual"] != true
                        && senal > vistos[i]["senal"].as_i64().unwrap_or(0));
                if reemplazar {
                    vistos[i] = candidato;
                }
            } else {
                indices.insert(clave, vistos.len());
                vistos.push(candidato);
            }
        }
        let mut lista = vistos;
        lista.sort_by_key(|v| (v["actual"] != true, -v["senal"].as_i64().unwrap_or(0)));
        dispositivos.push(json!({
            "id": ruta, "nombre": texto_de(&info, "Interface"), "estado": u32_de(&info, "State"), "redes": lista,
            "perfiles": lista_perfiles.iter().map(|p| json!({ "id": p.uuid, "nombre": String::from_utf8_lossy(&p.ssid), "disponible": p.posible })).collect::<Vec<_>>(),
        }));
    }
    Ok(
        json!({ "disponible": true, "activado": bool_de(&d, "WirelessEnabled"), "hardware": bool_de(&d, "WirelessHardwareEnabled"), "adaptadores": dispositivos }),
    )
}

async fn accion_async(accion: &str, datos: &Value) -> R<()> {
    let c = conectar().await?;
    let cad = |k: &str| {
        datos
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    if accion == "radio" {
        let Some(activo) = datos.get("activo").and_then(Value::as_bool) else {
            return Err("Estado de radio no válido.".into());
        };
        let () = proxy(&c, RAIZ, PROPS)
            .await?
            .call("Set", &(NM, "WirelessEnabled", Variant::new(activo)))
            .await
            .map_err(e)?;
        return Ok(());
    }
    let adaptador = cad("adaptador");
    if !adaptadores(&c).await?.iter().any(|(r, _)| *r == adaptador) {
        return Err("El adaptador Wi-Fi ya no está disponible.".into());
    }
    match accion {
        "scan" => {
            let () = proxy(&c, &adaptador, WIFI)
                .await?
                .call("RequestScan", &(HashMap::<String, Variant>::new(),))
                .await
                .map_err(e)?;
            Ok(())
        }
        "desconectar" => {
            let () = proxy(&c, &adaptador, DEVICE)
                .await?
                .call("Disconnect", &())
                .await
                .map_err(e)?;
            Ok(())
        }
        "olvidar" | "perfil" => {
            let uuid = cad("perfil");
            let ps = perfiles(&c, &adaptador).await?;
            let elegido = ps
                .iter()
                .find(|p| p.uuid == uuid)
                .ok_or("El perfil Wi-Fi ya no está disponible.")?;
            if accion == "olvidar" {
                let () = proxy(&c, &elegido.ruta, CONEXION)
                    .await?
                    .call("Delete", &())
                    .await
                    .map_err(e)?;
            } else {
                let _: zbus::OwnedObjectPath = proxy(&c, RAIZ, NM)
                    .await?
                    .call(
                        "ActivateConnection",
                        &(
                            zbus::ObjectPath::try_from(elegido.ruta.as_str()).map_err(e)?,
                            zbus::ObjectPath::try_from(adaptador.as_str()).map_err(e)?,
                            zbus::ObjectPath::try_from("/").map_err(e)?,
                        ),
                    )
                    .await
                    .map_err(e)?;
            }
            Ok(())
        }
        "conectar" => {
            let punto = cad("ap");
            let (ssid, tipo) = if !punto.is_empty() {
                let (_, ssid, d) = redes(&c, &adaptador)
                    .await?
                    .into_iter()
                    .find(|(r, _, _)| *r == punto)
                    .ok_or("La red ya no está disponible. Vuelve a buscar.")?;
                (ssid, tipo_de(&d).to_string())
            } else {
                (cad("ssid").into_bytes(), cad("seguridad"))
            };
            let ajustes = configuracion(&ssid, &tipo, datos, punto.is_empty())?;
            let ruta_punto = if punto.is_empty() {
                "/".to_string()
            } else {
                punto
            };
            let opciones: HashMap<&str, Variant> =
                HashMap::from([("persist", Variant::new("disk".to_string()))]);
            let _: (
                zbus::OwnedObjectPath,
                zbus::OwnedObjectPath,
                HashMap<String, zbus::OwnedVariant>,
            ) = proxy(&c, RAIZ, NM)
                .await?
                .call(
                    "AddAndActivateConnection2",
                    &(
                        ajustes,
                        zbus::ObjectPath::try_from(adaptador.as_str()).map_err(e)?,
                        zbus::ObjectPath::try_from(ruta_punto.as_str()).map_err(e)?,
                        opciones,
                    ),
                )
                .await
                .map_err(e)?;
            Ok(())
        }
        _ => Err("Acción Wi-Fi desconocida.".into()),
    }
}

// ---------------------------------------------------------------- trait

pub(crate) type Redes = Arc<dyn Wifi>;

/// NetworkManager detrás de un trait, como `ordenes.rs` con los programas externos. Las acciones llegan con el cuerpo ya leído y el
/// nombre de la acción ya validado por la ruta.
pub(crate) trait Wifi: Send + Sync + std::panic::RefUnwindSafe {
    /// Radio, adaptadores, redes visibles y perfiles guardados.
    fn estado(&self) -> R<Value>;
    /// `radio`, `scan`, `conectar`, `desconectar`, `olvidar` o `perfil`.
    fn accion(&self, accion: &str, datos: &Value) -> R<()>;
    /// Solo para informar a la interfaz, nunca para decidir.
    fn simulado(&self) -> bool;
}

/// El NetworkManager del equipo, por el bus del sistema.
pub(crate) struct WifiNm;

impl Wifi for WifiNm {
    fn estado(&self) -> R<Value> {
        zbus::block_on(estado_async())
    }
    fn accion(&self, accion: &str, datos: &Value) -> R<()> {
        zbus::block_on(accion_async(accion, datos))
    }
    fn simulado(&self) -> bool {
        false
    }
}

/// Punto de entrada desde la API. `estado` nunca falla: si NetworkManager no responde, devuelve `disponible: false` y el motivo.
pub fn manejar(accion: &str, cuerpo: &[u8], w: &Redes) -> Resultado {
    let datos = crate::simulacion::cuerpo(cuerpo)?;
    if accion == "estado" {
        let mut estado = w
            .estado()
            .unwrap_or_else(|m| json!({ "disponible": false, "motivo": m }));
        estado["simulado"] = json!(w.simulado());
        return Ok(estado);
    }
    w.accion(accion, &datos)
        .map(|()| json!({ "ok": true, "simulado": w.simulado() }))
        .map_err(Error::Invalido)
}

// ---------------------------------------------------------------- simulado

const ADAPTADOR_SIMULADO: &str = "/org/freedesktop/NetworkManager/Devices/3";

/// Una red visible de ejemplo: nombre, seguridad, señal y frecuencia.
struct RedSimulada {
    nombre: &'static str,
    seguridad: &'static str,
    senal: u8,
    frecuencia: u32,
}

const REDES_SIMULADAS: [RedSimulada; 3] = [
    RedSimulada {
        nombre: "Casa",
        seguridad: "psk",
        senal: 82,
        frecuencia: 2437,
    },
    RedSimulada {
        nombre: "Oficina",
        seguridad: "sae",
        senal: 61,
        frecuencia: 5180,
    },
    RedSimulada {
        nombre: "Café",
        seguridad: "abierta",
        senal: 34,
        frecuencia: 2412,
    },
];

fn punto_simulado(i: usize) -> String {
    format!("/org/freedesktop/NetworkManager/AccessPoint/{}", i + 1)
}

struct Ejemplo {
    radio: bool,
    /// (uuid, nombre) de cada perfil guardado.
    perfiles: Vec<(String, String)>,
    /// Nombre de la red conectada.
    actual: Option<String>,
    siguiente: u32,
}

/// Un NetworkManager de mentira: un adaptador `wlan0`, tres redes y un perfil guardado (Casa, conectada). Las acciones cambian ese
/// estado y validan lo mismo que las reales: el adaptador, los perfiles y la configuración de la red (`configuracion`).
pub(crate) struct WifiSimulado {
    ejemplo: Mutex<Ejemplo>,
}

impl Default for WifiSimulado {
    fn default() -> Self {
        WifiSimulado {
            ejemplo: Mutex::new(Ejemplo {
                radio: true,
                perfiles: vec![("sim-casa".into(), "Casa".into())],
                actual: Some("Casa".into()),
                siguiente: 1,
            }),
        }
    }
}

impl Wifi for WifiSimulado {
    fn estado(&self) -> R<Value> {
        let g = crate::bloquear(&self.ejemplo);
        let visibles: &[RedSimulada] = if g.radio { &REDES_SIMULADAS } else { &[] };
        let redes: Vec<Value> = visibles.iter().enumerate().map(|(i, r)| {
            let guardada = g.perfiles.iter().find(|(_, n)| n == r.nombre).map(|(u, _)| u.clone());
            let actual = g.actual.as_deref() == Some(r.nombre);
            json!({ "ap": punto_simulado(i), "nombre": r.nombre, "seguridad": r.seguridad, "senal": r.senal, "frecuencia": r.frecuencia, "guardada": guardada, "actual": actual })
        }).collect();
        // Estados de NetworkManager: 100 conectado, 30 desconectado, 20 no disponible (radio apagada).
        let estado = if !g.radio {
            20
        } else if g.actual.is_some() {
            100
        } else {
            30
        };
        let mut redes = redes;
        redes.sort_by_key(|v| v["actual"] != true);
        let perfiles: Vec<Value> = g
            .perfiles
            .iter()
            .map(|(u, n)| json!({ "id": u, "nombre": n, "disponible": true }))
            .collect();
        Ok(
            json!({ "disponible": true, "activado": g.radio, "hardware": true, "adaptadores": [{ "id": ADAPTADOR_SIMULADO, "nombre": "wlan0", "estado": estado, "redes": redes, "perfiles": perfiles }] }),
        )
    }

    fn accion(&self, accion: &str, datos: &Value) -> R<()> {
        let mut g = crate::bloquear(&self.ejemplo);
        let cad = |k: &str| {
            datos
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        if accion == "radio" {
            let Some(activo) = datos.get("activo").and_then(Value::as_bool) else {
                return Err("Estado de radio no válido.".into());
            };
            g.radio = activo;
            if !activo {
                g.actual = None;
            }
            return Ok(());
        }
        if cad("adaptador") != ADAPTADOR_SIMULADO {
            return Err("El adaptador Wi-Fi ya no está disponible.".into());
        }
        match accion {
            "scan" => Ok(()),
            "desconectar" => {
                g.actual = None;
                Ok(())
            }
            "olvidar" | "perfil" => {
                let uuid = cad("perfil");
                let i = g
                    .perfiles
                    .iter()
                    .position(|(u, _)| *u == uuid)
                    .ok_or("El perfil Wi-Fi ya no está disponible.")?;
                if accion == "olvidar" {
                    let (_, nombre) = g.perfiles.remove(i);
                    if g.actual.as_ref() == Some(&nombre) {
                        g.actual = None;
                    }
                } else if g.radio {
                    g.actual = Some(g.perfiles[i].1.clone());
                }
                Ok(())
            }
            "conectar" => {
                let punto = cad("ap");
                let (nombre, tipo) = if !punto.is_empty() {
                    let i = (0..REDES_SIMULADAS.len())
                        .find(|&i| punto_simulado(i) == punto && g.radio)
                        .ok_or("La red ya no está disponible. Vuelve a buscar.")?;
                    (
                        REDES_SIMULADAS[i].nombre.to_string(),
                        REDES_SIMULADAS[i].seguridad.to_string(),
                    )
                } else {
                    (cad("ssid"), cad("seguridad"))
                };
                configuracion(nombre.as_bytes(), &tipo, datos, punto.is_empty())?;
                if !g.perfiles.iter().any(|(_, n)| *n == nombre) {
                    let uuid = format!("sim-{}", g.siguiente);
                    g.siguiente += 1;
                    g.perfiles.push((uuid, nombre.clone()));
                }
                g.actual = Some(nombre);
                Ok(())
            }
            _ => Err("Acción Wi-Fi desconocida.".into()),
        }
    }

    fn simulado(&self) -> bool {
        true
    }
}

