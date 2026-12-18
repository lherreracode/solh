//! El decoder (todas las arquitecturas de `Config`) en el host, en f64, con las operaciones de `ia_tensor::referencia`: la «verdad» contra la que se comparan los logits de la
//! GPU. Es lento (matmul ingenuo) y solo sirve para pruebas.
use ia_tensor::referencia as r;

use crate::cargar::{dtype_de, Fuente};
use crate::config::{Activacion, Config};

fn leer(fuente: &impl Fuente, nombre: &str) -> Vec<f64> {
    let t = fuente
        .tensor(nombre)
        .unwrap_or_else(|| panic!("falta {nombre}"));
    let n = t.dimensiones.iter().product();
    ia_tensor::dtype::decodificar(t.bytes, n, dtype_de(t.tipo).unwrap())
        .unwrap()
        .into_iter()
        .map(f64::from)
        .collect()
}

/// `x · Wᵀ (+ b)` con x: [n, entrada] y W: [salida, entrada].
fn lineal(x: &[f64], n: usize, w: &[f64], salida: usize, b: Option<&[f64]>) -> Vec<f64> {
    let entrada = x.len() / n;
    let (mut y, _) = r::matmul(x, w, 1, n, entrada, salida, true, false);
    if let Some(b) = b {
        for fila in y.chunks_mut(salida) {
            for (v, s) in fila.iter_mut().zip(b) {
                *v += s;
            }
        }
    }
    y
}

fn sumar(a: &mut [f64], b: &[f64]) {
    for (x, y) in a.iter_mut().zip(b) {
        *x += y;
    }
}

/// Logits [n, vocab] de `ids`, empezando en la posición 0.
pub fn logits(c: &Config, fuente: &impl Fuente, ids: &[u32]) -> Vec<f64> {
    let (n, h, d) = (ids.len(), c.hidden_size, c.dim_cabeza());
    let (hq, hkv) = (c.num_attention_heads, c.num_key_value_heads);
    let eps = c.rms_norm_eps;
    let (cos, sen) = r::tablas_rope_frecuencias(n, &c.frecuencias_rope());
    let local = c
        .frecuencias_rope_local()
        .map(|f| r::tablas_rope_frecuencias(n, &f));
    let sesgo = |p: &dyn Fn(&str) -> Vec<f64>, s: &str| c.sesgo_qkv.then(|| p(s));
    // Las normas de Gemma multiplican por 1 + w.
    let peso_norma = |w: Vec<f64>| -> Vec<f64> {
        if c.norma_mas_uno {
            w.into_iter().map(|x| 1.0 + x).collect()
        } else {
            w
        }
    };
    let posiciones: Vec<u32> = (0..n as u32).collect();

    let embed = leer(fuente, "model.embed_tokens.weight");
    let mut x: Vec<f64> = ids
        .iter()
        .flat_map(|&i| embed[i as usize * h..(i as usize + 1) * h].to_vec())
        .collect();
    if let Some(e) = c.escala_embedding {
        // redondeada al tipo de los pesos, como en el decoder y en `transformers`
        let t = fuente.tensor("model.embed_tokens.weight").unwrap();
        let tipo = dtype_de(t.tipo).unwrap();
        let e = ia_tensor::dtype::decodificar(
            &ia_tensor::dtype::codificar(&[e as f32], tipo).unwrap(),
            1,
            tipo,
        )
        .unwrap()[0];
        x.iter_mut().for_each(|v| *v *= f64::from(e));
    }
    for capa in 0..c.num_hidden_layers {
        let p = |s: &str| leer(fuente, &format!("model.layers.{capa}.{s}"));
        let es_local = c.capas_locales.get(capa).copied().unwrap_or(false);
        let xn = r::rmsnorm(&x, h, &peso_norma(p("input_layernorm.weight")), eps);
        let q = lineal(
            &xn,
            n,
            &p("self_attn.q_proj.weight"),
            hq * d,
            sesgo(&p, "self_attn.q_proj.bias").as_deref(),
        );
        let k = lineal(
            &xn,
            n,
            &p("self_attn.k_proj.weight"),
            hkv * d,
            sesgo(&p, "self_attn.k_proj.bias").as_deref(),
        );
        let v = lineal(
            &xn,
            n,
            &p("self_attn.v_proj.weight"),
            hkv * d,
            sesgo(&p, "self_attn.v_proj.bias").as_deref(),
        );
        let (q, k) = if c.norma_qk {
            (
                r::rmsnorm(&q, d, &peso_norma(p("self_attn.q_norm.weight")), eps),
                r::rmsnorm(&k, d, &peso_norma(p("self_attn.k_norm.weight")), eps),
            )
        } else {
            (q, k)
        };
        let (cs, sn) = match (&local, es_local) {
            (Some((cl, sl)), true) => (cl, sl),
            _ => (&cos, &sen),
        };
        let q = r::rope(&q, hq, d, cs, sn, &posiciones);
        let k = r::rope(&k, hkv, d, cs, sn, &posiciones);
        let ventana = if es_local { c.ventana } else { None };
        let (a, _) = r::atencion_con(
            &q,
            &k,
            &v,
            [n, n, hq, hkv, d, 0],
            true,
            ventana,
            c.escala_atencion,
        );
        let a = lineal(&a, n, &p("self_attn.o_proj.weight"), h, None);
        let a = if c.normas_sandwich {
            r::rmsnorm(
                &a,
                h,
                &peso_norma(p("post_attention_layernorm.weight")),
                eps,
            )
        } else {
            a
        };
        sumar(&mut x, &a);

        let nombre_norma_mlp = if c.normas_sandwich {
            "pre_feedforward_layernorm.weight"
        } else {
            "post_attention_layernorm.weight"
        };
        let xn = r::rmsnorm(&x, h, &peso_norma(p(nombre_norma_mlp)), eps);
        let g = lineal(
            &xn,
            n,
            &p("mlp.gate_proj.weight"),
            c.intermediate_size,
            None,
        );
        let u = lineal(&xn, n, &p("mlp.up_proj.weight"), c.intermediate_size, None);
        let act = match c.activacion {
            Activacion::Silu => r::silu,
            Activacion::GeluTanh => r::gelu_tanh,
        };
        let m: Vec<f64> = g.iter().zip(&u).map(|(&g, &u)| act(g) * u).collect();
        let m = lineal(&m, n, &p("mlp.down_proj.weight"), h, None);
        let m = if c.normas_sandwich {
            r::rmsnorm(
                &m,
                h,
                &peso_norma(p("post_feedforward_layernorm.weight")),
                eps,
            )
        } else {
            m
        };
        sumar(&mut x, &m);
    }
    let x = r::rmsnorm(&x, h, &peso_norma(leer(fuente, "model.norm.weight")), eps);
    let cabeza = if c.tie_word_embeddings {
        embed
    } else {
        leer(fuente, "lm_head.weight")
    };
    lineal(&x, n, &cabeza, c.vocab_size, None)
}
