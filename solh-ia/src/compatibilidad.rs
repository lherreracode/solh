//! Si IA LH puede usar un modelo de Hugging Face, antes de bajar los pesos: que el motor corra su arquitectura y que entre en la
//! GPU (`config.json`, [`ia_modelo::requisitos`]), que el tokenizador reproduzca su `tokenizer.json` y que su plantilla de chat
//! compile (`tokenizer_config.json`). Lo usan la app, la descarga y `solh-ia examinar`, así los tres dicen lo mismo.
//!
//! El tokenizador se mira recién si la arquitectura se puede: son unos MB más (17 en Llama 3), que la descarga después no vuelve a
//! pedir.
use ia_descargas::{catalogo, Error, Examen, Perfil};
use ia_modelo::{Requisitos, Tarea};
use ia_tokenizador::chat::Plantilla;
use ia_tokenizador::Tokenizador;

/// `tokenizer.json` más grande que esto no se examina.
const MAX_TOKENIZADOR: u64 = 64 << 20;
const MAX_CONFIG_TOKENIZADOR: u64 = 8 << 20;

/// Qué archivos se aceptan de `repo`: lo que dice el catálogo; un repositorio que no está se trata como un modelo de texto.
pub fn perfil_de(repo: &str) -> Perfil {
    catalogo::SUGERIDOS
        .iter()
        .find(|s| s.repo == repo)
        .map_or(Perfil::Texto, |s| s.perfil())
}

/// Examina `repo` en `referencia`. Un error es de red o de Hugging Face; que el modelo no se pueda usar va en `motivo`. Los modelos
/// de voz (Whisper, Kokoro) se examinan con su perfil y no tienen tokenizador ni plantilla de chat que mirar.
pub fn examinar(hub: &str, repo: &str, referencia: &str) -> Result<(Examen, Requisitos), Error> {
    let perfil = perfil_de(repo);
    let mut examen = ia_descargas::examinar_perfil(hub, repo, referencia, &perfil)?;
    let mut requisitos = ia_modelo::requisitos::analizar(&examen.config);
    if perfil == Perfil::Texto {
        match requisitos.tarea {
            // Un Whisper fuera del catálogo: se vuelve a examinar con su perfil para bajar también su preprocesador.
            Tarea::VozATexto if requisitos.motor_pendiente => {
                examen = ia_descargas::examinar_perfil(hub, repo, referencia, &Perfil::Whisper)?;
            }
            // Kokoro necesita elegir voces: eso se hace desde el catálogo.
            Tarea::TextoAVoz => {
                requisitos.motor_pendiente = false;
                requisitos.motivo =
                    Some("los modelos de texto a voz se bajan desde el catálogo, donde se eligen sus voces".into());
            }
            _ => {}
        }
    }
    if requisitos.tarea == Tarea::Texto && requisitos.motivo.is_none() {
        requisitos.motivo = motivo_tokenizador(&mut examen, hub)?;
    }
    Ok((examen, requisitos))
}

fn motivo_tokenizador(e: &mut Examen, hub: &str) -> Result<Option<String>, Error> {
    let texto = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let tokenizador = texto(e.leer(hub, "tokenizer.json", MAX_TOKENIZADOR)?);
    if let Err(error) = Tokenizador::desde_json(&tokenizador) {
        return Ok(Some(format!(
            "su tokenizador no es uno de los que IA LH reproduce (byte-level de Qwen, Llama 3 o DeepSeek, o SentencePiece): {}",
            corto(&error.to_string())
        )));
    }
    if !e.archivos.iter().any(|a| a.ruta == "tokenizer_config.json") {
        return Ok(Some(
            "no trae tokenizer_config.json, donde está su plantilla de chat".into(),
        ));
    }
    let config = texto(e.leer(hub, "tokenizer_config.json", MAX_CONFIG_TOKENIZADOR)?);
    Ok(Plantilla::desde_config(&config)
        .err()
        .map(|error| format!("su plantilla de chat no se puede usar: {error}")))
}

/// Un mensaje para la app: el detalle (a veces un JSON entero) hasta 160 caracteres.
fn corto(s: &str) -> String {
    match s.char_indices().nth(160) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_owned(),
    }
}
