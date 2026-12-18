//! Lo que pide un modelo antes de bajarlo o cargarlo (`ia_modelo::requisitos`), para la app: `GET /api/ia/modelos/examinar` y el
//! campo `requisitos` de la lista de modelos.
use ia_descargas::{catalogo, hub, modelos};
use serde_json::{json, Value};
use solh_complemento::http::{Peticion, Respuesta};

use super::{error, ok, App};

/// Lo que pide un modelo, para la app: si el motor lo corre y cuánta VRAM ocupa (los pesos, la KV cache por token, el trabajo y el
/// margen); la app lo compara con la VRAM de la GPU.
pub(super) fn requisitos_json(r: &ia_modelo::Requisitos, pesos: u64) -> Value {
    json!({
        "arquitectura": r.arquitectura,
        "tarea": r.tarea.id(),
        "soportado": r.soportado(),
        // un modelo de voz válido que el motor todavía no corre: se puede bajar
        "motor_pendiente": r.motor_pendiente,
        "motivo": r.motivo,
        "capas": r.capas,
        "bytes_pesos": pesos,
        "kv_por_token": r.kv_por_token,
        "trabajo": r.trabajo,
        "margen": ia_modelo::requisitos::MARGEN,
        "contexto_max": r.contexto_max,
        "contexto_minimo": ia_modelo::requisitos::CONTEXTO_MINIMO,
        // lo que pesaría cuantizado a 4 bits (M9), para decir si entra así
        "bytes_q4": r.bytes_q4,
    })
}

/// `GET /api/ia/modelos/examinar?repo=…&revision=…`: antes de bajar, la revisión, los archivos y lo que pide el modelo según su
/// `config.json` (lo único que se baja). Tarda lo que tarde Hugging Face en contestar tres pedidos chicos.
pub(super) fn examinar(p: &Peticion, app: &App) -> Option<Respuesta> {
    let Some(repo) = p.param("repo").map(str::trim).filter(|r| !r.is_empty()) else {
        return error(400, "Falta «repo».");
    };
    if !hub::repo_valido(repo) {
        return error(400, "El repositorio tiene que ser «organización/nombre».");
    }
    let revision = p
        .param("revision")
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .unwrap_or("main");
    match crate::compatibilidad::examinar(&app.hub, repo, revision) {
        Ok((e, req)) => {
            let instalado = modelos::listar(&app.modelos)
                .into_iter()
                .any(|m| m.repo == e.repo && m.revision == e.revision && m.registro.is_some());
            ok(json!({
                "repo": e.repo,
                "revision": e.revision,
                "archivos": e.archivos.len(),
                "bytes": e.archivos.iter().map(|a| a.tamano).sum::<u64>(),
                "instalado": instalado,
                "requisitos": requisitos_json(&req, e.bytes_pesos()),
            }))
        }
        Err(e @ ia_descargas::Error::Validacion(_)) => error(400, e.to_string()),
        Err(e) => error(502, e.to_string()),
    }
}

/// Los sugeridos, cada uno con sus requisitos (de su `config.json` guardado en el catálogo), igual que los modelos bajados.
pub(super) fn catalogo() -> Value {
    Value::Array(
        catalogo::SUGERIDOS
            .iter()
            .map(|s| {
                let mut v = json!(s);
                v["requisitos"] =
                    requisitos_json(&ia_modelo::requisitos::analizar(s.config), s.bytes);
                v
            })
            .collect(),
    )
}
