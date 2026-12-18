//! El servicio y su proceso `solh-ia motor`. Se lanza recién cuando hace falta (cargar un modelo) y, si muere, el trabajo en curso
//! termina con error y el próximo pedido lanza otro. Un hilo lee sus respuestas: los tokens y el fin van al trabajo del chat; el
//! resto, a quien hizo el pedido de control.
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};
use solh_complemento::bloquear;
use solh_complemento::procesos;

use crate::protocolo::{Pedido, Respuesta};
use crate::trabajos::Trabajo;

pub struct ProcesoMotor {
    hijo: Child,
    entrada: Mutex<ChildStdin>,
    control: Mutex<mpsc::Receiver<Respuesta>>,
    /// El trabajo (una respuesta del chat o una revisión) que recibe los eventos del motor.
    generacion: Arc<Mutex<Option<Arc<Trabajo>>>>,
    vivo: Arc<AtomicBool>,
    /// Métricas de la última respuesta terminada.
    pub ultima: Arc<Mutex<Option<Value>>>,
}

impl ProcesoMotor {
    pub fn lanzar(ejecutable: &PathBuf) -> Result<Self, String> {
        let mut orden = Command::new(ejecutable);
        let mut hijo = procesos::en_grupo(&mut orden)
            .arg("motor")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("No se pudo iniciar el motor: {e}"))?;
        let (Some(entrada), Some(salida)) = (hijo.stdin.take(), hijo.stdout.take()) else {
            procesos::matar(&mut hijo);
            return Err("No se pudo conectar con el motor.".into());
        };
        let (tx, rx) = mpsc::channel();
        let generacion: Arc<Mutex<Option<Arc<Trabajo>>>> = Arc::default();
        let vivo = Arc::new(AtomicBool::new(true));
        let ultima: Arc<Mutex<Option<Value>>> = Arc::default();
        {
            let (generacion, vivo, ultima) = (generacion.clone(), vivo.clone(), ultima.clone());
            std::thread::spawn(move || {
                for linea in BufReader::new(salida).lines() {
                    let Ok(linea) = linea else { break };
                    let Ok(r) = serde_json::from_str::<Respuesta>(&linea) else {
                        log::warn!("IA LH: el motor mandó una línea inválida.");
                        continue;
                    };
                    let mut g = bloquear(&generacion);
                    let actual = g.as_ref().filter(|t| match &r {
                        Respuesta::Token { id, .. }
                        | Respuesta::Fin { id, .. }
                        | Respuesta::Avance { id, .. }
                        | Respuesta::Revisado { id, .. }
                        | Respuesta::Propuesto { id, .. } => *id == t.id,
                        Respuesta::Error { id: Some(id), .. } => *id == t.id,
                        _ => false,
                    });
                    match (actual, r) {
                        (Some(t), Respuesta::Token { texto, .. }) => {
                            t.emitir(json!({"tipo": "token", "texto": texto}))
                        }
                        (
                            Some(t),
                            Respuesta::Fin {
                                motivo,
                                tokens_prompt,
                                tokens,
                                ttft_ms,
                                tokens_por_segundo,
                                ..
                            },
                        ) => {
                            let m = json!({
                                "tipo": "fin", "motivo": motivo, "tokens_prompt": tokens_prompt, "tokens": tokens,
                                "ttft_ms": ttft_ms, "tokens_por_segundo": tokens_por_segundo,
                            });
                            *bloquear(&ultima) = Some(m.clone());
                            t.terminar(m);
                            *g = None;
                        }
                        (
                            Some(t),
                            Respuesta::Avance {
                                hecho,
                                total,
                                ruta,
                                hallazgos,
                                ..
                            },
                        ) => t.emitir(json!({
                            "tipo": "avance", "hecho": hecho, "total": total, "ruta": ruta, "hallazgos": hallazgos,
                        })),
                        (
                            Some(t),
                            Respuesta::Revisado {
                                markdown, informe, ..
                            },
                        ) => {
                            t.terminar(json!({"tipo": "fin", "markdown": markdown, "informe": informe}));
                            *g = None;
                        }
                        (Some(t), Respuesta::Propuesto { propuesta, .. }) => {
                            t.terminar(json!({"tipo": "fin", "propuesta": propuesta}));
                            *g = None;
                        }
                        (Some(t), Respuesta::Error { mensaje, .. }) => {
                            t.terminar(json!({"tipo": "error", "mensaje": mensaje}));
                            *g = None;
                        }
                        (_, otra) => {
                            drop(g);
                            let _ = tx.send(otra);
                        }
                    }
                }
                vivo.store(false, Ordering::SeqCst);
                if let Some(t) = bloquear(&generacion).take() {
                    t.terminar(json!({"tipo": "error", "mensaje": "El motor se cerró de golpe. Probá cargar el modelo otra vez."}));
                }
            });
        }
        let p = Self {
            hijo,
            entrada: Mutex::new(entrada),
            control: Mutex::new(rx),
            generacion,
            vivo,
            ultima,
        };
        match p.esperar(Duration::from_secs(10))? {
            Respuesta::Listo => Ok(p),
            otra => Err(format!(
                "El motor respondió algo inesperado al arrancar: {otra:?}"
            )),
        }
    }

    pub fn vivo(&self) -> bool {
        self.vivo.load(Ordering::SeqCst)
    }

    pub fn generando(&self) -> bool {
        bloquear(&self.generacion).is_some()
    }

    fn escribir(&self, p: &Pedido) -> Result<(), String> {
        let mut linea = serde_json::to_string(p).map_err(|e| e.to_string())?;
        linea.push('\n');
        let mut e = bloquear(&self.entrada);
        e.write_all(linea.as_bytes())
            .and_then(|_| e.flush())
            .map_err(|_| "El motor no responde.".to_owned())
    }

    fn esperar(&self, plazo: Duration) -> Result<Respuesta, String> {
        bloquear(&self.control)
            .recv_timeout(plazo)
            .map_err(|_| "El motor tardó demasiado en responder.".to_owned())
    }

    /// Un pedido que no es una generación (cargar, soltar, estado). No se puede mientras hay una respuesta en curso: el motor
    /// atiende de a uno.
    pub fn pedir(&self, p: &Pedido, plazo: Duration) -> Result<Respuesta, String> {
        if self.generando() {
            return Err("Hay una respuesta en curso: esperá a que termine o detenela.".into());
        }
        // Se descartan respuestas viejas que hayan quedado (por ejemplo, de un pedido que venció).
        while bloquear(&self.control).try_recv().is_ok() {}
        self.escribir(p)?;
        match self.esperar(plazo)? {
            Respuesta::Error { mensaje, .. } => Err(mensaje),
            r => Ok(r),
        }
    }

    /// Arranca una generación o una revisión: los eventos van a `trabajo`.
    pub fn generar(&self, trabajo: Arc<Trabajo>, p: &Pedido) -> Result<(), String> {
        {
            let mut g = bloquear(&self.generacion);
            if g.is_some() {
                return Err("Hay una respuesta en curso: esperá a que termine o detenela.".into());
            }
            *g = Some(trabajo);
        }
        self.escribir(p).inspect_err(|_| {
            bloquear(&self.generacion).take();
        })
    }

    pub fn cancelar(&self, id: &str) {
        let _ = self.escribir(&Pedido::Cancelar { id: id.to_owned() });
    }
}

impl Drop for ProcesoMotor {
    fn drop(&mut self) {
        procesos::matar(&mut self.hijo);
    }
}
