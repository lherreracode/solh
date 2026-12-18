//! `solh-ia convertir ORIGEN.pth DESTINO.safetensors`: pasa pesos de PyTorch (`.pth`, `.pt`) a Safetensors, sin ejecutar nada del
//! archivo (`crates/ia-pth`). Sirve para Kokoro y sus voces, que solo se publican en `.pth` (`docs/audio.md`).
use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub const USO: &str = "Uso: solh-ia convertir ORIGEN.pth DESTINO.safetensors";

pub fn ejecutar(args: &[OsString]) -> Result<PathBuf, String> {
    let [origen, destino] = args else {
        return Err(USO.into());
    };
    let destino = PathBuf::from(destino);
    let r =
        ia_pth::convertir::a_safetensors(Path::new(origen), &destino).map_err(|e| e.to_string())?;
    eprintln!("{} tensores, {:.1} MB", r.convertidos, r.bytes as f64 / 1e6);
    if !r.omitidos.is_empty() {
        eprintln!(
            "Omitidos {} tensores enteros (contadores o índices, no pesos): {}",
            r.omitidos.len(),
            r.omitidos.join(", ")
        );
    }
    Ok(destino)
}

/// Lo que queda por hacer después de bajar un modelo del catálogo: Kokoro viene en `.pth` y se pasa a Safetensors (`ia-pth`, que no
/// ejecuta nada del archivo). Los demás modelos no necesitan nada. Se puede repetir: lo ya convertido no se vuelve a hacer.
pub fn tras_descargar(repo: &str, carpeta: &Path, avisar: &mut dyn FnMut()) -> Result<(), String> {
    let es_kokoro = ia_descargas::catalogo::SUGERIDOS
        .iter()
        .any(|s| s.repo == repo && s.tarea == "texto_a_voz");
    if !es_kokoro {
        return Ok(());
    }
    avisar();
    let r = ia_pth::convertir::kokoro(carpeta).map_err(|e| e.to_string())?;
    log::info!(
        "IA LH: {repo} convertido a Safetensors ({} voces nuevas, {} ya estaban).",
        r.voces_convertidas,
        r.voces_que_ya_estaban
    );
    Ok(())
}

