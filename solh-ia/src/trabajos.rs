//! Trabajos largos (descargas y respuestas del chat): `solhd` corta cada pedido a los 90 s, así que nada espera a que terminen. Cada
//! trabajo guarda sus eventos y el shell los pide con sondeo largo (`desde=N`): la respuesta sale apenas hay algo nuevo, o a los
//! `espera` segundos con la lista vacía. Es el mismo patrón que la Terminal de SOLH.
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use solh_complemento::bloquear;

/// Eventos que se guardan por trabajo. Una respuesta larga tiene unos pocos miles; si se pasa, se pierden los más viejos.
const MAX_EVENTOS: usize = 50_000;
/// Trabajos terminados que se conservan para que el shell lea el final.
const MAX_TERMINADOS: usize = 32;

#[derive(Default)]
struct Cola {
    /// Índice del primer evento de `eventos`.
    base: u64,
    eventos: VecDeque<Value>,
    terminado: bool,
}

pub struct Trabajo {
    pub id: String,
    pub tipo: &'static str,
    cola: Mutex<Cola>,
    aviso: Condvar,
    pub cancelar: Arc<AtomicBool>,
    ultimo_sondeo: Mutex<Instant>,
}

impl Trabajo {
    pub fn emitir(&self, evento: Value) {
        let mut c = bloquear(&self.cola);
        if c.terminado {
            return;
        }
        c.eventos.push_back(evento);
        if c.eventos.len() > MAX_EVENTOS {
            c.eventos.pop_front();
            c.base += 1;
        }
        self.aviso.notify_all();
    }

    /// Último evento (`fin`, `error` o `cancelado`). Después no se agrega nada.
    pub fn terminar(&self, evento: Value) {
        self.emitir(evento);
        bloquear(&self.cola).terminado = true;
        self.aviso.notify_all();
    }

    pub fn terminado(&self) -> bool {
        bloquear(&self.cola).terminado
    }

    /// Hace cuánto no lo consulta nadie.
    pub fn sin_sondeo(&self) -> Duration {
        bloquear(&self.ultimo_sondeo).elapsed()
    }

    /// Los eventos desde `desde`, esperando hasta `espera` si todavía no hay ninguno.
    pub fn eventos(&self, desde: u64, espera: Duration) -> Value {
        *bloquear(&self.ultimo_sondeo) = Instant::now();
        let limite = Instant::now() + espera;
        let mut c = bloquear(&self.cola);
        loop {
            let fin = c.base + c.eventos.len() as u64;
            if desde < fin || c.terminado {
                break;
            }
            let resta = limite.saturating_duration_since(Instant::now());
            if resta.is_zero() {
                break;
            }
            c = self
                .aviso
                .wait_timeout(c, resta)
                .map_or_else(|e| e.into_inner().0, |r| r.0);
        }
        let inicio = desde.max(c.base);
        let eventos: Vec<Value> = c
            .eventos
            .iter()
            .skip((inicio - c.base) as usize)
            .cloned()
            .collect();
        json!({
            "id": self.id,
            "tipo": self.tipo,
            "desde": inicio,
            "siguiente": c.base + c.eventos.len() as u64,
            "perdidos": inicio > desde,
            "terminado": c.terminado,
            "eventos": eventos,
        })
    }
}

#[derive(Default)]
pub struct Trabajos {
    lista: Mutex<HashMap<String, Arc<Trabajo>>>,
    contador: AtomicU64,
}

impl Trabajos {
    pub fn nuevo(&self, tipo: &'static str) -> Arc<Trabajo> {
        let n = self.contador.fetch_add(1, Ordering::SeqCst) + 1;
        let semilla = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        let t = Arc::new(Trabajo {
            id: format!("{tipo}-{n}-{:x}", semilla & 0xffff_ffff),
            tipo,
            cola: Mutex::default(),
            aviso: Condvar::new(),
            cancelar: Arc::default(),
            ultimo_sondeo: Mutex::new(Instant::now()),
        });
        let mut lista = bloquear(&self.lista);
        // Se olvidan los terminados más viejos.
        let mut terminados: Vec<String> = lista
            .values()
            .filter(|t| t.terminado())
            .map(|t| t.id.clone())
            .collect();
        if terminados.len() >= MAX_TERMINADOS {
            terminados.sort_by_key(|id| {
                id.split('-')
                    .nth(1)
                    .and_then(|n| n.parse::<u64>().ok())
                    .unwrap_or(0)
            });
            for id in &terminados[..terminados.len() + 1 - MAX_TERMINADOS] {
                lista.remove(id);
            }
        }
        lista.insert(t.id.clone(), t.clone());
        t
    }

    pub fn buscar(&self, id: &str) -> Option<Arc<Trabajo>> {
        bloquear(&self.lista).get(id).cloned()
    }

    /// Los que siguen en curso.
    pub fn activos(&self) -> Vec<Arc<Trabajo>> {
        bloquear(&self.lista)
            .values()
            .filter(|t| !t.terminado())
            .cloned()
            .collect()
    }
}
