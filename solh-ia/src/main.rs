mod api;
mod bench;
mod calidad;
mod chats;
mod compatibilidad;
mod convertir;
mod cuantizar;
mod datos;
mod diagnostico;
#[allow(dead_code)] // E1: lo usa el agente que escribe (E2 de docs/editar.md)
mod editar;
mod motor;
mod proceso_motor;
mod protocolo;
mod revisar;
mod trabajos;
mod vector_add;
mod vulkan;

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use api::App;
use ia_comun::config::Config;
use ia_comun::registro;
use solh_complemento::http::{Peticion, Respuesta};
use solh_complemento::procesos::{self, Fin};
use solh_complemento::servicio::{self, Contexto};

fn main() {
    let mut argumentos = std::env::args_os().skip(1);
    let comando = argumentos.next();
    if comando.as_deref() == Some(std::ffi::OsStr::new("inspeccionar-pesos")) {
        let Some(ruta) = argumentos.next().filter(|_| argumentos.next().is_none()) else {
            eprintln!("Uso: solh-ia inspeccionar-pesos ARCHIVO.safetensors | CARPETA_DEL_MODELO");
            std::process::exit(2);
        };
        match inspeccionar_pesos(&ruta) {
            Ok(informe) => println!("{informe}"),
            Err(error) => {
                eprintln!("No se pudieron inspeccionar los pesos: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("bench")) {
        let argumentos: Vec<_> = argumentos.collect();
        if argumentos.first().is_some_and(|a| a == "editar") {
            let opciones = match editar::bench::argumentos(&argumentos[1..]) {
                Ok(o) => o,
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(2);
                }
            };
            match editar::bench::ejecutar(&opciones) {
                Ok((_, archivo)) => eprintln!("Guardado en {}", archivo.display()),
                Err(error) => {
                    eprintln!("No se pudo medir: {error}");
                    std::process::exit(1);
                }
            }
            return;
        }
        if argumentos.first().is_some_and(|a| a == "revisar") {
            let opciones = match revisar::bench::argumentos(&argumentos[1..]) {
                Ok(o) => o,
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(2);
                }
            };
            match revisar::bench::ejecutar(&opciones) {
                Ok((_, archivo)) => eprintln!("Guardado en {}", archivo.display()),
                Err(error) => {
                    eprintln!("No se pudo medir: {error}");
                    std::process::exit(1);
                }
            }
            return;
        }
        let opciones = match bench::argumentos(&argumentos) {
            Ok(o) => o,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        };
        match bench::ejecutar(&opciones) {
            Ok((resultado, archivo)) => {
                println!("{resultado:#}");
                eprintln!("Guardado en {}", archivo.display());
            }
            Err(error) => {
                eprintln!("No se pudo medir: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("calidad")) {
        let argumentos: Vec<_> = argumentos.collect();
        match calidad::ejecutar(&argumentos) {
            Ok(ruta) => eprintln!("Guardado en {}", ruta.display()),
            Err(error) => {
                eprintln!("No se pudo medir: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("convertir")) {
        let argumentos: Vec<_> = argumentos.collect();
        match convertir::ejecutar(&argumentos) {
            Ok(destino) => println!("{}", destino.display()),
            Err(error) => {
                eprintln!("No se pudo convertir: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("cuantizar")) {
        let argumentos: Vec<_> = argumentos.collect();
        match cuantizar::ejecutar(&argumentos) {
            Ok(destino) => println!("{}", destino.display()),
            Err(error) => {
                eprintln!("No se pudo cuantizar: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("examinar")) {
        let argumentos: Vec<_> = argumentos.collect();
        match examinar(&argumentos) {
            Ok(texto) => print!("{texto}"),
            Err(error) => {
                eprintln!("No se pudo examinar: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("descargar")) {
        let argumentos: Vec<_> = argumentos.collect();
        if let Err(error) = descargar(&argumentos) {
            eprintln!("No se pudo descargar: {error}");
            std::process::exit(1);
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("revisar")) {
        let argumentos: Vec<_> = argumentos.collect();
        let opciones = match revisar::argumentos(&argumentos) {
            Ok(o) => o,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        };
        match revisar::ejecutar(&opciones) {
            Ok(informe) => match &opciones.salida {
                Some(ruta) => {
                    if let Err(error) = std::fs::write(ruta, informe) {
                        eprintln!("No se pudo escribir {}: {error}", ruta.display());
                        std::process::exit(1);
                    }
                    eprintln!("Informe en {}", ruta.display());
                }
                None => print!("{informe}"),
            },
            Err(error) => {
                eprintln!("No se pudo revisar: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("editar")) {
        let argumentos: Vec<_> = argumentos.collect();
        let opciones = match editar::consola::argumentos(&argumentos) {
            Ok(o) => o,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        };
        match editar::consola::ejecutar(&opciones) {
            Ok(texto) => print!("{texto}"),
            Err(error) => {
                eprintln!("No se pudo editar: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("datos")) {
        let argumentos: Vec<_> = argumentos.collect();
        match datos::ejecutar(&argumentos) {
            Ok(texto) => print!("{texto}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("motor")) {
        motor::principal();
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("diagnostico")) {
        let simulado = Contexto::del_entorno().es_simulado();
        let mut estado = diagnostico::estado(simulado);
        // Vulkan solo se consulta a mano: el servicio no carga controladores de GPU en su proceso.
        let informe = if simulado {
            serde_json::json!({ "disponible": false, "dispositivos": [], "error": "Desactivado en modo simulación." })
        } else {
            vulkan::informe()
        };
        agregar_vulkan(&mut estado, informe);
        println!("{estado:#}");
        return;
    }
    if comando.as_deref() == Some(std::ffi::OsStr::new("vector-add")) {
        let argumentos: Vec<_> = argumentos.collect();
        let indice = match vector_add::argumentos_indice(&argumentos) {
            Ok(indice) => indice,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(2);
            }
        };
        match vector_add::ejecutar(indice) {
            Ok(informe) => {
                println!("{informe:#}");
                if informe["correcto"] != true {
                    std::process::exit(1);
                }
            }
            Err(error) => {
                eprintln!("No se pudo ejecutar vector-add: {error}");
                std::process::exit(1);
            }
        }
        return;
    }
    let casa = match solh_complemento::entorno::casa() {
        Some(casa) => casa,
        None => std::env::temp_dir(),
    };
    let config = match Config::cargar(&casa) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("No se pudo preparar IA LH: {error}");
            std::process::exit(1);
        }
    };
    if let Err(error) = registro::iniciar(&casa) {
        eprintln!("No se pudo iniciar el registro de IA LH: {error}");
        std::process::exit(1);
    }
    let simulado = Contexto::del_entorno().es_simulado();
    let ejecutable = match std::env::current_exe() {
        Ok(e) => e,
        Err(error) => {
            eprintln!("No se pudo ubicar el ejecutable de IA LH: {error}");
            std::process::exit(1);
        }
    };
    log::info!("IA LH: servicio listo (simulado={simulado}).");
    let app = App::nueva(&casa, config, ejecutable, ia_descargas::hub::HUB.to_owned());
    app.vigilar_inactividad();
    let atender_app = app.clone();
    let responder: Arc<servicio::Atender> =
        Arc::new(move |peticion, contexto| atender(peticion, contexto, &atender_app));
    let ocupado: Arc<servicio::Ocupado> = Arc::new(move || app.ocupado());
    servicio::principal(
        "ia",
        env!("CARGO_PKG_VERSION"),
        Duration::from_secs(180),
        responder,
        ocupado,
    );
}

const USO_DESCARGAR: &str =
    "Uso: solh-ia descargar ORGANIZACION/MODELO [--revision REF] [--carpeta BASE]";

/// `solh-ia descargar`: la misma descarga verificada que la app (SHA-256 o id de git de cada archivo), desde la consola. Sin
/// `--revision`, la fijada en el catálogo o la última de main. Por omisión baja donde la busca la app
/// (`~/.local/share/solh-ia/modelos`).
fn descargar(args: &[std::ffi::OsString]) -> Result<(), String> {
    use ia_descargas::{catalogo, hub, Avance};
    let mut args = args.iter();
    let repo = args
        .next()
        .and_then(|r| r.to_str())
        .ok_or(USO_DESCARGAR)?
        .to_owned();
    if !hub::repo_valido(&repo) {
        return Err("el repositorio tiene que ser «organización/nombre»".into());
    }
    let mut revision = None;
    let mut base = None;
    while let Some(a) = args.next() {
        let valor = args.next().ok_or(USO_DESCARGAR)?;
        match a.to_str() {
            Some("--revision") => revision = Some(valor.to_str().ok_or(USO_DESCARGAR)?.to_owned()),
            Some("--carpeta") => base = Some(std::path::PathBuf::from(valor)),
            _ => return Err(USO_DESCARGAR.into()),
        }
    }
    let revision = revision.unwrap_or_else(|| {
        catalogo::SUGERIDOS
            .iter()
            .find(|s| s.repo == repo)
            .and_then(|s| s.revision)
            .unwrap_or("main")
            .to_owned()
    });
    let base = match base {
        Some(b) => b,
        None => solh_complemento::entorno::casa()
            .ok_or("no se sabe cuál es la carpeta personal")?
            .join(".local/share/solh-ia/modelos"),
    };
    let cancelar = std::sync::atomic::AtomicBool::new(false);
    let mut ultimo = std::time::Instant::now();
    let mut avance = |a: Avance| match a {
        Avance::Plan {
            revision,
            archivos,
            total,
        } => {
            eprintln!(
                "{repo} @ {revision}: {archivos} archivos, {} MiB",
                total / (1 << 20)
            );
        }
        Avance::Bytes {
            archivo,
            hechos,
            total,
        } => {
            if ultimo.elapsed().as_secs() >= 5 || hechos == total {
                ultimo = std::time::Instant::now();
                eprintln!(
                    "{archivo}: {} de {} MiB",
                    hechos / (1 << 20),
                    total / (1 << 20)
                );
            }
        }
        Avance::Verificando { archivo } => eprintln!("{archivo}: verificando"),
    };
    let (examen, requisitos) = compatibilidad::examinar(ia_descargas::hub::HUB, &repo, &revision)
        .map_err(|e| e.to_string())?;
    if let Some(m) = &requisitos.motivo {
        if !requisitos.bajable() {
            return Err(format!("no se baja: {m}"));
        }
        // Un modelo de voz válido se baja aunque el motor todavía no lo corra.
        eprintln!("Aviso: {m}.");
    }
    if let Some(s) = catalogo::SUGERIDOS.iter().find(|s| s.repo == repo) {
        eprintln!("Licencia de {}: {}.", s.nombre, s.licencia);
    }
    let m = ia_descargas::descargar_examinado(
        ia_descargas::hub::HUB,
        &base,
        examen,
        &cancelar,
        &mut avance,
    )
    .map_err(|e| e.to_string())?;
    let carpeta = ia_descargas::modelos::carpeta_de(&base, &m.repo, &m.revision)
        .map_err(|e| e.to_string())?;
    convertir::tras_descargar(&m.repo, &carpeta, &mut || {
        eprintln!("Convirtiendo a Safetensors…")
    })?;
    println!("{}", carpeta.display());
    Ok(())
}

const USO_EXAMINAR: &str =
    "Uso: solh-ia examinar ORGANIZACION/MODELO [--revision REF] [--vram GIB]";

/// `solh-ia examinar`: lo que ve la app antes de bajar un modelo. Baja solo `config.json` y dice si el motor lo corre, cuánto pesa
/// y cuánto contexto entraría en `--vram` GiB (por omisión, 8: la RTX 3070).
fn examinar(args: &[std::ffi::OsString]) -> Result<String, String> {
    use std::fmt::Write as _;
    let mut args = args.iter();
    let repo = args
        .next()
        .and_then(|r| r.to_str())
        .ok_or(USO_EXAMINAR)?
        .to_owned();
    let mut revision = "main".to_owned();
    let mut vram = 8u64 << 30;
    while let Some(a) = args.next() {
        let valor = args.next().and_then(|v| v.to_str()).ok_or(USO_EXAMINAR)?;
        match a.to_str() {
            Some("--revision") => revision = valor.to_owned(),
            Some("--vram") => {
                vram =
                    (valor.parse::<f64>().map_err(|_| USO_EXAMINAR)? * (1u64 << 30) as f64) as u64
            }
            _ => return Err(USO_EXAMINAR.into()),
        }
    }
    let (e, r) = compatibilidad::examinar(ia_descargas::hub::HUB, &repo, &revision)
        .map_err(|e| e.to_string())?;
    let pesos = e.bytes_pesos();
    let gb = |b: u64| format!("{:.2} GB", b as f64 / 1e9);
    let mut s = String::new();
    let _ = writeln!(s, "{} @ {}", e.repo, e.revision);
    let _ = writeln!(s, "Arquitectura: {}", r.arquitectura);
    let _ = writeln!(
        s,
        "Pesos: {} en {} archivos",
        gb(pesos),
        e.archivos
            .iter()
            .filter(|a| a.ruta.ends_with(".safetensors"))
            .count()
    );
    if let Some(kv) = r.kv_por_token {
        let _ = writeln!(s, "KV cache: {} KiB por token (f16)", kv >> 10);
    }
    let gib = vram as f64 / (1u64 << 30) as f64;
    let minimo = ia_modelo::requisitos::CONTEXTO_MINIMO;
    let entra = |bytes: u64| r.contexto_que_entra(bytes, vram).filter(|n| *n >= minimo);
    match (&r.motivo, entra(pesos), r.bytes_q4.and_then(entra)) {
        (Some(m), _, _) => {
            let _ = writeln!(s, "No se puede usar: {m}.");
        }
        (None, Some(n), _) => {
            let _ = writeln!(
                s,
                "Entra en {gib:.1} GiB con hasta {n} tokens de contexto (máximo del modelo: {}).",
                r.contexto_max.map_or("?".into(), |m| m.to_string())
            );
        }
        (None, None, Some(n)) => {
            let _ = writeln!(
                s,
                "No entra en {gib:.1} GiB tal como viene; cuantizado a 4 bits ({}) entra con hasta {n} tokens de contexto: \
                 bajarlo y correr `solh-ia cuantizar`.",
                gb(r.bytes_q4.unwrap_or(0))
            );
        }
        (None, None, None) if r.kv_por_token.is_some() => {
            let _ = writeln!(
                s,
                "No entra en {gib:.1} GiB, ni cuantizado a 4 bits: hacen falta {} con {minimo} tokens de contexto.",
                gb(r.vram(r.bytes_q4.unwrap_or(pesos), minimo).unwrap_or(0))
            );
        }
        (None, None, None) => {
            let _ = writeln!(
                s,
                "No se pudo estimar la VRAM: al config.json le faltan dimensiones."
            );
        }
    }
    Ok(s)
}

/// Un archivo: valida el encabezado sin leer los pesos. Una carpeta: abre el modelo (un archivo o shards con índice) y lo resume.
fn inspeccionar_pesos(ruta: &std::ffi::OsStr) -> Result<String, Box<dyn std::error::Error>> {
    let ruta = std::path::Path::new(ruta);
    if !ruta.is_dir() {
        let archivo = std::fs::File::open(ruta)?;
        let longitud = archivo.metadata()?.len();
        return Ok(format!(
            "Tensores válidos: {}",
            ia_safetensors::contar_tensores(archivo, longitud)?
        ));
    }
    let modelo = ia_safetensors::Modelo::abrir(ruta)?;
    let mut tipos = std::collections::BTreeMap::new();
    for nombre in modelo.nombres() {
        if let Some(t) = modelo.tensor(nombre) {
            *tipos.entry(format!("{:?}", t.tipo)).or_insert(0usize) += 1;
        }
    }
    Ok(format!(
        "Tensores válidos: {} en {} archivo(s), {} capas, {} MB. Tipos: {tipos:?}",
        modelo.nombres().len(),
        modelo.archivos().len(),
        modelo.capas(),
        modelo.bytes() / 1_000_000
    ))
}

fn atender(peticion: &Peticion, contexto: &Contexto, app: &Arc<App>) -> Option<Respuesta> {
    if peticion.ruta != "/api/ia/estado" {
        return api::atender(peticion, contexto, app);
    }
    if peticion.metodo != "GET" {
        return Some(Respuesta::error(405, "Método no permitido."));
    }
    log::debug!("IA LH: consulta de estado.");
    let simulado = contexto.es_simulado();
    let mut respuesta = diagnostico::estado(simulado);
    if !simulado {
        app.diagnosticos.fetch_add(1, Ordering::SeqCst);
        let informe = diagnostico_aislado().unwrap_or_else(
            |error| serde_json::json!({ "disponible": false, "dispositivos": [], "error": error }),
        );
        agregar_vulkan(&mut respuesta, informe);
        app.diagnosticos.fetch_sub(1, Ordering::SeqCst);
    }
    respuesta["backend_preferido"] = serde_json::json!(app.backend_preferido);
    respuesta["minutos_sin_modelo"] = app.minutos_sin_modelo.into();
    respuesta["trabajos"] = app.trabajos.activos().len().into();
    respuesta["api_local"] = app.api_local.load(Ordering::SeqCst).into();
    respuesta["puerto_api_local"] = app.puerto_api_local.into();
    let resumen = app.resumen();
    respuesta["modelo_cargado"] = resumen["modelo_cargado"].clone();
    respuesta["descargas"] = resumen["descargas"].clone();
    Some(Respuesta::json(200, respuesta.to_string()))
}

fn agregar_vulkan(estado: &mut serde_json::Value, informe: serde_json::Value) {
    if informe["disponible"] == true {
        let rtx_visible = informe["dispositivos"]
            .as_array()
            .is_some_and(|dispositivos| dispositivos.iter().any(|d| d["rtx_3070"] == true));
        if rtx_visible {
            estado["mensaje"] =
                "Vulkan reconoce la RTX 3070. Ejecutá solh-ia vector-add para validar el cómputo."
                    .into();
        } else if estado["gpus"]
            .as_array()
            .is_some_and(|gpus| !gpus.is_empty())
        {
            estado["mensaje"] = "La RTX 3070 aparece en el bus PCI, pero Vulkan no la enumera. Revisá el controlador NVIDIA en Ajustes → Drivers.".into();
        }
    }
    estado["vulkan"] = informe;
}

fn diagnostico_aislado() -> Result<serde_json::Value, String> {
    let ejecutable = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut orden = Command::new(ejecutable);
    let mut hijo = procesos::en_grupo(&mut orden)
        .arg("diagnostico")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar el diagnóstico Vulkan: {e}"))?;
    let Some(salida) = hijo.stdout.take() else {
        procesos::matar(&mut hijo);
        return Err("No se pudo capturar el diagnóstico Vulkan.".into());
    };
    // Drenar la salida mientras el hijo se ejecuta evita que se bloquee al llenar la tubería.
    let lectura = match std::thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        salida.take(1024 * 1024).read_to_end(&mut bytes)?;
        Ok::<_, std::io::Error>(bytes)
    }) {
        Ok(lectura) => lectura,
        Err(e) => {
            procesos::matar(&mut hijo);
            return Err(e.to_string());
        }
    };
    match procesos::vigilar(
        &mut hijo,
        Duration::from_secs(5),
        Duration::from_secs(5),
        || Ok::<_, ()>(()),
    ) {
        Ok(Fin::Termino(estado)) if estado.success() => {}
        Ok(Fin::Termino(estado)) => {
            return Err(format!("El diagnóstico Vulkan terminó con {estado}."))
        }
        Ok(_) => return Err("El diagnóstico Vulkan superó los 5 segundos.".into()),
        Err(e) => return Err(format!("No se pudo esperar el diagnóstico Vulkan: {e}")),
    }
    let bytes = lectura
        .join()
        .map_err(|_| "Falló la lectura del diagnóstico Vulkan.")?
        .map_err(|e| e.to_string())?;
    let informe: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("El diagnóstico Vulkan devolvió datos inválidos: {e}"))?;
    informe
        .get("vulkan")
        .cloned()
        .ok_or_else(|| "Falta el resultado de Vulkan.".into())
}


