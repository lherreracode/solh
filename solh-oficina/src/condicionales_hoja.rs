//! Formatos condicionales del archivo (`conditionalFormatting`), evaluados por el motor para mostrarlos: la pantalla solo recibe, de cada celda, el estilo
//! que le toca. Se entienden las reglas `expression`, `cellIs`, de texto (`containsText`…), `duplicateValues`/`uniqueValues`, `top10` y `colorScale`;
//! las demás (barras de datos, conjuntos de íconos…) se ignoran. Es de solo lectura: el archivo no se modifica.
//! Al editar una celda se vuelve a evaluar con los valores nuevos (`vista_xlsx`).
use crate::{
    estilos_hoja::{bordes_json, celda_a1, color_de, colores_del_tema, fuente_json, hex, hijo, NS},
    formula::{analizar, Evaluador, Expr, Origen},
    hoja::Valor,
    hoja::{rutas_de_hojas, separar_datos},
    paquete::{xml_seguro, Paquete},
    R,
};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

/// Celdas que se evalúan por hoja como máximo y estilos distintos que se mandan.
const MAX_CELDAS: u64 = 400_000;
const MAX_ESTILOS: usize = 5_000;

type Rgb = (u8, u8, u8);
type Rango = (u32, u32, u32, u32);

enum Tipo {
    Expresion(Expr),
    CeldaEs {
        operador: String,
        a: Expr,
        b: Option<Expr>,
    },
    Texto {
        modo: String,
        texto: String,
    },
    Repetidos(bool),
    Mejores {
        cantidad: u32,
        porcentaje: bool,
        abajo: bool,
    },
    Escala {
        puntos: Vec<(String, Option<f64>)>,
        colores: Vec<Rgb>,
    },
}

struct Regla {
    rangos: Vec<Rango>,
    base: (u32, u32),
    prioridad: u32,
    parar: bool,
    estilo: Map<String, Value>,
    tipo: Tipo,
}

/// El estilo de un `<dxf>`: relleno (en un dxf el color de fondo es `bgColor`), fuente y bordes.
fn dxf_json(d: roxmltree::Node, tema: &[Rgb]) -> Map<String, Value> {
    let mut m = Map::new();
    if let Some(rel) = hijo(d, "fill").and_then(|f| hijo(f, "patternFill")) {
        let color = ["bgColor", "fgColor"]
            .iter()
            .find_map(|t| hijo(rel, t).and_then(|c| color_de(c, tema)));
        if let Some(c) = color {
            if rel.attribute("patternType") != Some("none") {
                m.insert("fondo".into(), json!(hex(c)));
            }
        }
    }
    if let Some(f) = hijo(d, "font") {
        fuente_json(f, &mut m, tema);
    }
    if let Some(b) = hijo(d, "border") {
        bordes_json(b, &mut m, tema);
    }
    m
}

fn rangos_de(sqref: &str) -> Vec<Rango> {
    sqref
        .split_whitespace()
        .filter_map(|r| {
            let (a, b) = r.split_once(':').unwrap_or((r, r));
            let ((f0, c0), (f1, c1)) = (celda_a1(a)?, celda_a1(b)?);
            Some((f0.min(f1), c0.min(c1), f0.max(f1), c0.max(c1)))
        })
        .collect()
}

fn numero(v: &Valor) -> Option<f64> {
    match v {
        Valor::Num(n) => Some(*n),
        _ => None,
    }
}

fn texto_de(v: &Valor) -> String {
    match v {
        Valor::Texto(t) => t.clone(),
        Valor::Num(n) => n.to_string(),
        Valor::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        _ => String::new(),
    }
}

fn verdadero(v: &Valor) -> bool {
    match v {
        Valor::Bool(b) => *b,
        Valor::Num(n) => *n != 0.0,
        _ => false,
    }
}

/// Compara dos valores como Excel en una regla `cellIs`; `None` si no son comparables (un número con un texto).
fn comparar(a: &Valor, b: &Valor) -> Option<std::cmp::Ordering> {
    match (a, b) {
        (Valor::Num(x), Valor::Num(y)) => x.partial_cmp(y),
        (Valor::Vacio, Valor::Num(y)) => 0f64.partial_cmp(y),
        (Valor::Num(x), Valor::Vacio) => x.partial_cmp(&0f64),
        (Valor::Texto(x), Valor::Texto(y)) => Some(x.to_lowercase().cmp(&y.to_lowercase())),
        (Valor::Vacio, Valor::Texto(y)) => Some("".cmp(y.to_lowercase().as_str())),
        (Valor::Texto(x), Valor::Vacio) => Some(x.to_lowercase().as_str().cmp("")),
        (Valor::Bool(x), Valor::Bool(y)) => Some(x.cmp(y)),
        (Valor::Vacio, Valor::Vacio) => Some(std::cmp::Ordering::Equal),
        _ => None,
    }
}

fn mezclar(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let m = |x: u8, y: u8| {
        (x as f64 + (y as f64 - x as f64) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    (m(a.0, b.0), m(a.1, b.1), m(a.2, b.2))
}

/// Valor de un punto de una escala (`min`, `max`, `num`, `percent`, `percentile`) sobre los números ordenados `v`.
fn punto(tipo: &str, valor: Option<f64>, v: &[f64]) -> f64 {
    let (min, max) = (v[0], v[v.len() - 1]);
    match tipo {
        "min" => min,
        "max" => max,
        "num" => valor.unwrap_or(min),
        "percent" => min + (max - min) * valor.unwrap_or(0.0) / 100.0,
        "percentile" => {
            let pos = valor.unwrap_or(0.0).clamp(0.0, 100.0) / 100.0 * (v.len() - 1) as f64;
            let (i, f) = (pos.floor() as usize, pos.fract());
            let sig = v[(i + 1).min(v.len() - 1)];
            v[i] + (sig - v[i]) * f
        }
        _ => min,
    }
}

/// Las reglas de formato condicional de una hoja, ya leídas del archivo (se evalúan con `evaluar`, las veces que haga falta).
pub struct Condicionales {
    reglas: Vec<Regla>,
}

fn sin_reglas() -> Value {
    json!({ "estilos": [], "filas": {} })
}

/// Lo mismo en un solo paso: `{estilos: […], filas: {"fila": [[c0, c1, estilo]…]}}` con el formato condicional de la hoja sobre los valores de `origen`.
pub fn leer(p: &Paquete, hoja: usize, origen: &dyn Origen, dims: (u32, u32)) -> R<Value> {
    Ok(cargar(p, hoja)?.evaluar(origen, hoja, dims))
}

/// Lee las reglas de la hoja `hoja`.
pub fn cargar(p: &Paquete, hoja: usize) -> R<Condicionales> {
    let vacio = Condicionales { reglas: Vec::new() };
    let Some(styles) = p.parte("xl/styles.xml") else {
        return Ok(vacio);
    };
    let Ok(styles) = xml_seguro(&styles.datos) else {
        return Ok(vacio);
    };
    let Ok(dstyles) = roxmltree::Document::parse(styles) else {
        return Ok(vacio);
    };
    let tema = colores_del_tema(p);
    let dxfs: Vec<Map<String, Value>> = hijo(dstyles.root_element(), "dxfs")
        .map(|g| {
            g.children()
                .filter(|c| c.is_element() && c.has_tag_name((NS, "dxf")))
                .map(|d| dxf_json(d, &tema))
                .collect()
        })
        .unwrap_or_default();

    let ruta = rutas_de_hojas(p)?
        .get(hoja)
        .ok_or("Hoja desconocida.")?
        .1
        .clone();
    let completo = xml_seguro(&p.parte(&ruta).ok_or("Falta la parte de la hoja.")?.datos)?;
    let (reducido, _) = separar_datos(completo);
    let Ok(doc) = roxmltree::Document::parse(&reducido) else {
        return Ok(vacio);
    };

    let mut reglas: Vec<Regla> = Vec::new();
    for cf in doc
        .root_element()
        .children()
        .filter(|c| c.is_element() && c.has_tag_name((NS, "conditionalFormatting")))
    {
        let rangos: Vec<Rango> = rangos_de(cf.attribute("sqref").unwrap_or(""))
            .into_iter()
            .collect();
        if rangos.is_empty() {
            continue;
        }
        let base = (
            rangos.iter().map(|r| r.0).min().unwrap_or(0),
            rangos.iter().map(|r| r.1).min().unwrap_or(0),
        );
        for r in cf
            .children()
            .filter(|c| c.is_element() && c.has_tag_name((NS, "cfRule")))
        {
            let formulas: Vec<Expr> = r
                .children()
                .filter(|c| c.is_element() && c.has_tag_name((NS, "formula")))
                .filter_map(|f| analizar(f.text().unwrap_or("")).ok())
                .collect();
            let estilo = r
                .attribute("dxfId")
                .and_then(|i| i.parse::<usize>().ok())
                .and_then(|i| dxfs.get(i))
                .cloned()
                .unwrap_or_default();
            let attr = |a: &str| r.attribute(a).unwrap_or("");
            let tipo = match attr("type") {
                "expression" => formulas.into_iter().next().map(Tipo::Expresion),
                "cellIs" => {
                    let mut f = formulas.into_iter();
                    f.next().map(|a| Tipo::CeldaEs {
                        operador: attr("operator").to_string(),
                        a,
                        b: f.next(),
                    })
                }
                "containsText" | "notContainsText" | "beginsWith" | "endsWith" => {
                    Some(Tipo::Texto {
                        modo: attr("type").to_string(),
                        texto: attr("text").to_string(),
                    })
                }
                "duplicateValues" => Some(Tipo::Repetidos(true)),
                "uniqueValues" => Some(Tipo::Repetidos(false)),
                "top10" => Some(Tipo::Mejores {
                    cantidad: attr("rank").parse().unwrap_or(10),
                    porcentaje: matches!(attr("percent"), "1" | "true"),
                    abajo: matches!(attr("bottom"), "1" | "true"),
                }),
                "colorScale" => hijo(r, "colorScale").and_then(|cs| {
                    let puntos: Vec<(String, Option<f64>)> = cs
                        .children()
                        .filter(|c| c.is_element() && c.has_tag_name((NS, "cfvo")))
                        .map(|c| {
                            (
                                c.attribute("type").unwrap_or("min").to_string(),
                                c.attribute("val").and_then(|v| v.parse().ok()),
                            )
                        })
                        .collect();
                    let colores: Vec<Rgb> = cs
                        .children()
                        .filter(|c| c.is_element() && c.has_tag_name((NS, "color")))
                        .filter_map(|c| color_de(c, &tema))
                        .collect();
                    ((2..=3).contains(&puntos.len()) && colores.len() == puntos.len())
                        .then_some(Tipo::Escala { puntos, colores })
                }),
                _ => None,
            };
            if let Some(tipo) = tipo {
                reglas.push(Regla {
                    rangos: rangos.clone(),
                    base,
                    prioridad: attr("priority").parse().unwrap_or(u32::MAX),
                    parar: matches!(attr("stopIfTrue"), "1" | "true"),
                    estilo,
                    tipo,
                });
            }
        }
    }
    reglas.sort_by_key(|r| r.prioridad);
    Ok(Condicionales { reglas })
}

impl Condicionales {
    pub fn vacio(&self) -> bool {
        self.reglas.is_empty()
    }

    /// `{estilos: […], filas: {"fila": [[c0, c1, estilo]…]}}`. `dims` = (filas, columnas) usadas de la hoja: las reglas no se evalúan más allá.
    pub fn evaluar(&self, origen: &dyn Origen, hoja: usize, dims: (u32, u32)) -> Value {
        evaluar(&self.reglas, origen, hoja, dims)
    }
}

fn evaluar(reglas: &[Regla], origen: &dyn Origen, hoja: usize, dims: (u32, u32)) -> Value {
    if reglas.is_empty() || dims.0 == 0 || dims.1 == 0 {
        return sin_reglas();
    }
    let ev = Evaluador { origen, hoja };
    // celda → (estilo acumulado, ya no admite más reglas)
    let mut acum: BTreeMap<(u32, u32), (Map<String, Value>, bool)> = BTreeMap::new();
    let mut evaluadas = 0u64;
    for r in reglas {
        let rangos: Vec<Rango> = r
            .rangos
            .iter()
            .filter(|x| x.0 < dims.0 && x.1 < dims.1)
            .map(|x| (x.0, x.1, x.2.min(dims.0 - 1), x.3.min(dims.1 - 1)))
            .collect();
        let celdas = || {
            rangos.iter().flat_map(|&(f0, c0, f1, c1)| {
                (f0..=f1).flat_map(move |f| (c0..=c1).map(move |c| (f, c)))
            })
        };
        evaluadas += rangos
            .iter()
            .map(|x| (x.2 - x.0 + 1) as u64 * (x.3 - x.1 + 1) as u64)
            .sum::<u64>();
        if evaluadas > MAX_CELDAS {
            break;
        }
        // Datos de toda la regla, solo para las que comparan entre celdas.
        let numeros: Vec<f64> = match &r.tipo {
            Tipo::Mejores { .. } | Tipo::Escala { .. } => {
                let mut v: Vec<f64> = celdas()
                    .filter_map(|(f, c)| numero(&origen.valor(hoja, f, c)))
                    .collect();
                v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                v
            }
            _ => Vec::new(),
        };
        let mut conteo: HashMap<String, u32> = HashMap::new();
        if matches!(r.tipo, Tipo::Repetidos(_)) {
            for (f, c) in celdas() {
                let v = origen.valor(hoja, f, c);
                if !matches!(v, Valor::Vacio) {
                    *conteo.entry(texto_de(&v).to_lowercase()).or_default() += 1;
                }
            }
        }
        let umbral = match &r.tipo {
            Tipo::Mejores {
                cantidad,
                porcentaje,
                abajo,
            } if !numeros.is_empty() => {
                let n = if *porcentaje {
                    ((numeros.len() as f64 * *cantidad as f64 / 100.0).ceil() as usize).max(1)
                } else {
                    (*cantidad as usize).max(1)
                }
                .min(numeros.len());
                Some(if *abajo {
                    numeros[n - 1]
                } else {
                    numeros[numeros.len() - n]
                })
            }
            _ => None,
        };
        let puntos_escala: Option<Vec<f64>> = match &r.tipo {
            Tipo::Escala { puntos, .. } if !numeros.is_empty() => {
                Some(puntos.iter().map(|(t, v)| punto(t, *v, &numeros)).collect())
            }
            _ => None,
        };
        for (f, c) in celdas() {
            if acum.get(&(f, c)).is_some_and(|x| x.1) {
                continue;
            }
            let v = origen.valor(hoja, f, c);
            let (df, dc) = (f as i64 - r.base.0 as i64, c as i64 - r.base.1 as i64);
            let valor_de = |e: &Expr| ev.evaluar(&e.desplazar(df, dc));
            let mut estilo = r.estilo.clone();
            let coincide = match &r.tipo {
                Tipo::Expresion(e) => verdadero(&valor_de(e)),
                Tipo::CeldaEs { operador, a, b } => {
                    use std::cmp::Ordering::*;
                    let a = valor_de(a);
                    let c1 = comparar(&v, &a);
                    match operador.as_str() {
                        "equal" => c1 == Some(Equal),
                        "notEqual" => c1 != Some(Equal),
                        "greaterThan" => c1 == Some(Greater),
                        "lessThan" => c1 == Some(Less),
                        "greaterThanOrEqual" => matches!(c1, Some(Greater | Equal)),
                        "lessThanOrEqual" => matches!(c1, Some(Less | Equal)),
                        "between" | "notBetween" => {
                            let dentro = b.as_ref().is_some_and(|b| {
                                matches!(c1, Some(Greater | Equal))
                                    && matches!(comparar(&v, &valor_de(b)), Some(Less | Equal))
                            });
                            dentro == (operador == "between")
                        }
                        _ => false,
                    }
                }
                Tipo::Texto { modo, texto } => {
                    let (t, buscado) = (texto_de(&v).to_lowercase(), texto.to_lowercase());
                    match modo.as_str() {
                        "containsText" => t.contains(&buscado),
                        "notContainsText" => !t.contains(&buscado),
                        "beginsWith" => t.starts_with(&buscado),
                        _ => t.ends_with(&buscado),
                    }
                }
                Tipo::Repetidos(repetidos) => {
                    !matches!(v, Valor::Vacio)
                        && conteo
                            .get(&texto_de(&v).to_lowercase())
                            .is_some_and(|n| (*n > 1) == *repetidos)
                }
                Tipo::Mejores { abajo, .. } => match (numero(&v), umbral) {
                    (Some(x), Some(u)) => {
                        if *abajo {
                            x <= u
                        } else {
                            x >= u
                        }
                    }
                    _ => false,
                },
                Tipo::Escala { colores, .. } => match (numero(&v), &puntos_escala) {
                    (Some(x), Some(pts)) => {
                        let i = (0..pts.len() - 1)
                            .find(|i| x <= pts[i + 1])
                            .unwrap_or(pts.len() - 2);
                        let ancho = pts[i + 1] - pts[i];
                        let t = if ancho > 0.0 {
                            ((x - pts[i]) / ancho).clamp(0.0, 1.0)
                        } else {
                            1.0
                        };
                        estilo.insert(
                            "fondo".into(),
                            json!(hex(mezclar(colores[i], colores[i + 1], t))),
                        );
                        true
                    }
                    _ => false,
                },
            };
            if !coincide {
                continue;
            }
            let e = acum.entry((f, c)).or_default();
            for (k, val) in estilo {
                e.0.entry(k).or_insert(val);
            }
            if r.parar {
                e.1 = true;
            }
        }
    }

    // Estilos distintos con su índice, y las celdas en tramos por fila.
    let mut tabla: Vec<Value> = Vec::new();
    let mut indices: HashMap<String, usize> = HashMap::new();
    let mut filas: BTreeMap<u32, Vec<(u32, u32, usize)>> = BTreeMap::new();
    for ((f, c), (m, _)) in acum {
        if m.is_empty() {
            continue;
        }
        let v = Value::Object(m);
        let clave = v.to_string();
        let i = match indices.get(&clave) {
            Some(i) => *i,
            None => {
                if tabla.len() >= MAX_ESTILOS {
                    continue;
                }
                tabla.push(v);
                indices.insert(clave, tabla.len() - 1);
                tabla.len() - 1
            }
        };
        let fila = filas.entry(f).or_default();
        match fila.last_mut() {
            Some(u) if u.2 == i && u.1 + 1 == c => u.1 = c,
            _ => fila.push((c, c, i)),
        }
    }
    let filas: Map<String, Value> = filas
        .into_iter()
        .map(|(f, t)| {
            (
                f.to_string(),
                Value::Array(t.into_iter().map(|(a, b, e)| json!([a, b, e])).collect()),
            )
        })
        .collect();
    json!({ "estilos": tabla, "filas": filas })
}

