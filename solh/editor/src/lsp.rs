//! Puente para los servidores de lenguaje (LSP). El navegador no puede lanzar programas ni hablar por stdio, así que
//! `solhd` arranca el servidor, le pone y le quita el encabezado `Content-Length` y entrega los mensajes por HTTP:
//! `iniciar` → `enviar` (mensaje JSON) → `recibir` (espera hasta que llegue algo) → `cerrar`.
//! Solo se pueden lanzar los servidores del catálogo; nunca un comando que llegue desde la página.
use crate::archivos::normalizar;
use crate::bloquear;
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::respuesta_valor;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

pub(crate) fn rutas(p: &Peticion, simular: bool) -> Option<Respuesta> {
    Some(match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/lsp/catalogo") => {
            if p.param("renovar") == Some("1") {
                ejecutables(true);
            }
            Respuesta::json(200, catalogo().to_string())
        }
        ("POST", "/api/lsp/iniciar") => respuesta_valor(iniciar(
            p.param("servidor").unwrap_or(""),
            p.param("raiz").unwrap_or(""),
        )),
        ("POST", "/api/lsp/enviar") => respuesta_valor(enviar(
            p.param("sesion").and_then(|v| v.parse().ok()).unwrap_or(0),
            &p.cuerpo,
        )),
        ("GET", "/api/lsp/recibir") => respuesta_valor(recibir(
            p.param("sesion").and_then(|v| v.parse().ok()).unwrap_or(0),
            p.param("espera").and_then(|v| v.parse().ok()).unwrap_or(20),
        )),
        ("POST", "/api/lsp/cerrar") => respuesta_valor(cerrar(
            p.param("sesion").and_then(|v| v.parse().ok()).unwrap_or(0),
        )),
        ("POST", "/api/lsp/instalar") => {
            respuesta_valor(instalar(p.param("servidor").unwrap_or(""), simular))
        }
        ("GET", "/api/lsp/instalacion") => {
            respuesta_valor(estado_instalacion(p.param("servidor").unwrap_or("")))
        }
        (_, r) if r.starts_with("/api/lsp/") => Respuesta::error(405, "Método no permitido"),
        _ => return None,
    })
}

const MAX_SESIONES: usize = 8;
const INACTIVO: Duration = Duration::from_secs(20 * 60);
const MAX_MENSAJE: usize = 64 * 1024 * 1024;

pub struct Servidor {
    pub id: &'static str,
    pub nombre: &'static str,
    pub extensiones: &'static [&'static str],
    pub comando: &'static str,
    pub args: &'static [&'static str],
    /// Paquetes de npm (requiere Node.js).
    pub npm: Option<&'static str>,
    pub manual: &'static str,
}

pub const CATALOGO: &[Servidor] = &[
    Servidor {
        id: "ts",
        nombre: "TypeScript / JavaScript",
        extensiones: &["js", "mjs", "cjs", "jsx", "ts", "mts", "tsx"],
        comando: "typescript-language-server",
        args: &["--stdio"],
        npm: Some("typescript-language-server typescript"),
        manual: "npm install -g typescript-language-server typescript",
    },
    Servidor {
        id: "html",
        nombre: "HTML",
        extensiones: &["html", "htm"],
        comando: "vscode-html-language-server",
        args: &["--stdio"],
        npm: Some("vscode-langservers-extracted"),
        manual: "npm install -g vscode-langservers-extracted",
    },
    Servidor {
        id: "css",
        nombre: "CSS",
        extensiones: &["css", "scss", "less"],
        comando: "vscode-css-language-server",
        args: &["--stdio"],
        npm: Some("vscode-langservers-extracted"),
        manual: "npm install -g vscode-langservers-extracted",
    },
    Servidor {
        id: "json",
        nombre: "JSON",
        extensiones: &["json", "jsonc"],
        comando: "vscode-json-language-server",
        args: &["--stdio"],
        npm: Some("vscode-langservers-extracted"),
        manual: "npm install -g vscode-langservers-extracted",
    },
    Servidor {
        id: "php",
        nombre: "PHP",
        extensiones: &["php"],
        comando: "intelephense",
        args: &["--stdio"],
        npm: Some("intelephense"),
        manual: "npm install -g intelephense",
    },
    Servidor {
        id: "python",
        nombre: "Python",
        extensiones: &["py"],
        comando: "pylsp",
        args: &[],
        npm: None,
        manual: "sudo apt install python3-pylsp",
    },
    Servidor {
        id: "rust",
        nombre: "Rust",
        extensiones: &["rs"],
        comando: "rust-analyzer",
        args: &[],
        npm: None,
        manual: "rustup component add rust-analyzer rust-src",
    },
    Servidor {
        id: "go",
        nombre: "Go",
        extensiones: &["go"],
        comando: "gopls",
        args: &[],
        npm: None,
        manual: "sudo apt install gopls",
    },
    Servidor {
        id: "c",
        nombre: "C / C++",
        extensiones: &["c", "h", "cpp", "hpp", "cc"],
        comando: "clangd",
        args: &[],
        npm: None,
        manual: "sudo apt install clangd",
    },
];

/// Carpeta donde SOLH instala por su cuenta servidores de npm (sin tocar el sistema).
fn carpeta_npm() -> Option<PathBuf> {
    crate::entorno::casa_texto().map(|c| PathBuf::from(c).join(".local/share/solh/lsp"))
}

fn dirs_de_busqueda() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect();
    if let Some(c) = crate::entorno::casa_texto().map(PathBuf::from) {
        for extra in [
            ".cargo/bin",
            ".local/bin",
            "go/bin",
            ".local/share/solh/lsp/node_modules/.bin",
        ] {
            v.push(c.join(extra));
        }
    }
    for fijo in ["/usr/local/bin", "/usr/bin", "/bin"] {
        v.push(PathBuf::from(fijo));
    }
    v
}

static EJECUTABLES: OnceLock<Mutex<(Instant, BTreeMap<String, PathBuf>)>> = OnceLock::new();

fn ejecutables(renovar: bool) -> BTreeMap<String, PathBuf> {
    let cache = EJECUTABLES
        .get_or_init(|| Mutex::new((Instant::now() - Duration::from_secs(61), BTreeMap::new())));
    let mut cache = bloquear(cache);
    if renovar || cache.0.elapsed() >= Duration::from_secs(60) {
        let mut encontrados = BTreeMap::new();
        for dir in dirs_de_busqueda() {
            if let Ok(entradas) = fs::read_dir(dir) {
                for entrada in entradas.flatten() {
                    // `fs::metadata` sigue los enlaces simbólicos (en Debian npm, npx o node son enlaces); `DirEntry::metadata` no, y los descartaba.
                    if let Ok(meta) = fs::metadata(entrada.path()) {
                        if meta.is_file() && meta.permissions().mode() & 0o111 != 0 {
                            if let Ok(nombre) = entrada.file_name().into_string() {
                                encontrados.entry(nombre).or_insert_with(|| entrada.path());
                            }
                        }
                    }
                }
            }
        }
        cache.1 = encontrados;
        cache.0 = Instant::now();
    }
    cache.1.clone()
}

pub fn localizar(comando: &str) -> Option<PathBuf> {
    if comando.contains('/') {
        return None;
    }
    ejecutables(false).get(comando).cloned()
}

fn path_ampliado() -> String {
    dirs_de_busqueda()
        .iter()
        .map(|d| d.display().to_string())
        .collect::<Vec<_>>()
        .join(":")
}

fn por_id(id: &str) -> Result<&'static Servidor, Error> {
    CATALOGO.iter().find(|x| x.id == id).ok_or(Error::Http(
        404,
        "Servidor de lenguaje desconocido.".to_string(),
    ))
}

/// Un archivo ejecutable no siempre es un servidor: el `rust-analyzer` de rustup es un atajo que falla si falta el componente.
fn funciona(x: &Servidor) -> bool {
    let bin = match localizar(x.comando) {
        Some(b) => b,
        None => return false,
    };
    if x.id == "rust" {
        return Command::new(bin)
            .arg("--version")
            .env("PATH", path_ampliado())
            .stdin(Stdio::null())
            .output()
            .is_ok_and(|o| o.status.success());
    }
    true
}

pub fn catalogo() -> Value {
    let npm = localizar("npm").is_some();
    Value::Array(
        CATALOGO
            .iter()
            .map(|x| {
                let disponible = funciona(x);
                let instalable = !disponible && x.npm.is_some() && npm;
                json!({
                    "id": x.id,
                    "nombre": x.nombre,
                    "extensiones": x.extensiones,
                    "disponible": disponible,
                    "instalable": instalable,
                    "manual": x.manual,
                    "requiere_node": x.npm.is_some() && !npm,
                })
            })
            .collect(),
    )
}

// ---------------------------------------------------------------- Sesiones

struct Cola {
    datos: Mutex<(VecDeque<String>, bool)>, // mensajes pendientes, ¿sigue vivo?
    aviso: Condvar,
}

struct Sesion {
    hijo: Child,
    entrada: Arc<Mutex<ChildStdin>>,
    cola: Arc<Cola>,
    errores: Arc<Mutex<String>>,
    ultimo: Instant,
}

static SESIONES: Mutex<BTreeMap<u64, Sesion>> = Mutex::new(BTreeMap::new());
static SIGUIENTE: Mutex<u64> = Mutex::new(1);
static LIMPIADOR: Mutex<bool> = Mutex::new(false);

/// Lee mensajes `Content-Length: n\r\n\r\n{json}` de la salida del servidor.
fn leer_mensajes<R: Read>(lector: R, cola: Arc<Cola>) {
    let mut r = BufReader::new(lector);
    loop {
        let mut largo: Option<usize> = None;
        loop {
            let mut linea = String::new();
            match r.read_line(&mut linea) {
                Ok(0) | Err(_) => {
                    let mut d = bloquear(&cola.datos);
                    d.1 = false;
                    cola.aviso.notify_all();
                    return;
                }
                Ok(_) => {}
            }
            let l = linea.trim();
            if l.is_empty() {
                break;
            }
            if let Some(v) = l.to_ascii_lowercase().strip_prefix("content-length:") {
                largo = v.trim().parse().ok();
            }
        }
        let n = match largo {
            Some(n) if n <= MAX_MENSAJE => n,
            _ => continue,
        };
        let mut cuerpo = vec![0u8; n];
        if r.read_exact(&mut cuerpo).is_err() {
            let mut d = bloquear(&cola.datos);
            d.1 = false;
            cola.aviso.notify_all();
            return;
        }
        let mut d = bloquear(&cola.datos);
        d.0.push_back(String::from_utf8_lossy(&cuerpo).to_string());
        cola.aviso.notify_all();
    }
}

fn arrancar_limpiador() {
    let mut ya = bloquear(&LIMPIADOR);
    if *ya {
        return;
    }
    *ya = true;
    thread::spawn(|| loop {
        thread::sleep(Duration::from_secs(30));
        let mut ses = bloquear(&SESIONES);
        let muertas: Vec<u64> = ses
            .iter()
            .filter(|(_, x)| x.ultimo.elapsed() > INACTIVO)
            .map(|(k, _)| *k)
            .collect();
        for k in muertas {
            if let Some(mut x) = ses.remove(&k) {
                solh_comun::procesos::matar(&mut x.hijo);
            }
        }
    });
}

pub fn iniciar(servidor: &str, raiz: &str) -> Resultado {
    let srv = por_id(servidor)?;
    let dir = normalizar(raiz)?;
    if !dir.is_dir() {
        return Err(Error::Http(
            400,
            "La raíz del proyecto debe ser una carpeta.".into(),
        ));
    }
    let bin = {
        let _ = ejecutables(true);
        localizar(srv.comando)
    }
    .ok_or(Error::Http(
        409,
        format!("{} no está instalado.", srv.nombre),
    ))?;
    {
        let mut ses = bloquear(&SESIONES);
        // Sin servidores olvidados: se quitan los que ya terminaron antes de contar.
        let muertas: Vec<u64> = ses
            .iter_mut()
            .filter_map(|(k, x)| {
                x.hijo
                    .try_wait()
                    .map_or(true, |e| e.is_some())
                    .then_some(*k)
            })
            .collect();
        for k in muertas {
            ses.remove(&k);
        }
        if ses.len() >= MAX_SESIONES {
            return Err(Error::Http(
                429,
                "Hay demasiados servidores de lenguaje abiertos.".into(),
            ));
        }
    }
    let mut orden = Command::new(bin);
    orden
        .args(srv.args)
        .current_dir(&dir)
        .env("PATH", path_ampliado())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // grupo propio: los servidores en node lanzan hijos (tsserver, workers) que deben caer con él al cerrarlo
    let mut hijo = solh_comun::procesos::en_grupo(&mut orden)
        .spawn()
        .map_err(|e| Error::Http(500, format!("No se pudo iniciar {}: {}", srv.nombre, e)))?;
    let entrada = Arc::new(Mutex::new(
        hijo.stdin
            .take()
            .ok_or(Error::Http(500, "Sin entrada estándar.".to_string()))?,
    ));
    let salida = hijo
        .stdout
        .take()
        .ok_or(Error::Http(500, "Sin salida estándar.".to_string()))?;
    let errores = hijo.stderr.take();
    let cola = Arc::new(Cola {
        datos: Mutex::new((VecDeque::new(), true)),
        aviso: Condvar::new(),
    });
    let c2 = Arc::clone(&cola);
    thread::spawn(move || leer_mensajes(salida, c2));
    // Se guarda el final de lo que el servidor escribe por su salida de errores: sirve para explicar por qué falló.
    let cola_err = Arc::new(Mutex::new(String::new()));
    if let Some(mut e) = errores {
        let ce = Arc::clone(&cola_err);
        thread::spawn(move || {
            let mut b = [0u8; 4096];
            while let Ok(n) = e.read(&mut b) {
                if n == 0 {
                    break;
                }
                let mut t = bloquear(&ce);
                t.push_str(&String::from_utf8_lossy(&b[..n]));
                if t.len() > 4000 {
                    let c = t.len() - 4000;
                    let c = (c..t.len())
                        .find(|i| t.is_char_boundary(*i))
                        .unwrap_or(t.len());
                    *t = t[c..].to_string();
                }
            }
        });
    }
    // Sin espera de arranque: antes se esperaban 350 ms a ver si el servidor moría, y un servidor sano los pagaba siempre (el lector sigue vivo hasta que se
    // cierra). Si muere al iniciar, el primer `recibir` responde `vivo: false` con el final de su salida de errores, y el Editor falla en el acto con ese motivo.
    if let Ok(Some(_)) = hijo.try_wait() {
        let motivo = bloquear(&cola_err)
            .trim()
            .lines()
            .take(3)
            .collect::<Vec<_>>()
            .join(" ");
        return Err(Error::Http(
            500,
            format!(
                "{} se cerró al iniciar.{}",
                srv.nombre,
                if motivo.is_empty() {
                    String::new()
                } else {
                    format!(" {}", motivo)
                }
            ),
        ));
    }
    let id = {
        let mut n = bloquear(&SIGUIENTE);
        let v = *n;
        *n += 1;
        v
    };
    bloquear(&SESIONES).insert(
        id,
        Sesion {
            hijo,
            entrada,
            cola,
            errores: cola_err,
            ultimo: Instant::now(),
        },
    );
    arrancar_limpiador();
    Ok(json!({"sesion": id as i64, "servidor": srv.nombre}))
}

/// Lo de una sesión abierta con un servidor de lenguaje: su entrada, la cola de mensajes que llegan y el texto de error acumulado.
type PartesSesion = (Arc<Mutex<ChildStdin>>, Arc<Cola>, Arc<Mutex<String>>);

fn sesion(id: u64) -> Result<PartesSesion, Error> {
    let mut ses = bloquear(&SESIONES);
    let x = ses.get_mut(&id).ok_or(Error::Http(
        404,
        "La sesión del servidor de lenguaje terminó.".to_string(),
    ))?;
    x.ultimo = Instant::now();
    Ok((
        Arc::clone(&x.entrada),
        Arc::clone(&x.cola),
        Arc::clone(&x.errores),
    ))
}

pub fn enviar(id: u64, mensaje: &[u8]) -> Resultado {
    if mensaje.is_empty() || mensaje.len() > MAX_MENSAJE {
        return Err(Error::Http(400, "Mensaje no válido.".into()));
    }
    let (entrada, _, _) = sesion(id)?;
    let mut e = bloquear(&entrada);
    let cab = format!("Content-Length: {}\r\n\r\n", mensaje.len());
    e.write_all(cab.as_bytes())
        .and_then(|_| e.write_all(mensaje))
        .and_then(|_| e.flush())
        .map_err(|_| {
            Error::Http(
                410,
                "El servidor de lenguaje dejó de responder.".to_string(),
            )
        })?;
    Ok(json!({"ok": true}))
}

/// Espera hasta `espera` segundos a que haya mensajes del servidor y los entrega todos.
pub fn recibir(id: u64, espera: u64) -> Resultado {
    let (_, cola, errores) = sesion(id)?;
    let limite = Instant::now() + Duration::from_secs(espera.min(30));
    let mut d = bloquear(&cola.datos);
    while d.0.is_empty() && d.1 {
        let restante = limite.saturating_duration_since(Instant::now());
        if restante.is_zero() {
            break;
        }
        d = cola
            .aviso
            .wait_timeout(d, restante)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
    let mensajes: Vec<String> = d.0.drain(..).collect();
    let motivo = if d.1 {
        String::new()
    } else {
        bloquear(&errores)
            .trim()
            .lines()
            .rev()
            .take(3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" ")
    };
    Ok(json!({"mensajes": mensajes, "vivo": d.1, "motivo": motivo}))
}

pub fn cerrar(id: u64) -> Resultado {
    if let Some(mut x) = bloquear(&SESIONES).remove(&id) {
        solh_comun::procesos::matar(&mut x.hijo);
    }
    Ok(json!({"ok": true}))
}

// ---------------------------------------------------------------- Instalación

static INSTALACIONES: Mutex<BTreeMap<String, (String, String)>> = Mutex::new(BTreeMap::new()); // estado, salida

type PasoInstalacion = (String, Vec<String>);

fn ejecutar_instalacion(id: String, pasos: Vec<PasoInstalacion>) {
    let marca = |estado: &str, salida: &str| {
        bloquear(&INSTALACIONES).insert(id.clone(), (estado.to_string(), salida.to_string()));
    };
    let mut registro = String::new();
    for (prog, args) in pasos {
        registro.push_str(&format!("$ {} {}\n", prog, args.join(" ")));
        marca("en curso", &registro);
        match Command::new(&prog)
            .args(&args)
            .env("PATH", path_ampliado())
            .env("DEBIAN_FRONTEND", "noninteractive")
            .stdin(Stdio::null())
            .output()
        {
            Ok(o) => {
                registro.push_str(
                    &String::from_utf8_lossy(&o.stdout)
                        .lines()
                        .rev()
                        .take(6)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
                registro.push('\n');
                if !o.status.success() {
                    registro.push_str(
                        &String::from_utf8_lossy(&o.stderr)
                            .lines()
                            .take(6)
                            .collect::<Vec<_>>()
                            .join("\n"),
                    );
                    marca("error", &registro);
                    return;
                }
            }
            Err(e) => {
                registro.push_str(&format!("{}\n", e));
                marca("error", &registro);
                return;
            }
        }
    }
    ejecutables(true);
    marca("ok", &registro);
}

fn pasos_instalacion(srv: &Servidor, simular: bool) -> Result<Vec<PasoInstalacion>, Error> {
    if simular {
        return Ok(vec![("sleep".into(), vec!["1".into()])]);
    }
    // Los que no son de npm (Python, Go y C de Debian; Rust de rustup) no se instalan desde aquí: el usuario no tiene apt sin contraseña. Se muestra la orden manual.
    let pasos = if let (Some(pkgs), Some(npm), Some(dir)) =
        (srv.npm, localizar("npm"), carpeta_npm())
    {
        let mut a = vec![
            "install".to_string(),
            "--no-audit".into(),
            "--no-fund".into(),
            "--prefix".into(),
            dir.display().to_string(),
        ];
        a.extend(pkgs.split(' ').map(|x| x.to_string()));
        let _ = fs::create_dir_all(&dir);
        vec![(npm.display().to_string(), a)]
    } else if srv.npm.is_some() {
        return Err(Error::Http(409, format!("{} necesita Node.js y npm, que no están instalados en este sistema. Instálalos primero y vuelve a intentarlo.", srv.nombre)));
    } else {
        return Err(Error::Http(
            409,
            format!(
                "No se puede instalar desde aquí (falta el permiso de administrador). Prueba: {}",
                srv.manual
            ),
        ));
    };
    Ok(pasos)
}

pub fn instalar(servidor: &str, simular: bool) -> Resultado {
    let srv = por_id(servidor)?;
    if localizar(srv.comando).is_some() {
        return Err(Error::Http(
            409,
            format!("{} ya está instalado.", srv.nombre),
        ));
    }
    if bloquear(&INSTALACIONES)
        .get(srv.id)
        .is_some_and(|x| x.0 == "en curso")
    {
        return Err(Error::Http(409, "Ya hay una instalación en curso.".into()));
    }
    let pasos = pasos_instalacion(srv, simular)?;
    let id = srv.id.to_string();
    bloquear(&INSTALACIONES).insert(id.clone(), ("en curso".into(), String::new()));
    thread::spawn(move || ejecutar_instalacion(id, pasos));
    Ok(json!({"ok": true}))
}

pub fn estado_instalacion(servidor: &str) -> Resultado {
    let srv = por_id(servidor)?;
    let (estado, salida) = bloquear(&INSTALACIONES)
        .get(srv.id)
        .cloned()
        .unwrap_or(("ninguna".into(), String::new()));
    Ok(json!({"estado": estado, "salida": salida, "disponible": localizar(srv.comando).is_some()}))
}

/// ¿Hay servidores de lenguaje abiertos? Mientras sea así el servicio no se apaga (cerraría el diagnóstico del Editor a medias).
pub(crate) fn ocupado() -> bool {
    !SESIONES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_empty()
}

