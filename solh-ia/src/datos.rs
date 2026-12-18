//! Los datos de entrenamiento (P6, `docs/entrenamiento.md`), desde la documentación oficial bajada en `docsentre/`:
//!
//! - `solh-ia datos extraer [--docs DIR]`: los ejemplos de código del manual de PHP y de MDN → `datos/ejemplos.jsonl`.
//! - `solh-ia datos generar --modelo DIR [--docs DIR] [--limite N] [--lenguaje L] [--crudo]`: el modelo arma una tarea del agente
//!   por ejemplo; las que pasan los chequeos → `datos/tareas.jsonl`.
//! - `solh-ia datos formatear [--docs DIR]`: las tareas → conversaciones del agente en `datos/{entrenamiento,validacion,prueba}.jsonl`.
pub(crate) mod correr;
pub(crate) mod extraer;
pub(crate) mod formato;
pub(crate) mod generar;

const USO: &str = "uso: solh-ia datos extraer|generar|formatear [opciones]   (ver src/datos.rs)";

fn docs_de(args: &[std::ffi::OsString]) -> Result<std::path::PathBuf, String> {
    match args {
        [] => Ok("docsentre".into()),
        [o, d] if o == "--docs" => Ok(d.into()),
        _ => Err(USO.into()),
    }
}

pub fn ejecutar(args: &[std::ffi::OsString]) -> Result<String, String> {
    let (sub, resto) = args.split_first().ok_or(USO)?;
    match sub.to_str() {
        Some("extraer") => extraer::ejecutar(&docs_de(resto)?),
        Some("generar") => generar::ejecutar(&generar::argumentos(resto)?),
        Some("formatear") => formato::ejecutar(&docs_de(resto)?),
        _ => Err(USO.into()),
    }
}
