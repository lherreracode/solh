//! `solhd diagnostico`: comprueba lo que se puede automatizar de «SOLH en un USB, en una PC real» (PLAN-USB.md, etapa 3) y deja un informe
//! del equipo para ver qué hardware y qué firmware faltan. Solo lee: nunca monta, escribe ni instala nada fuera de su propio informe.
//!   solhd diagnostico                              informe (y copia en la carpeta personal)
//!   solhd diagnostico persistencia iniciar [PAQ]   deja un archivo, un ajuste y (a mano) un paquete para comprobar tras reiniciar
//!   solhd diagnostico persistencia verificar       comprueba que sobrevivieron y cuenta los reinicios
//!   solhd diagnostico rendimiento [CARPETA]        mide velocidad del medio (lectura/escritura seguida y al azar) para comparar pendrives y SSD
//! Las pruebas que dependen de mirar y escuchar (audio, Wi-Fi conectado, monitor externo, retirar el USB) quedan en una lista para el usuario.
use crate::error::{Error, Resultado};
use crate::ordenes::{Orden, Reales, Sistema};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estado {
    Ok,
    Aviso,
    Fallo,
    Info,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub estado: Estado,
    pub texto: String,
}

pub struct Seccion {
    pub titulo: &'static str,
    pub items: Vec<Item>,
}

/// Dónde está lo que se lee (en las pruebas, un árbol de mentira).
pub struct Entorno {
    pub sys: PathBuf,
    pub proc_: PathBuf,
    pub dev: PathBuf,
}

impl Entorno {
    pub fn real() -> Entorno {
        Entorno {
            sys: "/sys".into(),
            proc_: "/proc".into(),
            dev: "/dev".into(),
        }
    }
    fn leer(&self, base: &Path, rel: &str) -> String {
        leer(&base.join(rel))
    }
}

fn leer(p: &Path) -> String {
    fs::read_to_string(p)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}
fn item(estado: Estado, texto: impl Into<String>) -> Item {
    Item {
        estado,
        texto: texto.into(),
    }
}

fn es_bus_usb(ruta: &Path) -> bool {
    ruta.components().any(|c| {
        c.as_os_str().to_str().is_some_and(|n| {
            n.len() > 3 && n.starts_with("usb") && n[3..].bytes().all(|b| b.is_ascii_digit())
        })
    })
}

fn nombre_enlace(p: &Path) -> String {
    fs::read_link(p)
        .ok()
        .and_then(|l| l.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_default()
}

/// Disco entero al que pertenece un dispositivo de bloques (una partición → su disco).
fn disco_de(sys: &Path, nombre: &str) -> Option<(String, PathBuf)> {
    let real = fs::canonicalize(sys.join("class/block").join(nombre)).ok()?;
    let disco = if real.join("partition").exists() {
        real.parent()?.file_name()?.to_string_lossy().to_string()
    } else {
        nombre.to_string()
    };
    let ruta = if real.join("partition").exists() {
        real.parent()?.to_path_buf()
    } else {
        real
    };
    Some((disco, ruta))
}

fn discos(e: &Entorno) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(e.sys.join("block"))
        .map(|r| {
            r.flatten()
                .map(|x| x.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    v.retain(|n| {
        !["loop", "ram", "zram", "dm-", "sr", "md", "nbd"]
            .iter()
            .any(|p| n.starts_with(p))
    });
    v.sort();
    v
}

fn tamano_gb(e: &Entorno, disco: &str) -> String {
    let s: f64 = e
        .leer(&e.sys, &format!("block/{disco}/size"))
        .parse()
        .unwrap_or(0.0);
    format!("{:.1} GB", s * 512.0 / 1e9)
}

/// Registro del kernel del arranque actual. El usuario `solh` está en el grupo `systemd-journal`, así que no necesita sudo.
fn registro_kernel(sis: &Sistema) -> Result<String, String> {
    const EJEMPLO: &str = "Linux version 6.12.0-solh (simulado)\nusb 2-1: new high-speed USB device number 2 using xhci_hcd\n";
    for (prog, args) in [
        ("journalctl", &["-k", "-b", "--no-pager", "-o", "cat"][..]),
        ("dmesg", &[][..]),
    ] {
        if let Ok(t) = sis.ejecutar(
            &Orden::nueva(prog)
                .args(args)
                .plazo(Duration::from_secs(20))
                .si_simula(EJEMPLO),
        ) {
            if !t.is_empty() {
                return Ok(t);
            }
        }
    }
    Err("ni journalctl ni dmesg se pudieron leer sin permisos".into())
}

pub fn informe(e: &Entorno, registro: Result<String, String>, sis: &Sistema) -> Vec<Seccion> {
    let mut s = vec![
        Seccion {
            titulo: "Equipo",
            items: equipo(e),
        },
        Seccion {
            titulo: "Arranque desde USB",
            items: vec![arranque_usb(e)],
        },
        Seccion {
            titulo: "Discos internos",
            items: discos_internos(e),
        },
        Seccion {
            titulo: "Gráficos y pantallas",
            items: pantalla(e),
        },
        Seccion {
            titulo: "Red",
            items: red(e),
        },
        Seccion {
            titulo: "Sonido",
            items: audio(e),
        },
        Seccion {
            titulo: "Teclado y ratón",
            items: entrada(e),
        },
        Seccion {
            titulo: "Firmware que el kernel no encontró",
            items: firmware(registro),
        },
    ];
    // Solo en el entorno real: en las pruebas, `e` es un árbol de mentira y el espacio de la máquina que las corre no importa.
    if e.sys == Path::new("/sys") {
        s.push(Seccion {
            titulo: "Espacio del medio",
            items: espacio(
                Path::new("/"),
                &crate::entorno::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_default(),
                sis,
            ),
        });
    }
    s.push(Seccion { titulo: "Para comprobar a mano (no se puede automatizar)", items: [
        "Sonido: reproduce un archivo desde el Reproductor y escúchalo; prueba el volumen en Ajustes → Sonido.",
        "Wi-Fi: Ajustes → Red → conecta a una red y abre una página en el Navegador.",
        "Ethernet: conecta un cable y comprueba que el panel muestra tráfico de red.",
        "Monitor externo: conéctalo, usa Ajustes → Pantalla para espejar o extender, y desenchúfalo en caliente.",
        "Persistencia: `solhd diagnostico persistencia iniciar`, instala el paquete que indica, reinicia tres veces y corre `verificar`.",
        "Rendimiento: `solhd diagnostico rendimiento` en cada medio y puerto (pendrive USB 3, SSD externo) y compara los informes.",
        "Retirar el USB: apaga, saca el pendrive, y comprueba que el equipo vuelve a su sistema de siempre. Vuelve a probar en otro puerto USB y, si quieres portabilidad, en una segunda PC.",
    ].iter().map(|t| item(Estado::Info, *t)).collect() });
    s
}

pub fn a_texto(secciones: &[Seccion]) -> String {
    let mut t = String::new();
    for s in secciones {
        t.push_str(&format!("\n== {} ==\n", s.titulo));
        for i in &s.items {
            let m = match i.estado {
                Estado::Ok => "[ok]   ",
                Estado::Aviso => "[aviso]",
                Estado::Fallo => "[FALLA]",
                Estado::Info => "       ",
            };
            t.push_str(&format!("{m} {}\n", i.texto));
        }
    }
    t
}

fn hay_fallos(s: &[Seccion]) -> bool {
    s.iter()
        .any(|x| x.items.iter().any(|i| i.estado == Estado::Fallo))
}

/// Punto de entrada de `solhd diagnostico …`. Devuelve el código de salida.
pub fn cli(args: &[String]) -> i32 {
    let home = crate::entorno::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let e = Entorno::real();
    // La línea de órdenes corre siempre sobre el sistema de verdad.
    let sis: Sistema = std::sync::Arc::new(Reales);
    if args.first().map(String::as_str) == Some("persistencia") {
        return match persistencia(&args[1..], &home, &e, &|p| paquete_instalado(p, &sis)) {
            Ok((t, ok)) => {
                print!("{t}");
                if ok {
                    0
                } else {
                    1
                }
            }
            Err(m) => {
                eprintln!("solhd: {m}");
                2
            }
        };
    }
    if args.first().map(String::as_str) == Some("rendimiento") {
        let dir = args
            .get(1)
            .map(PathBuf::from)
            .unwrap_or_else(|| home.clone());
        println!(
            "Midiendo el medio de {} (unos 20 s; no lo retires)…",
            dir.display()
        );
        let mut items = Vec::new();
        if let Some(t) = tiempo_de_arranque(&sis) {
            items.push(item(Estado::Info, format!("Arranque: {t}")));
        }
        match medir_rendimiento(&dir, 256, 4.0) {
            Ok(r) => items.extend(rendimiento_a_items(&r)),
            Err(m) => {
                eprintln!("solhd: {m}");
                return 1;
            }
        }
        let s = [
            Seccion {
                titulo: "Rendimiento del medio",
                items,
            },
            Seccion {
                titulo: "Espacio del medio",
                items: espacio(Path::new("/"), &home, &sis),
            },
        ];
        let texto = format!(
            "Rendimiento de SOLH en USB — {}\n{}",
            crate::ajustes::fecha_iso_local(),
            a_texto(&s)
        );
        print!("{texto}");
        let destino = home.join(format!(
            "rendimiento-usb-{}.txt",
            crate::ajustes::fecha_iso_local().replace([':', ' ', 'T'], "-")
        ));
        match fs::write(&destino, &texto) {
            Ok(()) => println!(
                "\nInforme guardado en {} (compara el de cada medio y cada puerto)",
                destino.display()
            ),
            Err(er) => eprintln!("\nNo se pudo guardar el informe: {er}"),
        }
        return 0;
    }
    if !args.is_empty() {
        eprintln!(
            "Uso: solhd diagnostico [persistencia iniciar|verificar | rendimiento [CARPETA]]"
        );
        return 2;
    }
    let s = informe(&e, registro_kernel(&sis), &sis);
    let texto = format!(
        "Diagnóstico de SOLH en USB — {}\n{}",
        crate::ajustes::fecha_iso_local(),
        a_texto(&s)
    );
    print!("{texto}");
    let destino = home.join(format!(
        "diagnostico-usb-{}.txt",
        crate::ajustes::fecha_iso_local().replace([':', ' ', 'T'], "-")
    ));
    match fs::write(&destino, &texto) {
        Ok(()) => println!("\nInforme guardado en {}", destino.display()),
        Err(er) => eprintln!("\nNo se pudo guardar el informe: {er}"),
    }
    if hay_fallos(&s) {
        1
    } else {
        0
    }
}

mod equipo;
use equipo::*;
mod persistencia;
use persistencia::*;
mod rendimiento;
use rendimiento::*;
mod api;

pub(crate) use api::rutas;
pub(crate) use rendimiento::libre_y_total;

#[cfg(test)]
mod pruebas;
