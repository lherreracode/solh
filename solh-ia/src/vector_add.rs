//! `solh-ia vector-add`: la prueba de humo de cómputo (M0), hecha con la base Vulkan del motor (`ia-vulkan`).
use std::ffi::OsString;
use std::time::{Duration, Instant};

use ash::vk;
use ia_vulkan::{Contexto, Eleccion, Kernel, Opciones, Uso};
use serde_json::{json, Value};

const ELEMENTOS: usize = 64;
const PLAZO: Duration = Duration::from_secs(60);

pub fn argumentos_indice(argumentos: &[OsString]) -> Result<Option<usize>, String> {
    let uso = "Uso: solh-ia vector-add [--indice N]";
    match argumentos {
        [] => Ok(None),
        [indice] => {
            let texto = indice.to_str().ok_or(uso)?;
            let valor = texto.strip_prefix("--indice=").unwrap_or(texto);
            valor.parse().map(Some).map_err(|_| uso.to_owned())
        }
        [bandera, indice] if bandera.to_str() == Some("--indice") => {
            let texto = indice.to_str().ok_or(uso)?;
            texto.parse().map(Some).map_err(|_| uso.to_owned())
        }
        _ => Err(uso.to_owned()),
    }
}

fn kernel(s: &ia_shaders::Shader) -> Kernel {
    Kernel {
        nombre: s.nombre,
        spirv: s.spirv,
        entrada: s.entrada,
        buffers: s.buffers,
        push_constants: s.push_constants,
    }
}

fn bytes_de(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

fn ms(desde: Instant) -> f64 {
    desde.elapsed().as_secs_f64() * 1000.0
}

/// Sin `indice`, la RTX 3070 (o la que elija `SOLH_IA_GPU`); con `indice`, el dispositivo Vulkan N, para probar otros.
pub fn ejecutar(indice: Option<usize>) -> Result<Value, String> {
    let mut opciones = Opciones::default();
    if let Some(i) = indice {
        opciones.eleccion = Eleccion::Indice(i);
    }
    let mut ctx = Contexto::abrir(&opciones).map_err(|e| e.to_string())?;
    let a: Vec<f32> = (0..ELEMENTOS).map(|i| i as f32).collect();
    let b: Vec<f32> = (0..ELEMENTOS).map(|i| (i * 2) as f32).collect();
    let esperado: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x + y).collect();
    let bytes = (ELEMENTOS * 4) as u64;
    let mut buffer = || {
        ctx.crear_buffer(bytes, Uso::Dispositivo)
            .map_err(|e| e.to_string())
    };
    let (ba, bb, salida) = (buffer()?, buffer()?, buffer()?);

    let t0 = Instant::now();
    ctx.subir(ba, 0, &bytes_de(&a)).map_err(|e| e.to_string())?;
    ctx.subir(bb, 0, &bytes_de(&b)).map_err(|e| e.to_string())?;
    let copia_entrada = ms(t0);

    let t1 = Instant::now();
    let vector_add = kernel(&ia_shaders::VECTOR_ADD);
    let mut lote = ctx.lote().map_err(|e| e.to_string())?;
    lote.despachar(
        &vector_add,
        &[ba, bb, salida],
        &[],
        [
            (ELEMENTOS as u32).div_ceil(ia_shaders::VECTOR_ADD.grupo_x),
            1,
            1,
        ],
    )
    .map_err(|e| e.to_string())?;
    let t = lote.enviar().map_err(|e| e.to_string())?;
    ctx.esperar(t, PLAZO).map_err(|e| e.to_string())?;
    let computo = ms(t1);

    let t2 = Instant::now();
    let leido = ctx.bajar(salida, 0, bytes).map_err(|e| e.to_string())?;
    let lectura = ms(t2);
    let obtenido: Vec<f32> = leido
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    let correcto = obtenido.len() == esperado.len()
        && esperado
            .iter()
            .zip(&obtenido)
            .all(|(e, o)| (o - e).abs() <= 1e-5 * e.abs() + 1e-6);

    let i = ctx.info();
    Ok(json!({
        "dispositivo": {
            "nombre": i.nombre,
            "vendor_id": format!("{:#06x}", i.vendor_id),
            "device_id": format!("{:#06x}", i.device_id),
            "pci": i.pci,
            "rtx_3070": i.rtx_3070,
            "controlador": i.controlador,
            "api": format!("{}.{}.{}", vk::api_version_major(i.api), vk::api_version_minor(i.api), vk::api_version_patch(i.api)),
            "shader_float16": i.shader_float16,
            "cooperative_matrix": i.cooperative_matrix,
        },
        "elementos": ELEMENTOS,
        "correcto": correcto,
        "esperado": esperado,
        "obtenido": obtenido,
        "tiempos_ms": { "copia_entrada": copia_entrada, "computo": computo, "lectura": lectura }
    }))
}

