//! M5: Qwen2 en la GPU contra la referencia en f64 del host (`referencia.rs`). Las de GPU están ignoradas por omisión:
//! `cargo test --release -p ia-modelo -- --ignored --test-threads=1 --nocapture`. Las del modelo real además lo necesitan bajado.
use std::time::Instant;

use ia_safetensors::{Modelo, Pesos};
use ia_tensor::dtype::{codificar, DType};
use ia_tensor::prng::Prng;
use ia_tensor::Motor;
use serde_json::{json, Value};

use crate::config::Config;
use crate::decoder::{Decoder, Logits};
use crate::{referencia, Error};

pub(crate) fn motor() -> Motor {
    Motor::abrir(&ia_vulkan::Opciones::default()).expect("no se pudo abrir el dispositivo")
}

pub(crate) fn config_chica(tie: bool) -> Value {
    json!({
        "architectures": ["Qwen2ForCausalLM"], "model_type": "qwen2", "hidden_act": "silu",
        "vocab_size": 64, "hidden_size": 32, "intermediate_size": 48, "num_hidden_layers": 2,
        "num_attention_heads": 4, "num_key_value_heads": 2, "rms_norm_eps": 1e-6, "rope_theta": 10000.0,
        "max_position_embeddings": 64, "tie_word_embeddings": tie, "use_sliding_window": false, "sliding_window": 64
    })
}

/// Un archivo Safetensors en memoria con pesos al azar para `config`.
pub(crate) fn pesos_al_azar(c: &Config, dtype: DType, semilla: u64) -> Vec<u8> {
    let mut azar = Prng::nuevo(semilla);
    let (h, d) = (c.hidden_size, c.dim_cabeza());
    let (hq, hkv, i) = (
        c.num_attention_heads * d,
        c.num_key_value_heads * d,
        c.intermediate_size,
    );
    let mut tensores: Vec<(String, Vec<usize>, f32, f32)> = vec![(
        "model.embed_tokens.weight".into(),
        vec![c.vocab_size, h],
        -1.0,
        1.0,
    )];
    for l in 0..c.num_hidden_layers {
        let p = |s: &str| format!("model.layers.{l}.{s}");
        tensores.extend([
            (p("input_layernorm.weight"), vec![h], 0.8, 1.2),
            (p("self_attn.q_proj.weight"), vec![hq, h], -0.3, 0.3),
            (p("self_attn.k_proj.weight"), vec![hkv, h], -0.3, 0.3),
            (p("self_attn.v_proj.weight"), vec![hkv, h], -0.3, 0.3),
        ]);
        if c.norma_qk {
            tensores.extend([
                (p("self_attn.q_norm.weight"), vec![d], 0.8, 1.2),
                (p("self_attn.k_norm.weight"), vec![d], 0.8, 1.2),
            ]);
        }
        // Solo las arquitecturas con bias en Q, K y V (Qwen2) los tienen.
        if c.sesgo_qkv {
            tensores.extend([
                (p("self_attn.q_proj.bias"), vec![hq], -0.2, 0.2),
                (p("self_attn.k_proj.bias"), vec![hkv], -0.2, 0.2),
                (p("self_attn.v_proj.bias"), vec![hkv], -0.2, 0.2),
            ]);
        }
        tensores.extend([
            (p("self_attn.o_proj.weight"), vec![h, hq], -0.3, 0.3),
            (p("post_attention_layernorm.weight"), vec![h], 0.8, 1.2),
        ]);
        if c.normas_sandwich {
            tensores.extend([
                (p("pre_feedforward_layernorm.weight"), vec![h], -0.2, 0.2),
                (p("post_feedforward_layernorm.weight"), vec![h], -0.2, 0.2),
            ]);
        }
        tensores.extend([
            (p("mlp.gate_proj.weight"), vec![i, h], -0.3, 0.3),
            (p("mlp.up_proj.weight"), vec![i, h], -0.3, 0.3),
            (p("mlp.down_proj.weight"), vec![h, i], -0.3, 0.3),
        ]);
    }
    tensores.push(("model.norm.weight".into(), vec![h], 0.8, 1.2));
    if !c.tie_word_embeddings {
        tensores.push(("lm_head.weight".into(), vec![c.vocab_size, h], -0.3, 0.3));
    }
    let nombre_tipo = match dtype {
        DType::F32 => "F32",
        DType::F16 => "F16",
        DType::BF16 => "BF16",
        DType::U32 => unreachable!(),
    };
    let mut encabezado = serde_json::Map::new();
    let mut datos = Vec::new();
    for (nombre, dims, a, b) in tensores {
        let valores = azar.vector(dims.iter().product(), a, b);
        let bytes = codificar(&valores, dtype).unwrap();
        encabezado.insert(
            nombre,
            json!({"dtype": nombre_tipo, "shape": dims, "data_offsets": [datos.len(), datos.len() + bytes.len()]}),
        );
        datos.extend(bytes);
    }
    let mut json = Value::Object(encabezado).to_string().into_bytes();
    while !json.len().is_multiple_of(8) {
        json.push(b' ');
    }
    let mut archivo = (json.len() as u64).to_le_bytes().to_vec();
    archivo.extend(json);
    archivo.extend(datos);
    archivo
}

/// |gpu − cpu| ≤ tol · max|cpu| en cada logit, y el mismo argmax en cada posición cuando la diferencia entre los dos primeros
/// supera el error permitido. Devuelve el peor error relativo.
pub(crate) fn comparar(gpu: &[f32], cpu: &[f64], vocab: usize, tol: f64) -> f64 {
    assert_eq!(gpu.len(), cpu.len());
    let escala = cpu.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let limite = tol * escala;
    let mut peor = 0.0f64;
    for (k, (&g, &c)) in gpu.iter().zip(cpu).enumerate() {
        assert!(g.is_finite(), "logit {k} no es finito: {g}");
        let e = (f64::from(g) - c).abs();
        assert!(
            e <= limite,
            "logit {k} (posición {}): gpu {g}, cpu {c}, error {e} > {limite}",
            k / vocab
        );
        peor = peor.max(e / escala);
    }
    for (pos, (g, c)) in gpu.chunks(vocab).zip(cpu.chunks(vocab)).enumerate() {
        let mut orden: Vec<usize> = (0..vocab).collect();
        orden.sort_by(|&a, &b| c[b].total_cmp(&c[a]));
        let maximo = |v: &[f32]| {
            (0..vocab)
                .max_by(|&a, &b| v[a].total_cmp(&v[b]).then(b.cmp(&a)))
                .unwrap()
        };
        if c[orden[0]] - c[orden[1]] > 2.0 * limite {
            assert_eq!(maximo(g), orden[0], "argmax en la posición {pos}");
        }
    }
    peor
}

#[test]
fn config_del_modelo_real_y_rechazos() {
    let c = Config::desde_json(&config_chica(true).to_string()).unwrap();
    assert_eq!(c.dim_cabeza(), 8);
    let cambios: &[(&str, Value, bool)] = &[
        ("use_sliding_window", json!(true), true),
        ("rope_scaling", json!({"type": "yarn", "factor": 4.0}), true),
        ("architectures", json!(["LlamaForCausalLM"]), true),
        ("hidden_act", json!("gelu"), true),
        ("num_key_value_heads", json!(3), false),
        ("hidden_size", json!(30), false),
        ("vocab_size", json!(0), false),
    ];
    for (campo, valor, no_soportado) in cambios {
        let mut j = config_chica(true);
        j[*campo] = valor.clone();
        match Config::desde_json(&j.to_string()) {
            Err(Error::NoSoportado(_)) if *no_soportado => {}
            Err(Error::Config(_)) if !no_soportado => {}
            otro => panic!("{campo}: {otro:?}"),
        }
    }
}

#[test]
#[ignore = "requiere Vulkan (por omisión, la RTX 3070)"]
fn qwen2_chico_coincide_con_la_referencia() {
    let mut motor = motor();
    for (tie, dtype) in [(true, DType::BF16), (false, DType::F32), (true, DType::F16)] {
        let c = Config::desde_json(&config_chica(tie).to_string()).unwrap();
        let archivo = pesos_al_azar(&c, dtype, 7 + tie as u64);
        let pesos = Pesos::leer(&archivo).unwrap();
        let modelo = Decoder::cargar(&mut motor, &pesos, c.clone()).unwrap();
        let ids: Vec<u32> = (0..23).map(|k| (k * 37 + 5) % 64).collect();

        let todos = modelo.logits(&mut motor, &ids, Logits::Todos).unwrap();
        assert_eq!(todos.dims(), [ids.len(), 64]);
        let gpu = motor.a_f32(&todos).unwrap();
        let cpu = referencia::logits(&c, &pesos, &ids);
        let peor = comparar(&gpu, &cpu, 64, 1e-5);

        let ultimo = modelo.logits(&mut motor, &ids, Logits::Ultimo).unwrap();
        assert_eq!(ultimo.dims(), [1, 64]);
        // Con una sola fila, la cabeza va por la GEMV (M8): otro orden de suma, no los mismos bits.
        let esperado = &gpu[gpu.len() - 64..];
        let escala = esperado.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        for (a, b) in motor.a_f32(&ultimo).unwrap().iter().zip(esperado) {
            assert!(
                (a - b).abs() <= 1e-6 * escala,
                "el último coincide con Todos: {a} y {b}"
            );
        }
        println!("tie={tie} {dtype:?}: peor error relativo {peor:.2e}");
    }
}

#[test]
#[ignore = "requiere Vulkan (por omisión, la RTX 3070)"]
fn errores_de_carga_y_de_entrada() {
    let mut motor = motor();
    let c = Config::desde_json(&config_chica(true).to_string()).unwrap();
    let archivo = pesos_al_azar(&c, DType::BF16, 1);
    let pesos = Pesos::leer(&archivo).unwrap();

    let mut j = config_chica(true);
    j["intermediate_size"] = json!(40);
    let otra = Config::desde_json(&j.to_string()).unwrap();
    assert!(matches!(
        Decoder::cargar(&mut motor, &pesos, otra),
        Err(Error::Forma(_))
    ));
    let sin_cabeza = Config::desde_json(&config_chica(false).to_string()).unwrap();
    assert!(
        matches!(Decoder::cargar(&mut motor, &pesos, sin_cabeza), Err(Error::Falta(n)) if n == "lm_head.weight")
    );

    let modelo = Decoder::cargar(&mut motor, &pesos, c).unwrap();
    assert!(matches!(
        modelo.logits(&mut motor, &[], Logits::Ultimo),
        Err(Error::Forma(_))
    ));
    assert!(
        modelo.logits(&mut motor, &[64], Logits::Ultimo).is_err(),
        "id fuera del vocabulario"
    );
    let largo: Vec<u32> = vec![1; 65];
    assert!(matches!(
        modelo.logits(&mut motor, &largo, Logits::Ultimo),
        Err(Error::Forma(_))
    ));
}

pub(crate) fn real() -> (Config, Modelo, ia_tokenizador::Tokenizador) {
    let carpeta = crate::pruebas_qwen::carpeta();
    let c =
        Config::leer(&carpeta.join("config.json")).expect("config.json (¿está bajado el modelo?)");
    let modelo = Modelo::abrir(&carpeta).unwrap();
    let tok = ia_tokenizador::Tokenizador::abrir(&carpeta.join("tokenizer.json")).unwrap();
    (c, modelo, tok)
}

#[test]
#[ignore = "requiere Qwen2.5-Coder-0.5B-Instruct bajado y la RTX 3070"]
fn qwen2_real_coincide_con_la_referencia_en_cpu() {
    let (c, archivos, tok) = real();
    let mut motor = motor();
    let t0 = Instant::now();
    let modelo = Decoder::cargar(&mut motor, &archivos, c.clone()).unwrap();
    println!("carga: {:?}", t0.elapsed());
    let ids = tok.codificar(
        "def suma(a, b):\n    return",
        ia_tokenizador::Especiales::Ignorar,
    );
    let t1 = Instant::now();
    let todos = modelo.logits(&mut motor, &ids, Logits::Todos).unwrap();
    let gpu = motor.a_f32(&todos).unwrap();
    let t_gpu = t1.elapsed();
    let t2 = Instant::now();
    let cpu = referencia::logits(&c, &archivos, &ids);
    let peor = comparar(&gpu, &cpu, c.vocab_size, 1e-4);
    println!(
        "{} tokens: GPU {t_gpu:?}, CPU en f64 {:?}; peor error relativo {peor:.2e}",
        ids.len(),
        t2.elapsed()
    );
}

#[test]
#[ignore = "requiere Qwen2.5-Coder-0.5B-Instruct bajado y la RTX 3070"]
fn qwen2_real_genera_texto_en_greedy() {
    use ia_tokenizador::chat::{Mensaje, Rol};
    let (c, archivos, tok) = real();
    let mut motor = motor();
    let modelo = Decoder::cargar(&mut motor, &archivos, c).unwrap();
    let pedido = [Mensaje::nuevo(
        Rol::Usuario,
        "Write a Python function named add that returns the sum of two numbers. Only the code.",
    )];
    let mut ids = tok.codificar_chat(&pedido, &[], true);
    let fin = tok.id("<|im_end|>").unwrap();
    let inicio = ids.len();
    let t0 = Instant::now();
    for _ in 0..24 {
        let l = modelo.logits(&mut motor, &ids, Logits::Ultimo).unwrap();
        let maximo = motor.argmax(&l).unwrap();
        let siguiente = motor.a_u32(&maximo).unwrap()[0];
        if siguiente == fin {
            break;
        }
        ids.push(siguiente);
    }
    let texto = tok.decodificar(&ids[inicio..], true).unwrap();
    println!(
        "{} tokens en {:?} (sin KV cache):\n{texto}",
        ids.len() - inicio,
        t0.elapsed()
    );
    assert!(texto.contains("def add("), "{texto}");
}
