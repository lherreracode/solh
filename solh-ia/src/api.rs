//! API de IA LH (`/api/ia/*`, PLAN-IA §3.2) salvo `/api/ia/estado`, que arma `main.rs` con el diagnóstico.
//!
//! Nada de esto espera más de unos segundos: las descargas y las respuestas del chat son trabajos (`trabajos.rs`) que el shell
//! sigue con `/api/ia/trabajos/eventos`. Cargar un modelo sí espera (un 3B tarda unos segundos), con un plazo de 80 s.
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ia_comun::config::{Backend, Config};
use ia_descargas::{catalogo, hub, modelos, Avance};
use serde_json::{json, Value};
use solh_complemento::bloquear;
use solh_complemento::http::{Peticion, Respuesta};
use solh_complemento::servicio::Contexto;

use crate::chats::{self, Chat};
use crate::proceso_motor::ProcesoMotor;
use crate::protocolo::{MensajeChat, Parametros, Pedido};
use crate::trabajos::{Trabajo, Trabajos};

mod cuantizar;
mod editar;
mod examinar;
mod herramientas;
mod revisar;

/// Sin sondeos durante este tiempo, una respuesta se cancela (la ventana se cerró).
const SIN_SONDEO: Duration = Duration::from_secs(60);
const PLAZO_CARGA: Duration = Duration::from_secs(80);
const MAX_CUERPO: usize = 8 << 20;

pub struct App {
    /// La casa del usuario: solo se revisan carpetas de adentro.
    casa: PathBuf,
    modelos: PathBuf,
    chats: PathBuf,
    /// Los pedidos al agente que escribe, con lo aceptado y lo rechazado (E5; quedan en el equipo).
    ediciones: PathBuf,
    ejecutable: PathBuf,
    hub: String,
    pub trabajos: Trabajos,
    motor: Mutex<Option<ProcesoMotor>>,
    /// `(repo, revisión)` del modelo en la GPU.
    cargado: Mutex<Option<(String, String)>>,
    metricas: Mutex<Option<Arc<Mutex<Option<Value>>>>>,
    /// Descargas en curso: `repo@revisión` → id del trabajo.
    descargas: Mutex<HashMap<String, String>>,
    /// Cuantizaciones en curso: `repo@revisión` → id del trabajo.
    cuantizaciones: Mutex<HashMap<String, String>>,
    ultimo_uso: Mutex<Instant>,
    pub diagnosticos: AtomicUsize,
    pub api_local: AtomicBool,
    pub backend_preferido: Backend,
    pub minutos_sin_modelo: u64,
    pub puerto_api_local: u16,
}

impl App {
    pub fn nueva(
        casa: &std::path::Path,
        config: Config,
        ejecutable: PathBuf,
        hub: String,
    ) -> Arc<Self> {
        let datos = casa.join(".local/share/solh-ia");
        Arc::new(Self {
            casa: casa.to_path_buf(),
            modelos: datos.join("modelos"),
            chats: datos.join("chats"),
            ediciones: datos.join("ediciones"),
            ejecutable,
            hub,
            trabajos: Trabajos::default(),
            motor: Mutex::default(),
            cargado: Mutex::default(),
            metricas: Mutex::default(),
            descargas: Mutex::default(),
            cuantizaciones: Mutex::default(),
            ultimo_uso: Mutex::new(Instant::now()),
            diagnosticos: AtomicUsize::new(0),
            api_local: AtomicBool::new(config.api_local),
            backend_preferido: config.backend_preferido,
            minutos_sin_modelo: config.minutos_sin_modelo,
            puerto_api_local: config.puerto_api_local,
        })
    }

    fn sin_uso(&self) -> bool {
        bloquear(&self.ultimo_uso).elapsed() > Duration::from_secs(self.minutos_sin_modelo * 60)
    }

    /// El servicio no se apaga mientras haya trabajos, diagnósticos, la API local o un modelo en uso reciente.
    pub fn ocupado(&self) -> bool {
        !self.trabajos.activos().is_empty()
            || self.diagnosticos.load(Ordering::SeqCst) > 0
            || self.api_local.load(Ordering::SeqCst)
            || (bloquear(&self.cargado).is_some() && !self.sin_uso())
    }

    /// Suelta el modelo después de `minutos_sin_modelo` sin uso, aunque el servicio siga vivo por otra cosa.
    pub fn vigilar_inactividad(self: &Arc<Self>) {
        let app = Arc::downgrade(self);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(30));
            let Some(app) = app.upgrade() else { return };
            let generando = bloquear(&app.motor).as_ref().is_some_and(|m| m.generando());
            if bloquear(&app.cargado).is_some() && app.sin_uso() && !generando {
                log::info!("IA LH: se suelta el modelo por inactividad.");
                app.soltar();
            }
        });
    }

    /// Lo que va en `/api/ia/estado`.
    pub fn resumen(&self) -> Value {
        let cargado = bloquear(&self.cargado).clone();
        json!({
            "modelo_cargado": cargado.map(|(repo, revision)| json!({"repo": repo, "revision": revision})),
            "descargas": bloquear(&self.descargas).len(),
        })
    }

    fn soltar(&self) {
        // Cerrar el proceso libera toda la VRAM, sin depender de lo que haga el controlador con los bloques.
        *bloquear(&self.motor) = None;
        *bloquear(&self.cargado) = None;
    }
}

fn error(codigo: u16, mensaje: impl AsRef<str>) -> Option<Respuesta> {
    Some(Respuesta::error(codigo, mensaje.as_ref()))
}

fn ok(v: Value) -> Option<Respuesta> {
    Some(Respuesta::json(200, v.to_string()))
}

fn cuerpo(p: &Peticion) -> Result<Value, Option<Respuesta>> {
    if p.cuerpo.len() > MAX_CUERPO {
        return Err(error(413, "El pedido es demasiado grande."));
    }
    serde_json::from_slice(&p.cuerpo).map_err(|_| error(400, "El cuerpo no es JSON válido."))
}

fn texto<'a>(v: &'a Value, campo: &str) -> Result<&'a str, Option<Respuesta>> {
    v[campo]
        .as_str()
        .ok_or_else(|| error(400, format!("Falta «{campo}».")))
}

/// Atiende las rutas de este módulo. `None` = no es una de ellas.
pub fn atender(p: &Peticion, ctx: &Contexto, app: &Arc<App>) -> Option<Respuesta> {
    let ruta = p.ruta.strip_prefix("/api/ia/")?;
    let metodo_esperado = match ruta {
        "catalogo"
        | "modelos"
        | "modelos/examinar"
        | "chats"
        | "chats/leer"
        | "trabajos/eventos"
        | "metricas"
        | "herramientas/estado" => "GET",
        "modelos/descargar"
        | "modelos/borrar"
        | "modelos/cargar"
        | "modelos/soltar"
        | "modelos/cuantizar"
        | "chat"
        | "chats/guardar"
        | "chats/borrar"
        | "trabajos/cancelar"
        | "revisar"
        | "editar"
        | "aplicar"
        | "herramientas/contexto" => "POST",
        _ => return None,
    };
    if p.metodo != metodo_esperado {
        return error(405, "Método no permitido.");
    }
    let simulado = ctx.es_simulado();
    let r = match ruta {
        "herramientas/estado" => ok(json!({
            "engram": !simulado && herramientas::ejecutable(&app.casa, "engram").is_some(),
        })),
        "herramientas/contexto" if simulado => {
            error(503, "El contexto no está disponible en modo simulación.")
        }
        "herramientas/contexto" => herramientas::atender(p, app, ctx.ordenes.as_ref()),
        "catalogo" => ok(examinar::catalogo()),
        "modelos" => ok(listar_modelos(app)),
        "modelos/descargar" if simulado => {
            error(503, "Las descargas están desactivadas en modo simulación.")
        }
        "modelos/descargar" => descargar(p, app),
        "modelos/cuantizar" if simulado => {
            error(503, "La cuantización está desactivada en modo simulación.")
        }
        "modelos/cuantizar" => cuantizar::cuantizar(p, app),
        "modelos/examinar" if simulado => {
            error(503, "Hugging Face no se consulta en modo simulación.")
        }
        "modelos/examinar" => examinar::examinar(p, app),
        "modelos/borrar" => borrar(p, app),
        "modelos/cargar" if simulado => error(503, "La GPU no se usa en modo simulación."),
        "modelos/cargar" => cargar(p, app),
        "modelos/soltar" => {
            app.soltar();
            ok(json!({"soltado": true}))
        }
        "chat" if simulado => error(503, "El chat no está disponible en modo simulación."),
        "chat" => chat(p, app),
        "revisar" if simulado => error(503, "La revisión no está disponible en modo simulación."),
        "revisar" => revisar::revisar(p, app),
        "editar" if simulado => error(503, "El agente no está disponible en modo simulación."),
        "editar" => editar::editar(p, app),
        "aplicar" => editar::aplicar(p, app),
        "trabajos/eventos" => eventos(p, app),
        "trabajos/cancelar" => cancelar(p, app),
        "chats" => ok(chats::listar(&app.chats)),
        "chats/leer" => match p.param("id").map(|id| chats::leer(&app.chats, id)) {
            None => error(400, "Falta «id»."),
            Some(Ok(c)) => ok(json!(c)),
            Some(Err(e)) => error(404, e),
        },
        "chats/guardar" => guardar_chat(p, app),
        "chats/borrar" => match cuerpo(p).and_then(|v| texto(&v, "id").map(str::to_owned)) {
            Err(r) => r,
            Ok(id) => match chats::borrar(&app.chats, &id) {
                Ok(()) => ok(json!({"borrado": true})),
                Err(e) => error(400, e),
            },
        },
        "metricas" => {
            let ultima = bloquear(&app.metricas)
                .as_ref()
                .and_then(|m| bloquear(m).clone());
            ok(json!({"ultima": ultima, "modelo_cargado": app.resumen()["modelo_cargado"]}))
        }
        _ => None,
    };
    r
}

fn listar_modelos(app: &App) -> Value {
    let cargado = bloquear(&app.cargado).clone();
    let descargas = bloquear(&app.descargas).clone();
    let cuantizaciones = bloquear(&app.cuantizaciones).clone();
    let mut lista: Vec<Value> = modelos::listar(&app.modelos)
        .into_iter()
        .map(|m| {
            let clave = format!("{}@{}", m.repo, m.revision);
            let bytes = m.registro.as_ref().map_or_else(
                || {
                    std::fs::read_dir(&m.carpeta)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter_map(|e| e.metadata().ok())
                        .map(|md| md.len())
                        .sum()
                },
                |r| r.bytes(),
            );
            json!({
                "repo": m.repo,
                "revision": m.revision,
                "completo": m.registro.is_some(),
                "bytes": bytes,
                "cargado": cargado.as_ref() == Some(&(m.repo.clone(), m.revision.clone())),
                "descarga": descargas.get(&clave),
                "cuantizacion": cuantizaciones.get(&clave),
                // con pesos de 4 bits (`q4/`): son los que se cargan
                "cuantizado": ia_modelo::requisitos::carpeta_pesos(&m.carpeta) != m.carpeta,
                "licencia_local": m.carpeta.join("LICENSE").is_file(),
                "requisitos": std::fs::read_to_string(m.carpeta.join("config.json"))
                    .ok()
                    .map(|t| examinar::requisitos_json(&ia_modelo::requisitos::analizar(&t), ia_modelo::requisitos::bytes_pesos(&m.carpeta))),
            })
        })
        .collect();
    // Descargas que todavía no crearon su carpeta (resolviendo la revisión).
    for (clave, trabajo) in &descargas {
        if !lista.iter().any(|m| m["descarga"] == json!(trabajo)) {
            let (repo, revision) = clave.split_once('@').unwrap_or((clave, ""));
            lista.push(json!({"repo": repo, "revision": revision, "completo": false, "bytes": 0, "cargado": false, "descarga": trabajo}));
        }
    }
    json!(lista)
}

fn descargar(p: &Peticion, app: &Arc<App>) -> Option<Respuesta> {
    let v = match cuerpo(p) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let repo = match texto(&v, "repo") {
        Ok(r) => r.to_owned(),
        Err(r) => return r,
    };
    // Cuantizar a 4 bits apenas termine de bajar (lo pide la app cuando el modelo solo entra así en la GPU).
    let cuantizar_al_final = v["cuantizar"].as_bool().unwrap_or(false);
    if !hub::repo_valido(&repo) {
        return error(400, "El repositorio tiene que ser «organización/nombre».");
    }
    // Sin revisión: la fijada en el catálogo o, si no está, la última de main (queda anotada en modelo.json).
    let revision = v["revision"]
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| {
            catalogo::SUGERIDOS
                .iter()
                .find(|s| s.repo == repo)
                .and_then(|s| s.revision)
                .unwrap_or("main")
                .to_owned()
        });
    let clave = format!("{repo}@{revision}");
    let trabajo = {
        let mut d = bloquear(&app.descargas);
        if let Some(id) = d.get(&clave) {
            return ok(json!({"trabajo": id, "ya_estaba": true}));
        }
        let t = app.trabajos.nuevo("descarga");
        d.insert(clave.clone(), t.id.clone());
        t
    };
    log::info!("IA LH: descarga de {repo} @ {revision}.");
    let (app2, t) = (app.clone(), trabajo.clone());
    std::thread::spawn(move || {
        let mut avance = |a: Avance| {
            t.emitir(match a {
                Avance::Plan { revision, archivos, total } => {
                    json!({"tipo": "plan", "revision": revision, "archivos": archivos, "total": total})
                }
                Avance::Bytes { archivo, hechos, total } => {
                    json!({"tipo": "avance", "archivo": archivo, "hechos": hechos, "total": total})
                }
                Avance::Verificando { archivo } => json!({"tipo": "verificando", "archivo": archivo}),
            })
        };
        // Primero se examina (config.json, tokenizador y plantilla): lo que IA LH no puede usar no se baja.
        let r = crate::compatibilidad::examinar(&app2.hub, &repo, &revision).and_then(|(examen, req)| {
            t.emitir(json!({"tipo": "examen", "requisitos": examinar::requisitos_json(&req, examen.bytes_pesos())}));
            match req.motivo {
                // Un modelo de voz válido se baja aunque su motor todavía no esté (`motor_pendiente`).
                Some(m) if !req.bajable() => Err(ia_descargas::Error::Validacion(format!("No se baja {repo}: {m}."))),
                _ => ia_descargas::descargar_examinado(&app2.hub, &app2.modelos, examen, &t.cancelar, &mut avance),
            }
        });
        bloquear(&app2.descargas).remove(&clave);
        match r {
            Ok(m) => {
                log::info!(
                    "IA LH: {} @ {} descargado y verificado.",
                    m.repo,
                    m.revision
                );
                // Kokoro viene en `.pth`: se pasa a Safetensors apenas termina de bajar (el avance dice «convirtiendo»).
                let cuantizado = modelos::carpeta_de(&app2.modelos, &m.repo, &m.revision)
                    .map_err(|e| e.to_string())
                    .and_then(|carpeta| {
                        crate::convertir::tras_descargar(&m.repo, &carpeta, &mut || {
                            t.emitir(json!({"tipo": "convirtiendo"}))
                        })?;
                        if cuantizar_al_final {
                            cuantizar::en_trabajo(&carpeta, &t)
                        } else {
                            Ok(())
                        }
                    });
                match cuantizado {
                    Ok(()) => t.terminar(
                        json!({"tipo": "fin", "repo": m.repo, "revision": m.revision, "bytes": m.bytes(), "cuantizado": cuantizar_al_final}),
                    ),
                    Err(e) => t.terminar(json!({"tipo": "error", "mensaje": format!("Se bajó, pero no se pudo preparar: {e}")})),
                }
            }
            Err(ia_descargas::Error::Cancelado) => t.terminar(json!({"tipo": "cancelado"})),
            Err(e) => {
                log::warn!("IA LH: falló la descarga de {repo}: {e}");
                t.terminar(json!({"tipo": "error", "mensaje": e.to_string()}));
            }
        }
    });
    ok(json!({"trabajo": trabajo.id}))
}

pub(super) fn repo_y_revision(p: &Peticion) -> Result<(String, String), Option<Respuesta>> {
    let v = cuerpo(p)?;
    let repo = texto(&v, "repo")?.to_owned();
    let revision = texto(&v, "revision")?.to_owned();
    if !hub::repo_valido(&repo) || !hub::sha_valido(&revision) {
        return Err(error(400, "Repositorio o revisión no válidos."));
    }
    Ok((repo, revision))
}

fn borrar(p: &Peticion, app: &App) -> Option<Respuesta> {
    let (repo, revision) = match repo_y_revision(p) {
        Ok(x) => x,
        Err(r) => return r,
    };
    if bloquear(&app.cargado).as_ref() == Some(&(repo.clone(), revision.clone())) {
        return error(409, "Ese modelo está cargado: soltalo antes de borrarlo.");
    }
    if bloquear(&app.descargas).contains_key(&format!("{repo}@{revision}")) {
        return error(
            409,
            "Ese modelo se está descargando: cancelá la descarga antes.",
        );
    }
    match modelos::borrar(&app.modelos, &repo, &revision) {
        Ok(()) => ok(json!({"borrado": true})),
        Err(e) => error(400, e.to_string()),
    }
}

fn cargar(p: &Peticion, app: &App) -> Option<Respuesta> {
    let (repo, revision) = match repo_y_revision(p) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let Some(m) = modelos::listar(&app.modelos)
        .into_iter()
        .find(|m| m.repo == repo && m.revision == revision && m.registro.is_some())
    else {
        return error(404, "Ese modelo no está descargado entero.");
    };
    let mut motor = bloquear(&app.motor);
    if motor.as_ref().is_some_and(|m| m.generando()) {
        return error(
            409,
            "Hay una respuesta en curso: esperá a que termine o detenela.",
        );
    }
    if !motor.as_ref().is_some_and(|m| m.vivo()) {
        *bloquear(&app.cargado) = None;
        match ProcesoMotor::lanzar(&app.ejecutable) {
            Ok(nuevo) => {
                *bloquear(&app.metricas) = Some(nuevo.ultima.clone());
                *motor = Some(nuevo);
            }
            Err(e) => return error(500, e),
        }
    }
    let Some(proceso) = motor.as_ref() else {
        return error(500, "No se pudo iniciar el motor.");
    };
    *bloquear(&app.cargado) = None;
    let carpeta = m.carpeta.to_string_lossy().into_owned();
    log::info!("IA LH: se carga {repo} @ {revision}.");
    match proceso.pedir(&Pedido::Cargar { carpeta }, PLAZO_CARGA) {
        Ok(crate::protocolo::Respuesta::Cargado {
            capas,
            contexto,
            vram,
            milisegundos,
            contexto_util,
            ..
        }) => {
            *bloquear(&app.cargado) = Some((repo.clone(), revision.clone()));
            *bloquear(&app.ultimo_uso) = Instant::now();
            ok(
                json!({"repo": repo, "revision": revision, "capas": capas, "contexto": contexto, "contexto_util": contexto_util, "vram": vram, "milisegundos": milisegundos}),
            )
        }
        Ok(otra) => error(500, format!("Respuesta inesperada del motor: {otra:?}")),
        Err(e) => {
            // Un motor que no respondió a tiempo puede haber quedado a medio cargar: se cierra.
            *motor = None;
            error(500, e)
        }
    }
}

fn chat(p: &Peticion, app: &Arc<App>) -> Option<Respuesta> {
    let v = match cuerpo(p) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let mensajes: Vec<MensajeChat> = match serde_json::from_value(v["mensajes"].clone()) {
        Ok(m) => m,
        Err(_) => {
            return error(
                400,
                "«mensajes» tiene que ser una lista de {rol, contenido}.",
            )
        }
    };
    if mensajes.is_empty()
        || mensajes
            .iter()
            .any(|m| !matches!(m.rol.as_str(), "system" | "user" | "assistant"))
    {
        return error(
            400,
            "Hace falta al menos un mensaje, con rol system, user o assistant.",
        );
    }
    let parametros: Parametros = if v["parametros"].is_null() {
        Parametros::default()
    } else {
        match serde_json::from_value(v["parametros"].clone()) {
            Ok(p) => p,
            Err(e) => return error(400, format!("Parámetros no válidos: {e}")),
        }
    };
    arrancar(app, "chat", |id| Pedido::Generar {
        id,
        mensajes,
        parametros,
    })
}

/// Arranca en el motor un trabajo que sigue el shell (una respuesta del chat o una revisión). Hace falta un modelo cargado.
fn arrancar(
    app: &Arc<App>,
    tipo: &'static str,
    pedido: impl FnOnce(String) -> Pedido,
) -> Option<Respuesta> {
    if bloquear(&app.cargado).is_none() {
        return error(409, "Primero cargá un modelo.");
    }
    let trabajo = app.trabajos.nuevo(tipo);
    {
        let motor = bloquear(&app.motor);
        let Some(proceso) = motor.as_ref().filter(|m| m.vivo()) else {
            drop(motor);
            *bloquear(&app.cargado) = None;
            trabajo.terminar(json!({"tipo": "error", "mensaje": "El motor no está corriendo."}));
            return error(409, "El motor se cerró: cargá el modelo otra vez.");
        };
        if let Err(e) = proceso.generar(trabajo.clone(), &pedido(trabajo.id.clone())) {
            trabajo.terminar(json!({"tipo": "error", "mensaje": e}));
            return error(409, e);
        }
    }
    *bloquear(&app.ultimo_uso) = Instant::now();
    vigilar_trabajo(app.clone(), trabajo.clone());
    ok(json!({"trabajo": trabajo.id}))
}

/// Cancela la respuesta (o la revisión) si lo piden o si nadie la sigue mirando.
fn vigilar_trabajo(app: Arc<App>, t: Arc<Trabajo>) {
    std::thread::spawn(move || {
        let mut avisado = false;
        while !t.terminado() {
            std::thread::sleep(Duration::from_millis(100));
            if !avisado && (t.cancelar.load(Ordering::SeqCst) || t.sin_sondeo() > SIN_SONDEO) {
                avisado = true;
                if let Some(m) = bloquear(&app.motor).as_ref() {
                    m.cancelar(&t.id);
                }
            }
        }
        *bloquear(&app.ultimo_uso) = Instant::now();
    });
}

fn eventos(p: &Peticion, app: &App) -> Option<Respuesta> {
    let Some(t) = p.param("id").and_then(|id| app.trabajos.buscar(id)) else {
        return error(404, "No existe ese trabajo (o ya se olvidó).");
    };
    let desde = p.param("desde").and_then(|d| d.parse().ok()).unwrap_or(0);
    let espera = p
        .param("espera")
        .and_then(|e| e.parse::<u64>().ok())
        .unwrap_or(25)
        .min(25);
    ok(t.eventos(desde, Duration::from_secs(espera)))
}

fn cancelar(p: &Peticion, app: &App) -> Option<Respuesta> {
    let id = match cuerpo(p).and_then(|v| texto(&v, "id").map(str::to_owned)) {
        Ok(id) => id,
        Err(r) => return r,
    };
    let Some(t) = app.trabajos.buscar(&id) else {
        return error(404, "No existe ese trabajo.");
    };
    t.cancelar.store(true, Ordering::SeqCst);
    ok(json!({"cancelando": !t.terminado()}))
}

fn guardar_chat(p: &Peticion, app: &App) -> Option<Respuesta> {
    let v = match cuerpo(p) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let chat: Chat = match serde_json::from_value(v) {
        Ok(c) => c,
        Err(e) => return error(400, format!("Chat no válido: {e}")),
    };
    match chats::guardar(&app.chats, chat) {
        Ok(c) => ok(json!({"id": c.id, "actualizado": c.actualizado})),
        Err(e) => error(400, e),
    }
}
