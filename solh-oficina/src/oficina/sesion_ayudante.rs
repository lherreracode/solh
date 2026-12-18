use super::*;

// ---------------------------------------------------------------- sesión del ayudante
/// `oficina abrir RUTA` | `oficina guardar RUTA DESTINO|- VERSION|-` | `oficina csv-leer RUTA` | `oficina csv-exportar RUTA DESTINO|- VERSION|-`
/// (las ediciones y la configuración de CSV, en JSON por la entrada estándar).
/// Tamaño máximo de una petición de sesión (una línea de JSON).
pub(super) const MAX_PETICION: u64 = 32 * 1024 * 1024;

/// Atiende una petición de la sesión: `{"op":"vista","ediciones":[…]}`, `{"op":"filtro","entrada":{…}}` o `{"op":"filas","h":N,"desde":F,"hasta":F}`.
pub(super) fn atender_sesion(
    s: &mut SesionHoja,
    ruta: &Path,
    version: &str,
    p: &Value,
) -> Result<Value, (i32, String)> {
    let falla = |m: String| (1, m);
    verificar_version(ruta, version)?;
    match p["op"].as_str() {
        Some("vista") => {
            s.poner_ediciones(&p["ediciones"]).map_err(falla)?;
            let graficos = graficos_json(
                &s.graficos,
                &Value::Array(s.aplicadas.clone()),
                &s.calc.libro,
            )
            .map_err(falla)?;
            Ok(
                json!({ "cambios": diferencias_en(&s.base, &s.calc.libro, &s.tocadas).map_err(falla)?, "hojas": tamanos_de(&s.calc.libro), "graficos": graficos, "condicionales": condicionales_de(s) }),
            )
        }
        Some("filtro") => {
            s.poner_ediciones(&p["entrada"]["ediciones"])
                .map_err(falla)?;
            filtro_con(&s.calc, &p["entrada"])
        }
        Some("html") => {
            s.poner_ediciones(&p["ediciones"]).map_err(falla)?;
            html_de_hojas(s, &p["opciones"])
                .map(|h| json!({ "html": h }))
                .map_err(falla)
        }
        Some("filas") => {
            let n = |k: &str| {
                p[k].as_u64()
                    .filter(|v| *v <= u32::MAX as u64)
                    .ok_or_else(|| (1, format!("Tramo no válido: «{k}».")))
            };
            filas_de(
                &s.base,
                n("h")? as usize,
                n("desde")? as u32,
                n("hasta")? as u32,
            )
            .map_err(falla)
        }
        _ => Err((2, "Operación de sesión inválida.".into())),
    }
}

/// Pone o quita (`None`) el ancho de una columna en una lista ordenada de tramos `(desde, hasta, px)`, partiendo el tramo que la contenía.
pub(super) fn poner_ancho_px(tramos: &mut Vec<(u32, u32, u32)>, c: u32, px: Option<u32>) {
    let mut nuevos = Vec::new();
    for &(a, b, w) in tramos.iter() {
        if c < a || c > b {
            nuevos.push((a, b, w));
            continue;
        }
        if a < c {
            nuevos.push((a, c - 1, w));
        }
        if c < b {
            nuevos.push((c + 1, b, w));
        }
    }
    if let Some(w) = px {
        nuevos.push((c, c, w));
    }
    nuevos.sort();
    *tramos = nuevos;
}

/// El HTML imprimible de la hoja activa (o de todas) tal como está en pantalla: con las ediciones de formato, relleno, ancho y paneles que todavía
/// no se guardaron. `opciones`: `{h, hojas:"activa"|"todas", horizontal, ajustar_ancho, cuadricula, encabezados, rango:[f0,c0,f1,c1]|null}`.
pub(super) fn html_de_hojas(s: &SesionHoja, opciones: &Value) -> R<String> {
    use solh_oficina::imprimir_hoja::{a_html, HojaImprimible, Opciones};
    let n = s.calc.libro.hojas.len();
    let activa = opciones["h"]
        .as_u64()
        .filter(|h| (*h as usize) < n)
        .ok_or("La hoja que se quiere imprimir no existe.")? as usize;
    let todas = match opciones["hojas"].as_str() {
        Some("todas") => true,
        Some("activa") | None => false,
        _ => return Err("Opción «hojas» no válida.".into()),
    };
    let booleano = |k: &str, defecto: bool| match &opciones[k] {
        Value::Null => Ok(defecto),
        Value::Bool(b) => Ok(*b),
        _ => Err(format!("Opción «{k}» no válida.")),
    };
    let rango = match &opciones["rango"] {
        Value::Null => None,
        Value::Array(v) if v.len() == 4 => {
            let g = |i: usize, tope: u64| {
                v[i].as_u64()
                    .filter(|x| *x < tope)
                    .ok_or("Opción «rango» no válida.".to_string())
            };
            Some((
                g(0, 1_048_576)? as u32,
                g(1, 16_384)? as u32,
                g(2, 1_048_576)? as u32,
                g(3, 16_384)? as u32,
            ))
        }
        _ => return Err("Opción «rango» no válida.".into()),
    };
    let op = Opciones {
        horizontal: booleano("horizontal", false)?,
        ajustar_ancho: booleano("ajustar_ancho", true)?,
        cuadricula: booleano("cuadricula", true)?,
        encabezados: booleano("encabezados", false)?,
        rango,
    };
    // lo del archivo (reglas, anchos y paneles) más las ediciones de vista pendientes, en orden
    let mut reglas = s.reglas.clone();
    let mut anchos: Vec<Vec<(u32, u32, u32)>> = s
        .vistas
        .iter()
        .map(|v| {
            v.anchos
                .iter()
                .map(|(a, b, ch)| (*a, *b, (ch * 7.0 + 5.0).round() as u32))
                .collect()
        })
        .collect();
    let mut fijas: Vec<u32> = s.vistas.iter().map(|v| v.congelar_filas).collect();
    for e in ediciones_hoja(&Value::Array(s.aplicadas.clone()), n)? {
        match e {
            EdicionHoja::Formato { h, rango, formato } => reglas[h].push((rango, formato)),
            EdicionHoja::Relleno { h, rango, color } => reglas[h].push((
                rango,
                format!("relleno:{}", color.unwrap_or_else(|| "ninguno".into())),
            )),
            EdicionHoja::Ancho { h, c, ancho } => poner_ancho_px(
                &mut anchos[h],
                c,
                ancho.map(|w| (w * 7.0 + 5.0).round() as u32),
            ),
            EdicionHoja::Congelar { h, filas, .. } => fijas[h] = filas,
            _ => {}
        }
    }
    let indices: Vec<usize> = if todas {
        (0..n).collect()
    } else {
        vec![activa]
    };
    // Los gráficos de cada hoja (los del archivo más los agregados en pantalla y no guardados), con sus datos ya calculados.
    let graficos = graficos_json(
        &s.graficos,
        &Value::Array(s.aplicadas.clone()),
        &s.calc.libro,
    )?;
    let de_la_hoja = |i: usize| -> Vec<String> {
        graficos
            .iter()
            .filter(|g| g["h"] == i)
            .map(|g| g.to_string())
            .collect()
    };
    let hojas: Vec<HojaImprimible> = indices
        .iter()
        .map(|&i| HojaImprimible {
            hoja: &s.calc.libro.hojas[i],
            reglas: reglas[i].clone(),
            anchos: anchos[i].clone(),
            filas_fijas: fijas[i],
            graficos: de_la_hoja(i),
            formato: s.formatos[i].clone(),
            condicional: s.condicionales[i].evaluar(
                &s.calc,
                i,
                s.calc.libro.hojas[i].dimensiones(),
            ),
        })
        .collect();
    a_html(&hojas, s.fecha1904, &op)
}

/// Una línea de JSON por petición y una por respuesta (`{"ok":true,"v":…}` o `{"ok":false,"c":código,"m":"mensaje"}`), hasta que se cierra la entrada.
pub(super) fn bucle_sesion(
    s: &mut Result<SesionHoja, String>,
    ruta: &Path,
    version: &str,
    mut entrada: impl BufRead,
    mut salida: impl Write,
) -> i32 {
    let mut linea = String::new();
    loop {
        linea.clear();
        match (&mut entrada).take(MAX_PETICION).read_line(&mut linea) {
            Ok(0) => return 0,
            Ok(_) => {}
            Err(_) => return 1,
        }
        let r = match (serde_json::from_str::<Value>(&linea), &mut *s) {
            (Ok(p), Ok(sesion)) => atender_sesion(sesion, ruta, version, &p),
            (Ok(_), Err(m)) => Err((1, m.clone())),
            (Err(_), _) => Err((1, "Petición no válida.".to_string())),
        };
        let v = match r {
            Ok(v) => json!({ "ok": true, "v": v }),
            Err((c, m)) => json!({ "ok": false, "c": c, "m": m }),
        };
        if writeln!(salida, "{v}")
            .and_then(|_| salida.flush())
            .is_err()
        {
            return 0;
        }
    }
}

/// Ayudante persistente de un libro: lo lee una vez y atiende peticiones hasta que `solhd` cierra la entrada (o lo mata por inactividad).
pub(super) fn sesion_hoja(ruta: &Path, version: &str) -> i32 {
    let mut s = SesionHoja::nueva(ruta);
    bucle_sesion(
        &mut s,
        ruta,
        version,
        std::io::stdin().lock(),
        std::io::stdout().lock(),
    )
}

pub fn ayudante(args: &[String]) -> i32 {
    let salir = |m: &str, c: i32| -> i32 {
        eprintln!("{m}");
        c
    };
    match args {
        [a, ruta] if a == "abrir" => match abrir_json(Path::new(ruta)) {
            Ok(v) => {
                println!("{v}");
                0
            }
            Err(m) => salir(&m, 1),
        },
        [a, ruta, destino, version] if a == "guardar" => {
            let mut entrada = String::new();
            if std::io::stdin()
                .take(32 * 1024 * 1024)
                .read_to_string(&mut entrada)
                .is_err()
            {
                return salir("No se pudo leer la petición.", 1);
            }
            let Ok(edic) = serde_json::from_str::<Value>(&entrada) else {
                return salir("Petición no válida.", 1);
            };
            let (dest, ver) = (
                (destino != "-").then(|| PathBuf::from(destino)),
                (version != "-").then_some(version.as_str()),
            );
            let es_hoja = super::es_hoja(Path::new(ruta));
            let es_odt = Path::new(ruta)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("odt"));
            let r = if es_hoja {
                guardar_xlsx(Path::new(ruta), dest.as_deref(), ver, &edic)
            } else if es_odt {
                guardar_odt(Path::new(ruta), dest.as_deref(), ver, &edic)
            } else {
                guardar_docx(Path::new(ruta), dest.as_deref(), ver, &edic)
            };
            match r {
                Ok(v) => {
                    println!("{v}");
                    0
                }
                Err((c, m)) => salir(&m, c),
            }
        }
        [a, ruta, hoja, desde, hasta] if a == "hoja-filas" => {
            let (Ok(h), Ok(d), Ok(f)) = (
                hoja.parse::<usize>(),
                desde.parse::<u32>(),
                hasta.parse::<u32>(),
            ) else {
                return salir("Tramo no válido.", 1);
            };
            match filas_hoja(Path::new(ruta), h, d, f) {
                Ok(v) => {
                    println!("{v}");
                    0
                }
                Err(m) => salir(&m, 1),
            }
        }
        [a, ruta, version] if a == "hoja-filtro" => {
            let mut entrada = String::new();
            if std::io::stdin()
                .take(32 * 1024 * 1024)
                .read_to_string(&mut entrada)
                .is_err()
            {
                return salir("No se pudo leer la petición.", 1);
            }
            let Ok(petic) = serde_json::from_str::<Value>(&entrada) else {
                return salir("Petición no válida.", 1);
            };
            match filtro_xlsx(Path::new(ruta), version, &petic) {
                Ok(v) => {
                    println!("{v}");
                    0
                }
                Err((c, m)) => salir(&m, c),
            }
        }
        [a, ruta, version] if a == "hoja-sesion" => sesion_hoja(Path::new(ruta), version),
        [a, ruta, version] if a == "hoja-vista" => {
            let mut entrada = String::new();
            if std::io::stdin()
                .take(32 * 1024 * 1024)
                .read_to_string(&mut entrada)
                .is_err()
            {
                return salir("No se pudo leer la petición.", 1);
            }
            let Ok(edic) = serde_json::from_str::<Value>(&entrada) else {
                return salir("Petición no válida.", 1);
            };
            match vista_xlsx(Path::new(ruta), version, &edic) {
                Ok(v) => {
                    println!("{v}");
                    0
                }
                Err((c, m)) => salir(&m, c),
            }
        }
        [a, ruta, parte] if a == "imagen" => {
            let d = match abrir_paquete(Path::new(ruta)).and_then(Documento::abrir) {
                Ok(d) => d,
                Err(m) => return salir(&m, 1),
            };
            match d.imagen(parte) {
                Ok((_, bytes)) => {
                    let _ = std::io::stdout().write_all(bytes);
                    0
                }
                Err(m) => salir(&m, 1),
            }
        }
        [a, ruta, version] if a == "html" => {
            let mut entrada = String::new();
            if std::io::stdin()
                .take(32 * 1024 * 1024)
                .read_to_string(&mut entrada)
                .is_err()
            {
                return salir("No se pudo leer la petición.", 1);
            }
            let Ok(edic) = serde_json::from_str::<Value>(&entrada) else {
                return salir("Petición no válida.", 1);
            };
            match html_docx(Path::new(ruta), version, &edic) {
                Ok(h) => {
                    let _ = std::io::stdout().write_all(h.as_bytes());
                    0
                }
                Err((c, m)) => salir(&m, c),
            }
        }
        [a, ruta, version] if a == "vista" => {
            let mut entrada = String::new();
            if std::io::stdin()
                .take(32 * 1024 * 1024)
                .read_to_string(&mut entrada)
                .is_err()
            {
                return salir("No se pudo leer la petición.", 1);
            }
            let Ok(edic) = serde_json::from_str::<Value>(&entrada) else {
                return salir("Petición no válida.", 1);
            };
            match vista_docx(Path::new(ruta), version, &edic) {
                Ok(v) => {
                    println!("{v}");
                    0
                }
                Err((c, m)) => salir(&m, c),
            }
        }
        [a, ruta] if a == "csv-leer" => {
            let mut entrada = String::new();
            if std::io::stdin()
                .take(32 * 1024 * 1024)
                .read_to_string(&mut entrada)
                .is_err()
            {
                return salir("No se pudo leer la petición.", 1);
            }
            let Ok(petic) = serde_json::from_str::<Value>(&entrada) else {
                return salir("Petición no válida.", 1);
            };
            match csv_leer_archivo(Path::new(ruta), &petic) {
                Ok(v) => {
                    println!("{v}");
                    0
                }
                Err(m) => salir(&m, 1),
            }
        }
        [a, ruta, destino, version] if a == "csv-exportar" => {
            let mut entrada = String::new();
            if std::io::stdin()
                .take(32 * 1024 * 1024)
                .read_to_string(&mut entrada)
                .is_err()
            {
                return salir("No se pudo leer la petición.", 1);
            }
            let Ok(petic) = serde_json::from_str::<Value>(&entrada) else {
                return salir("Petición no válida.", 1);
            };
            let (dest, ver) = (
                (destino != "-").then(|| PathBuf::from(destino)),
                (version != "-").then_some(version.as_str()),
            );
            match exportar_csv(Path::new(ruta), dest.as_deref(), ver, &petic) {
                Ok(v) => {
                    println!("{v}");
                    0
                }
                Err((c, m)) => salir(&m, c),
            }
        }
        _ => salir("Operación inválida.", 2),
    }
}

/// Los formatos condicionales del archivo de cada hoja con los valores ya editados.
fn condicionales_de(s: &SesionHoja) -> Vec<Value> {
    s.condicionales
        .iter()
        .enumerate()
        .map(|(i, c)| c.evaluar(&s.calc, i, s.calc.libro.hojas[i].dimensiones()))
        .collect()
}
