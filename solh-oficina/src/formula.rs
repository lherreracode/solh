//! Fórmulas de hojas de cálculo: análisis (con la precedencia de Excel), impresión en la forma estándar del archivo (funciones en inglés,
//! decimales con punto, argumentos con coma) y evaluación. Se aceptan nombres de función en español al escribir (SUMA, SI, BUSCARV…) y
//! se guardan en inglés. Nada se ejecuta ni se lee fuera de la hoja: no hay funciones de archivo, red ni macros.
use crate::hoja::{referencia, Valor};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64),
    Texto(String),
    Bool(bool),
    Error(String),
    /// Referencia a una celda. `abs_*`: marcada con `$`.
    Ref {
        hoja: Option<String>,
        fila: u32,
        col: u32,
        abs_fila: bool,
        abs_col: bool,
    },
    Rango {
        hoja: Option<String>,
        f0: u32,
        c0: u32,
        f1: u32,
        c1: u32,
        abs: [bool; 4],
    },
    Neg(Box<Expr>),
    Mas(Box<Expr>),
    Pct(Box<Expr>),
    Bin(Op, Box<Expr>, Box<Expr>),
    Func(String, Vec<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Suma,
    Resta,
    Mult,
    Div,
    Pot,
    Concat,
    Igual,
    Distinto,
    Menor,
    MenorIgual,
    Mayor,
    MayorIgual,
}

pub const MAX_RANGO: u64 = 5_000_000;

mod analisis;
pub use analisis::*;
mod impresion;
pub use impresion::*;

// ------------------------------------------------------------------ evaluación
/// De dónde salen los valores de las celdas. `hoja` es el índice de la hoja de la fórmula; `None` = la misma.
pub trait Origen {
    fn valor(&self, hoja: usize, fila: u32, col: u32) -> Valor;
    fn indice_hoja(&self, nombre: &str) -> Option<usize>;
    /// Si la celda contiene un `SUBTOTAL` (que `SUBTOTAL` ignora al sumar rangos que lo incluyen).
    fn es_subtotal(&self, _hoja: usize, _fila: u32, _col: u32) -> bool {
        false
    }
    /// Fecha y hora actuales como número de serie de Excel (días desde 1899-12-30). Por omisión, la hora universal.
    fn ahora(&self) -> f64 {
        let s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        s / 86400.0 + 25569.0
    }
}

fn err(e: &str) -> Valor {
    Valor::Error(e.into())
}

trait IntoValor {
    fn into_valor(self) -> Valor;
}
impl IntoValor for f64 {
    fn into_valor(self) -> Valor {
        Valor::Num(self)
    }
}

/// Funciones que el motor conoce: con la cantidad de argumentos equivocada dan #VALUE!; las demás dan #NAME?.
const CONOCIDAS: &[&str] = &[
    "SUM",
    "AVERAGE",
    "MIN",
    "MAX",
    "COUNT",
    "COUNTA",
    "ABS",
    "SQRT",
    "ROUND",
    "IF",
    "IFERROR",
    "AND",
    "OR",
    "NOT",
    "TRUE",
    "FALSE",
    "CONCATENATE",
    "CONCAT",
    "LEN",
    "UPPER",
    "LOWER",
    "TRIM",
    "LEFT",
    "RIGHT",
    "VLOOKUP",
    "SUMIF",
    "COUNTIF",
    "INDEX",
    "MATCH",
    "SUBTOTAL",
    "COUNTIFS",
    "SUMIFS",
    "AVERAGEIFS",
    "AVERAGEIF",
    "TODAY",
    "NOW",
    "DATE",
    "YEAR",
    "MONTH",
    "DAY",
    "EOMONTH",
    "EDATE",
    "DAYS",
    "INT",
    "MOD",
    "ROUNDUP",
    "ROUNDDOWN",
    "PRODUCT",
    "COUNTBLANK",
    "ISBLANK",
    "ISNUMBER",
    "ISTEXT",
    "ISERROR",
    "VALUE",
    "CHOOSE",
];

/// Días desde 1899-12-30 (número de serie de Excel, con su error del año 1900 corregido para fechas desde marzo de 1900) de una fecha civil.
/// El mes y el día pueden salirse de rango (se normalizan: mes 13 = enero del año siguiente, día 0 = último día del mes anterior).
fn serie_de_fecha(y: i64, m: i64, d: i64) -> i64 {
    let (y, m) = (y + (m - 1).div_euclid(12), (m - 1).rem_euclid(12) + 1);
    let a = y - i64::from(m <= 2);
    let era = a.div_euclid(400);
    let yoe = a - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468 + (d - 1) + 25569
}

fn fecha_de_serie(serie: i64) -> (i64, u32, u32) {
    let z = serie - 25569 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn a_num(v: &Valor) -> Result<f64, Valor> {
    match v {
        Valor::Num(n) => Ok(*n),
        Valor::Vacio => Ok(0.0),
        Valor::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Valor::Texto(t) => t
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| err("#VALUE!")),
        Valor::Error(_) => Err(v.clone()),
    }
}

fn a_texto(v: &Valor) -> String {
    match v {
        Valor::Num(n) => num_a_texto(*n),
        Valor::Texto(t) => t.clone(),
        Valor::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
        Valor::Error(e) => e.clone(),
        Valor::Vacio => String::new(),
    }
}

fn a_bool(v: &Valor) -> Result<bool, Valor> {
    match v {
        Valor::Bool(b) => Ok(*b),
        Valor::Num(n) => Ok(*n != 0.0),
        Valor::Vacio => Ok(false),
        Valor::Texto(t) => match t.to_uppercase().as_str() {
            "TRUE" | "VERDADERO" => Ok(true),
            "FALSE" | "FALSO" => Ok(false),
            _ => Err(err("#VALUE!")),
        },
        Valor::Error(_) => Err(v.clone()),
    }
}

fn comparar_texto(x: &str, y: &str) -> Ordering {
    x.chars()
        .flat_map(char::to_lowercase)
        .cmp(y.chars().flat_map(char::to_lowercase))
}

/// Orden de Excel entre valores de distinto tipo: números < texto < lógicos; el texto no distingue mayúsculas.
fn comparar(a: &Valor, b: &Valor) -> Ordering {
    let rango = |v: &Valor| match v {
        Valor::Vacio => 0,
        Valor::Num(_) => 1,
        Valor::Texto(_) => 2,
        Valor::Bool(_) => 3,
        Valor::Error(_) => 4,
    };
    match (a, b) {
        (Valor::Num(x), Valor::Num(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (Valor::Texto(x), Valor::Texto(y)) => comparar_texto(x, y),
        (Valor::Bool(x), Valor::Bool(y)) => x.cmp(y),
        (Valor::Vacio, Valor::Num(y)) => 0f64.partial_cmp(y).unwrap_or(Ordering::Equal),
        (Valor::Num(x), Valor::Vacio) => x.partial_cmp(&0f64).unwrap_or(Ordering::Equal),
        (Valor::Vacio, Valor::Texto(y)) => comparar_texto("", y),
        (Valor::Texto(x), Valor::Vacio) => comparar_texto(x, ""),
        (Valor::Vacio, Valor::Vacio) => Ordering::Equal,
        _ => rango(a).cmp(&rango(b)),
    }
}

pub struct Evaluador<'a> {
    pub origen: &'a dyn Origen,
    pub hoja: usize,
}

impl Evaluador<'_> {
    pub fn evaluar(&self, e: &Expr) -> Valor {
        self.arg(e)
    }

    fn hoja_de(&self, h: &Option<String>) -> Result<usize, Valor> {
        match h {
            None => Ok(self.hoja),
            Some(n) => self.origen.indice_hoja(n).ok_or_else(|| err("#REF!")),
        }
    }

    fn arg(&self, e: &Expr) -> Valor {
        match e {
            Expr::Num(n) => Valor::Num(*n),
            Expr::Texto(t) => Valor::Texto(t.clone()),
            Expr::Bool(b) => Valor::Bool(*b),
            Expr::Error(x) if x == "#EMPTY" => Valor::Vacio,
            Expr::Error(x) => Valor::Error(x.clone()),
            Expr::Ref {
                hoja, fila, col, ..
            } => match self.hoja_de(hoja) {
                Ok(h) => self.origen.valor(h, *fila, *col),
                Err(e) => e,
            },
            Expr::Rango {
                hoja,
                f0,
                c0,
                f1,
                c1,
                ..
            } => {
                let h = match self.hoja_de(hoja) {
                    Ok(h) => h,
                    Err(e) => return e,
                };
                let (filas, columnas) = ((*f1 - *f0 + 1) as u64, (*c1 - *c0 + 1) as u64);
                if filas * columnas > MAX_RANGO {
                    return err("#VALUE!");
                }
                self.origen.valor(h, *f0, *c0)
            }
            Expr::Neg(x) => match a_num(&self.evaluar(x)) {
                Ok(n) => Valor::Num(-n),
                Err(e) => e,
            },
            Expr::Mas(x) => self.evaluar(x),
            Expr::Pct(x) => match a_num(&self.evaluar(x)) {
                Ok(n) => Valor::Num(n / 100.0),
                Err(e) => e,
            },
            Expr::Bin(o, a, b) => self.binaria(*o, &self.evaluar(a), &self.evaluar(b)),
            Expr::Func(n, args) => self.funcion(n, args),
        }
    }

    /// Recorre un argumento sin materializar los rangos. El booleano indica si cada valor viene de un rango:
    /// Excel convierte los argumentos directos a número/lógico, pero en rangos ignora texto y vacíos.
    fn recorrer_argumento(
        &self,
        e: &Expr,
        visitar: &mut impl FnMut(Valor, bool) -> Result<(), Valor>,
    ) -> Result<(), Valor> {
        match e {
            Expr::Rango {
                hoja,
                f0,
                c0,
                f1,
                c1,
                ..
            } => {
                let h = match self.hoja_de(hoja) {
                    Ok(h) => h,
                    Err(e) => {
                        visitar(e, false)?;
                        return Ok(());
                    }
                };
                let (filas, cols) = ((*f1 - *f0 + 1) as u64, (*c1 - *c0 + 1) as u64);
                if filas * cols > MAX_RANGO {
                    visitar(err("#VALUE!"), false)?;
                    return Ok(());
                }
                for f in *f0..=*f1 {
                    for c in *c0..=*c1 {
                        visitar(self.origen.valor(h, f, c), true)?;
                    }
                }
            }
            Expr::Ref {
                hoja, fila, col, ..
            } => {
                let valor = self
                    .hoja_de(hoja)
                    .map_or_else(|e| e, |h| self.origen.valor(h, *fila, *col));
                visitar(valor, false)?;
            }
            otro => visitar(self.evaluar(otro), false)?,
        }
        Ok(())
    }

    fn datos_rango(&self, e: &Expr) -> Option<(usize, u32, u32, usize, usize)> {
        let Expr::Rango {
            hoja,
            f0,
            c0,
            f1,
            c1,
            ..
        } = e
        else {
            return None;
        };
        let h = self.hoja_de(hoja).ok()?;
        let (filas, columnas) = ((*f1 - *f0 + 1) as usize, (*c1 - *c0 + 1) as usize);
        ((filas as u64) * (columnas as u64) <= MAX_RANGO).then_some((h, *f0, *c0, filas, columnas))
    }

    fn dimensiones_rango(&self, e: &Expr) -> Option<(usize, usize)> {
        self.datos_rango(e)
            .map(|(_, _, _, filas, columnas)| (filas, columnas))
    }

    fn binaria(&self, o: Op, a: &Valor, b: &Valor) -> Valor {
        if let Valor::Error(_) = a {
            return a.clone();
        }
        if let Valor::Error(_) = b {
            return b.clone();
        }
        match o {
            Op::Concat => Valor::Texto(a_texto(a) + &a_texto(b)),
            Op::Igual | Op::Distinto | Op::Menor | Op::MenorIgual | Op::Mayor | Op::MayorIgual => {
                let c = comparar(a, b);
                Valor::Bool(match o {
                    Op::Igual => c == Ordering::Equal,
                    Op::Distinto => c != Ordering::Equal,
                    Op::Menor => c == Ordering::Less,
                    Op::MenorIgual => c != Ordering::Greater,
                    Op::Mayor => c == Ordering::Greater,
                    _ => c != Ordering::Less,
                })
            }
            _ => {
                let (x, y) = match (a_num(a), a_num(b)) {
                    (Ok(x), _) => match a_num(b) {
                        Ok(y) => (x, y),
                        Err(e) => return e,
                    },
                    (Err(e), _) => return e,
                };
                let r = match o {
                    Op::Suma => x + y,
                    Op::Resta => x - y,
                    Op::Mult => x * y,
                    Op::Div => {
                        if y == 0.0 {
                            return err("#DIV/0!");
                        }
                        x / y
                    }
                    _ => x.powf(y),
                };
                if r.is_nan() || r.is_infinite() {
                    err("#NUM!")
                } else {
                    Valor::Num(r)
                }
            }
        }
    }

    fn estadisticas_numericas(
        &self,
        args: &[Expr],
    ) -> Result<(f64, usize, Option<f64>, Option<f64>), Valor> {
        let (mut total, mut cuenta, mut minimo, mut maximo) = (0.0, 0, None, None);
        let mut incluir = |n: f64| {
            total += n;
            cuenta += 1;
            minimo = Some(minimo.map_or(n, |m: f64| m.min(n)));
            maximo = Some(maximo.map_or(n, |m: f64| m.max(n)));
        };
        for a in args {
            self.recorrer_argumento(a, &mut |v, en_rango| {
                let numero = if en_rango {
                    match v {
                        Valor::Num(n) => Some(n),
                        Valor::Error(_) => return Err(v),
                        _ => None,
                    }
                } else {
                    Some(a_num(&v)?)
                };
                if let Some(n) = numero {
                    incluir(n);
                }
                Ok(())
            })?;
        }
        drop(incluir);
        Ok((total, cuenta, minimo, maximo))
    }

    fn producto_numeros(&self, args: &[Expr]) -> Result<f64, Valor> {
        let mut producto = 1.0;
        let mut multiplicar = |n: f64| producto *= n;
        for a in args {
            self.recorrer_argumento(a, &mut |v, en_rango| {
                let numero = if en_rango {
                    match v {
                        Valor::Num(n) => Some(n),
                        Valor::Error(_) => return Err(v),
                        _ => None,
                    }
                } else {
                    Some(a_num(&v)?)
                };
                if let Some(n) = numero {
                    multiplicar(n);
                }
                Ok(())
            })?;
        }
        drop(multiplicar);
        Ok(producto)
    }

    fn funcion(&self, n: &str, args: &[Expr]) -> Valor {
        let aridad = |min: usize, max: usize| (min..=max).contains(&args.len());
        let num = |i: usize| a_num(&self.evaluar(&args[i]));
        macro_rules! t {
            ($e:expr) => {
                match $e {
                    Ok(x) => x,
                    Err(e) => return e,
                }
            };
        }
        match n {
            "SUM" => Valor::Num(t!(self.estadisticas_numericas(args)).0),
            "AVERAGE" => {
                let (suma, cuenta, _, _) = t!(self.estadisticas_numericas(args));
                if cuenta == 0 {
                    err("#DIV/0!")
                } else {
                    Valor::Num(suma / cuenta as f64)
                }
            }
            "MIN" => Valor::Num(t!(self.estadisticas_numericas(args)).2.unwrap_or(0.0)),
            "MAX" => Valor::Num(t!(self.estadisticas_numericas(args)).3.unwrap_or(0.0)),
            "COUNT" | "COUNTA" => {
                let mut c = 0;
                for a in args {
                    if let Err(e) = self.recorrer_argumento(a, &mut |v, en_rango| {
                        let contar = if en_rango {
                            if n == "COUNT" {
                                matches!(&v, Valor::Num(_))
                            } else {
                                v != Valor::Vacio
                            }
                        } else if n == "COUNT" {
                            a_num(&v).is_ok() && !matches!(&v, Valor::Vacio)
                        } else {
                            v != Valor::Vacio
                        };
                        if contar {
                            c += 1;
                        }
                        Ok(())
                    }) {
                        return e;
                    }
                }
                Valor::Num(c as f64)
            }
            "ABS" if aridad(1, 1) => Valor::Num(t!(num(0)).abs()),
            "SQRT" if aridad(1, 1) => {
                let x = t!(num(0));
                if x < 0.0 {
                    err("#NUM!")
                } else {
                    Valor::Num(x.sqrt())
                }
            }
            "ROUND" if aridad(1, 2) => {
                let x = t!(num(0));
                let d = if args.len() > 1 {
                    t!(num(1)).trunc() as i32
                } else {
                    0
                };
                let f = 10f64.powi(d.clamp(-15, 15));
                Valor::Num((x * f).round() / f) // con d negativo, f < 1: redondea a decenas, centenas…
            }
            "IF" if aridad(2, 3) => {
                let c = t!(a_bool(&self.evaluar(&args[0])));
                if c {
                    self.evaluar(&args[1])
                } else if args.len() > 2 {
                    self.evaluar(&args[2])
                } else {
                    Valor::Bool(false)
                }
            }
            "IFERROR" if aridad(2, 2) => match self.evaluar(&args[0]) {
                Valor::Error(_) => self.evaluar(&args[1]),
                v => v,
            },
            "AND" | "OR" if !args.is_empty() => {
                let (mut y, mut o) = (true, false);
                for a in args {
                    if let Err(e) = self.recorrer_argumento(a, &mut |v, en_rango| {
                        if en_rango && matches!(&v, Valor::Texto(_) | Valor::Vacio) {
                            return Ok(());
                        }
                        let b = a_bool(&v)?;
                        y &= b;
                        o |= b;
                        Ok(())
                    }) {
                        return e;
                    }
                }
                Valor::Bool(if n == "AND" { y } else { o })
            }
            "NOT" if aridad(1, 1) => Valor::Bool(!t!(a_bool(&self.evaluar(&args[0])))),
            "TRUE" if args.is_empty() => Valor::Bool(true),
            "FALSE" if args.is_empty() => Valor::Bool(false),
            "CONCATENATE" | "CONCAT" => {
                let mut salida = String::new();
                for a in args {
                    if let Err(e) = self.recorrer_argumento(a, &mut |v, _| {
                        salida.push_str(&a_texto(&v));
                        Ok(())
                    }) {
                        return e;
                    }
                }
                Valor::Texto(salida)
            }
            "LEN" if aridad(1, 1) => {
                Valor::Num(a_texto(&self.evaluar(&args[0])).chars().count() as f64)
            }
            "UPPER" if aridad(1, 1) => {
                Valor::Texto(a_texto(&self.evaluar(&args[0])).to_uppercase())
            }
            "LOWER" if aridad(1, 1) => {
                Valor::Texto(a_texto(&self.evaluar(&args[0])).to_lowercase())
            }
            "TRIM" if aridad(1, 1) => {
                let s = a_texto(&self.evaluar(&args[0]));
                let mut partes = s.split_whitespace();
                let mut salida = String::with_capacity(s.len());
                if let Some(p) = partes.next() {
                    salida.push_str(p);
                    for p in partes {
                        salida.push(' ');
                        salida.push_str(p);
                    }
                }
                Valor::Texto(salida)
            }
            "LEFT" | "RIGHT" if aridad(1, 2) => {
                let s = a_texto(&self.evaluar(&args[0]));
                let k = if args.len() > 1 {
                    let x = t!(num(1));
                    if x < 0.0 {
                        return err("#VALUE!");
                    }
                    x as usize
                } else {
                    1
                };
                if n == "LEFT" {
                    let fin = s.char_indices().nth(k).map_or(s.len(), |(i, _)| i);
                    Valor::Texto(s[..fin].to_string())
                } else {
                    let inicio = if k == 0 {
                        s.len()
                    } else {
                        s.char_indices().rev().nth(k - 1).map_or(0, |(i, _)| i)
                    };
                    Valor::Texto(s[inicio..].to_string())
                }
            }
            "VLOOKUP" if aridad(3, 4) => {
                let buscado = self.evaluar(&args[0]);
                if let Valor::Error(_) = buscado {
                    return buscado;
                }
                let Some((h, f0, c0, filas, columnas)) = self.datos_rango(&args[1]) else {
                    return err("#VALUE!");
                };
                let col = t!(num(2)).trunc() as i64;
                if col < 1 {
                    return err("#VALUE!");
                }
                if col as usize > columnas {
                    return err("#REF!");
                }
                let exacta = if args.len() > 3 {
                    !t!(a_bool(&self.evaluar(&args[3])))
                } else {
                    false
                };
                let mut fila = None;
                for i in 0..filas {
                    let primero = self.origen.valor(h, f0 + i as u32, c0);
                    if exacta {
                        if comparar(&primero, &buscado) == Ordering::Equal
                            && std::mem::discriminant(&primero) == std::mem::discriminant(&buscado)
                        {
                            fila = Some(i);
                            break;
                        }
                    } else if comparar(&primero, &buscado) == Ordering::Greater {
                        break;
                    } else {
                        // La última fila cuyo primer valor no supera al buscado (la primera columna va ordenada).
                        fila = Some(i);
                    }
                }
                match fila {
                    Some(i) => self.origen.valor(h, f0 + i as u32, c0 + col as u32 - 1),
                    None => err("#N/A"),
                }
            }
            "SUMIF" | "COUNTIF" if aridad(2, if n == "SUMIF" { 3 } else { 2 }) => {
                let Some((h, f0, c0, filas, columnas)) = self.datos_rango(&args[0]) else {
                    return err("#VALUE!");
                };
                let criterio = self.evaluar(&args[1]);
                if let Valor::Error(_) = criterio {
                    return criterio;
                }
                let rango_suma = if n == "SUMIF" && args.len() == 3 {
                    match self.datos_rango(&args[2]) {
                        Some((hs, fs, cs, f, c)) if (f, c) == (filas, columnas) => {
                            Some((hs, fs, cs))
                        }
                        _ => return err("#VALUE!"),
                    }
                } else {
                    None
                };
                let casa = criterio_a_funcion(&criterio);
                let (mut total, mut cuenta, mut k) = (0.0, 0usize, 0usize);
                for f in f0..f0 + filas as u32 {
                    for c in c0..c0 + columnas as u32 {
                        let valor = self.origen.valor(h, f, c);
                        if casa(&valor) {
                            cuenta += 1;
                            if n == "SUMIF" {
                                let sumando = match rango_suma {
                                    Some((hs, fs, cs)) => self.origen.valor(
                                        hs,
                                        fs + (k / columnas) as u32,
                                        cs + (k % columnas) as u32,
                                    ),
                                    None => valor,
                                };
                                if let Valor::Num(x) = sumando {
                                    total += x;
                                }
                            }
                        }
                        k += 1;
                    }
                }
                Valor::Num(if n == "SUMIF" { total } else { cuenta as f64 })
            }
            "INDEX" if aridad(2, 3) => {
                let rango = self.datos_rango(&args[0]);
                let (filas, cols) = rango.map_or((1, 1), |(_, _, _, f, c)| (f, c));
                let r = t!(num(1)).trunc() as i64;
                let c = if args.len() > 2 {
                    t!(num(2)).trunc() as i64
                } else {
                    0
                };
                let (r, c) = if args.len() == 2 && cols == 1 {
                    (r, 1)
                } else if args.len() == 2 && filas == 1 {
                    (1, r)
                } else {
                    (r, if args.len() == 2 { 1 } else { c })
                };
                if r == 0 || c == 0 {
                    return err("#VALUE!");
                }
                if r < 0 || c < 0 || r as usize > filas || c as usize > cols {
                    return err("#REF!");
                }
                match rango {
                    Some((h, f0, c0, _, _)) => {
                        self.origen.valor(h, f0 + r as u32 - 1, c0 + c as u32 - 1)
                    }
                    None => self.evaluar(&args[0]),
                }
            }
            "MATCH" if aridad(2, 3) => {
                let buscado = self.evaluar(&args[0]);
                if let Valor::Error(_) = buscado {
                    return buscado;
                }
                let Some((h, f0, c0, filas, columnas)) = self.datos_rango(&args[1]) else {
                    return err("#N/A");
                };
                if filas != 1 && columnas != 1 {
                    return err("#N/A");
                }
                let tipo = if args.len() > 2 {
                    let x = t!(num(2));
                    if x > 0.0 {
                        1
                    } else if x < 0.0 {
                        -1
                    } else {
                        0
                    }
                } else {
                    1
                }; // (f64::signum(0.0) es 1: no sirve)
                let misma_clase =
                    |v: &Valor| std::mem::discriminant(v) == std::mem::discriminant(&buscado);
                let casa = (tipo == 0).then(|| {
                    criterio_a_funcion(&match &buscado {
                        Valor::Texto(t) if !t.starts_with(['>', '<', '=']) => {
                            Valor::Texto(t.clone())
                        }
                        o => o.clone(),
                    })
                });
                let mut pos = None;
                'buscar: for i in 0..filas * columnas {
                    let (f, c) = (f0 + (i / columnas) as u32, c0 + (i % columnas) as u32);
                    let dato = self.origen.valor(h, f, c);
                    match tipo {
                        0 => {
                            if casa.as_ref().unwrap()(&dato) && misma_clase(&dato) {
                                pos = Some(i);
                                break;
                            }
                        }
                        1 if misma_clase(&dato) => {
                            if comparar(&dato, &buscado) == Ordering::Greater {
                                break 'buscar;
                            }
                            pos = Some(i);
                        }
                        -1 if misma_clase(&dato) => {
                            if comparar(&dato, &buscado) == Ordering::Less {
                                break 'buscar;
                            }
                            pos = Some(i);
                        }
                        _ => {}
                    }
                }
                match pos {
                    Some(i) => Valor::Num(i as f64 + 1.0),
                    None => err("#N/A"),
                }
            }
            "SUBTOTAL" if args.len() >= 2 => {
                let f = t!(num(0)).trunc() as i64;
                let f = if (101..=111).contains(&f) { f - 100 } else { f };
                if !(1..=11).contains(&f) {
                    return err("#VALUE!");
                }
                let guardar_numeros = matches!(f, 7 | 8 | 10 | 11);
                let mut nums = Vec::new();
                let (mut suma, mut cuenta, mut no_vacias, mut minimo, mut maximo, mut producto) =
                    (0.0, 0usize, 0usize, None, None, 1.0);
                let mut acumular = |v: Valor| -> Result<(), Valor> {
                    if let Valor::Error(_) = v {
                        return Err(v);
                    }
                    if v != Valor::Vacio {
                        no_vacias += 1;
                    }
                    if let Valor::Num(x) = v {
                        suma += x;
                        cuenta += 1;
                        minimo = Some(minimo.map_or(x, |m: f64| m.min(x)));
                        maximo = Some(maximo.map_or(x, |m: f64| m.max(x)));
                        producto *= x;
                        if guardar_numeros {
                            nums.push(x);
                        }
                    }
                    Ok(())
                };
                for a in &args[1..] {
                    match a {
                        Expr::Rango {
                            hoja,
                            f0,
                            c0,
                            f1,
                            c1,
                            ..
                        } => {
                            let h = t!(self.hoja_de(hoja));
                            if ((f1 - f0 + 1) as u64) * ((c1 - c0 + 1) as u64) > MAX_RANGO {
                                return err("#VALUE!");
                            }
                            for fi in *f0..=*f1 {
                                for ci in *c0..=*c1 {
                                    if !self.origen.es_subtotal(h, fi, ci) {
                                        if let Err(e) = acumular(self.origen.valor(h, fi, ci)) {
                                            return e;
                                        }
                                    }
                                }
                            }
                        }
                        Expr::Ref {
                            hoja, fila, col, ..
                        } => {
                            let h = t!(self.hoja_de(hoja));
                            if !self.origen.es_subtotal(h, *fila, *col) {
                                if let Err(e) = acumular(self.origen.valor(h, *fila, *col)) {
                                    return e;
                                }
                            }
                        }
                        otro => {
                            if let Err(e) = acumular(self.evaluar(otro)) {
                                return e;
                            }
                        }
                    }
                }
                drop(acumular);
                let n_ = cuenta as f64;
                match f {
                    1 => {
                        if cuenta == 0 {
                            err("#DIV/0!")
                        } else {
                            Valor::Num(suma / n_)
                        }
                    }
                    2 => Valor::Num(n_),
                    3 => Valor::Num(no_vacias as f64),
                    4 => Valor::Num(maximo.unwrap_or(0.0)),
                    5 => Valor::Num(minimo.unwrap_or(0.0)),
                    6 => Valor::Num(producto),
                    9 => Valor::Num(suma),
                    _ => {
                        if cuenta == 0 || (matches!(f, 7 | 10) && cuenta < 2) {
                            return err("#DIV/0!");
                        }
                        let media = nums.iter().sum::<f64>() / n_;
                        let ss: f64 = nums.iter().map(|x| (x - media).powi(2)).sum();
                        match f {
                            7 => Valor::Num((ss / (n_ - 1.0)).sqrt()),
                            8 => Valor::Num((ss / n_).sqrt()),
                            10 => Valor::Num(ss / (n_ - 1.0)),
                            _ => Valor::Num(ss / n_),
                        }
                    }
                }
            }
            "COUNTIFS" | "SUMIFS" | "AVERAGEIFS" | "AVERAGEIF" if args.len() >= 2 => {
                // SUMIFS/AVERAGEIFS: (rango, criterio_rango1, criterio1, …); COUNTIFS: (criterio_rango1, criterio1, …); AVERAGEIF: (rango, criterio, [promedio])
                let con_valores = matches!(n, "SUMIFS" | "AVERAGEIFS");
                let (rango_valores, pares): (Option<&Expr>, Vec<(&Expr, &Expr)>) =
                    if n == "AVERAGEIF" {
                        (
                            Some(args.get(2).unwrap_or(&args[0])),
                            vec![(&args[0], &args[1])],
                        )
                    } else {
                        let (v, resto) = if con_valores {
                            (Some(&args[0]), &args[1..])
                        } else {
                            (None, args)
                        };
                        if resto.is_empty() || resto.len() % 2 != 0 {
                            return err("#VALUE!");
                        }
                        (v, resto.chunks(2).map(|c| (&c[0], &c[1])).collect())
                    };
                let mut mascara: Option<Vec<bool>> = None;
                let mut activas = 0usize;
                let mut dim = (0, 0);
                for (rango, crit) in pares {
                    let Some((filas, columnas)) = self.dimensiones_rango(rango) else {
                        return err("#VALUE!");
                    };
                    if mascara.is_some() && dim != (filas, columnas) {
                        return err("#VALUE!");
                    }
                    dim = (filas, columnas);
                    let c = self.evaluar(crit);
                    if let Valor::Error(_) = c {
                        return c;
                    }
                    let casa = criterio_a_funcion(&c);
                    if mascara.is_none() {
                        activas = filas * columnas;
                        mascara = Some(vec![true; activas]);
                    }
                    let m = mascara.as_mut().unwrap();
                    if activas > 0 {
                        let mut indice = 0;
                        let resultado = self.recorrer_argumento(rango, &mut |dato, _| {
                            if m[indice] && !casa(&dato) {
                                m[indice] = false;
                                activas -= 1;
                            }
                            indice += 1;
                            Ok(())
                        });
                        if let Err(e) = resultado {
                            return e;
                        }
                    }
                }
                let m = mascara.unwrap_or_default();
                match rango_valores {
                    None => Valor::Num(m.iter().filter(|x| **x).count() as f64),
                    Some(r) => {
                        let Some((filas, columnas)) = self.dimensiones_rango(r) else {
                            return err("#VALUE!");
                        };
                        if (filas, columnas) != dim {
                            return err("#VALUE!");
                        }
                        let (mut suma, mut cantidad, mut indice) = (0.0, 0usize, 0usize);
                        let resultado = self.recorrer_argumento(r, &mut |d, _| {
                            if m[indice] {
                                if let Valor::Num(x) = d {
                                    suma += x;
                                    cantidad += 1;
                                }
                            }
                            indice += 1;
                            Ok(())
                        });
                        if let Err(e) = resultado {
                            return e;
                        }
                        if n == "SUMIFS" {
                            Valor::Num(suma)
                        } else if cantidad == 0 {
                            err("#DIV/0!")
                        } else {
                            Valor::Num(suma / cantidad as f64)
                        }
                    }
                }
            }
            "TODAY" if args.is_empty() => Valor::Num(self.origen.ahora().floor()),
            "NOW" if args.is_empty() => Valor::Num(self.origen.ahora()),
            "DATE" if aridad(3, 3) => {
                let (y, m, d) = (
                    t!(num(0)).trunc() as i64,
                    t!(num(1)).trunc() as i64,
                    t!(num(2)).trunc() as i64,
                );
                let y = if (0..=1899).contains(&y) { y + 1900 } else { y };
                if !(1900..=9999).contains(&y) {
                    return err("#NUM!");
                }
                Valor::Num(serie_de_fecha(y, m, d) as f64)
            }
            "YEAR" | "MONTH" | "DAY" if aridad(1, 1) => {
                let x = t!(num(0));
                if x < 0.0 {
                    return err("#NUM!");
                }
                let (y, m, d) = fecha_de_serie(x.floor() as i64);
                Valor::Num(match n {
                    "YEAR" => y,
                    "MONTH" => m as i64,
                    _ => d as i64,
                } as f64)
            }
            "EOMONTH" | "EDATE" if aridad(2, 2) => {
                let (x, meses) = (t!(num(0)), t!(num(1)).trunc() as i64);
                if x < 0.0 {
                    return err("#NUM!");
                }
                let (y, m, d) = fecha_de_serie(x.floor() as i64);
                let total = y * 12 + (m as i64 - 1) + meses;
                let (ny, nm) = (total.div_euclid(12), total.rem_euclid(12) + 1);
                if !(1900..=9999).contains(&ny) {
                    return err("#NUM!");
                }
                let ultimo = serie_de_fecha(ny, nm + 1, 0);
                Valor::Num(if n == "EOMONTH" {
                    ultimo
                } else {
                    (serie_de_fecha(ny, nm, 1) + (d as i64 - 1)).min(ultimo)
                } as f64)
            }
            "DAYS" if aridad(2, 2) => Valor::Num((t!(num(0)).floor() - t!(num(1)).floor()).trunc()),
            "INT" if aridad(1, 1) => Valor::Num(t!(num(0)).floor()),
            "MOD" if aridad(2, 2) => {
                let (a, b) = (t!(num(0)), t!(num(1)));
                if b == 0.0 {
                    err("#DIV/0!")
                } else {
                    Valor::Num(a - b * (a / b).floor())
                }
            }
            "ROUNDUP" | "ROUNDDOWN" if aridad(2, 2) => {
                let (x, d) = (t!(num(0)), t!(num(1)).trunc() as i32);
                let f = 10f64.powi(d.clamp(-15, 15));
                let y = x.abs() * f;
                // 1e-9 de tolerancia: 2.3 * 10 = 23.000000000000004 no debe subir a 24
                let r = if n == "ROUNDUP" {
                    (y - 1e-9).ceil()
                } else {
                    (y + 1e-9).floor()
                };
                Valor::Num(x.signum() * r / f)
            }
            "PRODUCT" => Valor::Num(t!(self.producto_numeros(args))),
            "COUNTBLANK" if aridad(1, 1) => {
                if let Some((h, f0, c0, filas, columnas)) = self.datos_rango(&args[0]) {
                    let mut cuenta = 0usize;
                    for f in f0..f0 + filas as u32 {
                        for c in c0..c0 + columnas as u32 {
                            let v = self.origen.valor(h, f, c);
                            if matches!(&v, Valor::Vacio)
                                || matches!(&v, Valor::Texto(t) if t.is_empty())
                            {
                                cuenta += 1;
                            }
                        }
                    }
                    Valor::Num(cuenta as f64)
                } else {
                    Valor::Num(f64::from(matches!(self.evaluar(&args[0]), Valor::Vacio)))
                }
            }
            "ISBLANK" if aridad(1, 1) => Valor::Bool(self.evaluar(&args[0]) == Valor::Vacio),
            "ISNUMBER" if aridad(1, 1) => {
                Valor::Bool(matches!(self.evaluar(&args[0]), Valor::Num(_)))
            }
            "ISTEXT" if aridad(1, 1) => {
                Valor::Bool(matches!(self.evaluar(&args[0]), Valor::Texto(_)))
            }
            "ISERROR" if aridad(1, 1) => {
                Valor::Bool(matches!(self.evaluar(&args[0]), Valor::Error(_)))
            }
            "VALUE" if aridad(1, 1) => t!(a_num(&self.evaluar(&args[0]))).into_valor(),
            "CHOOSE" if args.len() >= 2 => {
                let i = t!(num(0)).trunc() as i64;
                if i < 1 || i as usize >= args.len() {
                    err("#VALUE!")
                } else {
                    self.evaluar(&args[i as usize])
                }
            }
            _ if CONOCIDAS.contains(&n) => err("#VALUE!"),
            _ => err("#NAME?"),
        }
    }
}

/// Criterio de `SUMIF`/`COUNTIF`: un valor (igualdad) o texto con operador (`>5`, `<=3`, `<>x`) y comodines `*` y `?`.
fn criterio_a_funcion(c: &Valor) -> Box<dyn Fn(&Valor) -> bool> {
    if let Valor::Texto(t) = c {
        for (pre, o) in [
            (">=", Op::MayorIgual),
            ("<=", Op::MenorIgual),
            ("<>", Op::Distinto),
            (">", Op::Mayor),
            ("<", Op::Menor),
            ("=", Op::Igual),
        ] {
            if let Some(resto) = t.strip_prefix(pre) {
                let ref_v = resto
                    .trim()
                    .replace(',', ".")
                    .parse::<f64>()
                    .map(Valor::Num)
                    .unwrap_or_else(|_| Valor::Texto(resto.to_string()));
                return Box::new(move |v| {
                    if matches!(o, Op::Igual | Op::Distinto) {
                        if let Valor::Texto(p) = &ref_v {
                            let g = glob(p, &a_texto(v));
                            return if o == Op::Igual { g } else { !g };
                        }
                    }
                    if std::mem::discriminant(v) != std::mem::discriminant(&ref_v) {
                        return o == Op::Distinto;
                    }
                    let k = comparar(v, &ref_v);
                    match o {
                        Op::Igual => k == Ordering::Equal,
                        Op::Distinto => k != Ordering::Equal,
                        Op::Menor => k == Ordering::Less,
                        Op::MenorIgual => k != Ordering::Greater,
                        Op::Mayor => k == Ordering::Greater,
                        _ => k != Ordering::Less,
                    }
                });
            }
        }
        let t = t.clone();
        if let Ok(n) = t.trim().replace(',', ".").parse::<f64>() {
            return Box::new(move |v| matches!(v, Valor::Num(x) if *x == n));
        }
        return Box::new(move |v| matches!(v, Valor::Texto(s) if glob(&t, s)));
    }
    let c = c.clone();
    Box::new(move |v| {
        std::mem::discriminant(v) == std::mem::discriminant(&c)
            && comparar(v, &c) == Ordering::Equal
    })
}

/// Coincidencia de texto con `*` (cualquier cosa) y `?` (un carácter), sin distinguir mayúsculas.
fn glob(patron: &str, texto: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (
        patron.to_lowercase().chars().collect(),
        texto.to_lowercase().chars().collect(),
    );
    fn rec(p: &[char], t: &[char]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some('*') => (0..=t.len()).any(|k| rec(&p[1..], &t[k..])),
            Some('?') => !t.is_empty() && rec(&p[1..], &t[1..]),
            Some(c) => t.first() == Some(c) && rec(&p[1..], &t[1..]),
        }
    }
    rec(&p, &t)
}

#[cfg(test)]
mod pruebas;
