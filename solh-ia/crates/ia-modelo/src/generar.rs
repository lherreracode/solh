//! Generación (M6): prefill del prompt en bloque, después un token por vez con la KV cache, muestreo en el host y paradas.
//!
//! El muestreo sigue el orden de `transformers`: penalización por repetición, temperatura, top-k, top-p y sorteo con un PRNG propio
//! con semilla. Con temperatura 0 es greedy (el primero entre iguales). La cancelación se revisa antes de cada token.
use std::sync::atomic::{AtomicBool, Ordering};

use ia_tensor::prng::Prng;
use ia_tensor::Motor;

use crate::decoder::{Decoder, KvCache, Logits};
use crate::Error;

#[derive(Debug, Clone, PartialEq)]
pub struct Muestreo {
    /// 0 = greedy.
    pub temperatura: f32,
    /// 0 = sin límite.
    pub top_k: usize,
    /// 1 = sin límite.
    pub top_p: f32,
    /// 1 = sin penalización. Mayor que 1 desalienta los tokens que ya aparecieron (prompt incluido), como `transformers`.
    pub penalizacion_repeticion: f32,
    pub semilla: u64,
}

impl Muestreo {
    pub fn greedy() -> Self {
        Self {
            temperatura: 0.0,
            top_k: 0,
            top_p: 1.0,
            penalizacion_repeticion: 1.0,
            semilla: 0,
        }
    }

    fn validar(&self) -> Result<(), Error> {
        let bien = self.temperatura.is_finite()
            && self.temperatura >= 0.0
            && self.top_p > 0.0
            && self.top_p <= 1.0
            && self.penalizacion_repeticion.is_finite()
            && self.penalizacion_repeticion > 0.0;
        if bien {
            Ok(())
        } else {
            Err(Error::Forma(format!("muestreo inválido: {self:?}")))
        }
    }
}

#[derive(Debug, Clone)]
pub struct Pedido<'a> {
    pub prompt: &'a [u32],
    pub max_tokens: usize,
    /// Tokens que terminan la generación (`<|im_end|>`, `<|endoftext|>`). No se emiten.
    pub parada: &'a [u32],
    /// Los ids desde este valor no se generan nunca: la tabla de Qwen2.5 tiene filas de relleno que el tokenizador no conoce.
    pub ids_validos: usize,
    pub muestreo: Muestreo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fin {
    /// Salió un token de parada.
    Parada(u32),
    /// Llegó a `max_tokens`.
    Largo,
    /// Se llenó el contexto del modelo.
    Contexto,
    Cancelado,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generado {
    pub tokens: Vec<u32>,
    pub fin: Fin,
}

/// Genera a partir de `pedido.prompt`. `emitir` recibe cada token apenas sale (para el streaming).
pub fn generar(
    modelo: &Decoder,
    motor: &mut Motor,
    pedido: &Pedido,
    cancelar: &AtomicBool,
    emitir: impl FnMut(u32),
) -> Result<Generado, Error> {
    validar(modelo, pedido)?;
    let contexto = modelo.config().max_position_embeddings;
    let capacidad = (pedido.prompt.len() + pedido.max_tokens).min(contexto);
    let mut sesion = Sesion::nueva(modelo, motor, capacidad)?;
    sesion.generar(modelo, motor, pedido, cancelar, emitir)
}

fn validar(modelo: &Decoder, pedido: &Pedido) -> Result<(), Error> {
    pedido.muestreo.validar()?;
    let contexto = modelo.config().max_position_embeddings;
    if pedido.prompt.is_empty() {
        return Err(Error::Forma("el prompt está vacío".into()));
    }
    if pedido.prompt.len() >= contexto {
        return Err(Error::Contexto {
            pedido: pedido.prompt.len() + 1,
            capacidad: contexto,
        });
    }
    Ok(())
}

/// Una conversación que sigue (R5, el agente): la KV cache y los tokens que ya pasaron por ella. Cada [`Sesion::generar`] recibe el
/// prompt entero; lo que coincide con lo ya procesado no se vuelve a calcular, y desde la primera diferencia la cache se recorta y
/// sigue. Así un paso del agente solo paga el resultado de la herramienta y lo nuevo, no todo el prompt.
pub struct Sesion {
    cache: KvCache,
    /// Los tokens que están en la cache, en orden.
    procesados: Vec<u32>,
}

impl Sesion {
    /// Una sesión vacía con lugar para `capacidad` tokens.
    pub fn nueva(modelo: &Decoder, motor: &mut Motor, capacidad: usize) -> Result<Self, Error> {
        Ok(Self {
            cache: modelo.nueva_cache(motor, capacidad)?,
            procesados: Vec::new(),
        })
    }

    pub fn capacidad(&self) -> usize {
        self.cache.capacidad()
    }

    /// Tokens que ya están en la cache.
    pub fn procesados(&self) -> usize {
        self.procesados.len()
    }

    /// Genera a partir de `pedido.prompt` (entero), reusando el prefijo que ya está en la cache.
    pub fn generar(
        &mut self,
        modelo: &Decoder,
        motor: &mut Motor,
        pedido: &Pedido,
        cancelar: &AtomicBool,
        mut emitir: impl FnMut(u32),
    ) -> Result<Generado, Error> {
        validar(modelo, pedido)?;
        // En común con lo procesado, dejando al menos un token del prompt para tener sus logits.
        let comun = self
            .procesados
            .iter()
            .zip(pedido.prompt)
            .take_while(|(a, b)| a == b)
            .count()
            .min(pedido.prompt.len() - 1);
        self.cache.recortar(comun);
        self.procesados.truncate(comun);
        let cache = &mut self.cache;
        let mut azar = Prng::nuevo(pedido.muestreo.semilla);
        let mut vistos: Vec<u32> = pedido.prompt.to_vec();
        let mut tokens = Vec::new();
        let mut entrada: Vec<u32> = pedido.prompt[comun..].to_vec();
        let fin = loop {
            if tokens.len() == pedido.max_tokens {
                break Fin::Largo;
            }
            if cancelar.load(Ordering::Relaxed) {
                break Fin::Cancelado;
            }
            if cache.largo() + entrada.len() > cache.capacidad() {
                break Fin::Contexto;
            }
            let logits = modelo.adelante(motor, &entrada, cache, Logits::Ultimo)?;
            self.procesados.extend_from_slice(&entrada);
            let mut valores = motor.a_f32(&logits)?;
            valores.truncate(pedido.ids_validos.min(valores.len()));
            let token = muestrear(&mut valores, &vistos, &pedido.muestreo, &mut azar)?;
            if pedido.parada.contains(&token) {
                break Fin::Parada(token);
            }
            emitir(token);
            tokens.push(token);
            vistos.push(token);
            entrada.clear();
            entrada.push(token);
        };
        Ok(Generado { tokens, fin })
    }
}

/// Elige el próximo token a partir de los logits. Modifica `logits`.
pub fn muestrear(
    logits: &mut [f32],
    vistos: &[u32],
    m: &Muestreo,
    azar: &mut Prng,
) -> Result<u32, Error> {
    if logits.is_empty() {
        return Err(Error::Forma("no hay logits".into()));
    }
    if logits.iter().any(|v| v.is_nan()) {
        return Err(Error::Forma("los logits tienen NaN".into()));
    }
    if m.penalizacion_repeticion != 1.0 {
        let p = m.penalizacion_repeticion;
        let mut hecho = vec![false; logits.len()];
        for &id in vistos {
            let i = id as usize;
            if i < logits.len() && !hecho[i] {
                hecho[i] = true;
                logits[i] = if logits[i] < 0.0 {
                    logits[i] * p
                } else {
                    logits[i] / p
                };
            }
        }
    }
    if m.temperatura == 0.0 {
        return Ok(argmax(logits));
    }
    // Candidatos ordenados de mayor a menor (a igual logit, el id menor primero, para que sea reproducible).
    let mut orden: Vec<u32> = (0..logits.len() as u32).collect();
    let mayor = |a: &u32, b: &u32| {
        logits[*b as usize]
            .total_cmp(&logits[*a as usize])
            .then(a.cmp(b))
    };
    if m.top_k > 0 && m.top_k < orden.len() {
        orden.select_nth_unstable_by(m.top_k - 1, mayor);
        orden.truncate(m.top_k);
    }
    orden.sort_unstable_by(mayor);
    let maximo = f64::from(logits[orden[0] as usize]) / f64::from(m.temperatura);
    let mut probabilidades: Vec<f64> = orden
        .iter()
        .map(|&i| (f64::from(logits[i as usize]) / f64::from(m.temperatura) - maximo).exp())
        .collect();
    let total: f64 = probabilidades.iter().sum();
    for p in &mut probabilidades {
        *p /= total;
    }
    if m.top_p < 1.0 {
        // Se queda con los primeros hasta que la probabilidad acumulada llega a top_p (al menos uno).
        let mut acumulada = 0.0;
        let mut corte = probabilidades.len();
        for (k, p) in probabilidades.iter().enumerate() {
            acumulada += p;
            if acumulada >= f64::from(m.top_p) {
                corte = k + 1;
                break;
            }
        }
        probabilidades.truncate(corte);
        orden.truncate(corte);
    }
    let total: f64 = probabilidades.iter().sum();
    let mut sorteo = azar.unidad() * total;
    for (k, p) in probabilidades.iter().enumerate() {
        if sorteo < *p {
            return Ok(orden[k]);
        }
        sorteo -= p;
    }
    Ok(orden[orden.len() - 1])
}

fn argmax(v: &[f32]) -> u32 {
    let mut mejor = 0;
    for (i, x) in v.iter().enumerate() {
        if *x > v[mejor] {
            mejor = i;
        }
    }
    mejor as u32
}
