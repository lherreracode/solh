//! El router de ejemplo del modo simulado: un MikroTik de mentira que corre en un hilo y habla el protocolo binario de la API de
//! RouterOS por un canal local. Winbox se conecta a él con el mismo cliente (`routeros.rs`) que usa con uno de verdad, así que en
//! simulado corren el login, la codificación y la lectura de respuestas. Acepta cualquier usuario y contraseña.
//!
//! Lo que imita: `print` de los menús (con datos de ejemplo en los principales y vacíos en el resto), `add`, `set`, `remove`,
//! `enable` y `disable` sobre esas tablas (los cambios duran mientras viva el servicio), ping, traceroute, tráfico de una interfaz y
//! reiniciar o apagar (que no hacen nada). Una orden que no conoce responde `!trap` con «no such command», como RouterOS.
use super::routeros::{encode_length, Conector, RosError, RouterOs};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

type Fila = BTreeMap<String, String>;
type Tablas = BTreeMap<String, Vec<Fila>>;

pub struct RouterSimulado {
    tablas: Arc<Mutex<(Tablas, u32)>>,
}

impl Default for RouterSimulado {
    fn default() -> Self {
        RouterSimulado {
            tablas: Arc::new(Mutex::new((tablas_de_ejemplo(), 100))),
        }
    }
}

impl Conector for RouterSimulado {
    fn conectar(
        &self,
        _host: &str,
        user: &str,
        pass: &str,
        _port: u16,
        _tls: bool,
        _esperada: Option<&str>,
        _timeout: Duration,
    ) -> Result<RouterOs, RosError> {
        let (cliente, servidor) = UnixStream::pair()
            .map_err(|e| RosError(format!("No se pudo abrir el router simulado ({e})")))?;
        let tablas = self.tablas.clone();
        std::thread::spawn(move || atender(servidor, &tablas));
        RouterOs::sobre(Box::new(cliente), user, pass)
    }
    fn simulado(&self) -> bool {
        true
    }
}

fn fila(pares: &[(&str, &str)]) -> Fila {
    pares
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn tablas_de_ejemplo() -> Tablas {
    let mut t = Tablas::new();
    let mut poner = |ruta: &str, filas: Vec<Fila>| {
        let filas = filas
            .into_iter()
            .enumerate()
            .map(|(i, mut f)| {
                f.entry(".id".into()).or_insert(format!("*{:X}", i + 1));
                f
            })
            .collect();
        t.insert(ruta.to_string(), filas);
    };
    poner(
        "/system/identity",
        vec![fila(&[("name", "MikroTik-simulado")])],
    );
    poner(
        "/system/resource",
        vec![fila(&[
            ("uptime", "3d4h12m"),
            ("version", "7.16.2 (stable, simulado)"),
            ("board-name", "hAP ax2"),
            ("cpu", "ARM64"),
            ("cpu-load", "7"),
            ("free-memory", "780140544"),
            ("total-memory", "1073741824"),
            ("free-hdd-space", "98041856"),
            ("total-hdd-space", "134217728"),
            ("architecture-name", "arm64"),
        ])],
    );
    poner(
        "/system/clock",
        vec![fila(&[
            ("time", "10:30:00"),
            ("date", "2026-11-28"),
            ("time-zone-name", "America/Argentina/Buenos_Aires"),
        ])],
    );
    poner(
        "/system/routerboard",
        vec![fila(&[
            ("model", "C52iG-5HaxD2HaxD"),
            ("serial-number", "SIMULADO01"),
            ("firmware-type", "ipq6000"),
            ("current-firmware", "7.16.2"),
            ("upgrade-firmware", "7.16.2"),
        ])],
    );
    poner(
        "/system/package",
        vec![fila(&[
            ("name", "routeros"),
            ("version", "7.16.2"),
            ("build-time", "2026-10-01"),
            ("disabled", "false"),
        ])],
    );
    poner(
        "/user",
        vec![fila(&[
            ("name", "admin"),
            ("group", "full"),
            ("address", ""),
            ("last-logged-in", "2026-11-28 10:29:00"),
        ])],
    );
    let ether = |n: &str, mac: &str, run: &str| {
        fila(&[
            ("name", n),
            ("type", "ether"),
            ("mtu", "1500"),
            ("mac-address", mac),
            ("running", run),
            ("disabled", "false"),
            ("rx-byte", "182736451"),
            ("tx-byte", "91827364"),
        ])
    };
    poner(
        "/interface",
        vec![
            ether("ether1", "48:A9:8A:00:00:01", "true"),
            ether("ether2", "48:A9:8A:00:00:02", "true"),
            ether("ether3", "48:A9:8A:00:00:03", "false"),
            fila(&[
                ("name", "bridge"),
                ("type", "bridge"),
                ("mtu", "1500"),
                ("mac-address", "48:A9:8A:00:00:02"),
                ("running", "true"),
                ("disabled", "false"),
                ("rx-byte", "0"),
                ("tx-byte", "0"),
            ]),
            fila(&[
                ("name", "wifi1"),
                ("type", "wifi"),
                ("mtu", "1500"),
                ("mac-address", "48:A9:8A:00:00:10"),
                ("running", "true"),
                ("disabled", "false"),
                ("rx-byte", "51234987"),
                ("tx-byte", "23456789"),
            ]),
        ],
    );
    poner(
        "/interface/ethernet",
        ["ether1", "ether2", "ether3"]
            .iter()
            .map(|n| {
                fila(&[
                    ("name", n),
                    ("mac-address", "48:A9:8A:00:00:01"),
                    ("speed", "1G-baseT-full"),
                    ("full-duplex", "true"),
                    ("auto-negotiation", "true"),
                    ("disabled", "false"),
                ])
            })
            .collect(),
    );
    poner(
        "/interface/bridge",
        vec![fila(&[
            ("name", "bridge"),
            ("mtu", "auto"),
            ("mac-address", "48:A9:8A:00:00:02"),
            ("protocol-mode", "rstp"),
            ("disabled", "false"),
        ])],
    );
    poner(
        "/interface/bridge/port",
        ["ether2", "ether3", "wifi1"]
            .iter()
            .map(|n| {
                fila(&[
                    ("interface", n),
                    ("bridge", "bridge"),
                    ("pvid", "1"),
                    ("horizon", "none"),
                    ("disabled", "false"),
                ])
            })
            .collect(),
    );
    poner(
        "/ip/address",
        vec![
            fila(&[
                ("address", "192.168.88.1/24"),
                ("network", "192.168.88.0"),
                ("interface", "bridge"),
                ("disabled", "false"),
            ]),
            fila(&[
                ("address", "200.45.10.23/29"),
                ("network", "200.45.10.16"),
                ("interface", "ether1"),
                ("disabled", "false"),
            ]),
        ],
    );
    poner(
        "/ip/route",
        vec![
            fila(&[
                ("dst-address", "0.0.0.0/0"),
                ("gateway", "200.45.10.17"),
                ("distance", "1"),
                ("active", "true"),
                ("static", "true"),
                ("disabled", "false"),
            ]),
            fila(&[
                ("dst-address", "192.168.88.0/24"),
                ("gateway", "bridge"),
                ("distance", "0"),
                ("active", "true"),
                ("static", "false"),
                ("disabled", "false"),
            ]),
        ],
    );
    poner(
        "/ip/pool",
        vec![fila(&[
            ("name", "dhcp"),
            ("ranges", "192.168.88.10-192.168.88.254"),
            ("next-pool", "none"),
        ])],
    );
    poner(
        "/ip/dns",
        vec![fila(&[
            ("servers", "1.1.1.1,8.8.8.8"),
            ("dynamic-servers", ""),
            ("allow-remote-requests", "true"),
            ("cache-size", "2048KiB"),
            ("cache-used", "152KiB"),
        ])],
    );
    poner(
        "/ip/dhcp-server",
        vec![fila(&[
            ("name", "defconf"),
            ("interface", "bridge"),
            ("lease-time", "30m"),
            ("address-pool", "dhcp"),
            ("disabled", "false"),
        ])],
    );
    poner(
        "/ip/dhcp-server/lease",
        vec![
            fila(&[
                ("address", "192.168.88.20"),
                ("mac-address", "A4:83:E7:11:22:33"),
                ("host-name", "notebook"),
                ("server", "defconf"),
                ("status", "bound"),
                ("expires-after", "24m"),
            ]),
            fila(&[
                ("address", "192.168.88.31"),
                ("mac-address", "3C:22:FB:44:55:66"),
                ("host-name", "telefono"),
                ("server", "defconf"),
                ("status", "bound"),
                ("expires-after", "11m"),
            ]),
        ],
    );
    poner(
        "/ip/service",
        [
            ("telnet", "23", "true"),
            ("ftp", "21", "true"),
            ("www", "80", "false"),
            ("ssh", "22", "false"),
            ("api", "8728", "false"),
            ("winbox", "8291", "false"),
            ("api-ssl", "8729", "false"),
        ]
        .iter()
        .map(|(n, p, d)| fila(&[("name", n), ("port", p), ("address", ""), ("disabled", d)]))
        .collect(),
    );
    poner(
        "/ip/firewall/filter",
        vec![
            fila(&[
                ("chain", "input"),
                ("action", "accept"),
                ("src-address", ""),
                ("dst-address", ""),
                ("protocol", ""),
                ("dst-port", ""),
                ("in-interface", ""),
                ("out-interface", ""),
                ("disabled", "false"),
            ]),
            fila(&[
                ("chain", "input"),
                ("action", "drop"),
                ("src-address", ""),
                ("dst-address", ""),
                ("protocol", ""),
                ("dst-port", ""),
                ("in-interface", "ether1"),
                ("out-interface", ""),
                ("disabled", "false"),
            ]),
        ],
    );
    poner(
        "/ip/firewall/nat",
        vec![fila(&[
            ("chain", "srcnat"),
            ("action", "masquerade"),
            ("src-address", ""),
            ("dst-address", ""),
            ("protocol", ""),
            ("dst-port", ""),
            ("to-addresses", ""),
            ("to-ports", ""),
            ("disabled", "false"),
        ])],
    );
    poner(
        "/ip/arp",
        vec![fila(&[
            ("address", "192.168.88.20"),
            ("mac-address", "A4:83:E7:11:22:33"),
            ("interface", "bridge"),
            ("published", "false"),
            ("dynamic", "true"),
        ])],
    );
    poner(
        "/ip/neighbor",
        vec![fila(&[
            ("interface", "ether2"),
            ("address", "192.168.88.2"),
            ("mac-address", "48:A9:8A:AA:BB:CC"),
            ("identity", "switch-oficina"),
            ("platform", "MikroTik"),
            ("board", "CRS326"),
            ("version", "7.15"),
        ])],
    );
    poner(
        "/system/health",
        vec![fila(&[
            ("voltage", "24.1"),
            ("temperature", "44"),
            ("state", "ok"),
            ("active-fan", "none"),
        ])],
    );
    t
}

fn leer_largo(c: &mut UnixStream) -> Option<usize> {
    let mut b = [0u8; 1];
    c.read_exact(&mut b).ok()?;
    let (extra, cabeza) = match b[0] as usize {
        x @ 0..=0x7F => return Some(x),
        x @ 0x80..=0xBF => (1, x & 0x3F),
        x @ 0xC0..=0xDF => (2, x & 0x1F),
        x @ 0xE0..=0xEF => (3, x & 0x0F),
        _ => (4, 0),
    };
    let mut resto = vec![0u8; extra];
    c.read_exact(&mut resto).ok()?;
    Some(resto.iter().fold(cabeza, |a, x| (a << 8) | *x as usize))
}

fn leer_oracion(c: &mut UnixStream) -> Option<Vec<String>> {
    let mut palabras = Vec::new();
    loop {
        let largo = leer_largo(c)?;
        if largo == 0 {
            return Some(palabras);
        }
        let mut p = vec![0u8; largo];
        c.read_exact(&mut p).ok()?;
        palabras.push(String::from_utf8_lossy(&p).into_owned());
    }
}

fn enviar(c: &mut UnixStream, palabras: &[String]) -> bool {
    let mut salida = Vec::new();
    for p in palabras {
        salida.extend(encode_length(p.len()));
        salida.extend(p.as_bytes());
    }
    salida.push(0);
    c.write_all(&salida).is_ok()
}

fn fila_a_palabras(f: &Fila) -> Vec<String> {
    std::iter::once("!re".to_string())
        .chain(f.iter().map(|(k, v)| format!("={k}={v}")))
        .collect()
}

/// `=clave=valor` → (clave, valor).
fn parametros(palabras: &[String]) -> Vec<(String, String)> {
    palabras
        .iter()
        .filter_map(|p| {
            p.strip_prefix('=')?
                .split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
        })
        .collect()
}

/// Responde una orden: las oraciones que van antes de `!done` y, si hubo, el `=ret=`.
fn responder(
    orden: &str,
    palabras: &[String],
    datos: &mut (Tablas, u32),
) -> Result<(Vec<Vec<String>>, Option<String>), String> {
    let params = parametros(palabras);
    let param = |k: &str| params.iter().find(|(c, _)| c == k).map(|(_, v)| v.clone());
    let (tablas, siguiente) = datos;
    match orden {
        "/login" => Ok((vec![], None)),
        "/system/reboot" | "/system/shutdown" => Ok((vec![], None)),
        "/ping" => {
            let destino = param("address").unwrap_or_default();
            let n: u32 = param("count")
                .and_then(|c| c.parse().ok())
                .unwrap_or(4)
                .min(20);
            Ok((
                (0..n)
                    .map(|i| {
                        vec![
                            "!re".into(),
                            format!("=seq={i}"),
                            format!("=host={destino}"),
                            "=size=56".into(),
                            "=ttl=57".into(),
                            format!("=time={}ms", 11 + i % 4),
                            format!("=sent={}", i + 1),
                            format!("=received={}", i + 1),
                            "=packet-loss=0".into(),
                        ]
                    })
                    .collect(),
                None,
            ))
        }
        "/tool/traceroute" => {
            let destino = param("address").unwrap_or_default();
            Ok((
                vec![
                    vec![
                        "!re".into(),
                        "=address=200.45.10.17".into(),
                        "=loss=0%".into(),
                        "=last=1.2ms".into(),
                    ],
                    vec![
                        "!re".into(),
                        format!("=address={destino}"),
                        "=loss=0%".into(),
                        "=last=12.8ms".into(),
                    ],
                ],
                None,
            ))
        }
        "/interface/monitor-traffic" => {
            // Varía con el tiempo, para que el gráfico se mueva.
            let t = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
                % 60;
            let rx = 2_000_000 + t * 180_000;
            Ok((
                vec![vec![
                    "!re".into(),
                    format!("=rx-bits-per-second={rx}"),
                    format!("=tx-bits-per-second={}", rx / 3),
                    "=rx-packets-per-second=410".into(),
                    "=tx-packets-per-second=220".into(),
                ]],
                None,
            ))
        }
        _ => {
            let (ruta, verbo) = orden.rsplit_once('/').ok_or("no such command")?;
            let buscar = |filas: &[Fila]| {
                param(".id").and_then(|id| filas.iter().position(|f| f.get(".id") == Some(&id)))
            };
            match verbo {
                "print" => Ok((
                    tablas
                        .get(ruta)
                        .map(|f| f.iter().map(fila_a_palabras).collect())
                        .unwrap_or_default(),
                    None,
                )),
                "add" => {
                    *siguiente += 1;
                    let id = format!("*{:X}", *siguiente);
                    let mut f: Fila = params.iter().filter(|(k, _)| k != ".id").cloned().collect();
                    f.insert(".id".into(), id.clone());
                    f.entry("disabled".into()).or_insert_with(|| "false".into());
                    tablas.entry(ruta.to_string()).or_default().push(f);
                    Ok((vec![], Some(id)))
                }
                "set" | "remove" | "enable" | "disable" => {
                    let filas = tablas.entry(ruta.to_string()).or_default();
                    let i = buscar(filas).ok_or("no such item")?;
                    match verbo {
                        "remove" => {
                            filas.remove(i);
                        }
                        "set" => {
                            for (k, v) in params.iter().filter(|(k, _)| k != ".id") {
                                filas[i].insert(k.clone(), v.clone());
                            }
                        }
                        _ => {
                            filas[i].insert("disabled".into(), (verbo == "disable").to_string());
                        }
                    }
                    Ok((vec![], None))
                }
                _ => Err("no such command".into()),
            }
        }
    }
}

/// Atiende una conexión hasta que el cliente la cierra.
fn atender(mut c: UnixStream, tablas: &Mutex<(Tablas, u32)>) {
    while let Some(palabras) = leer_oracion(&mut c) {
        let Some(orden) = palabras.first().cloned() else {
            continue;
        };
        let resultado = responder(
            &orden,
            &palabras[1..],
            &mut tablas.lock().unwrap_or_else(|e| e.into_inner()),
        );
        let mut salida: Vec<Vec<String>> = Vec::new();
        match resultado {
            Ok((filas, ret)) => {
                salida.extend(filas);
                salida.push(
                    std::iter::once("!done".to_string())
                        .chain(ret.map(|r| format!("=ret={r}")))
                        .collect(),
                );
            }
            Err(m) => {
                salida.push(vec!["!trap".into(), format!("=message={m}")]);
                salida.push(vec!["!done".into()]);
            }
        }
        if !salida.iter().all(|o| enviar(&mut c, o)) {
            return;
        }
    }
}
