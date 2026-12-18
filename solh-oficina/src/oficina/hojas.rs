use super::*;

// ---------------------------------------------------------------- hojas
pub(super) fn celda_json(f: u32, c: u32, x: Option<&Celda>) -> Value {
    let (t, v) = x.map_or(("v", Value::Null), |x| valor_json(&x.valor));
    // `formula` es la del archivo (en inglés) y `fx` la misma para mostrar (en español).
    let fx = x
        .and_then(|x| x.formula.as_deref())
        .and_then(|t| solh_oficina::formula::analizar(t).ok())
        .map(|e| e.texto_es());
    json!({ "f": f, "c": c, "t": t, "v": v, "formula": x.and_then(|x| x.formula.clone()), "fx": fx })
}

/// Las primeras filas de una hoja, enteras, hasta `MAX_CELDAS_ENVIADAS` celdas, y cuántas filas se enviaron. El resto lo pide la grilla por tramos.
pub(super) fn celdas_iniciales(h: &Hoja) -> (Vec<Value>, u32) {
    let (mut v, mut ultima) = (Vec::new(), 0u32);
    for ((f, c), x) in &h.celdas {
        if v.len() >= MAX_CELDAS_ENVIADAS && *f != ultima {
            return (v, *f);
        }
        v.push(celda_json(*f, *c, Some(x)));
        ultima = *f;
    }
    (v, h.dimensiones().0)
}

/// Filas máximas por pedido de tramo.
pub(super) const MAX_FILAS_TRAMO: u32 = 2_000;

/// Celdas de las filas `desde..hasta` (la fila 0 es la primera) de una hoja.
pub fn filas_hoja(ruta: &Path, hoja: usize, desde: u32, hasta: u32) -> R<Value> {
    filas_de(&abrir_libro(&abrir_paquete(ruta)?)?, hoja, desde, hasta)
}

/// Lo mismo, sobre un libro que ya está en memoria (la sesión de edición).
pub(super) fn filas_de(libro: &Libro, hoja: usize, desde: u32, hasta: u32) -> R<Value> {
    if hasta <= desde || hasta - desde > MAX_FILAS_TRAMO {
        return Err(format!("Pide entre 1 y {MAX_FILAS_TRAMO} filas por vez."));
    }
    let h = libro.hojas.get(hoja).ok_or("No existe esa hoja.")?;
    let celdas: Vec<Value> = h
        .celdas
        .range((desde, 0)..(hasta, 0))
        .map(|((f, c), x)| celda_json(*f, *c, Some(x)))
        .collect();
    Ok(json!({ "hoja": hoja, "desde": desde, "hasta": hasta, "celdas": celdas }))
}

pub(super) const MAX_EDICIONES_HOJA: usize = 50_000;

/// Una edición de hoja: escribir lo que tipeó el usuario en una celda, o copiar un rectángulo a otro lugar (las referencias relativas
/// de las fórmulas se desplazan, como al copiar y pegar). Hoja, fila y columna desde 0.
pub(super) enum EdicionHoja {
    Formato {
        h: usize,
        rango: String,
        formato: String,
    },
    /// Color de fondo (`RRGGBB`) del rango, o sin fondo con `None`. No cambia ninguna celda.
    Relleno {
        h: usize,
        rango: String,
        color: Option<String>,
    },
    /// Congela las primeras `filas` filas y `cols` columnas de la hoja (0 y 0 quita la congelación). No cambia ninguna celda.
    Congelar {
        h: usize,
        filas: u32,
        cols: u32,
    },
    /// Ancho de la columna `c` en caracteres de Excel (`None` vuelve al ancho por omisión). No cambia ninguna celda.
    Ancho {
        h: usize,
        c: u32,
        ancho: Option<f64>,
    },
    /// Agrega un gráfico a la hoja (se escribe al guardar). No cambia ninguna celda.
    Grafico {
        h: usize,
        nuevo: solh_oficina::grafico::Nuevo,
    },
    /// Quita el gráfico número `n` de la hoja, en el orden en que se listan.
    QuitarGrafico {
        h: usize,
        n: usize,
    },
    Celda {
        h: usize,
        f: u32,
        c: u32,
        t: String,
    },
    /// De la hoja `h` a la hoja `hd` (la misma si no se indica).
    Copiar {
        h: usize,
        hd: usize,
        de: (u32, u32, u32, u32),
        a: (u32, u32),
    },
    /// Ordena las filas del rectángulo por la columna `col` (las fórmulas se mueven con su fila, como al copiarlas).
    Ordenar {
        h: usize,
        r: (u32, u32, u32, u32),
        col: u32,
        asc: bool,
    },
}

/// Celdas máximas que mueve una sola copia.
pub(super) const MAX_CELDAS_COPIA: u64 = 200_000;

pub(super) fn ediciones_hoja(v: &Value, hojas: usize) -> R<Vec<EdicionHoja>> {
    let lista = v.as_array().ok_or("Las ediciones deben ser una lista.")?;
    if lista.len() > MAX_EDICIONES_HOJA {
        return Err("Son demasiadas ediciones juntas.".into());
    }
    lista
        .iter()
        .map(|e| {
            let num = |x: &Value, k: &str, tope: u64| {
                x.as_u64()
                    .filter(|n| *n < tope)
                    .ok_or_else(|| format!("Edición no válida: «{k}»."))
            };
            let h = num(&e["h"], "h", hojas as u64)? as usize;
            if e["op"] == "formato" {
                let rango = e["rango"].as_str().ok_or("Falta el rango.")?;
                let (a, b) = rango.split_once(':').ok_or("Rango inválido.")?;
                let coord = solh_oficina::hoja::referencia;
                let (f, c) = coord(a).ok_or("Inicio inválido.")?;
                let (g, d) = coord(b).ok_or("Fin inválido.")?;
                let formato = e["formato"].as_str().unwrap_or("");
                if f > g || c > d || !matches!(formato, "moneda" | "fecha" | "porcentaje") {
                    return Err("Formato inválido.".into());
                }
                return Ok(EdicionHoja::Formato {
                    h,
                    rango: rango.into(),
                    formato: formato.into(),
                });
            }
            if e["op"] == "relleno" {
                let rango = e["rango"].as_str().ok_or("Falta el rango.")?;
                let (a, b) = rango.split_once(':').ok_or("Rango inválido.")?;
                let coord = solh_oficina::hoja::referencia;
                let ((f, c), (g, d)) = (
                    coord(a).ok_or("Inicio inválido.")?,
                    coord(b).ok_or("Fin inválido.")?,
                );
                if f > g || c > d {
                    return Err("Rango inválido.".into());
                }
                // la clave es obligatoria: `null` quita el relleno, y un olvido no debe borrarlo en silencio
                let color = match e.get("color") {
                    None => {
                        return Err(
                            "Edición no válida: falta «color» (null para quitar el relleno)."
                                .into(),
                        )
                    }
                    Some(Value::Null) => None,
                    Some(c) => Some(
                        c.as_str()
                            .filter(|c| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit()))
                            .ok_or("Edición no válida: «color».")?
                            .to_ascii_uppercase(),
                    ),
                };
                return Ok(EdicionHoja::Relleno {
                    h,
                    rango: rango.into(),
                    color,
                });
            }
            if e["op"] == "congelar" {
                return Ok(EdicionHoja::Congelar {
                    h,
                    filas: num(&e["filas"], "filas", 1_048_576)? as u32,
                    cols: num(&e["cols"], "cols", 16_384)? as u32,
                });
            }
            if e["op"] == "ancho" {
                let ancho = if e["ancho"].is_null() {
                    None
                } else {
                    Some(
                        e["ancho"]
                            .as_f64()
                            .filter(|w| *w > 0.0 && *w <= solh_oficina::vista_hoja::MAX_ANCHO)
                            .ok_or("Edición no válida: «ancho».")?,
                    )
                };
                return Ok(EdicionHoja::Ancho {
                    h,
                    c: num(&e["c"], "c", 16_384)? as u32,
                    ancho,
                });
            }
            if e["op"] == "grafico" {
                use solh_oficina::{
                    grafico::{Nuevo, Tipo},
                    hoja::referencia,
                };
                let tipo = e["tipo"]
                    .as_str()
                    .and_then(Tipo::de)
                    .ok_or("Edición no válida: «tipo».")?;
                let (a, b) = e["rango"]
                    .as_str()
                    .and_then(|r| r.split_once(':'))
                    .ok_or("Edición no válida: «rango».")?;
                let ((f0, c0), (f1, c1)) = (
                    referencia(a).ok_or("Edición no válida: «rango».")?,
                    referencia(b).ok_or("Edición no válida: «rango».")?,
                );
                if f1 < f0 || c1 < c0 {
                    return Err("Edición no válida: «rango».".into());
                }
                let titulo = match &e["titulo"] {
                    Value::Null => String::new(),
                    Value::String(t)
                        if t.chars().count() <= 200 && !t.contains(|c: char| c.is_control()) =>
                    {
                        t.clone()
                    }
                    _ => return Err("Edición no válida: «titulo».".into()),
                };
                let encabezado = match &e["encabezado"] {
                    Value::Null => true,
                    Value::Bool(b) => *b,
                    _ => return Err("Edición no válida: «encabezado».".into()),
                };
                let ancla = e["ancla"]
                    .as_array()
                    .filter(|l| l.len() == 4)
                    .ok_or("Edición no válida: «ancla».")?;
                let a = |i: usize, tope: u64| {
                    ancla[i]
                        .as_u64()
                        .filter(|x| *x < tope)
                        .map(|x| x as u32)
                        .ok_or_else(|| "Edición no válida: «ancla».".to_string())
                };
                let nuevo = Nuevo {
                    tipo,
                    titulo,
                    rango: (f0, c0, f1, c1),
                    encabezado,
                    ancla: (a(0, 1_048_000)?, a(1, 16_000)?, a(2, 60)?, a(3, 100)?),
                };
                if nuevo.ancla.2 == 0 || nuevo.ancla.3 == 0 {
                    return Err("Edición no válida: «ancla».".into());
                }
                return Ok(EdicionHoja::Grafico { h, nuevo });
            }
            if e["op"] == "quitar_grafico" {
                return Ok(EdicionHoja::QuitarGrafico {
                    h,
                    n: num(&e["n"], "n", solh_oficina::grafico::MAX_GRAFICOS as u64)? as usize,
                });
            }
            if e["op"] == "copiar" {
                let par = |k: &str, n: usize| {
                    e[k].as_array()
                        .filter(|l| l.len() == n)
                        .ok_or_else(|| format!("Edición no válida: «{k}»."))
                };
                let (de, a) = (par("de", 4)?, par("a", 2)?);
                let (f0, c0, f1, c1) = (
                    num(&de[0], "de", 1_048_576)? as u32,
                    num(&de[1], "de", 16_384)? as u32,
                    num(&de[2], "de", 1_048_576)? as u32,
                    num(&de[3], "de", 16_384)? as u32,
                );
                let (fd, cd) = (
                    num(&a[0], "a", 1_048_576)? as u32,
                    num(&a[1], "a", 16_384)? as u32,
                );
                if f1 < f0 || c1 < c0 {
                    return Err("Edición no válida: «de».".into());
                }
                if (f1 - f0 + 1) as u64 * (c1 - c0 + 1) as u64 > MAX_CELDAS_COPIA {
                    return Err("Son demasiadas celdas para copiarlas juntas.".into());
                }
                if fd as u64 + (f1 - f0) as u64 >= 1_048_576
                    || cd as u64 + (c1 - c0) as u64 >= 16_384
                {
                    return Err("La copia se sale de la hoja.".into());
                }
                let hd = if e["hd"].is_null() {
                    h
                } else {
                    num(&e["hd"], "hd", hojas as u64)? as usize
                };
                return Ok(EdicionHoja::Copiar {
                    h,
                    hd,
                    de: (f0, c0, f1, c1),
                    a: (fd, cd),
                });
            }
            if e["op"] == "ordenar" {
                let r = e["rango"]
                    .as_array()
                    .filter(|l| l.len() == 4)
                    .ok_or("Edición no válida: «rango».")?;
                let (f0, c0, f1, c1) = (
                    num(&r[0], "rango", 1_048_576)? as u32,
                    num(&r[1], "rango", 16_384)? as u32,
                    num(&r[2], "rango", 1_048_576)? as u32,
                    num(&r[3], "rango", 16_384)? as u32,
                );
                let col = num(&e["col"], "col", 16_384)? as u32;
                if f1 < f0 || c1 < c0 || col < c0 || col > c1 {
                    return Err("Edición no válida: «rango».".into());
                }
                if (f1 - f0 + 1) as u64 * (c1 - c0 + 1) as u64 > MAX_CELDAS_COPIA {
                    return Err("Son demasiadas celdas para ordenarlas juntas.".into());
                }
                return Ok(EdicionHoja::Ordenar {
                    h,
                    r: (f0, c0, f1, c1),
                    col,
                    asc: e["asc"].as_bool().unwrap_or(true),
                });
            }
            let t = e["t"]
                .as_str()
                .ok_or("Edición no válida: falta el texto.")?;
            if t.chars().count() > escribir_hoja::MAX_TEXTO {
                return Err("Una celda no admite tanto texto.".into());
            }
            if t.contains(|c: char| c.is_control() && !matches!(c, '\t' | '\n' | '\r')) {
                return Err("El texto de una celda no admite caracteres de control.".into());
            }
            Ok(EdicionHoja::Celda {
                h,
                f: num(&e["f"], "f", 1_048_576)? as u32,
                c: num(&e["c"], "c", 16_384)? as u32,
                t: t.to_string(),
            })
        })
        .collect()
}

/// Serie de Excel de este instante en hora local (para `TODAY` y `NOW`).
pub(super) fn ahora_local() -> f64 {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as libc::time_t);
    // SAFETY: `localtime_r` solo escribe en `tm`, que está inicializada en cero y es nuestra.
    let desfase = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            0
        } else {
            tm.tm_gmtoff
        }
    };
    (t as f64 + desfase as f64) / 86400.0 + 25569.0
}

/// Lo que hay que escribir en el destino para copiar una celda `df` filas y `dc` columnas más allá (la fórmula con sus referencias
/// relativas desplazadas, o el valor tal cual).
pub(super) fn texto_de_copia(x: Option<Celda>, df: i64, dc: i64) -> String {
    match x {
        None => String::new(),
        Some(Celda {
            formula: Some(t), ..
        }) => match solh_oficina::formula::analizar(&t) {
            Ok(e) => format!("={}", e.desplazar(df, dc).texto()),
            Err(_) => String::new(),
        },
        Some(Celda { valor, .. }) => match valor {
            Valor::Num(n) => n.to_string(),
            Valor::Bool(b) => if b { "TRUE" } else { "FALSE" }.into(),
            Valor::Texto(t) => format!("'{t}"),
            Valor::Error(e) => format!("'{e}"),
            Valor::Vacio => String::new(),
        },
    }
}

pub(super) type Pos = (usize, u32, u32);

/// Abre el libro con sus valores al día: si alguna fórmula no trae el resultado guardado (lo escriben así los generadores que no calculan, como
/// openpyxl) se recalcula todo, para que se vea y se exporte lo mismo que mostraría otra suite al abrirlo.
pub(super) fn abrir_libro(p: &Paquete) -> R<Libro> {
    let libro = Libro::abrir(p)?;
    let sin_resultado = |h: &solh_oficina::hoja::Hoja| {
        h.celdas
            .values()
            .any(|c| c.formula.is_some() && c.valor == Valor::Vacio)
    };
    if libro.truncado || !libro.hojas.iter().any(sin_resultado) {
        return Ok(libro);
    }
    let mut c = nueva_calc(&libro);
    c.recalcular_todo();
    Ok(c.libro)
}

pub(super) fn nueva_calc(libro: &Libro) -> Calculadora {
    let mut c = Calculadora::nueva(libro.clone());
    c.ahora = Some(ahora_local());
    c
}

/// Aplica una edición y anota en `tocadas` toda celda cuyo valor pudo cambiar (la editada y las que se recalculan).
pub(super) fn aplicar_una(
    c: &mut Calculadora,
    e: EdicionHoja,
    tocadas: &mut std::collections::BTreeSet<Pos>,
) -> R<()> {
    let donde = |f: u32, col: u32| format!("{}{}", solh_oficina::formula::letras_de(col), f + 1);
    match e {
        EdicionHoja::Formato { .. }
        | EdicionHoja::Relleno { .. }
        | EdicionHoja::Congelar { .. }
        | EdicionHoja::Ancho { .. }
        | EdicionHoja::Grafico { .. }
        | EdicionHoja::QuitarGrafico { .. } => {}
        EdicionHoja::Celda { h, f, c: col, t } => {
            tocadas.extend(
                c.establecer(h, f, col, &t)
                    .map_err(|m| format!("{}: {m}", donde(f, col)))?,
            );
        }
        EdicionHoja::Copiar {
            h,
            hd,
            de: (f0, c0, f1, c1),
            a: (fd, cd),
        } => {
            // Primero se lee todo el origen, para que copiar sobre sí mismo (o solaparse) dé lo mismo que en una hoja de cálculo.
            let origen: Vec<(u32, u32, Option<Celda>)> = (f0..=f1)
                .flat_map(|f| (c0..=c1).map(move |col| (f, col)))
                .map(|(f, col)| (f, col, c.libro.hojas[h].celda(f, col).cloned()))
                .collect();
            let (df, dc) = (fd as i64 - f0 as i64, cd as i64 - c0 as i64);
            for (f, col, x) in origen {
                let texto = texto_de_copia(x, df, dc);
                let (nf, nc) = ((f as i64 + df) as u32, (col as i64 + dc) as u32);
                tocadas.extend(
                    c.establecer(hd, nf, nc, &texto)
                        .map_err(|m| format!("{}: {m}", donde(nf, nc)))?,
                );
            }
        }
        EdicionHoja::Ordenar {
            h,
            r: (f0, c0, f1, c1),
            col,
            asc,
        } => {
            let ancho = (c1 - c0 + 1) as usize;
            let origen: Vec<Option<Celda>> = (f0..=f1)
                .flat_map(|f| (c0..=c1).map(move |x| (f, x)))
                .map(|(f, x)| c.libro.hojas[h].celda(f, x).cloned())
                .collect();
            let claves: Vec<Valor> = (0..(f1 - f0 + 1) as usize)
                .map(|i| {
                    origen[i * ancho + (col - c0) as usize]
                        .as_ref()
                        .map_or(Valor::Vacio, |x| x.valor.clone())
                })
                .collect();
            for (i, &s) in solh_oficina::ordenar::orden(&claves, asc)
                .iter()
                .enumerate()
            {
                if i == s {
                    continue;
                }
                for k in 0..ancho {
                    let (nf, nc) = (f0 + i as u32, c0 + k as u32);
                    tocadas.extend(
                        c.establecer(
                            h,
                            nf,
                            nc,
                            &texto_de_copia(origen[s * ancho + k].clone(), i as i64 - s as i64, 0),
                        )
                        .map_err(|m| format!("{}: {m}", donde(nf, nc)))?,
                    );
                }
            }
        }
    }
    Ok(())
}

pub(super) fn aplicar_hoja(libro: &Libro, ediciones: &Value) -> R<Calculadora> {
    let lista = ediciones_hoja(ediciones, libro.hojas.len())?;
    let mut c = nueva_calc(libro);
    let mut tocadas = Default::default();
    for e in lista {
        aplicar_una(&mut c, e, &mut tocadas)?;
    }
    Ok(c)
}

/// Sesión de edición de un libro (vive en un ayudante persistente): el libro tal como se abrió, el estado calculado con las ediciones
/// aplicadas hasta ahora y las celdas que esas ediciones tocaron. El cliente manda siempre la lista completa de ediciones; si empieza
/// con las ya aplicadas solo se aplica la cola (escribir una celda no relee ni recalcula todo), y si no (deshacer) se rehace desde el libro.
pub(super) struct SesionHoja {
    pub(super) base: Libro,
    pub(super) calc: Calculadora,
    pub(super) aplicadas: Vec<Value>,
    pub(super) tocadas: std::collections::BTreeSet<Pos>,
    // lo que la pantalla le agrega al libro y se necesita para imprimirlo: reglas de formato, paneles y anchos del archivo (por hoja) y el sistema de fechas
    pub(super) reglas: Vec<Vec<(String, String)>>,
    pub(super) vistas: Vec<solh_oficina::vista_hoja::VistaHoja>,
    pub(super) fecha1904: bool,
    pub(super) graficos: Vec<Vec<solh_oficina::grafico::Info>>,
    // formato visual del archivo (por hoja) y sus formatos condicionales, para imprimir como se ve en pantalla
    pub(super) formatos: Vec<Value>,
    pub(super) condicionales: Vec<solh_oficina::condicionales_hoja::Condicionales>,
}

impl SesionHoja {
    pub(super) fn nueva(ruta: &Path) -> R<SesionHoja> {
        let p = abrir_paquete(ruta)?;
        let base = abrir_libro(&p)?;
        let calc = nueva_calc(&base);
        let n = base.hojas.len();
        let reglas = (0..n)
            .map(|i| solh_oficina::formato_numero::leer(&p, i))
            .collect::<R<Vec<_>>>()?;
        let vistas = (0..n)
            .map(|i| solh_oficina::vista_hoja::leer(&p, i))
            .collect::<R<Vec<_>>>()?;
        Ok(SesionHoja {
            base,
            calc,
            aplicadas: Vec::new(),
            tocadas: Default::default(),
            reglas,
            vistas,
            fecha1904: fecha1904_de(&p)?,
            graficos: graficos_base(&p, n)?,
            formatos: (0..n)
                .map(|i| solh_oficina::estilos_hoja::leer(&p, i).unwrap_or(Value::Null))
                .collect(),
            condicionales: (0..n)
                .map(|i| solh_oficina::condicionales_hoja::cargar(&p, i))
                .collect::<R<Vec<_>>>()?,
        })
    }
    pub(super) fn reiniciar(&mut self) {
        self.calc = nueva_calc(&self.base);
        self.aplicadas.clear();
        self.tocadas.clear();
    }
    pub(super) fn poner_ediciones(&mut self, ediciones: &Value) -> R<()> {
        let lista = ediciones
            .as_array()
            .ok_or("Las ediciones deben ser una lista.")?;
        if lista.len() > MAX_EDICIONES_HOJA {
            return Err("Son demasiadas ediciones juntas.".into());
        }
        let n = self.aplicadas.len();
        if !(n <= lista.len() && lista[..n] == self.aplicadas[..]) {
            self.reiniciar();
        }
        let cola = &lista[self.aplicadas.len()..];
        let r =
            ediciones_hoja(&Value::Array(cola.to_vec()), self.base.hojas.len()).and_then(|ops| {
                for e in ops {
                    aplicar_una(&mut self.calc, e, &mut self.tocadas)?;
                }
                Ok(())
            });
        match r {
            Ok(()) => {
                self.aplicadas.extend(cola.iter().cloned());
                Ok(())
            }
            // a medias no sirve: el estado vuelve al libro y el error se informa
            Err(m) => {
                self.reiniciar();
                Err(m)
            }
        }
    }
}

/// Celdas que difieren del libro tal como se abrió, de todas las hojas: lo que la grilla debe superponer a lo que ya tiene.
pub(super) fn diferencias(a: &Libro, b: &Libro) -> R<Value> {
    let tocadas = a
        .hojas
        .iter()
        .zip(&b.hojas)
        .enumerate()
        .flat_map(|(i, (x, y))| {
            x.celdas
                .keys()
                .chain(y.celdas.keys())
                .map(move |&(f, c)| (i, f, c))
        })
        .collect();
    diferencias_en(a, b, &tocadas)
}

/// Lo mismo, pero mirando solo las celdas que las ediciones tocaron (el resto no puede haber cambiado): cuesta lo que cambió, no lo que pesa el libro.
pub(super) fn diferencias_en(
    a: &Libro,
    b: &Libro,
    tocadas: &std::collections::BTreeSet<Pos>,
) -> R<Value> {
    let mut v = Vec::new();
    for &(i, f, c) in tocadas {
        let (x, y) = (
            a.hojas[i].celdas.get(&(f, c)),
            b.hojas[i].celdas.get(&(f, c)),
        );
        if x == y {
            continue;
        }
        if v.len() >= MAX_EDICIONES_HOJA {
            return Err("Los cambios son demasiados para mostrarlos juntos.".into());
        }
        let mut j = celda_json(f, c, y);
        j["h"] = json!(i);
        v.push(j);
    }
    Ok(Value::Array(v))
}

pub(super) fn verificar_version(ruta: &Path, version: &str) -> Result<(), (i32, String)> {
    if guardado::version(ruta).map_err(|m| (1, m))? != version {
        return Err((
            SALIDA_CONFLICTO,
            "El archivo cambió desde que lo abriste. Guarda una copia o vuelve a abrirlo.".into(),
        ));
    }
    Ok(())
}

/// Aplica las ediciones a una hoja sin guardar: devuelve las celdas que cambian (con las recalculadas) y el tamaño de cada hoja.
pub fn vista_xlsx(ruta: &Path, version: &str, ediciones: &Value) -> Result<Value, (i32, String)> {
    let falla = |m: String| (1, m);
    verificar_version(ruta, version)?;
    let p = abrir_paquete(ruta).map_err(falla)?;
    let libro = abrir_libro(&p).map_err(falla)?;
    let c = aplicar_hoja(&libro, ediciones).map_err(falla)?;
    let graficos = graficos_json(
        &graficos_base(&p, libro.hojas.len()).map_err(falla)?,
        ediciones,
        &c.libro,
    )
    .map_err(falla)?;
    // Formatos condicionales del archivo con los valores ya editados.
    let condicionales: Vec<Value> = (0..c.libro.hojas.len())
        .map(|i| {
            solh_oficina::condicionales_hoja::leer(&p, i, &c, c.libro.hojas[i].dimensiones())
                .unwrap_or(Value::Null)
        })
        .collect();
    Ok(
        json!({ "cambios": diferencias(&libro, &c.libro).map_err(falla)?, "hojas": tamanos_de(&c.libro), "graficos": graficos, "condicionales": condicionales }),
    )
}

/// Los gráficos de todas las hojas tal como están (los del archivo más los agregados o quitados por las ediciones pendientes), con los valores
/// ya calculados para dibujarlos: `{h, n, tipo, titulo, ancla:[f0,c0,f1,c1], series:[{nombre, cat:[texto], val:[número|null]}]}`.
pub(super) fn graficos_json(
    base: &[Vec<solh_oficina::grafico::Info>],
    aplicadas: &Value,
    libro: &Libro,
) -> R<Vec<Value>> {
    use solh_oficina::{grafico, hoja::Valor};
    let mut por_hoja = base.to_vec();
    por_hoja.resize(libro.hojas.len(), Vec::new());
    for e in ediciones_hoja(aplicadas, libro.hojas.len())? {
        match e {
            EdicionHoja::Grafico { h, nuevo } => {
                if por_hoja[h].len() >= grafico::MAX_GRAFICOS {
                    return Err("La hoja ya tiene demasiados gráficos.".into());
                }
                por_hoja[h].push(grafico::info_de(&nuevo, &libro.hojas[h].nombre)?);
            }
            EdicionHoja::QuitarGrafico { h, n } => {
                if n >= por_hoja[h].len() {
                    return Err("No existe ese gráfico.".into());
                }
                por_hoja[h].remove(n);
            }
            _ => {}
        }
    }
    let texto = |v: &Valor| match v {
        Valor::Vacio => String::new(),
        Valor::Num(n) => n.to_string(),
        Valor::Texto(t) => t.clone(),
        Valor::Bool(b) => if *b { "VERDADERO" } else { "FALSO" }.into(),
        Valor::Error(e) => e.clone(),
    };
    let mut salida = Vec::new();
    for (h, lista) in por_hoja.iter().enumerate() {
        for (n, g) in lista.iter().enumerate() {
            let series: Vec<Value> = if g.tipo == "otro" {
                Vec::new()
            } else {
                g.series
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let nombre = s
                            .nombre
                            .as_deref()
                            .and_then(|r| grafico::valores(libro, r).ok())
                            .and_then(|v| v.first().map(texto))
                            .or_else(|| s.nombre_literal.clone())
                            .unwrap_or_else(|| format!("Serie {}", i + 1));
                        let cat: Vec<String> = s
                            .categorias
                            .as_deref()
                            .and_then(|r| grafico::valores(libro, r).ok())
                            .map(|v| v.iter().map(texto).collect())
                            .unwrap_or_default();
                        let val: Vec<Value> = s
                            .valores
                            .as_deref()
                            .and_then(|r| grafico::valores(libro, r).ok())
                            .map(|v| {
                                v.iter()
                                    .map(|x| match x {
                                        Valor::Num(n) if n.is_finite() => json!(n),
                                        _ => Value::Null,
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        json!({ "nombre": nombre, "cat": cat, "val": val })
                    })
                    .collect()
            };
            salida.push(json!({ "h": h, "n": n, "tipo": g.tipo, "titulo": g.titulo, "ancla": [g.ancla.0, g.ancla.1, g.ancla.2, g.ancla.3], "series": series }));
        }
    }
    Ok(salida)
}

pub(super) fn graficos_base(
    p: &solh_oficina::paquete::Paquete,
    hojas: usize,
) -> R<Vec<Vec<solh_oficina::grafico::Info>>> {
    // un gráfico que no se entiende no debe impedir abrir el libro: esa hoja se muestra sin gráficos
    Ok((0..hojas)
        .map(|i| solh_oficina::grafico::listar(p, i).unwrap_or_default())
        .collect())
}

pub(super) fn tamanos_de(libro: &Libro) -> Vec<Value> {
    libro
        .hojas
        .iter()
        .map(|h| {
            let (f, col) = h.dimensiones();
            json!({ "filas": f, "columnas": col })
        })
        .collect()
}

/// Valores distintos que se listan en un filtro como máximo.
pub(super) const MAX_VALORES_FILTRO: usize = 2_000;
pub(super) const MAX_CRITERIOS: usize = 64;
pub(super) const MAX_VALORES_CRITERIO: usize = 100_000;

/// Filtro de filas de una hoja (con las ediciones aplicadas): `{ediciones, h, desde, hasta, criterios: [{c, valores: ["texto"…]}], valores_de}`.
/// Una fila entre `desde` y `hasta` se ve si, en cada criterio, el texto de su celda (`texto_de_filtro`: vacía = "") está entre los valores
/// elegidos. Responde las filas ocultas o las visibles (la lista más corta), cuántas se ven y, si se pide `valores_de`, los valores distintos
/// de esa columna con su cantidad entre las filas que cumplen los demás criterios.
pub fn filtro_xlsx(ruta: &Path, version: &str, entrada: &Value) -> Result<Value, (i32, String)> {
    let falla = |m: String| (1, m);
    verificar_version(ruta, version)?;
    let libro = abrir_libro(&abrir_paquete(ruta).map_err(falla)?).map_err(falla)?;
    let c = aplicar_hoja(&libro, &entrada["ediciones"]).map_err(falla)?;
    filtro_con(&c, entrada)
}

/// El filtro sobre un libro ya calculado con las ediciones (de un pedido suelto o de la sesión).
pub(super) fn filtro_con(c: &Calculadora, entrada: &Value) -> Result<Value, (i32, String)> {
    let num = |k: &str, tope: u64| {
        entrada[k]
            .as_u64()
            .filter(|n| *n < tope)
            .ok_or_else(|| (1, format!("Filtro no válido: «{k}».")))
    };
    let h = num("h", c.libro.hojas.len() as u64)? as usize;
    let (desde, hasta) = (
        num("desde", 1_048_576)? as u32,
        num("hasta", 1_048_576)? as u32,
    );
    if hasta < desde {
        return Err((1, "Filtro no válido: «hasta».".into()));
    }
    let lista = entrada["criterios"]
        .as_array()
        .ok_or((1, "Filtro no válido: «criterios».".to_string()))?;
    if lista.len() > MAX_CRITERIOS {
        return Err((1, "Son demasiadas columnas filtradas.".into()));
    }
    let mut total_valores = 0usize;
    let criterios: Vec<(u32, std::collections::HashSet<String>)> = lista
        .iter()
        .map(|x| {
            let col = x["c"]
                .as_u64()
                .filter(|n| *n < 16_384)
                .ok_or((1, "Filtro no válido: «c».".to_string()))? as u32;
            let vs = x["valores"]
                .as_array()
                .ok_or((1, "Filtro no válido: «valores».".to_string()))?;
            total_valores += vs.len();
            if total_valores > MAX_VALORES_CRITERIO {
                return Err((1, "Son demasiados valores elegidos.".into()));
            }
            Ok((
                col,
                vs.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect(),
            ))
        })
        .collect::<Result<_, _>>()?;
    let valores_de = if entrada["valores_de"].is_null() {
        None
    } else {
        Some(num("valores_de", 16_384)? as u32)
    };
    let hoja = &c.libro.hojas[h];
    let texto = |f: u32, col: u32| {
        solh_oficina::ordenar::texto_de_filtro(
            &hoja.celda(f, col).map_or(Valor::Vacio, |x| x.valor.clone()),
        )
    };
    let pasa = |f: u32, salvo: Option<u32>| {
        criterios
            .iter()
            .all(|(col, vs)| Some(*col) == salvo || vs.contains(&texto(f, *col)))
    };
    let (mut ocultas, mut visibles): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
    let mut distintos: std::collections::BTreeMap<String, (Valor, u32)> = Default::default();
    for f in desde..=hasta {
        if let Some(col) = valores_de {
            if pasa(f, Some(col)) {
                let v = hoja.celda(f, col).map_or(Valor::Vacio, |x| x.valor.clone());
                distintos
                    .entry(solh_oficina::ordenar::texto_de_filtro(&v))
                    .or_insert((v, 0))
                    .1 += 1;
            }
        }
        if pasa(f, None) {
            visibles.push(f);
        } else {
            ocultas.push(f);
        }
    }
    let total = hasta - desde + 1;
    let (modo, filas) = if ocultas.len() <= visibles.len() {
        ("ocultas", &ocultas)
    } else {
        ("visibles", &visibles)
    };
    let mut salida =
        json!({ "modo": modo, "filas": filas, "visibles": visibles.len(), "total": total });
    if valores_de.is_some() {
        let orden = solh_oficina::ordenar::orden(
            &distintos
                .values()
                .map(|(v, _)| v.clone())
                .collect::<Vec<_>>(),
            true,
        );
        let todos: Vec<(&String, &(Valor, u32))> = distintos.iter().collect();
        salida["truncada"] = json!(todos.len() > MAX_VALORES_FILTRO);
        salida["valores"] = Value::Array(
            orden
                .into_iter()
                .take(MAX_VALORES_FILTRO)
                .map(|i| json!({ "t": todos[i].0, "n": todos[i].1 .1 }))
                .collect(),
        );
    }
    Ok(salida)
}

/// Escribe el resultado: una copia nueva en `destino` (nunca pisa nada) o, sin él, reemplaza el original de forma atómica si no cambió.
pub(super) fn escribir_resultado(
    ruta: &Path,
    destino: Option<&Path>,
    version: Option<&str>,
    bytes: &[u8],
) -> Result<Value, (i32, String)> {
    let falla = |m: String| (1, m);
    // Un XLS, ODS o DOC se abrió importado: nunca se reescribe, y su copia lleva la extensión del formato en que se guarda.
    if let Some(o) = Origen::de_ruta(ruta) {
        let ext = o.extension_destino();
        match destino {
            None => {
                return Err(falla(format!(
                    "Este archivo {} se abrió importado y no se reescribe: guarda una copia en {}.",
                    o.nombre(),
                    ext.to_uppercase()
                )))
            }
            Some(d) if !d.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) => {
                return Err(falla(format!(
                    "La copia de un archivo {} se guarda como .{ext}.",
                    o.nombre()
                )))
            }
            Some(_) => {}
        }
    }
    match destino {
        Some(dest) => guardado::guardar_copia(dest, bytes).map_err(falla)?,
        None => {
            verificar_version(ruta, version.unwrap_or(""))?;
            guardado::guardar_atomico(ruta, bytes, None).map_err(falla)?;
        }
    }
    let final_ = destino.unwrap_or(ruta);
    Ok(
        json!({ "ok": true, "ruta": final_.display().to_string(), "version": guardado::version(final_).unwrap_or_default() }),
    )
}

pub fn guardar_xlsx(
    ruta: &Path,
    destino: Option<&Path>,
    version: Option<&str>,
    ediciones: &Value,
) -> Result<Value, (i32, String)> {
    let falla = |m: String| (1, m);
    let mut paquete = abrir_paquete(ruta).map_err(falla)?;
    let libro = abrir_libro(&paquete).map_err(falla)?;
    let c = aplicar_hoja(&libro, ediciones).map_err(falla)?;
    escribir_hoja::guardar_cambios(&mut paquete, &libro, &c.libro).map_err(falla)?;
    for op in ediciones_hoja(ediciones, libro.hojas.len()).map_err(falla)? {
        match op {
            EdicionHoja::Formato { h, rango, formato } => {
                solh_oficina::formato_numero::aplicar(&mut paquete, h, &rango, &formato)
                    .map_err(falla)?
            }
            EdicionHoja::Relleno { h, rango, color } => {
                solh_oficina::formato_numero::aplicar_relleno(
                    &mut paquete,
                    h,
                    &rango,
                    color.as_deref(),
                )
                .map_err(falla)?
            }
            EdicionHoja::Congelar { h, filas, cols } => {
                solh_oficina::vista_hoja::congelar(&mut paquete, h, filas, cols).map_err(falla)?
            }
            EdicionHoja::Ancho { h, c, ancho } => {
                solh_oficina::vista_hoja::ancho_columna(&mut paquete, h, c, ancho).map_err(falla)?
            }
            EdicionHoja::Grafico { h, nuevo } => {
                solh_oficina::grafico::agregar(&mut paquete, h, &nuevo, &c.libro).map_err(falla)?
            }
            EdicionHoja::QuitarGrafico { h, n } => {
                solh_oficina::grafico::quitar(&mut paquete, h, n).map_err(falla)?
            }
            _ => {}
        }
    }
    escribir_resultado(ruta, destino, version, &paquete.a_bytes().map_err(falla)?)
}
