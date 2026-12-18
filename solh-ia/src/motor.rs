//! `solh-ia motor`: el proceso que tiene el modelo en la GPU. Lo lanza el servicio y le habla por stdin/stdout (`protocolo.rs`).
//!
//! Así una falla del controlador o de Vulkan mata este proceso y no al servicio, y soltar el modelo es cerrar el contexto: la VRAM
//! vuelve entera. Un hilo lee los pedidos; `cancelar` se atiende ahí mismo, aunque haya una generación en curso.
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

use ia_modelo::{generar, Config, Decoder, Fin, Muestreo, Pedido as PedidoGeneracion};
use ia_tensor::Motor;
use ia_tokenizador::chat::{Mensaje, Plantilla, Rol};
use ia_tokenizador::jinja::{Fecha, Variables};
use ia_tokenizador::Tokenizador;
use serde_json::Value;

use crate::protocolo::{MensajeChat, Parametros, Pedido, Respuesta};

/// Tokens por omisión de una respuesta.
const MAX_TOKENS: usize = 1024;

pub(crate) struct Cargado {
    pub(crate) carpeta: String,
    /// Tokens de contexto que entran en la VRAM que quedó (hasta `max_position_embeddings`).
    pub(crate) contexto_util: usize,
    // El orden importa: el modelo (sus tensores) se suelta antes que el motor.
    pub(crate) modelo: Decoder,
    pub(crate) tokenizador: Tokenizador,
    /// La plantilla de chat del modelo (`tokenizer_config.json`).
    pub(crate) plantilla: Plantilla,
    pub(crate) parada: Vec<u32>,
    pub(crate) por_omision: Muestreo,
    pub(crate) motor: Motor,
}

impl Cargado {
    /// Los ids de una conversación con la plantilla del modelo, listos para que responda el asistente. `pensar`: `enable_thinking`
    /// de los modelos que «piensan» antes de responder (Qwen3); `None` deja lo que haga la plantilla.
    pub(crate) fn prompt(
        &self,
        mensajes: &[Mensaje],
        pensar: Option<bool>,
    ) -> Result<Vec<u32>, String> {
        let variables = Variables {
            fecha: Fecha::hoy(),
            pensar,
        };
        self.tokenizador
            .codificar_conversacion(&self.plantilla, mensajes, true, variables)
            .map_err(|e| e.to_string())
    }
}

type Cancelaciones = Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>;

fn enviar(salida: &Mutex<std::io::Stdout>, r: &Respuesta) {
    let Ok(mut linea) = serde_json::to_string(r) else {
        return;
    };
    linea.push('\n');
    let mut s = salida.lock().unwrap_or_else(|e| e.into_inner());
    // Si el servicio cerró la tubería no hay a quién avisar: el proceso termina al leer el fin de stdin.
    let _ = s.write_all(linea.as_bytes());
    let _ = s.flush();
}

pub fn principal() {
    let salida = Arc::new(Mutex::new(std::io::stdout()));
    let cancelaciones: Cancelaciones = Arc::default();
    let (tx, rx) = mpsc::channel::<Pedido>();
    {
        let (salida, cancelaciones) = (salida.clone(), cancelaciones.clone());
        std::thread::spawn(move || {
            for linea in std::io::stdin().lock().lines() {
                let Ok(linea) = linea else { break };
                if linea.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<Pedido>(&linea) {
                    Ok(Pedido::Cancelar { id }) => {
                        let mapa = cancelaciones.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(c) = mapa.get(&id) {
                            c.store(true, Ordering::SeqCst);
                        }
                    }
                    Ok(p) => {
                        if tx.send(p).is_err() {
                            break;
                        }
                    }
                    Err(e) => enviar(
                        &salida,
                        &Respuesta::Error {
                            id: None,
                            mensaje: format!("pedido no válido: {e}"),
                        },
                    ),
                }
            }
            // stdin cerrado: el servicio se fue. Se cancela lo que haya para terminar rápido.
            for c in cancelaciones
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .values()
            {
                c.store(true, Ordering::SeqCst);
            }
        });
    }
    enviar(&salida, &Respuesta::Listo);
    let mut cargado: Option<Cargado> = None;
    for pedido in rx {
        match pedido {
            Pedido::Cargar { carpeta } => {
                cargado = None; // primero se libera el anterior
                let t0 = Instant::now();
                match cargar(&carpeta) {
                    Ok(mut c) => {
                        let r = Respuesta::Cargado {
                            carpeta: carpeta.clone(),
                            capas: c.modelo.config().num_hidden_layers,
                            contexto: c.modelo.config().max_position_embeddings,
                            vram: vram(&mut c.motor).0,
                            contexto_util: c.contexto_util,
                            milisegundos: t0.elapsed().as_millis() as u64,
                        };
                        cargado = Some(c);
                        enviar(&salida, &r);
                    }
                    Err(mensaje) => enviar(&salida, &Respuesta::Error { id: None, mensaje }),
                }
            }
            Pedido::Generar {
                id,
                mensajes,
                parametros,
            } => trabajo(
                &mut cargado,
                &cancelaciones,
                &salida,
                id,
                |c, id, cancelar| responder(c, id, &mensajes, &parametros, cancelar, &salida),
            ),
            Pedido::Revisar {
                id,
                carpeta,
                base,
                contexto,
                respuesta,
                agente,
            } => trabajo(
                &mut cargado,
                &cancelaciones,
                &salida,
                id,
                |c, id, cancelar| {
                    let pedido = Revision {
                        id,
                        carpeta: &carpeta,
                        base: base.as_deref(),
                        contexto: contexto.unwrap_or(8192),
                        respuesta: respuesta.unwrap_or(768),
                        agente,
                    };
                    revisar(c, &pedido, cancelar, &salida)
                },
            ),
            Pedido::Editar {
                id,
                carpeta,
                pedido,
            } => trabajo(
                &mut cargado,
                &cancelaciones,
                &salida,
                id,
                |c, id, cancelar| {
                    let avance = |hecho, total, ruta, cambios| {
                        enviar(
                            &salida,
                            &Respuesta::Avance {
                                id: id.to_owned(),
                                hecho,
                                total,
                                ruta: Some(ruta),
                                hallazgos: cambios,
                            },
                        )
                    };
                    let propuesta = crate::editar::servicio::en_motor(
                        c,
                        Path::new(&carpeta),
                        &pedido,
                        cancelar,
                        avance,
                    )?;
                    Ok(Respuesta::Propuesto {
                        id: id.to_owned(),
                        propuesta,
                    })
                },
            ),
            Pedido::Soltar => {
                cargado = None;
                enviar(&salida, &Respuesta::Soltado);
            }
            Pedido::Estado => {
                let (vram_usada, vram_total) =
                    cargado.as_mut().map_or((0, 0), |c| vram(&mut c.motor));
                enviar(
                    &salida,
                    &Respuesta::Estado {
                        carpeta: cargado.as_ref().map(|c| c.carpeta.clone()),
                        vram_usada,
                        vram_total,
                    },
                );
            }
            Pedido::Cancelar { .. } => {}
        }
    }
}

/// Un trabajo con el modelo cargado (una respuesta o una revisión): se puede cancelar por su `id` mientras corre, y termina con su
/// respuesta o con un error de ese `id`. Si el dispositivo se perdió, el modelo ya no sirve: se suelta para que el próximo `cargar`
/// abra otro contexto.
fn trabajo(
    cargado: &mut Option<Cargado>,
    cancelaciones: &Cancelaciones,
    salida: &Mutex<std::io::Stdout>,
    id: String,
    f: impl FnOnce(&mut Cargado, &str, &AtomicBool) -> Result<Respuesta, String>,
) {
    let cancelar = Arc::new(AtomicBool::new(false));
    let mapa = || cancelaciones.lock().unwrap_or_else(|e| e.into_inner());
    mapa().insert(id.clone(), cancelar.clone());
    let r = match cargado.as_mut() {
        None => Err("No hay un modelo cargado.".to_owned()),
        Some(c) => f(c, &id, &cancelar),
    };
    mapa().remove(&id);
    match r {
        Ok(fin) => enviar(salida, &fin),
        Err(mensaje) => {
            if cargado
                .as_mut()
                .is_some_and(|c| c.motor.contexto().perdido())
            {
                *cargado = None;
            }
            enviar(
                salida,
                &Respuesta::Error {
                    id: Some(id),
                    mensaje,
                },
            );
        }
    }
}

/// Lo que trae un pedido `revisar`, con los valores por omisión ya puestos.
struct Revision<'a> {
    id: &'a str,
    carpeta: &'a str,
    base: Option<&'a str>,
    contexto: usize,
    respuesta: usize,
    agente: bool,
}

fn revisar(
    c: &mut Cargado,
    p: &Revision,
    cancelar: &AtomicBool,
    salida: &Mutex<std::io::Stdout>,
) -> Result<Respuesta, String> {
    let Revision {
        id,
        carpeta,
        base,
        contexto,
        respuesta,
        agente,
    } = *p;
    if respuesta < 64 || respuesta * 2 > contexto {
        return Err(
            "La respuesta tiene que ser de 64 tokens o más y como mucho la mitad del contexto."
                .into(),
        );
    }
    let avance = |a: crate::revisar::Avance| {
        let r = match a {
            crate::revisar::Avance::Plan { pedazos } => Respuesta::Avance {
                id: id.to_owned(),
                hecho: 0,
                total: pedazos,
                ruta: None,
                hallazgos: 0,
            },
            crate::revisar::Avance::Pedazo {
                hecho,
                total,
                revisado,
            } => Respuesta::Avance {
                id: id.to_owned(),
                hecho,
                total,
                ruta: Some(revisado.pedazo.ruta.clone()),
                hallazgos: revisado.leido.hallazgos.len(),
            },
        };
        enviar(salida, &r);
    };
    let (markdown, informe) = crate::revisar::en_motor(
        c,
        Path::new(carpeta),
        base,
        crate::revisar::ParametrosRevision {
            contexto,
            respuesta,
            agente,
        },
        cancelar,
        avance,
    )?;
    Ok(Respuesta::Revisado {
        id: id.to_owned(),
        markdown,
        informe,
    })
}

/// La GPU del motor, para anotarla en las mediciones.
pub(crate) fn gpu(c: &mut Cargado) -> Value {
    let info = c.motor.contexto().info();
    serde_json::json!({
        "nombre": info.nombre,
        "controlador": info.controlador,
        "pci": info.pci,
    })
}

/// VRAM que el motor tiene pedida y el total de los heaps locales.
fn vram(motor: &mut Motor) -> (u64, u64) {
    let heaps = motor.contexto().memoria();
    let locales = heaps.iter().filter(|h| h.local);
    let usada = locales.clone().map(|h| h.reservado).sum();
    (usada, locales.map(|h| h.tamano).sum())
}

/// Antes de subir los pesos: con el presupuesto real de la GPU (que descuenta el margen del motor y lo que usa el escritorio), cuánto
/// contexto entra. Si no entran los pesos con [`requisitos::CONTEXTO_MINIMO`] tokens, no se intenta: subir gigas para fallar al
/// final deja a la persona esperando y no le dice por qué.
fn contexto_que_entra(
    r: &ia_modelo::Requisitos,
    ruta: &Path,
    motor: &mut Motor,
) -> Result<usize, String> {
    use ia_modelo::requisitos;
    let pesos = requisitos::bytes_pesos(ruta);
    let limite = motor
        .contexto()
        .memoria()
        .iter()
        .filter(|h| h.local)
        .map(|h| h.limite)
        .max()
        .unwrap_or(0);
    let (Some(trabajo), Some(kv)) = (r.trabajo, r.kv_por_token) else {
        return Ok(r.contexto_max.unwrap_or(0));
    };
    let libre = limite.saturating_sub(pesos + trabajo);
    let tokens = ((libre / kv) as usize).min(r.contexto_max.unwrap_or(usize::MAX));
    if tokens < requisitos::CONTEXTO_MINIMO {
        let gb = |b: u64| format!("{:.1} GB", b as f64 / 1e9);
        return Err(format!(
            "El modelo no entra en la GPU: los pesos ocupan {}, y con {} tokens de contexto hacen falta {}; quedan {} disponibles \
             (descontando lo que usa el escritorio). Probá con un modelo más chico.",
            gb(pesos),
            requisitos::CONTEXTO_MINIMO,
            gb(pesos + trabajo + kv * requisitos::CONTEXTO_MINIMO as u64),
            gb(limite)
        ));
    }
    Ok(tokens)
}

/// Carga el modelo de `carpeta` en la GPU (también lo usa `solh-ia revisar`).
pub(crate) fn cargar(carpeta: &str) -> Result<Cargado, String> {
    let ruta = Path::new(carpeta);
    let texto = std::fs::read_to_string(ruta.join("config.json"))
        .map_err(|e| format!("{}: {e}", ruta.join("config.json").display()))?;
    let requisitos = ia_modelo::requisitos::analizar(&texto);
    if requisitos.tarea != ia_modelo::Tarea::Texto {
        return Err(format!(
            "IA LH no puede usar este modelo para chatear: es de {}.",
            requisitos.tarea.nombre()
        ));
    }
    if let Some(m) = &requisitos.motivo {
        return Err(format!("IA LH no puede correr este modelo: {m}."));
    }
    let config = Config::desde_json(&texto).map_err(|e| e.to_string())?;
    let tokenizador =
        Tokenizador::abrir(&ruta.join("tokenizer.json")).map_err(|e| e.to_string())?;
    let plantilla = std::fs::read_to_string(ruta.join("tokenizer_config.json"))
        .map_err(|e| format!("{}: {e}", ruta.join("tokenizer_config.json").display()))
        .and_then(|t| Plantilla::desde_config(&t).map_err(|e| e.to_string()))?;
    // Los pesos cuantizados a 4 bits, si hay (`solh-ia cuantizar`, M9).
    let archivos = ia_safetensors::Modelo::abrir(&ia_modelo::requisitos::carpeta_pesos(ruta))
        .map_err(|e| e.to_string())?;
    let mut motor = Motor::abrir(&ia_vulkan::Opciones::default())
        .map_err(|e| format!("No se pudo abrir la GPU: {e}"))?;
    let contexto_util = contexto_que_entra(&requisitos, ruta, &mut motor)?;
    let modelo = Decoder::cargar(&mut motor, &archivos, config).map_err(|e| e.to_string())?;

    // Paradas y muestreo por omisión de generation_config.json; si falta, los tokens de fin de Qwen y greedy.
    let generacion: Value = std::fs::read(ruta.join("generation_config.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null);
    let mut parada: Vec<u32> = match &generacion["eos_token_id"] {
        Value::Number(n) => n.as_u64().into_iter().map(|n| n as u32).collect(),
        Value::Array(v) => v
            .iter()
            .filter_map(|n| n.as_u64())
            .map(|n| n as u32)
            .collect(),
        _ => Vec::new(),
    };
    for t in ["<|im_end|>", "<|endoftext|>"] {
        if let Some(id) = tokenizador.id(t) {
            if !parada.contains(&id) {
                parada.push(id);
            }
        }
    }
    let f = |k: &str| generacion[k].as_f64();
    let muestrea = generacion["do_sample"].as_bool().unwrap_or(false);
    let por_omision = Muestreo {
        temperatura: if muestrea {
            f("temperature").unwrap_or(1.0) as f32
        } else {
            0.0
        },
        top_k: generacion["top_k"].as_u64().unwrap_or(0) as usize,
        top_p: f("top_p").unwrap_or(1.0) as f32,
        penalizacion_repeticion: f("repetition_penalty").unwrap_or(1.0) as f32,
        semilla: 0,
    };
    Ok(Cargado {
        carpeta: carpeta.to_owned(),
        contexto_util,
        modelo,
        tokenizador,
        plantilla,
        parada,
        por_omision,
        motor,
    })
}

fn rol(r: &str) -> Result<Rol, String> {
    match r {
        "system" => Ok(Rol::Sistema),
        "user" => Ok(Rol::Usuario),
        "assistant" => Ok(Rol::Asistente),
        otro => Err(format!("rol desconocido: {otro}")),
    }
}

fn responder(
    c: &mut Cargado,
    id: &str,
    mensajes: &[MensajeChat],
    p: &Parametros,
    cancelar: &AtomicBool,
    salida: &Mutex<std::io::Stdout>,
) -> Result<Respuesta, String> {
    let mensajes: Vec<Mensaje> = mensajes
        .iter()
        .map(|m| Ok(Mensaje::nuevo(rol(&m.rol)?, m.contenido.clone())))
        .collect::<Result<_, String>>()?;
    let prompt = c.prompt(&mensajes, None)?;
    let semilla = p.semilla.unwrap_or_else(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
    });
    let muestreo = Muestreo {
        temperatura: p.temperatura.unwrap_or(c.por_omision.temperatura),
        top_k: p.top_k.unwrap_or(c.por_omision.top_k),
        top_p: p.top_p.unwrap_or(c.por_omision.top_p),
        penalizacion_repeticion: p
            .penalizacion_repeticion
            .unwrap_or(c.por_omision.penalizacion_repeticion),
        semilla,
    };
    let pedido = PedidoGeneracion {
        prompt: &prompt,
        max_tokens: p.max_tokens.unwrap_or(MAX_TOKENS),
        parada: &c.parada,
        ids_validos: c.tokenizador.ids(),
        muestreo,
    };
    let t0 = Instant::now();
    let mut primero = None;
    let mut flujo = c.tokenizador.flujo(true);
    let mut error_flujo = None;
    let g = generar(&c.modelo, &mut c.motor, &pedido, cancelar, |t| {
        primero.get_or_insert_with(|| t0.elapsed());
        match flujo.empujar(t) {
            Ok(texto) if !texto.is_empty() => enviar(
                salida,
                &Respuesta::Token {
                    id: id.to_owned(),
                    texto,
                },
            ),
            Ok(_) => {}
            Err(e) => error_flujo = Some(e.to_string()),
        }
    })
    .map_err(|e| e.to_string())?;
    if let Some(e) = error_flujo {
        return Err(e);
    }
    let resto = flujo.terminar();
    if !resto.is_empty() {
        enviar(
            salida,
            &Respuesta::Token {
                id: id.to_owned(),
                texto: resto,
            },
        );
    }
    let total = t0.elapsed();
    let ttft = primero.unwrap_or(total);
    let decode = total.saturating_sub(ttft).as_secs_f64();
    let motivo = match g.fin {
        Fin::Parada(_) => "parada",
        Fin::Largo => "largo",
        Fin::Contexto => "contexto",
        Fin::Cancelado => "cancelado",
    };
    Ok(Respuesta::Fin {
        id: id.to_owned(),
        motivo: motivo.into(),
        tokens_prompt: prompt.len(),
        tokens: g.tokens.len(),
        ttft_ms: ttft.as_millis() as u64,
        tokens_por_segundo: if decode > 0.0 {
            (g.tokens.len().saturating_sub(1)) as f64 / decode
        } else {
            0.0
        },
    })
}
