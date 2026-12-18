use super::*;

// ---------------------------------------------------------------- docx
/// Formato de párrafo para la pantalla: solo lo que está definido (a = alineación, i/d = sangría izquierda/derecha, p = primera línea,
/// b/s = espacio antes/después, l = interlineado [valor, exacto], x = propiedades de texto del estilo). Longitudes en puntos.
pub(super) fn formato_json(f: &solh_oficina::html::PP) -> Value {
    let mut o = serde_json::Map::new();
    if let Some(a) = &f.jc {
        o.insert("a".into(), json!(a));
    }
    for (k, v) in [
        ("i", f.izq),
        ("d", f.der),
        ("p", f.primera),
        ("b", f.antes),
        ("s", f.despues),
    ] {
        if let Some(v) = v {
            o.insert(k.into(), json!(v));
        }
    }
    if let Some((v, exacta)) = f.linea {
        o.insert("l".into(), json!([v, exacta]));
    }
    let x: Vec<Value> = f
        .texto
        .iter()
        .filter(|(k, _)| {
            matches!(
                k.as_str(),
                "font-size"
                    | "font-weight"
                    | "font-style"
                    | "color"
                    | "font-family"
                    | "text-decoration"
            )
        })
        .map(|(k, v)| json!([k, v]))
        .collect();
    if !x.is_empty() {
        o.insert("x".into(), Value::Array(x));
    }
    Value::Object(o)
}

/// El documento tal como lo ve la interfaz: párrafos con formato, listas y tablas.
pub(super) fn json_documento(d: &Documento, version: &str, macros: bool, externos: usize) -> Value {
    let niveles = d.niveles();
    let mut parrafos: Vec<Value> = d.parrafos_ricos().into_iter().map(|p| json!({
        "s": p.simple, "t": p.titulo, "n": p.unible,
        "l": p.lista.as_ref().map(|l| json!({ "nivel": l.nivel, "tipo": if l.tipo == TipoLista::Vineta { "vineta" } else { "numerada" }, "etiqueta": l.etiqueta, "num": l.num })),
        "f": formato_json(&p.formato),
        "im": p.imagenes.iter().map(|i| json!({ "parte": i.parte, "w": i.ancho, "h": i.alto, "alt": i.texto_alt,
            "flotante": i.flotante, "detras": i.detras, "envoltura": i.envoltura.nombre(), "x": i.x, "y": i.y })).collect::<Vec<_>>(),
        "tb": p.tabla.iter().map(|c| json!([c.tabla, c.fila, c.col, c.inicio, c.ancho, c.vmerge, c.sombreado])).collect::<Vec<_>>(),
        "c": p.corridas.iter().map(|c| json!({ "x": c.texto, "b": c.b, "i": c.i, "u": c.u, "p": c.props })).collect::<Vec<_>>(),
    })).collect();
    let truncado = parrafos.len() > MAX_PARRAFOS;
    parrafos.truncate(MAX_PARRAFOS);
    json!({ "tipo": "documento", "version": version, "parrafos": parrafos, "niveles": niveles,
        "listas": d.numeraciones().into_iter().map(|(n, v)| json!({ "num": n, "niveles": v.into_iter().map(|(f, t, i)| json!({ "formato": f, "texto": t, "inicio": i })).collect::<Vec<_>>() })).collect::<Vec<_>>(),
        "tablas": d.tablas().into_iter().map(|t| json!({
            "id": t.id, "rejilla": t.rejilla, "filas": t.filas, "combinada": t.combinada,
            "bordes": t.bordes.iter().map(|b| b.as_ref().map(|(sz, c)| json!([sz, c])).unwrap_or(Value::Null)).collect::<Vec<_>>(),
            "sombreado": t.sombreado,
        })).collect::<Vec<_>>(),
        "cab": { "h": InfoCab::leer(&d.paquete, false).map(|c| json!({ "t": c.texto, "a": c.alineacion, "pag": c.pagina })).unwrap_or(Value::Null),
                 "p": InfoCab::leer(&d.paquete, true).map(|c| json!({ "t": c.texto, "a": c.alineacion, "pag": c.pagina })).unwrap_or(Value::Null) },
        "truncado": truncado, "macros": macros, "externos": externos })
}

pub(super) enum Edicion {
    Plano(usize, String),
    Op(Op),
}

pub(super) fn corridas(v: &Value) -> R<Vec<Corrida>> {
    v.as_array()
        .ok_or("Edición no válida.")?
        .iter()
        .map(|c| {
            Ok(Corrida {
                texto: c["x"].as_str().ok_or("Edición no válida.")?.to_string(),
                b: c["b"].as_bool().unwrap_or(false),
                i: c["i"].as_bool().unwrap_or(false),
                u: c["u"].as_bool().unwrap_or(false),
                props: match &c["p"] {
                    Value::Null => Vec::new(),
                    Value::Array(a) => a
                        .iter()
                        .map(|x| x.as_str().map(String::from).ok_or("Edición no válida."))
                        .collect::<Result<_, _>>()?,
                    _ => return Err("Edición no válida.".into()),
                },
            })
        })
        .collect()
}

/// Campo de formato: ausente = no tocar; `null` = quitar el valor directo; número = escribirlo.
pub(super) fn opt_num(v: &Value, k: &str, min: f64, max: f64) -> R<Option<Option<f64>>> {
    match v.get(k) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(Value::Number(n)) => {
            let x = n.as_f64().ok_or("Edición no válida.")?;
            if !x.is_finite() || x < min || x > max {
                return Err("Valor de formato fuera de rango.".into());
            }
            Ok(Some(Some(x)))
        }
        _ => Err("Edición no válida.".into()),
    }
}

/// Convierte el `f` de la edición en cambios de formato directo. Todo se valida aquí, dentro del ayudante.
pub(super) fn formato_edicion(v: &Value) -> R<Formato> {
    if !v.is_object() {
        return Err("Edición no válida.".into());
    }
    let jc = match v.get("a") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::String(s)) => {
            let s = match s.as_str() {
                "left" | "start" => "left",
                "right" | "end" => "right",
                "center" => "center",
                "both" | "distribute" | "justify" => "both",
                _ => return Err("Alineación no válida.".into()),
            };
            Some(Some(s.to_string()))
        }
        _ => return Err("Edición no válida.".into()),
    };
    let linea = match v.get("l") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(Value::Array(a)) if a.len() == 2 => {
            let n = a[0].as_f64().ok_or("Edición no válida.")?;
            if !n.is_finite() || n < 1.0 || n > 5000.0 {
                return Err("Interlineado fuera de rango.".into());
            }
            Some(Some((n, a[1].as_bool().ok_or("Edición no válida.")?)))
        }
        _ => return Err("Edición no válida.".into()),
    };
    Ok(Formato {
        jc,
        izq: opt_num(v, "i", -1000.0, 1000.0)?,
        der: opt_num(v, "d", -1000.0, 1000.0)?,
        primera: opt_num(v, "p", -1000.0, 1000.0)?,
        antes: opt_num(v, "b", 0.0, 2000.0)?,
        despues: opt_num(v, "s", 0.0, 2000.0)?,
        linea,
    })
}

/// El archivo se lee aquí, dentro del ayudante con memoria limitada, y solo si de verdad es una imagen (lo comprueba el motor).
pub(super) fn imagen_nueva_edicion(e: &Value) -> R<ImagenNueva> {
    let ruta = crate::archivos::normalizar(e["ruta"].as_str().ok_or("Edición no válida.")?)
        .map_err(|e| e.mensaje().to_string())?;
    let meta = std::fs::metadata(&ruta).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("Elige un archivo de imagen.".into());
    }
    if meta.len() as usize > MAX_IMAGEN {
        return Err("La imagen es demasiado grande (máximo 20 MiB).".into());
    }
    let mut bytes = Vec::new();
    File::open(&ruta)
        .and_then(|f| f.take(MAX_IMAGEN as u64 + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("No se pudo leer la imagen: {e}"))?;
    Ok(ImagenNueva { bytes })
}

/// Entero con rango, para posiciones y tamaños de imagen.
pub(super) fn entero(v: &Value, k: &str, min: i64, max: i64) -> R<i32> {
    let n = v[k].as_i64().ok_or("Edición no válida.")?;
    if !(min..=max).contains(&n) {
        return Err("Valor fuera de rango.".into());
    }
    Ok(n as i32)
}

pub(super) fn anclaje_edicion(v: &Value) -> R<Anclaje> {
    if !v.is_object() {
        return Err("Edición no válida.".into());
    }
    Ok(Anclaje {
        detras: v["detras"].as_bool().unwrap_or(false),
        envoltura: Envoltura::de_nombre(v["envoltura"].as_str().unwrap_or("cuadrada"))
            .ok_or("Envoltura no válida.")?,
        x: entero(v, "x", -20_000, 20_000)?,
        y: entero(v, "y", -20_000, 20_000)?,
    })
}

/// Cambio parcial de imagen: un campo ausente significa «no tocar».
pub(super) fn cambio_imagen_edicion(v: &Value) -> R<CambioImagen> {
    if !v.is_object() {
        return Err("Edición no válida.".into());
    }
    let natural = |k: &str| -> R<Option<u32>> {
        match v.get(k) {
            None => Ok(None),
            Some(x) => Ok(Some(entero(&json!({ "x": x }), "x", 1, 20_000)? as u32)),
        }
    };
    let bandera = |k: &str| -> R<Option<bool>> {
        match v.get(k) {
            None => Ok(None),
            Some(Value::Bool(b)) => Ok(Some(*b)),
            _ => Err("Edición no válida.".into()),
        }
    };
    let desplazamiento = |k: &str| -> R<Option<i32>> {
        match v.get(k) {
            None => Ok(None),
            Some(_) => Ok(Some(entero(v, k, -20_000, 20_000)?)),
        }
    };
    Ok(CambioImagen {
        ancho: natural("w")?,
        alto: natural("h")?,
        flotante: bandera("flotante")?,
        detras: bandera("detras")?,
        envoltura: match v.get("envoltura") {
            None => None,
            Some(Value::String(s)) => Some(Envoltura::de_nombre(s).ok_or("Envoltura no válida.")?),
            _ => return Err("Edición no válida.".into()),
        },
        x: desplazamiento("x")?,
        y: desplazamiento("y")?,
    })
}

/// Color de borde o sombreado: ausente es error, `null` quita el valor directo, cadena lo pone.
pub(super) fn color_opcional(e: &Value) -> R<Option<String>> {
    match e.get("color") {
        Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        _ => Err("Edición no válida.".into()),
    }
}

/// `{"op":"plano","i":N,"texto":"…"}` · `{"op":"texto","i":N,"c":[…]}` · `{"op":"dividir","i":N,"a":[…],"b":[…]}` · `{"op":"unir","i":N,"c":[…]}`.
pub(super) fn edicion(e: &Value) -> R<Edicion> {
    let i = e["i"].as_u64().ok_or("Edición no válida.")? as usize;
    Ok(match e["op"].as_str() {
        Some("plano") => Edicion::Plano(
            i,
            e["texto"].as_str().ok_or("Edición no válida.")?.to_string(),
        ),
        Some("texto") => Edicion::Op(Op::Texto {
            i,
            corridas: corridas(&e["c"])?,
        }),
        Some("dividir") => Edicion::Op(Op::Dividir {
            i,
            a: corridas(&e["a"])?,
            b: corridas(&e["b"])?,
        }),
        Some("estilo") => Edicion::Op(Op::Estilo {
            i,
            nivel: match &e["nivel"] {
                Value::Null => None,
                v => Some(v.as_u64().filter(|n| *n <= 9).ok_or("Edición no válida.")? as u8),
            },
        }),
        Some("formato") => Edicion::Op(Op::Formato {
            i,
            formato: formato_edicion(&e["f"])?,
        }),
        Some("lista") => Edicion::Op(Op::Lista {
            i,
            lista: match e.get("tipo") {
                Some(Value::Null) => None, // quitar la lista: `tipo` explícitamente nulo
                Some(Value::String(t)) => {
                    let tipo = match t.as_str() {
                        "vineta" => TipoLista::Vineta,
                        "numerada" => TipoLista::Numerada,
                        _ => return Err("Edición no válida.".into()),
                    };
                    Some((
                        tipo,
                        e["nivel"]
                            .as_u64()
                            .filter(|n| *n <= 8)
                            .ok_or("Edición no válida.")? as u8,
                    ))
                }
                _ => return Err("Edición no válida.".into()),
            },
        }),
        Some("tabla_fila") => Edicion::Op(Op::Tabla(OpTabla::FilaNueva {
            i,
            despues: e["despues"].as_bool().ok_or("Edición no válida.")?,
        })),
        Some("tabla_fila_eliminar") => Edicion::Op(Op::Tabla(OpTabla::FilaEliminar { i })),
        Some("tabla_col") => Edicion::Op(Op::Tabla(OpTabla::ColNueva {
            i,
            despues: e["despues"].as_bool().ok_or("Edición no válida.")?,
        })),
        Some("tabla_col_eliminar") => Edicion::Op(Op::Tabla(OpTabla::ColEliminar { i })),
        Some("tabla_insertar") => Edicion::Op(Op::Tabla(OpTabla::Insertar {
            i,
            filas: e["filas"]
                .as_u64()
                .ok_or("Edición no válida.")?
                .min(u32::MAX as u64) as u32,
            cols: e["cols"]
                .as_u64()
                .ok_or("Edición no válida.")?
                .min(u32::MAX as u64) as u32,
        })),
        Some("tabla_eliminar") => Edicion::Op(Op::Tabla(OpTabla::Eliminar { i })),
        Some("tabla_bordes") => Edicion::Op(Op::Tabla(OpTabla::Bordes {
            i,
            color: color_opcional(e)?,
            ancho: e["ancho"].as_u64().unwrap_or(4).min(u32::MAX as u64) as u32,
        })),
        Some("tabla_sombreado") => Edicion::Op(Op::Tabla(OpTabla::Sombreado {
            i,
            color: color_opcional(e)?,
        })),
        Some("tabla_combinar") => Edicion::Op(Op::Tabla(OpTabla::Combinar {
            i,
            vertical: e["vertical"].as_bool().ok_or("Edición no válida.")?,
        })),
        Some("tabla_separar") => Edicion::Op(Op::Tabla(OpTabla::Separar { i })),
        Some("imagen") => Edicion::Op(Op::Imagen {
            i,
            imagen: imagen_nueva_edicion(e)?,
        }),
        Some("imagen_flotante") => Edicion::Op(Op::ImagenFlotante {
            i,
            imagen: imagen_nueva_edicion(e)?,
            anclaje: anclaje_edicion(&e["ancla"])?,
        }),
        Some("imagen_cambiar") => Edicion::Op(Op::ImagenCambiar {
            i,
            k: e["k"].as_u64().ok_or("Edición no válida.")? as usize,
            cambio: cambio_imagen_edicion(e)?,
        }),
        Some("imagen_eliminar") => Edicion::Op(Op::ImagenEliminar {
            i,
            k: e["k"].as_u64().ok_or("Edición no válida.")? as usize,
        }),
        Some("cabecera") | Some("pie") => {
            let texto = match e.get("texto") {
                Some(Value::String(s)) => Some(s.clone()),
                Some(Value::Null) => None,
                _ => return Err("Edición no válida.".into()),
            };
            Edicion::Op(Op::Cabecera {
                pie: e["op"] == "pie",
                texto,
                pagina: e["pagina"].as_bool().unwrap_or(false),
            })
        }
        Some("unir") => Edicion::Op(Op::Unir {
            i,
            corridas: corridas(&e["c"])?,
        }),
        _ => return Err("Edición no válida.".into()),
    })
}

pub(super) fn aplicar_ediciones(d: &mut Documento, ediciones: &Value) -> R<()> {
    for e in ediciones
        .as_array()
        .ok_or("Las ediciones no son una lista.")?
    {
        match edicion(e)? {
            Edicion::Plano(i, t) => d.editar_parrafo(i, &t),
            Edicion::Op(op) => d.aplicar(&op),
        }?;
    }
    Ok(())
}

/// El documento que resultaría de aplicar las ediciones, sin guardar nada (para las operaciones que cambian la estructura).
/// Falla con el código de conflicto si el archivo cambió desde que se abrió.
pub fn vista_docx(ruta: &Path, version: &str, ediciones: &Value) -> Result<Value, (i32, String)> {
    let falla = |m: String| (1, m);
    let p = abrir_paquete(ruta).map_err(falla)?;
    let (macros, externos) = (p.tiene_macros(), p.recursos_externos().len());
    let actual = guardado::version(ruta).map_err(falla)?;
    if actual != version {
        return Err((
            SALIDA_CONFLICTO,
            "El archivo cambió desde que lo abriste. Guarda una copia o vuelve a abrirlo.".into(),
        ));
    }
    let existentes: std::collections::HashSet<String> =
        p.partes.iter().map(|x| x.nombre.clone()).collect();
    let mut d = Documento::abrir(p).map_err(falla)?;
    aplicar_ediciones(&mut d, ediciones).map_err(falla)?;
    let mut v = json_documento(&d, &actual, macros, externos);
    // Las imágenes insertadas y aún sin guardar no están en el archivo: la interfaz las muestra desde el archivo de origen. Las partes
    // nuevas de medios se crean en el orden de las operaciones `imagen` e `imagen_flotante`, así que se emparejan una a una.
    let nuevas = d
        .paquete
        .partes
        .iter()
        .map(|x| x.nombre.as_str())
        .filter(|n| n.starts_with("word/media/solh") && !existentes.contains(*n));
    let origenes = ediciones
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["op"] == "imagen" || e["op"] == "imagen_flotante")
        .filter_map(|e| e["ruta"].as_str())
        .filter_map(|r| crate::archivos::normalizar(r).ok());
    v["origenes"] = Value::Object(
        nuevas
            .zip(origenes)
            .map(|(n, r)| (n.to_string(), Value::String(r.display().to_string())))
            .collect(),
    );
    Ok(v)
}

/// El documento (con las ediciones pendientes) como HTML con CSS de página, para imprimirlo a PDF.
pub fn html_docx(ruta: &Path, version: &str, ediciones: &Value) -> Result<String, (i32, String)> {
    let falla = |m: String| (1, m);
    let p = abrir_paquete(ruta).map_err(falla)?;
    if guardado::version(ruta).map_err(falla)? != version {
        return Err((
            SALIDA_CONFLICTO,
            "El archivo cambió desde que lo abriste. Guarda una copia o vuelve a abrirlo.".into(),
        ));
    }
    let mut d = Documento::abrir(p).map_err(falla)?;
    aplicar_ediciones(&mut d, ediciones).map_err(falla)?;
    d.a_html(true).map_err(falla)
}

/// Aplica ediciones, en orden, a un DOCX. Con `destino` guarda una copia nueva (nunca pisa nada); sin él reemplaza el original de
/// forma atómica, pero solo si no cambió desde que se abrió (`version`).
pub fn guardar_docx(
    ruta: &Path,
    destino: Option<&Path>,
    version: Option<&str>,
    ediciones: &Value,
) -> Result<Value, (i32, String)> {
    let falla = |m: String| (1, m);
    let mut d = Documento::abrir(abrir_paquete(ruta).map_err(falla)?).map_err(falla)?;
    aplicar_ediciones(&mut d, ediciones).map_err(falla)?;
    escribir_resultado(ruta, destino, version, &d.a_bytes().map_err(falla)?)
}
