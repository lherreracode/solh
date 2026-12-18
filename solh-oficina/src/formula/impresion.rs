use super::*;

// ------------------------------------------------------------------ impresión
pub fn letras_de(mut c: u32) -> String {
    let mut s = String::new();
    c += 1;
    while c > 0 {
        s.insert(0, (b'A' + ((c - 1) % 26) as u8) as char);
        c = (c - 1) / 26;
    }
    s
}

pub(super) fn nombre_hoja(h: &str) -> String {
    if h.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !h.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        format!("{h}!")
    } else {
        format!("'{}'!", h.replace('\'', "''"))
    }
}

pub(super) fn pr_ref(f: u32, c: u32, af: bool, ac: bool) -> String {
    format!(
        "{}{}{}{}",
        if ac { "$" } else { "" },
        letras_de(c),
        if af { "$" } else { "" },
        f + 1
    )
}

pub(super) fn num_a_texto(n: f64) -> String {
    if n.is_nan() || n.is_infinite() {
        return "#NUM!".into();
    }
    if n == 0.0 {
        return "0".into();
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    let mag = n.abs().log10().floor() as i32;
    if !(-5..=15).contains(&mag) {
        return format!("{n:e}");
    }
    let dec = (14 - mag).clamp(0, 20) as usize;
    let t = format!("{n:.dec$}");
    if t.contains('.') {
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        t
    }
}

pub(super) fn prec(e: &Expr) -> u8 {
    match e {
        Expr::Bin(
            Op::Igual | Op::Distinto | Op::Menor | Op::MenorIgual | Op::Mayor | Op::MayorIgual,
            ..,
        ) => 1,
        Expr::Bin(Op::Concat, ..) => 2,
        Expr::Bin(Op::Suma | Op::Resta, ..) => 3,
        Expr::Bin(Op::Mult | Op::Div, ..) => 4,
        Expr::Bin(Op::Pot, ..) => 5,
        Expr::Neg(_) | Expr::Mas(_) => 6,
        Expr::Pct(_) => 7,
        _ => 9,
    }
}

impl Expr {
    /// La fórmula como se guarda en el archivo (sin «=»).
    pub fn texto(&self) -> String {
        self.texto_con(false)
    }

    /// La fórmula como se muestra al usuario (sin «=»): funciones en español y «;» entre argumentos. `analizar` la entiende de vuelta.
    pub fn texto_es(&self) -> String {
        self.texto_con(true)
    }

    pub(super) fn texto_con(&self, es: bool) -> String {
        let hijo = |e: &Expr, minimo: u8| {
            let t = e.texto_con(es);
            if prec(e) < minimo {
                format!("({t})")
            } else {
                t
            }
        };
        match self {
            Expr::Num(n) => num_a_texto(*n),
            Expr::Texto(t) => format!("\"{}\"", t.replace('"', "\"\"")),
            Expr::Bool(b) => match (*b, es) {
                (true, false) => "TRUE",
                (false, false) => "FALSE",
                (true, true) => "VERDADERO",
                (false, true) => "FALSO",
            }
            .into(),
            Expr::Error(e) => {
                if e == "#EMPTY" {
                    String::new()
                } else {
                    e.clone()
                }
            }
            Expr::Ref {
                hoja,
                fila,
                col,
                abs_fila,
                abs_col,
            } => format!(
                "{}{}",
                hoja.as_ref().map(|h| nombre_hoja(h)).unwrap_or_default(),
                pr_ref(*fila, *col, *abs_fila, *abs_col)
            ),
            Expr::Rango {
                hoja,
                f0,
                c0,
                f1,
                c1,
                abs,
            } => format!(
                "{}{}:{}",
                hoja.as_ref().map(|h| nombre_hoja(h)).unwrap_or_default(),
                pr_ref(*f0, *c0, abs[0], abs[1]),
                pr_ref(*f1, *c1, abs[2], abs[3])
            ),
            Expr::Neg(e) => format!("-{}", hijo(e, 6)),
            Expr::Mas(e) => format!("+{}", hijo(e, 6)),
            Expr::Pct(e) => format!("{}%", hijo(e, 7)),
            Expr::Bin(o, a, b) => {
                let (s, p) = match o {
                    Op::Suma => ("+", 3),
                    Op::Resta => ("-", 3),
                    Op::Mult => ("*", 4),
                    Op::Div => ("/", 4),
                    Op::Pot => ("^", 5),
                    Op::Concat => ("&", 2),
                    Op::Igual => ("=", 1),
                    Op::Distinto => ("<>", 1),
                    Op::Menor => ("<", 1),
                    Op::MenorIgual => ("<=", 1),
                    Op::Mayor => (">", 1),
                    Op::MayorIgual => (">=", 1),
                };
                // todos se asocian por la izquierda: el derecho necesita paréntesis si tiene la misma precedencia
                format!("{}{s}{}", hijo(a, p), hijo(b, p + 1))
            }
            Expr::Func(n, args) => {
                let args = args
                    .iter()
                    .map(|a| a.texto_con(es))
                    .collect::<Vec<_>>()
                    .join(if es { ";" } else { "," });
                if es {
                    format!("{}({args})", nombre_es(n))
                } else {
                    format!(
                        "{}{n}({args})",
                        if matches!(
                            n.as_str(),
                            "DAYS"
                                | "CONCAT"
                                | "IFS"
                                | "SWITCH"
                                | "TEXTJOIN"
                                | "XLOOKUP"
                                | "MAXIFS"
                                | "MINIFS"
                        ) {
                            "_xlfn."
                        } else {
                            ""
                        }
                    )
                }
            }
        }
    }

    /// La misma fórmula copiada `df` filas y `dc` columnas más allá: las referencias relativas se mueven, las marcadas con `$` no. Si una
    /// referencia sale de la hoja, pasa a `#REF!`. Así se expanden las fórmulas compartidas de Excel.
    pub fn desplazar(&self, df: i64, dc: i64) -> Expr {
        let mover = |v: u32, d: i64, abs: bool, tope: u32| -> Option<u32> {
            if abs {
                return Some(v);
            }
            let n = v as i64 + d;
            (0..tope as i64).contains(&n).then_some(n as u32)
        };
        match self {
            Expr::Ref {
                hoja,
                fila,
                col,
                abs_fila,
                abs_col,
            } => match (
                mover(*fila, df, *abs_fila, 1_048_576),
                mover(*col, dc, *abs_col, 16_384),
            ) {
                (Some(f), Some(c)) => Expr::Ref {
                    hoja: hoja.clone(),
                    fila: f,
                    col: c,
                    abs_fila: *abs_fila,
                    abs_col: *abs_col,
                },
                _ => Expr::Error("#REF!".into()),
            },
            Expr::Rango {
                hoja,
                f0,
                c0,
                f1,
                c1,
                abs,
            } => match (
                mover(*f0, df, abs[0], 1_048_576),
                mover(*c0, dc, abs[1], 16_384),
                mover(*f1, df, abs[2], 1_048_576),
                mover(*c1, dc, abs[3], 16_384),
            ) {
                (Some(a), Some(b), Some(c), Some(d)) => Expr::Rango {
                    hoja: hoja.clone(),
                    f0: a,
                    c0: b,
                    f1: c,
                    c1: d,
                    abs: *abs,
                },
                _ => Expr::Error("#REF!".into()),
            },
            Expr::Neg(e) => Expr::Neg(e.desplazar(df, dc).into()),
            Expr::Mas(e) => Expr::Mas(e.desplazar(df, dc).into()),
            Expr::Pct(e) => Expr::Pct(e.desplazar(df, dc).into()),
            Expr::Bin(o, a, b) => {
                Expr::Bin(*o, a.desplazar(df, dc).into(), b.desplazar(df, dc).into())
            }
            Expr::Func(n, args) => Expr::Func(
                n.clone(),
                args.iter().map(|a| a.desplazar(df, dc)).collect(),
            ),
            otro => otro.clone(),
        }
    }

    /// Celdas y rangos de los que depende esta fórmula, para el recálculo: `(hoja, f0, c0, f1, c1)` (una celda = rango de 1 × 1).
    pub fn dependencias(&self, salida: &mut Vec<(Option<String>, u32, u32, u32, u32)>) {
        match self {
            Expr::Ref {
                hoja, fila, col, ..
            } => salida.push((hoja.clone(), *fila, *col, *fila, *col)),
            Expr::Rango {
                hoja,
                f0,
                c0,
                f1,
                c1,
                ..
            } => salida.push((hoja.clone(), *f0, *c0, *f1, *c1)),
            Expr::Neg(e) | Expr::Mas(e) | Expr::Pct(e) => e.dependencias(salida),
            Expr::Bin(_, a, b) => {
                a.dependencias(salida);
                b.dependencias(salida);
            }
            Expr::Func(_, args) => args.iter().for_each(|a| a.dependencias(salida)),
            _ => {}
        }
    }
}
