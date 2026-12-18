//! El decoder de las arquitecturas de [`crate::config::Arquitectura`] (M5) sobre el motor tensorial: embedding,
//! `num_hidden_layers` bloques (RMSNorm → atención con GQA y RoPE → residuo → RMSNorm → MLP SwiGLU → residuo), RMSNorm final y
//! proyección al vocabulario.
//!
//! Lo que cambia entre arquitecturas está en [`Config`]: bias en Q, K y V (Qwen2; nunca en O ni en el MLP), RMSNorm de Q y K por
//! cabeza (Qwen3), dimensión de cabeza y
//! frecuencias de RoPE (con escalado en Llama 3). Con `tie_word_embeddings`, la proyección final usa la tabla de embeddings (no hay
//! `lm_head.weight`). Los pesos quedan en su tipo (bf16 en Qwen2.5 y Llama 3) y todo el cálculo es en f32. Con [`KvCache`], cada
//! llamada procesa solo los tokens nuevos (M6).
//!
//! M8: al cargar, Q, K y V (con sus bias, si hay) se juntan en una sola matriz, y lo mismo gate y up. Así cada capa hace 4 productos
//! en vez de 7, y en el decode el bias va dentro de la GEMV.
use ia_safetensors::Tipo;
use ia_tensor::{DType, Motor, PesoQ4, Tensor};

use crate::cargar::{cargar_tensor, dtype_de, Fuente};
use crate::config::{Activacion, Config};
use crate::Error;

/// Capa lineal `x · Wᵀ (+ b)`. El peso queda como está en el modelo ([salida, entrada]); el bias se pasa a f32 al cargar, porque
/// la suma trabaja en f32.
struct Lineal {
    peso: Peso,
    sesgo: Option<Tensor>,
}

/// Los pesos de una capa lineal: como vienen en el modelo (f32, f16 o bf16) o cuantizados a 4 bits (M9, `docs/cuantizacion.md`).
enum Peso {
    Denso(Tensor),
    Q4(PesoQ4),
}

impl Lineal {
    fn aplicar(&self, motor: &mut Motor, x: &Tensor) -> Result<Tensor, Error> {
        Ok(match &self.peso {
            Peso::Denso(w) => motor.lineal(x, w, self.sesgo.as_ref())?,
            Peso::Q4(w) => motor.lineal_q4(x, w, self.sesgo.as_ref())?,
        })
    }
}

/// Junta los pesos q4 de varias capas (filas una abajo de la otra) y los sube: `<base>.qweight` U8 [salida, entrada/2],
/// `<base>.scales` y `<base>.mins` F16 [salida, entrada/grupo].
fn concatenar_q4(
    motor: &mut Motor,
    fuente: &impl Fuente,
    partes: &[(String, usize)],
    entrada: usize,
) -> Result<PesoQ4, Error> {
    let (mut valores, mut escalas, mut minimos) = (Vec::new(), Vec::new(), Vec::new());
    let mut filas = 0;
    let mut grupo = None;
    for (base, salida) in partes {
        let leer = |sufijo: &str, tipo: Tipo| -> Result<ia_safetensors::Tensor<'_>, Error> {
            let nombre = format!("{base}.{sufijo}");
            let t = fuente
                .tensor(&nombre)
                .ok_or_else(|| Error::Falta(nombre.clone()))?;
            if t.tipo != tipo || t.dimensiones.len() != 2 || t.dimensiones[0] != *salida {
                return Err(Error::Forma(format!(
                    "{nombre}: {:?} {:?}",
                    t.tipo, t.dimensiones
                )));
            }
            Ok(t)
        };
        let q = leer("qweight", Tipo::U8)?;
        let (e, m) = (leer("scales", Tipo::F16)?, leer("mins", Tipo::F16)?);
        let grupos = e.dimensiones[1];
        if q.dimensiones[1] * 2 != entrada
            || grupos == 0
            || !entrada.is_multiple_of(grupos)
            || m.dimensiones != e.dimensiones
        {
            return Err(Error::Forma(format!(
                "{base}: pesos q4 que no cierran con la entrada {entrada}"
            )));
        }
        let g = entrada / grupos;
        if grupo.is_some_and(|x| x != g) {
            return Err(Error::Forma(format!(
                "{base}: otro tamaño de grupo en la misma capa"
            )));
        }
        grupo = Some(g);
        valores.extend_from_slice(q.bytes);
        escalas.extend_from_slice(e.bytes);
        minimos.extend_from_slice(m.bytes);
        filas += salida;
    }
    let grupo = grupo.ok_or_else(|| Error::Forma("no hay nada que juntar".into()))?;
    Ok(motor.subir_q4_bytes(filas, entrada, grupo, &valores, &escalas, &minimos)?)
}

struct Capa {
    norma_atencion: Tensor,
    /// RMSNorm de Q y de K por cabeza ([d]), si la arquitectura la tiene (Qwen3).
    normas_qk: Option<(Tensor, Tensor)>,
    /// Q, K y V juntas: [hq + 2 · hkv, hidden], con su bias.
    qkv: Lineal,
    o: Lineal,
    /// Gemma: norma de la salida de la atención, antes de sumarla al residuo (`post_attention_layernorm`).
    norma_post_atencion: Option<Tensor>,
    /// La norma antes del MLP: `post_attention_layernorm` en Qwen y Llama, `pre_feedforward_layernorm` en Gemma.
    norma_mlp: Tensor,
    /// Gemma: norma de la salida del MLP, antes del residuo.
    norma_post_mlp: Option<Tensor>,
    /// Capa local: ventana deslizante y, si hay, tablas de RoPE locales.
    local: bool,
    /// Gate y up juntas: [2 · intermedio, hidden].
    compuerta_arriba: Lineal,
    abajo: Lineal,
}

/// Junta tensores del mismo tipo uno abajo del otro (por la primera dimensión), comprobando la forma de cada uno, y los sube como
/// uno solo.
fn concatenar(
    motor: &mut Motor,
    fuente: &impl Fuente,
    partes: &[(String, Vec<usize>)],
) -> Result<Tensor, Error> {
    let mut bytes = Vec::new();
    let mut dtype = None;
    let mut filas = 0;
    for (nombre, dims) in partes {
        let t = fuente
            .tensor(nombre)
            .ok_or_else(|| Error::Falta(nombre.clone()))?;
        if t.dimensiones != dims.as_slice() {
            return Err(Error::Forma(format!(
                "{nombre} es {:?} y config.json dice {dims:?}",
                t.dimensiones
            )));
        }
        let dt = dtype_de(t.tipo).ok_or_else(|| Error::TipoNoSoportado {
            nombre: nombre.clone(),
            tipo: t.tipo,
        })?;
        if dtype.is_some_and(|d| d != dt) {
            return Err(Error::NoSoportado(format!(
                "{nombre} está en {dt:?} y el resto de su grupo no"
            )));
        }
        dtype = Some(dt);
        filas += dims[0];
        bytes.extend_from_slice(t.bytes);
    }
    let (Some(dtype), Some((_, dims))) = (dtype, partes.first()) else {
        return Err(Error::Forma("no hay nada que juntar".into()));
    };
    let mut forma = dims.clone();
    forma[0] = filas;
    let nombre = &partes[0].0;
    motor
        .desde_bytes(&forma, dtype, &bytes)
        .map_err(|origen| Error::Tensor {
            nombre: nombre.clone(),
            origen,
        })
}

/// Columnas `desde..hasta` de `t` ([n, columnas]) con forma `dims`. Con una sola fila la vista ya es contigua; si no, se copia.
fn columnas(
    motor: &mut Motor,
    t: &Tensor,
    desde: usize,
    hasta: usize,
    dims: &[usize],
) -> Result<Tensor, Error> {
    let v = t.recortar(1, desde, hasta)?;
    let v = if v.forma().es_contigua() {
        v
    } else {
        motor.contiguo(&v)?
    };
    Ok(v.redimensionar(dims)?)
}

/// Qué logits devolver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Logits {
    /// [tokens, vocab]: uno por posición (para comparar con la referencia).
    Todos,
    /// [1, vocab]: solo el de la última posición (lo que usa la generación). Ahorra la proyección al vocabulario del resto.
    Ultimo,
}

fn sin_logits() -> Error {
    Error::Forma("el pase no devolvió logits".into())
}

/// Tokens por pase en un prefill largo (ver [`Qwen2::adelante`]).
pub const BLOQUE_PREFILL: usize = 2048;

pub struct Decoder {
    config: Config,
    embed: Tensor,
    capas: Vec<Capa>,
    norma: Tensor,
    /// `lm_head`, salvo con embeddings atados.
    cabeza: Option<Lineal>,
    cos: Tensor,
    sen: Tensor,
    /// Las tablas de RoPE de las capas locales, si tienen otro θ (Gemma 3).
    rope_local: Option<(Tensor, Tensor)>,
    /// [1, hidden] con la escala del embedding (Gemma), ya redondeada al tipo de los pesos.
    escala_embedding: Option<Tensor>,
    /// Tipo de la KV cache de [`Decoder::nueva_cache`]: f16 por omisión (M9: la mitad de VRAM por token, como `transformers` en
    /// 16 bits), f32 para comparar exacto contra la referencia.
    tipo_cache: DType,
}

impl Decoder {
    /// Sube los pesos a la GPU, comprobando la forma de cada uno contra `config`.
    pub fn cargar(motor: &mut Motor, fuente: &impl Fuente, config: Config) -> Result<Self, Error> {
        let c = &config;
        let (h, d) = (c.hidden_size, c.dim_cabeza());
        let (hq, hkv) = (c.num_attention_heads * d, c.num_key_value_heads * d);
        let tensor = |motor: &mut Motor, nombre: &str, dims: &[usize]| -> Result<Tensor, Error> {
            let t = cargar_tensor(motor, fuente, nombre)?;
            if t.dims() != dims {
                return Err(Error::Forma(format!(
                    "{nombre} es {:?} y config.json dice {dims:?}",
                    t.dims()
                )));
            }
            Ok(t)
        };
        // Varias capas lineales de la misma entrada como una: (nombre base, salida) de cada una.
        let juntas = |motor: &mut Motor,
                      partes: &[(String, usize)],
                      entrada: usize,
                      sesgo: bool|
         -> Result<Lineal, Error> {
            // Si el modelo está cuantizado (`solh-ia cuantizar`), la capa trae `qweight` en vez de `weight`.
            let peso = if fuente.tensor(&format!("{}.qweight", partes[0].0)).is_some() {
                Peso::Q4(concatenar_q4(motor, fuente, partes, entrada)?)
            } else {
                let pesos: Vec<_> = partes
                    .iter()
                    .map(|(b, salida)| (format!("{b}.weight"), vec![*salida, entrada]))
                    .collect();
                Peso::Denso(concatenar(motor, fuente, &pesos)?)
            };
            let sesgo = if sesgo {
                let bias: Vec<_> = partes
                    .iter()
                    .map(|(b, salida)| (format!("{b}.bias"), vec![*salida]))
                    .collect();
                let b = concatenar(motor, fuente, &bias)?;
                Some(motor.convertir(&b, DType::F32)?)
            } else {
                None
            };
            Ok(Lineal { peso, sesgo })
        };
        // Las RMSNorm de Gemma multiplican por `1 + w`: el 1 se suma acá, en f32, y el kernel es el mismo.
        let norma = |motor: &mut Motor, nombre: &str, dims: &[usize]| -> Result<Tensor, Error> {
            if !c.norma_mas_uno {
                return tensor(motor, nombre, dims);
            }
            let t = fuente
                .tensor(nombre)
                .ok_or_else(|| Error::Falta(nombre.to_owned()))?;
            if t.dimensiones != dims {
                return Err(Error::Forma(format!(
                    "{nombre} es {:?} y config.json dice {dims:?}",
                    t.dimensiones
                )));
            }
            let dt = dtype_de(t.tipo).ok_or_else(|| Error::TipoNoSoportado {
                nombre: nombre.to_owned(),
                tipo: t.tipo,
            })?;
            let mas_uno: Vec<f32> =
                ia_tensor::dtype::decodificar(t.bytes, dims.iter().product(), dt)?
                    .into_iter()
                    .map(|w| 1.0 + w)
                    .collect();
            Ok(motor.desde_f32(dims, &mas_uno)?)
        };
        let i_ = c.intermediate_size;

        let embed = tensor(motor, "model.embed_tokens.weight", &[c.vocab_size, h])?;
        let mut capas = Vec::with_capacity(c.num_hidden_layers);
        for i in 0..c.num_hidden_layers {
            let p = format!("model.layers.{i}");
            capas.push(Capa {
                norma_atencion: norma(motor, &format!("{p}.input_layernorm.weight"), &[h])?,
                normas_qk: if c.norma_qk {
                    Some((
                        norma(motor, &format!("{p}.self_attn.q_norm.weight"), &[d])?,
                        norma(motor, &format!("{p}.self_attn.k_norm.weight"), &[d])?,
                    ))
                } else {
                    None
                },
                qkv: juntas(
                    motor,
                    &[
                        (format!("{p}.self_attn.q_proj"), hq),
                        (format!("{p}.self_attn.k_proj"), hkv),
                        (format!("{p}.self_attn.v_proj"), hkv),
                    ],
                    h,
                    c.sesgo_qkv,
                )?,
                o: juntas(motor, &[(format!("{p}.self_attn.o_proj"), h)], hq, false)?,
                norma_post_atencion: if c.normas_sandwich {
                    Some(norma(
                        motor,
                        &format!("{p}.post_attention_layernorm.weight"),
                        &[h],
                    )?)
                } else {
                    None
                },
                norma_mlp: if c.normas_sandwich {
                    norma(
                        motor,
                        &format!("{p}.pre_feedforward_layernorm.weight"),
                        &[h],
                    )?
                } else {
                    norma(motor, &format!("{p}.post_attention_layernorm.weight"), &[h])?
                },
                norma_post_mlp: if c.normas_sandwich {
                    Some(norma(
                        motor,
                        &format!("{p}.post_feedforward_layernorm.weight"),
                        &[h],
                    )?)
                } else {
                    None
                },
                local: c.capas_locales.get(i).copied().unwrap_or(false),
                compuerta_arriba: juntas(
                    motor,
                    &[
                        (format!("{p}.mlp.gate_proj"), i_),
                        (format!("{p}.mlp.up_proj"), i_),
                    ],
                    h,
                    false,
                )?,
                abajo: juntas(motor, &[(format!("{p}.mlp.down_proj"), h)], i_, false)?,
            });
        }
        let norma_final = norma(motor, "model.norm.weight", &[h])?;
        let cabeza = if c.tie_word_embeddings {
            None
        } else {
            Some(juntas(
                motor,
                &[("lm_head".to_owned(), c.vocab_size)],
                h,
                false,
            )?)
        };
        let (cos, sen) =
            motor.tablas_rope_frecuencias(c.max_position_embeddings, &c.frecuencias_rope())?;
        let rope_local = match c.frecuencias_rope_local() {
            Some(f) => Some(motor.tablas_rope_frecuencias(c.max_position_embeddings, &f)?),
            None => None,
        };
        // Como `transformers`: la escala (f32) se pasa al tipo de los pesos antes de multiplicar (√1152 = 33,94 es 34 en bf16).
        let escala_embedding = match c.escala_embedding {
            Some(e) => {
                let tipo = embed.dtype();
                let redondeada = ia_tensor::dtype::decodificar(
                    &ia_tensor::dtype::codificar(&[e as f32], tipo)?,
                    1,
                    tipo,
                )?[0];
                Some(motor.desde_f32(&[1, h], &vec![redondeada; h])?)
            }
            None => None,
        };
        Ok(Self {
            config,
            embed,
            capas,
            norma: norma_final,
            cabeza,
            cos,
            sen,
            rope_local,
            escala_embedding,
            tipo_cache: DType::F16,
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// El tipo de la KV cache que crea [`Decoder::nueva_cache`]: `DType::F16` (por omisión) o `DType::F32`.
    pub fn usar_cache(&mut self, tipo: DType) -> Result<(), Error> {
        if !matches!(tipo, DType::F16 | DType::F32) {
            return Err(Error::Forma(format!(
                "la KV cache va en f16 o f32, no en {tipo:?}"
            )));
        }
        self.tipo_cache = tipo;
        Ok(())
    }

    /// Una KV cache vacía para hasta `capacidad` posiciones, del tipo de [`Decoder::usar_cache`]. Ocupa
    /// `2 · capas · capacidad · cabezas_kv · d · bytes del tipo` de VRAM (12 KiB por posición en Qwen2.5-0.5B con f16).
    pub fn nueva_cache(&self, motor: &mut Motor, capacidad: usize) -> Result<KvCache, Error> {
        self.nueva_cache_de(motor, capacidad, self.tipo_cache)
    }

    fn nueva_cache_de(
        &self,
        motor: &mut Motor,
        capacidad: usize,
        tipo: DType,
    ) -> Result<KvCache, Error> {
        let c = &self.config;
        if capacidad == 0 || capacidad > c.max_position_embeddings {
            return Err(Error::Forma(format!(
                "capacidad {capacidad}: tiene que estar entre 1 y el contexto del modelo ({})",
                c.max_position_embeddings
            )));
        }
        let dims = [capacidad, c.num_key_value_heads, c.dim_cabeza()];
        let mut capas = Vec::with_capacity(self.capas.len());
        for _ in &self.capas {
            capas.push((motor.ceros(&dims, tipo)?, motor.ceros(&dims, tipo)?));
        }
        Ok(KvCache {
            capas,
            capacidad,
            largo: 0,
        })
    }

    /// Logits (f32) de la secuencia `ids`, que empieza en la posición 0, sin guardar nada.
    pub fn logits(&self, motor: &mut Motor, ids: &[u32], cuales: Logits) -> Result<Tensor, Error> {
        // en f32: es lo que se compara contra la referencia
        let mut cache = self.nueva_cache_de(motor, ids.len().max(1), DType::F32)?;
        self.adelante(motor, ids, &mut cache, cuales)
    }

    /// Procesa `ids` a continuación de lo que ya tiene `cache` (posiciones `cache.largo()..`), agrega sus claves y valores a la
    /// cache y devuelve los logits. Si falla, la cache queda como estaba.
    ///
    /// Con `Logits::Ultimo`, un prompt largo se procesa de a `BLOQUE_PREFILL` tokens: las activaciones de un pase crecen con los
    /// tokens (en el 1.5B, el MLP de 30 000 tokens ocupa 2 GiB) y no entraban en la VRAM aunque la KV cache sí.
    pub fn adelante(
        &self,
        motor: &mut Motor,
        ids: &[u32],
        cache: &mut KvCache,
        cuales: Logits,
    ) -> Result<Tensor, Error> {
        if cuales == Logits::Todos || ids.len() <= BLOQUE_PREFILL {
            return self
                .pase(motor, ids, cache, Some(cuales))?
                .ok_or_else(sin_logits);
        }
        let largo = cache.largo;
        let mut resto = ids;
        while resto.len() > BLOQUE_PREFILL {
            if let Err(e) = self.pase(motor, &resto[..BLOQUE_PREFILL], cache, None) {
                cache.largo = largo;
                return Err(e);
            }
            resto = &resto[BLOQUE_PREFILL..];
        }
        match self.pase(motor, resto, cache, Some(Logits::Ultimo)) {
            Ok(l) => l.ok_or_else(sin_logits),
            Err(e) => {
                cache.largo = largo;
                Err(e)
            }
        }
    }

    /// Un pase hacia adelante. Sin `cuales`, no proyecta al vocabulario (un bloque intermedio del prefill).
    fn pase(
        &self,
        motor: &mut Motor,
        ids: &[u32],
        cache: &mut KvCache,
        cuales: Option<Logits>,
    ) -> Result<Option<Tensor>, Error> {
        let c = &self.config;
        let n = ids.len();
        if n == 0 {
            return Err(Error::Forma("no hay tokens".into()));
        }
        if cache.capas.len() != self.capas.len() {
            return Err(Error::Forma("la cache es de otro modelo".into()));
        }
        let pos0 = cache.largo;
        let fin = pos0 + n;
        if fin > cache.capacidad {
            return Err(Error::Contexto {
                pedido: fin,
                capacidad: cache.capacidad,
            });
        }
        let posiciones: Vec<u32> = (pos0 as u32..fin as u32).collect();
        let posiciones = motor.desde_u32(&[n], &posiciones)?;
        let eps = c.rms_norm_eps as f32;
        let d = c.dim_cabeza();

        let mut x = motor.embedding_ids(&self.embed, ids)?;
        if let Some(e) = &self.escala_embedding {
            x = motor.multiplicar(&x, &e.expandir(&[n, c.hidden_size])?)?;
        }
        let escala = c.escala_atencion.map(|e| e as f32);
        for (capa, (ck, cv)) in self.capas.iter().zip(&cache.capas) {
            // Atención: las claves y valores nuevos van a la cache, y la atención mira todas las posiciones hasta `fin`.
            let xn = motor.rmsnorm(&x, &capa.norma_atencion, eps)?;
            let qkv = capa.qkv.aplicar(motor, &xn)?;
            let (hq, hkv) = (c.num_attention_heads * d, c.num_key_value_heads * d);
            let q = columnas(motor, &qkv, 0, hq, &[n, c.num_attention_heads, d])?;
            let k = columnas(motor, &qkv, hq, hq + hkv, &[n, c.num_key_value_heads, d])?;
            let v = columnas(
                motor,
                &qkv,
                hq + hkv,
                hq + 2 * hkv,
                &[n, c.num_key_value_heads, d],
            )?;
            let (q, k) = match &capa.normas_qk {
                Some((nq, nk)) => (motor.rmsnorm(&q, nq, eps)?, motor.rmsnorm(&k, nk, eps)?),
                None => (q, k),
            };
            let (cos, sen) = match (&self.rope_local, capa.local) {
                (Some((cl, sl)), true) => (cl, sl),
                _ => (&self.cos, &self.sen),
            };
            let q = motor.rope(&q, cos, sen, &posiciones)?;
            let k = motor.rope(&k, cos, sen, &posiciones)?;
            let (k, v) = if ck.dtype() == DType::F32 {
                (k, v)
            } else {
                (
                    motor.convertir(&k, ck.dtype())?,
                    motor.convertir(&v, ck.dtype())?,
                )
            };
            motor.copiar_en(&ck.recortar(0, pos0, fin)?, &k)?;
            motor.copiar_en(&cv.recortar(0, pos0, fin)?, &v)?;
            let (kk, vv) = (ck.recortar(0, 0, fin)?, cv.recortar(0, 0, fin)?);
            let ventana = if capa.local { c.ventana } else { None };
            let a = motor
                .atencion_con(&q, &kk, &vv, pos0, true, ventana, escala)?
                .redimensionar(&[n, hq])?;
            let a = capa.o.aplicar(motor, &a)?;
            let a = match &capa.norma_post_atencion {
                Some(w) => motor.rmsnorm(&a, w, eps)?,
                None => a,
            };
            x = motor.sumar(&x, &a)?;
            // MLP
            let xn = motor.rmsnorm(&x, &capa.norma_mlp, eps)?;
            let gu = capa.compuerta_arriba.aplicar(motor, &xn)?;
            let i_ = c.intermediate_size;
            let (compuerta, arriba) = (gu.recortar(1, 0, i_)?, gu.recortar(1, i_, 2 * i_)?);
            let m = match c.activacion {
                Activacion::Silu => motor.swiglu(&compuerta, &arriba)?,
                Activacion::GeluTanh => motor.geglu(&compuerta, &arriba)?,
            };
            let m = capa.abajo.aplicar(motor, &m)?;
            let m = match &capa.norma_post_mlp {
                Some(w) => motor.rmsnorm(&m, w, eps)?,
                None => m,
            };
            x = motor.sumar(&x, &m)?;
        }
        let Some(cuales) = cuales else {
            cache.largo = fin;
            return Ok(None);
        };
        if cuales == Logits::Ultimo {
            x = x.recortar(0, n - 1, n)?;
        }
        let x = motor.rmsnorm(&x, &self.norma, eps)?;
        let logits = match &self.cabeza {
            Some(l) => l.aplicar(motor, &x)?,
            None => motor.matmul(&x, &self.embed.transponer(0, 1)?)?,
        };
        // Recién acá, con todo calculado: si algo falló antes, `largo` no cambió y lo escrito más allá se ignora.
        cache.largo = fin;
        Ok(Some(logits))
    }
}

/// Claves y valores de cada capa ([capacidad, cabezas_kv, d], f32) de las posiciones ya procesadas. Es de una sola conversación:
/// cada trabajo tiene la suya.
pub struct KvCache {
    capas: Vec<(Tensor, Tensor)>,
    capacidad: usize,
    largo: usize,
}

impl KvCache {
    /// Posiciones ya procesadas.
    pub fn largo(&self) -> usize {
        self.largo
    }

    pub fn capacidad(&self) -> usize {
        self.capacidad
    }

    /// Descarta las posiciones desde `largo` en adelante (para regenerar una respuesta sin volver a procesar el prompt).
    pub fn recortar(&mut self, largo: usize) {
        self.largo = self.largo.min(largo);
    }
}
