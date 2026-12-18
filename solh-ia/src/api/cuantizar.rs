//! Cuantizar a 4 bits un modelo bajado (M9): `POST /api/ia/modelos/cuantizar {"repo", "revision"}`, o al final de una descarga
//! pedida con `"cuantizar": true`. Es un trabajo con avance (`cuantizando`, tensor por tensor), como las descargas.
use std::path::Path;
use std::sync::Arc;

use ia_descargas::modelos;
use serde_json::json;
use solh_complemento::bloquear;
use solh_complemento::http::{Peticion, Respuesta};

use super::{error, ok, repo_y_revision, App};
use crate::trabajos::Trabajo;

pub(super) fn cuantizar(p: &Peticion, app: &Arc<App>) -> Option<Respuesta> {
    let (repo, revision) = match repo_y_revision(p) {
        Ok(x) => x,
        Err(r) => return r,
    };
    let Some(m) = modelos::listar(&app.modelos)
        .into_iter()
        .find(|m| m.repo == repo && m.revision == revision && m.registro.is_some())
    else {
        return error(404, "Ese modelo no está descargado entero.");
    };
    let clave = format!("{repo}@{revision}");
    let trabajo = {
        let mut c = bloquear(&app.cuantizaciones);
        if let Some(id) = c.get(&clave) {
            return ok(json!({"trabajo": id, "ya_estaba": true}));
        }
        let t = app.trabajos.nuevo("cuantizacion");
        c.insert(clave.clone(), t.id.clone());
        t
    };
    let (app2, t) = (app.clone(), trabajo.clone());
    std::thread::spawn(move || {
        let r = en_trabajo(&m.carpeta, &t);
        bloquear(&app2.cuantizaciones).remove(&clave);
        match r {
            Ok(()) => t.terminar(json!({"tipo": "fin"})),
            Err(e) => t.terminar(json!({"tipo": "error", "mensaje": e})),
        }
    });
    ok(json!({"trabajo": trabajo.id}))
}

/// Cuantiza `carpeta` y emite el avance en `t` (sin terminarlo).
pub(super) fn en_trabajo(carpeta: &Path, t: &Trabajo) -> Result<(), String> {
    log::info!("IA LH: se cuantiza {} a 4 bits.", carpeta.display());
    let mut avance = |hechos: usize, total: usize| {
        t.emitir(json!({"tipo": "cuantizando", "hechos": hechos, "total": total}));
    };
    crate::cuantizar::cuantizar_modelo(carpeta, crate::cuantizar::GRUPO, &mut avance).map(|_| ())
}
