//! Tienda: catálogo de programas para instalar, quitar y abrir, y actualizaciones del sistema. El catálogo es un JSON del sistema
//! (`/usr/share/solh/tienda/catalogo.json`, ver `profiles/kiosk/tienda/`): para agregar un programa se suma una entrada ahí.
//!
//! `solhd` corre como el usuario `solh` y nunca toca apt directamente: para instalar, quitar o actualizar llama a
//! `sudo -n solh-admin tienda …` (el ayudante con privilegios, que valida cada paquete contra el mismo catálogo y solo ejecuta `apt-get`).
//! Lo que no necesita privilegios (qué está instalado, qué hay para actualizar) se consulta aquí con `dpkg-query` y `apt list`.
//!
//! Las operaciones largas corren en segundo plano como los trabajos de Docker: la interfaz recibe un id y consulta `trabajo` para ir
//! viendo el avance. Solo hay una a la vez (apt toma un cerrojo). En `--simular` las órdenes van a `ordenes::Simuladas`: responden como dpkg y apt
//! a partir de un estado de ejemplo en memoria, que las instalaciones simuladas cambian (`al_simular`).
//!
//! Algunas entradas no son paquetes sino **herramientas para agentes** (`"herramienta": "openspec"`: OpenSpec, REA, Gentle AI): se instalan en la carpeta
//! personal, como el usuario y sin `sudo`. La orden exacta y el estado los da `agentes.rs`; aquí solo se ejecuta esa orden en segundo plano y se sigue
//! igual que una instalación con apt.
//!
//! Una entrada con `"requiere": "nvidia"` (IA LH) solo se muestra y se deja instalar si el equipo tiene una placa de video NVIDIA. Si ya está
//! instalada, se sigue mostrando para poder quitarla.
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use crate::lecturas::Equipo;
use crate::ordenes::{Fallo, Orden, Sistema};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

const CATALOGO: &str = "/usr/share/solh/tienda/catalogo.json";
const AYUDANTE: &str = "/usr/local/sbin/solh-admin";

#[derive(Clone, Debug, PartialEq)]
pub struct Programa {
    pub id: String,
    pub nombre: String,
    pub descripcion: String,
    pub categoria: String,
    pub paquetes: Vec<String>,
    pub comando: Vec<String>,
    /// Id de una aplicación del shell (un complemento instalado con el programa): «Abrir» la abre dentro del shell en vez de lanzar un comando.
    pub app: Option<String>,
    pub icono: String,
    pub color: Option<String>,
    pub destacado: bool,
    pub con_recomendados: bool,
    /// Herramienta para agentes (id de `agentes.rs`) que se instala como el usuario en vez de un paquete de Debian.
    pub herramienta: Option<String>,
    /// `"requiere": "nvidia"`: solo para equipos con placa de video NVIDIA.
    pub requiere_nvidia: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Catalogo {
    pub categorias: Vec<(String, String, String)>, // (id, nombre, icono)
    pub programas: Vec<Programa>,
}

fn id_valido(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 40
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Igual que el ayudante con privilegios: nombres de paquete de Debian.
fn paquete_valido(p: &str) -> bool {
    let b = p.as_bytes();
    !b.is_empty()
        && b.len() <= 100
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.')
        })
}

fn color_valido(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn texto(v: &Value, campo: &str) -> String {
    v[campo].as_str().unwrap_or("").trim().to_string()
}

/// Lee y valida el catálogo. Cualquier entrada mal formada es un error (mejor avisar que mostrar a medias).
pub fn leer_catalogo(json: &str) -> Result<Catalogo, String> {
    let v: Value =
        serde_json::from_str(json).map_err(|e| format!("El catálogo no es un JSON válido: {e}"))?;
    let mut categorias = Vec::new();
    for c in v["categorias"]
        .as_array()
        .ok_or("Al catálogo le falta «categorias».")?
    {
        let id = texto(c, "id");
        if !id_valido(&id) || texto(c, "nombre").is_empty() {
            return Err(format!("Categoría no válida: {c}"));
        }
        categorias.push((id, texto(c, "nombre"), texto(c, "icono")));
    }
    let mut ids = BTreeSet::new();
    let mut programas = Vec::new();
    for a in v["apps"].as_array().ok_or("Al catálogo le falta «apps».")? {
        let id = texto(a, "id");
        if !id_valido(&id) {
            return Err(format!("Identificador no válido: «{id}»."));
        }
        if !ids.insert(id.clone()) {
            return Err(format!("Identificador repetido: «{id}»."));
        }
        let (nombre, categoria) = (texto(a, "nombre"), texto(a, "categoria"));
        if nombre.is_empty() || texto(a, "descripcion").is_empty() {
            return Err(format!("«{id}» necesita nombre y descripción."));
        }
        if !categorias.iter().any(|(c, _, _)| *c == categoria) {
            return Err(format!(
                "«{id}» usa la categoría «{categoria}», que no existe."
            ));
        }
        let paquetes: Vec<String> = a["paquetes"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|p| p.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let herramienta = a["herramienta"].as_str().map(String::from);
        if herramienta.as_deref().is_some_and(|x| !id_valido(x)) {
            return Err(format!("«{id}» tiene una «herramienta» no válida."));
        }
        if herramienta.is_some() && !paquetes.is_empty() {
            return Err(format!(
                "«{id}» no puede ser a la vez herramienta y paquetes."
            ));
        }
        if (herramienta.is_none() && paquetes.is_empty())
            || paquetes.iter().any(|p| !paquete_valido(p))
        {
            return Err(format!(
                "«{id}» necesita paquetes con nombres de Debian válidos."
            ));
        }
        let comando: Vec<String> = a["comando"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|p| p.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        if herramienta.is_some() && !comando.is_empty() {
            return Err(format!(
                "«{id}» es una herramienta: se abre con «app», no con «comando»."
            ));
        }
        if comando.iter().any(|c| c.is_empty() || c.contains('\0'))
            || comando
                .first()
                .is_some_and(|c| c.contains('/') && !c.starts_with("/usr/"))
        {
            return Err(format!("«{id}» tiene un comando no válido."));
        }
        let app = a["app"].as_str().map(String::from);
        if app.as_deref().is_some_and(|x| !id_valido(x)) {
            return Err(format!("«{id}» tiene un «app» no válido."));
        }
        let color = a["color"].as_str().map(String::from);
        if color.as_deref().is_some_and(|c| !color_valido(c)) {
            return Err(format!(
                "«{id}» tiene un color no válido (se espera #rrggbb)."
            ));
        }
        let requiere_nvidia = match a["requiere"].as_str() {
            None => false,
            Some("nvidia") => true,
            Some(otro) => {
                return Err(format!(
                    "«{id}» pide «{otro}» en «requiere»: el único valor conocido es «nvidia»."
                ))
            }
        };
        programas.push(Programa {
            id,
            nombre,
            descripcion: texto(a, "descripcion"),
            categoria,
            paquetes,
            comando,
            app,
            icono: texto(a, "icono"),
            color,
            destacado: a["destacado"].as_bool().unwrap_or(false),
            con_recomendados: a["con_recomendados"].as_bool().unwrap_or(false),
            herramienta,
            requiere_nvidia,
        });
    }
    Ok(Catalogo {
        categorias,
        programas,
    })
}

fn catalogo() -> Result<Catalogo, Error> {
    let ruta = std::env::var("SOLH_CATALOGO").unwrap_or_else(|_| CATALOGO.into());
    let t = std::fs::read_to_string(&ruta).map_err(|e| {
        Error::de(
            503,
            format!("No se pudo leer el catálogo de la Tienda ({ruta}): {e}"),
        )
    })?;
    leer_catalogo(&t).map_err(|m| Error::de(500, m))
}

/// `dpkg-query -W -f='${Package}\t${db:Status-Status}\t${Version}\n'` → paquete → versión, solo de los instalados.
pub fn instalados_de(salida: &str) -> HashMap<String, String> {
    salida
        .lines()
        .filter_map(|l| {
            let mut c = l.split('\t');
            let (p, estado, version) = (c.next()?, c.next()?, c.next().unwrap_or(""));
            (estado == "installed").then(|| (p.to_string(), version.to_string()))
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Actualizable {
    pub paquete: String,
    pub nueva: String,
    pub actual: String,
}

/// `apt list --upgradable` → «vlc/stable-security 3.0.21-1 amd64 [upgradable from: 3.0.20-1]».
pub fn actualizables_de(salida: &str) -> Vec<Actualizable> {
    salida
        .lines()
        .filter_map(|l| {
            let (paquete, resto) = l.split_once('/')?;
            let nueva = resto.split_whitespace().nth(1)?;
            let actual = l
                .rsplit_once("from: ")
                .map(|(_, a)| a.trim_end_matches(']').trim())
                .unwrap_or("");
            (paquete_valido(paquete) && !nueva.is_empty()).then(|| Actualizable {
                paquete: paquete.into(),
                nueva: nueva.into(),
                actual: actual.into(),
            })
        })
        .collect()
}

/// Una consulta sin privilegios (`dpkg-query`, `apt list`): solo importa su salida, aunque termine con error.
fn consultar(
    sis: &Sistema,
    programa: &str,
    args: &[&str],
    simulada: String,
) -> Result<String, Error> {
    let orden = Orden::nueva(programa)
        .args(args)
        .env("LC_ALL", "C")
        .plazo(Duration::from_secs(60))
        .cualquier_estado()
        .si_simula(simulada);
    sis.ejecutar(&orden).map_err(|f| {
        Error::de(
            503,
            format!("No se pudo ejecutar {programa}: {}", f.texto(programa)),
        )
    })
}

// ---------------------------------------------------------------- estado simulado (--simular)

/// El estado de ejemplo de `--simular` (compartido con la detección de agentes: ver `simulacion::instalado_de_ejemplo`).
fn simulados() -> std::sync::MutexGuard<'static, BTreeSet<String>> {
    crate::simulacion::instalado_de_ejemplo()
}

/// `apt list --upgradable` del estado de ejemplo: vlc y gimp solo si están instalados.
fn apt_simulado() -> String {
    let s = simulados();
    [
        ("vlc", "3.0.21-1~deb13u2", "3.0.21-1~deb13u1"),
        ("gimp", "3.0.4-3", "3.0.4-2"),
        ("libssl3t64", "3.5.1-1+deb13u2", "3.5.1-1+deb13u1"),
        ("tzdata", "2025c-0+deb13u1", "2025b-5"),
    ]
    .iter()
    .filter(|(p, ..)| !matches!(*p, "vlc" | "gimp") || s.contains(*p))
    .map(|(p, n, a)| format!("{p}/stable {n} amd64 [upgradable from: {a}]\n"))
    .collect()
}

/// `dpkg-query -W` del estado de ejemplo: un paquete está instalado si lo trae algún programa instalado.
fn dpkg_simulado(c: &Catalogo, paquetes: &[&str]) -> String {
    let s = simulados();
    paquetes
        .iter()
        .map(|q| {
            let instalado = c
                .programas
                .iter()
                .any(|p| p.paquetes.iter().any(|x| x == q) && s.contains(&p.id));
            if instalado {
                format!("{q}\tinstalled\t1.0\n")
            } else {
                format!("{q}\tnot-installed\t\n")
            }
        })
        .collect()
}

// ---------------------------------------------------------------- consultas

fn instalados(c: &Catalogo, sis: &Sistema) -> Result<HashMap<String, String>, Error> {
    let mut paquetes: Vec<&str> = c
        .programas
        .iter()
        .flat_map(|p| p.paquetes.iter().map(String::as_str))
        .collect();
    paquetes.sort_unstable();
    paquetes.dedup();
    let simulada = dpkg_simulado(c, &paquetes);
    let mut args = vec!["-W", "-f=${Package}\t${db:Status-Status}\t${Version}\n"];
    args.extend(paquetes);
    Ok(instalados_de(&consultar(
        sis,
        "dpkg-query",
        &args,
        simulada,
    )?))
}

/// Estado de las herramientas para agentes: id de herramienta → versión (vacía si no se sabe), solo las instaladas.
fn herramientas_instaladas(c: &Catalogo, sis: &Sistema) -> HashMap<String, String> {
    if !c.programas.iter().any(|p| p.herramienta.is_some()) {
        return HashMap::new();
    }
    crate::agentes::herramientas(sis)
        .map(|v| herramientas_de(&v))
        .unwrap_or_default()
}

/// `{"herramientas":[{"id","instalado","version"}]}` → id → versión, solo las instaladas.
pub fn herramientas_de(v: &Value) -> HashMap<String, String> {
    v["herramientas"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|h| h["instalado"].as_bool() == Some(true))
        .filter_map(|h| {
            Some((
                h["id"].as_str()?.to_string(),
                h["version"].as_str().unwrap_or("").to_string(),
            ))
        })
        .collect()
}

fn actualizables(sis: &Sistema) -> Result<Vec<Actualizable>, Error> {
    Ok(actualizables_de(&consultar(
        sis,
        "apt",
        &["list", "--upgradable"],
        apt_simulado(),
    )?))
}

// ---------------------------------------------------------------- últimas versiones de las herramientas para agentes

/// Herramienta → última versión publicada. Se llena al buscar actualizaciones (necesita internet); hasta entonces no se ofrece actualizar.
static ULTIMAS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

fn ultimas_herramientas() -> HashMap<String, String> {
    ULTIMAS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .unwrap_or_default()
}

/// Consulta la última versión de cada herramienta para agentes. Las que no responden conservan lo que se sabía.
fn buscar_herramientas(sis: &Sistema) {
    let nuevas: Vec<(String, String)> = crate::agentes::ids_herramientas()
        .filter_map(|h| {
            crate::agentes::ultima_version_herramienta(h, sis).map(|v| (h.to_string(), v))
        })
        .collect();
    ULTIMAS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .extend(nuevas);
}

fn json_programa(
    p: &Programa,
    inst: &HashMap<String, String>,
    herramientas: &HashMap<String, String>,
    ultimas: &HashMap<String, String>,
    actualizables: &[Actualizable],
) -> Value {
    if let Some(h) = &p.herramienta {
        let version = herramientas.get(h);
        // Solo hay «Actualizar» si se sabe qué versión está instalada y se publicó una posterior.
        let nueva = version.filter(|v| !v.is_empty()).and_then(|v| {
            ultimas
                .get(h)
                .filter(|n| crate::agentes::es_mas_nueva(n, v))
        });
        return json!({
            "id": p.id, "nombre": p.nombre, "descripcion": p.descripcion, "categoria": p.categoria, "paquetes": p.paquetes, "icono": p.icono,
            "color": p.color, "destacado": p.destacado, "abrible": p.app.is_some(), "app": p.app, "herramienta": true,
            "instalado": version.is_some(), "version": version.filter(|v| !v.is_empty()), "actualizable": nueva.is_some(), "version_nueva": nueva,
            "version_consultable": crate::agentes::ids_herramientas().any(|x| x == h),
        });
    }
    let todos = p.paquetes.iter().all(|q| inst.contains_key(q));
    let nuevos: Vec<&Actualizable> = actualizables
        .iter()
        .filter(|a| p.paquetes.contains(&a.paquete))
        .collect();
    json!({
        "id": p.id, "nombre": p.nombre, "descripcion": p.descripcion, "categoria": p.categoria, "paquetes": p.paquetes, "icono": p.icono,
        "color": p.color, "destacado": p.destacado, "abrible": !p.comando.is_empty() || p.app.is_some(), "app": p.app,
        "instalado": todos, "version": p.paquetes.first().and_then(|q| inst.get(q)),
        "actualizable": todos && !nuevos.is_empty(), "version_nueva": nuevos.first().map(|a| a.nueva.clone()),
    })
}

/// Hay una placa de video NVIDIA (vendor `10de`, clase PCI `0x03xxxx`; su audio HDMI no cuenta), con o sin driver.
fn hay_nvidia(equipo: &Equipo) -> bool {
    equipo
        .hardware()
        .pci
        .iter()
        .any(|d| d.vendor == 0x10de && d.clase >> 16 == 0x03)
}

/// Si la Tienda muestra el programa: lo que pide NVIDIA solo con NVIDIA, salvo que ya esté instalado (así se puede quitar).
fn visible(p: &Programa, nvidia: bool, inst: &HashMap<String, String>) -> bool {
    !p.requiere_nvidia
        || nvidia
        || (!p.paquetes.is_empty() && p.paquetes.iter().all(|q| inst.contains_key(q)))
}

fn catalogo_json(sis: &Sistema, equipo: &Equipo) -> Resultado {
    let c = catalogo()?;
    let inst = instalados(&c, sis)?;
    let nvidia = hay_nvidia(equipo);
    let herramientas = herramientas_instaladas(&c, sis);
    let act = actualizables(sis)?;
    registrar(&act, false);
    let ultimas = ultimas_herramientas();
    let apps: Vec<Value> = c
        .programas
        .iter()
        .filter(|p| visible(p, nvidia, &inst))
        .map(|p| json_programa(p, &inst, &herramientas, &ultimas, &act))
        .collect();
    let categorias: Vec<Value> = c
        .categorias
        .iter()
        .map(|(id, nombre, icono)| json!({"id": id, "nombre": nombre, "icono": icono}))
        .collect();
    Ok(
        json!({ "categorias": categorias, "apps": apps, "actualizaciones": act.len(), "ocupado": OCUPADO.load(Ordering::SeqCst), "simulado": sis.simulado() }),
    )
}

fn actualizaciones_json(sis: &Sistema, equipo: &Equipo) -> Resultado {
    let c = catalogo()?;
    let act = actualizables(sis)?;
    registrar(&act, false);
    let lista: Vec<Value> = act
        .iter()
        .map(|a| {
            let app = c
                .programas
                .iter()
                .find(|p| p.paquetes.contains(&a.paquete))
                .map(|p| p.nombre.clone());
            json!({ "paquete": a.paquete, "actual": a.actual, "nueva": a.nueva, "programa": app })
        })
        .collect();
    Ok(
        json!({ "actualizaciones": lista, "indices": equipo.indices_apt(), "ocupado": OCUPADO.load(Ordering::SeqCst) }),
    )
}

// ---------------------------------------------------------------- actualizaciones pendientes (el punto de aviso del shell)

struct Pendientes {
    n: usize,
    ultima_busqueda: Option<u64>,
    buscando: bool,
    /// Las versiones del núcleo ya avisadas (`aviso_de_nucleo`).
    nucleo: String,
}
static PENDIENTES: Mutex<Pendientes> = Mutex::new(Pendientes {
    n: 0,
    ultima_busqueda: None,
    buscando: false,
    nucleo: String::new(),
});

/// Lo que no cubren las actualizaciones automáticas de Debian: el núcleo de SOLH y su motor web.
const NUCLEO: [&str; 2] = ["solh-base", "solh-cef"];

/// ¿Hay que avisar? Solo cuando aparece una versión del núcleo que no se había avisado. No instala nada: eso lo decide el usuario.
fn aviso_de_nucleo(avisado: &mut String, act: &[Actualizable]) -> Option<String> {
    let mut nuevas: Vec<String> = act
        .iter()
        .filter(|a| NUCLEO.contains(&a.paquete.as_str()))
        .map(|a| format!("{} {}", a.paquete, a.nueva))
        .collect();
    nuevas.sort();
    let versiones = nuevas.join(", ");
    if versiones == *avisado {
        return None;
    }
    *avisado = versiones;
    (!avisado.is_empty()).then(|| format!("Puede incluir correcciones de seguridad del navegador ({avisado}). Instálala desde Tienda → Actualizaciones."))
}

fn estado_pendientes() -> std::sync::MutexGuard<'static, Pendientes> {
    PENDIENTES.lock().unwrap_or_else(|e| e.into_inner())
}

fn ahora() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Anota cuántas actualizaciones hay. Se llama cada vez que se calculan (la Tienda, una búsqueda, el final de una operación).
fn registrar(act: &[Actualizable], fue_busqueda: bool) {
    let aviso = {
        let mut p = estado_pendientes();
        p.n = act.len();
        if fue_busqueda {
            p.ultima_busqueda = Some(ahora());
        }
        aviso_de_nucleo(&mut p.nucleo, act)
    };
    if let Some(texto) = aviso {
        crate::notificaciones::avisar("Tienda", "Hay una actualización de SOLH", &texto);
    }
}

pub fn pendientes_json() -> Value {
    let p = estado_pendientes();
    json!({ "pendientes": p.n, "ultima_busqueda": p.ultima_busqueda, "buscando": p.buscando, "reinicio": crate::sesion::reinicio_pendiente() })
}

/// `apt-get update` con el ayudante con privilegios (la misma orden de la Tienda). Devuelve el motivo si falla (por ejemplo sin internet).
fn actualizar_indices(sis: &Sistema) -> Result<(), String> {
    match sis.ejecutar(
        &Orden::sudo([ayudante().as_str(), "tienda", "indices"])
            .plazo(Duration::from_secs(10 * 60)),
    ) {
        Ok(_) => Ok(()),
        Err(Fallo::NoArranco(e)) => Err(format!("no se pudo ejecutar el ayudante: {e}")),
        Err(Fallo::Vencio) => Err("el ayudante no respondió a tiempo".into()),
        Err(Fallo::Salio { errores, .. }) => Err(errores
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("falló")
            .trim()
            .to_string()),
    }
}

/// Busca actualizaciones de TODO Debian (y del repositorio de SOLH): actualiza los índices y cuenta lo pendiente. No instala nada.
/// Si ya hay otra operación de la Tienda en curso, no se mete en el medio.
pub fn buscar_ahora(sis: &Sistema) -> Result<usize, String> {
    if OCUPADO.swap(true, Ordering::SeqCst) {
        return Err("hay otra operación en curso".into());
    }
    let _libera = Libera;
    estado_pendientes().buscando = true;
    buscar_herramientas(sis);
    let indices = actualizar_indices(sis);
    estado_pendientes().buscando = false;
    indices?;
    let act = actualizables(sis).map_err(|e| format!("{e:?}"))?;
    registrar(&act, true);
    Ok(act.len())
}

/// El bucle de la vigilancia: espera `primera`, busca, y vuelve a buscar cada `periodo` (o cada `reintento` si la búsqueda falló, por ejemplo
/// sin red todavía). `rondas` limita las vueltas (solo para las pruebas). Devuelve cuántas búsquedas salieron bien.
pub fn vigilar(
    primera: Duration,
    periodo: Duration,
    reintento: Duration,
    rondas: Option<usize>,
    buscar: &dyn Fn() -> Result<usize, String>,
) -> usize {
    let (mut buenas, mut vueltas) = (0, 0);
    std::thread::sleep(primera);
    loop {
        let espera = match buscar() {
            Ok(_) => {
                buenas += 1;
                periodo
            }
            Err(_) => reintento.min(periodo),
        };
        vueltas += 1;
        if rondas.is_some_and(|r| vueltas >= r) {
            return buenas;
        }
        std::thread::sleep(espera);
    }
}

/// Se llama una vez al arrancar `solhd`. La primera búsqueda espera `primera` (en la imagen real, 90 s: que el arranque termine y la red suba;
/// en `--simular`, nada) y luego se repite cada 6 horas; si falla, reintenta a los 30 minutos.
pub fn iniciar_vigilancia(sis: Sistema, primera: Duration) {
    std::thread::spawn(move || {
        vigilar(
            primera,
            Duration::from_secs(6 * 3600),
            Duration::from_secs(30 * 60),
            None,
            &|| buscar_ahora(&sis),
        );
    });
}

// ---------------------------------------------------------------- operaciones en segundo plano

pub(crate) static OCUPADO: AtomicBool = AtomicBool::new(false);

/// Libera el «ocupado» al terminar el trabajo, pase lo que pase (incluso si el hilo falla).
pub(crate) struct Libera;
impl Drop for Libera {
    fn drop(&mut self) {
        OCUPADO.store(false, Ordering::SeqCst);
    }
}

/// Qué hace una operación: los argumentos del ayudante (acción y paquetes) y, en simulado, cómo cambia el estado.
fn plan(
    c: &Catalogo,
    accion: &str,
    id: Option<&str>,
) -> Result<(Vec<String>, Option<Programa>), Error> {
    let programa = match id {
        Some(i) => Some(
            c.programas
                .iter()
                .find(|p| p.id == i)
                .cloned()
                .ok_or_else(|| Error::de(404, "Ese programa no está en el catálogo."))?,
        ),
        None => None,
    };
    let con = |a: &str, p: &Programa| {
        let mut v = vec![a.to_string()];
        v.extend(p.paquetes.iter().cloned());
        v
    };
    let args = match (accion, &programa) {
        ("instalar", Some(p)) => con(
            if p.con_recomendados {
                "instalar-completo"
            } else {
                "instalar"
            },
            p,
        ),
        ("quitar", Some(p)) => con("quitar", p),
        ("actualizar", Some(p)) => con("actualizar", p),
        ("actualizar-todo", None) => vec!["actualizar".into()],
        ("indices", None) => vec!["indices".into()],
        _ => return Err(Error::de(400, "Operación no válida.")),
    };
    Ok((args, programa))
}

fn ayudante() -> String {
    std::env::var("SOLH_AYUDANTE").unwrap_or_else(|_| AYUDANTE.into())
}

/// La orden de una herramienta: instalar y actualizar vuelven a correr su instalador (trae la última versión); quitar, su desinstalador.
fn orden_herramienta(herramienta: &str, accion: &str) -> Result<String, Error> {
    crate::agentes::orden_herramienta(herramienta, accion == "quitar")
        .ok_or_else(|| Error::de(404, "Herramienta desconocida."))
}

/// Lo que escriben el ayudante o el instalador de una herramienta en `--simular`.
const PASOS_SIMULADOS: &str = "[simulado] Leyendo la lista de paquetes…\n[simulado] Descargando…\n[simulado] Desempaquetando…\n[simulado] Configurando…\n[simulado] Listo.";

fn lanzar(accion: &str, id: Option<&str>, sis: &Sistema) -> Resultado {
    let c = catalogo()?;
    let (args, programa) = plan(&c, accion, id)?;
    // El ayudante con privilegios (apt) o, para una herramienta, su orden como el usuario y en su carpeta personal.
    let (orden, eco) = match programa.as_ref().and_then(|p| p.herramienta.as_deref()) {
        Some(h) => {
            let linea = orden_herramienta(h, accion)?;
            let mut o = Orden::nueva("/bin/bash").args(["-c", &linea]);
            if let Some(casa) = crate::entorno::casa_texto() {
                o = o.env("HOME", &casa).carpeta(casa);
            }
            (o, Some(format!("$ {linea}")))
        }
        None => (
            Orden::sudo([ayudante().as_str(), "tienda"]).args(&args),
            None,
        ),
    };
    // Sin plazo práctico: apt tarda lo que tarda.
    let mut orden = orden
        .plazo(Duration::from_secs(6 * 3600))
        .si_simula(PASOS_SIMULADOS);
    if let Some(p) = &programa {
        let id = p.id.clone();
        match accion {
            "instalar" => {
                orden = orden.al_simular(move || {
                    simulados().insert(id.clone());
                })
            }
            "quitar" => {
                orden = orden.al_simular(move || {
                    simulados().remove(&id);
                })
            }
            _ => {}
        }
    }
    if OCUPADO.swap(true, Ordering::SeqCst) {
        return Err(Error::de(
            409,
            "Ya hay una operación en curso: esperá a que termine.",
        ));
    }
    let (trabajo, t) = crate::trabajos::nuevo_trabajo();
    let accion = accion.to_string();
    let sis = sis.clone();
    std::thread::spawn(move || {
        let _libera = Libera;
        if let Some(e) = eco {
            crate::trabajos::linea(&t, e);
        }
        // `seguir` termina cuando termina el ayudante, aunque apt deje un proceso con la tubería abierta (antes el botón se quedaba en
        // «Instalando…» y el cerrojo de la Tienda no se liberaba).
        let ok = match sis.seguir(&orden, &mut |_, l| {
            crate::trabajos::linea(&t, l.to_string())
        }) {
            Ok(()) => true,
            Err(Fallo::NoArranco(e)) => {
                crate::trabajos::linea(&t, format!("No se pudo ejecutar el ayudante: {e}"));
                false
            }
            Err(_) => {
                crate::trabajos::linea(&t, "La operación no se pudo completar.".into());
                false
            }
        };
        if accion == "indices" {
            buscar_herramientas(&sis);
        }
        crate::trabajos::terminar(&t, ok);
        if let Ok(a) = actualizables(&sis) {
            registrar(&a, matches!(accion.as_str(), "indices" | "actualizar-todo"));
        }
    });
    Ok(json!({ "trabajo": trabajo }))
}

fn abrir(id: &str, sis: &Sistema) -> Resultado {
    let c = catalogo()?;
    let p = c
        .programas
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| Error::de(404, "Ese programa no está en el catálogo."))?;
    if p.comando.is_empty() {
        return Err(Error::de(
            400,
            "Este programa no tiene ventana: se usa desde la Terminal.",
        ));
    }
    let inst = instalados(&c, sis)?;
    if !p.paquetes.iter().all(|q| inst.contains_key(q)) {
        return Err(Error::de(409, "El programa no está instalado."));
    }
    sis.soltar(&Orden::nueva(&p.comando[0]).args(&p.comando[1..]))
        .map_err(|f| {
            Error::de(
                404,
                format!("No se pudo abrir {}: {}", p.nombre, f.texto(&p.comando[0])),
            )
        })?;
    Ok(json!({ "ok": true, "simulado": sis.simulado() }))
}

pub fn manejar(p: &Peticion, sub: &str, sis: &Sistema, equipo: &Equipo) -> Resultado {
    let get = p.metodo == "GET";
    let id = p.param("id");
    match (get, sub) {
        (true, "catalogo") => catalogo_json(sis, equipo),
        (true, "actualizaciones") => actualizaciones_json(sis, equipo),
        (true, "pendientes") => Ok(pendientes_json()),
        (true, "trabajo") => crate::trabajos::trabajo(p),
        (false, "instalar") => {
            let id = id.ok_or_else(|| Error::de(400, "Falta el programa."))?;
            if catalogo()?
                .programas
                .iter()
                .any(|p| p.id == id && p.requiere_nvidia)
                && !hay_nvidia(equipo)
            {
                return Err(Error::de(
                    409,
                    "Este programa necesita una placa de video NVIDIA y el equipo no tiene.",
                ));
            }
            lanzar("instalar", Some(id), sis)
        }
        (false, "quitar") => lanzar(
            "quitar",
            Some(id.ok_or_else(|| Error::de(400, "Falta el programa."))?),
            sis,
        ),
        (false, "actualizar") => lanzar(
            "actualizar",
            Some(id.ok_or_else(|| Error::de(400, "Falta el programa."))?),
            sis,
        ),
        (false, "actualizar-todo") => lanzar("actualizar-todo", None, sis),
        (false, "indices") => lanzar("indices", None, sis),
        (false, "abrir") => abrir(id.ok_or_else(|| Error::de(400, "Falta el programa."))?, sis),
        _ => Err(Error::de(404, "Ruta de la Tienda desconocida.")),
    }
}

pub(crate) fn rutas(
    p: &Peticion,
    sis: &Sistema,
    equipo: &Equipo,
) -> Option<crate::http::Respuesta> {
    let ruta = p.ruta.strip_prefix("/api/tienda/")?;
    Some(crate::respuesta_valor(manejar(p, ruta, sis, equipo)))
}

#[cfg(test)]
mod pruebas;
