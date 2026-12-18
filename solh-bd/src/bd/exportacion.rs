use super::*;
use std::collections::HashSet;

pub fn exportar(cuerpo: &[u8], est: &Estado) -> Resultado {
    let v: Value = serde_json::from_slice(cuerpo)
        .map_err(|_| Error::Http(400, "La petición no es válida.".to_string()))?;
    let con_claves = v
        .get("incluir_claves")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let lista = cargar(est)?;
    if lista.is_empty() {
        return Err(Error::Http(400, "No hay conexiones para exportar.".into()));
    }
    let items: Vec<Value> = lista
        .iter()
        .map(|c| {
            let mut j = c.a_publico_sin_clave();
            if con_claves {
                if let Some(k) = c.clave.clone().or_else(|| clave_en_memoria(&c.id, est)) {
                    j["clave"] = json!(k);
                }
            }
            j
        })
        .collect();
    let plano = serde_json::to_vec(&json!({ "conexiones": items }))
        .map_err(|e| Error::Http(500, e.to_string()))?;
    let archivo = crate::bd_export::construir(
        &plano,
        v.get("clave").and_then(|x| x.as_str()).unwrap_or(""),
    )
    .map_err(|e| Error::Http(400, e))?;
    Ok(json!({ "archivo": archivo, "cantidad": items.len() }))
}

pub fn importar(cuerpo: &[u8], est: &Estado) -> Resultado {
    let v: Value = serde_json::from_slice(cuerpo)
        .map_err(|_| Error::Http(400, "La petición no es válida.".to_string()))?;
    let plano = crate::bd_export::abrir(
        v.get("archivo")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .as_bytes(),
        v.get("clave").and_then(|x| x.as_str()).unwrap_or(""),
    )
    .map_err(|e| Error::Http(400, e))?;
    let contenido: Value = serde_json::from_slice(&plano)
        .map_err(|_| Error::Http(400, "El contenido del archivo no es válido.".to_string()))?;
    let items = contenido
        .get("conexiones")
        .and_then(|c| c.as_array())
        .ok_or(Error::Http(
            400,
            "El archivo no trae conexiones.".to_string(),
        ))?;
    let mut nombres: HashSet<String> = cargar(est)?.into_iter().map(|c| c.nombre).collect();
    let (mut importadas, mut omitidas) = (0, 0);
    for it in items {
        let mut it = it.clone();
        it["id"] = json!("");
        let mut nombre = texto(&it, "nombre").to_string();
        let base = nombre.clone();
        let mut n = 1;
        while nombres.contains(&nombre) {
            n += 1;
            nombre = format!("{} ({})", base, n);
        }
        it["nombre"] = json!(nombre);
        match guardar_conexion(it.to_string().as_bytes(), est) {
            Ok(_) => {
                importadas += 1;
                nombres.insert(nombre);
            }
            Err(_) => omitidas += 1,
        }
    }
    Ok(json!({ "importadas": importadas, "omitidas": omitidas }))
}

// ---------------------------------------------------------------- Divisor de sentencias
