use super::*;

// ------------------------------------------------------------------ análisis
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Tk {
    Num(f64),
    Cad(String),
    Id(String),
    Hoja(String),
    Err(String),
    Op(char),
    Cmp(Op),
    Abre,
    Cierra,
    Sep,
    Fin,
}

pub(super) fn es_id(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '$')
}

pub(super) fn tokenizar(s: &str) -> Result<Vec<Tk>, String> {
    let c: Vec<char> = s.chars().collect();
    let (mut i, mut v) = (0, Vec::new());
    while i < c.len() {
        let x = c[i];
        match x {
            ' ' | '\t' | '\n' => {
                i += 1;
            }
            '"' => {
                let mut t = String::new();
                i += 1;
                loop {
                    match c.get(i) {
                        None => return Err("Falta cerrar las comillas.".into()),
                        Some('"') if c.get(i + 1) == Some(&'"') => {
                            t.push('"');
                            i += 2;
                        }
                        Some('"') => {
                            i += 1;
                            break;
                        }
                        Some(&y) => {
                            t.push(y);
                            i += 1;
                        }
                    }
                }
                v.push(Tk::Cad(t));
            }
            '\'' => {
                // 'Nombre de hoja'!A1
                let mut t = String::new();
                i += 1;
                loop {
                    match c.get(i) {
                        None => return Err("Falta cerrar la comilla del nombre de la hoja.".into()),
                        Some('\'') if c.get(i + 1) == Some(&'\'') => {
                            t.push('\'');
                            i += 2;
                        }
                        Some('\'') => {
                            i += 1;
                            break;
                        }
                        Some(&y) => {
                            t.push(y);
                            i += 1;
                        }
                    }
                }
                if c.get(i) != Some(&'!') {
                    return Err("Después del nombre de la hoja va «!».".into());
                }
                i += 1;
                v.push(Tk::Hoja(t));
            }
            '#' => {
                let ini = i;
                i += 1;
                while i < c.len() && (c[i].is_alphanumeric() || matches!(c[i], '/' | '!' | '?')) {
                    i += 1;
                }
                v.push(Tk::Err(c[ini..i].iter().collect::<String>().to_uppercase()));
            }
            '0'..='9' | '.' => {
                let ini = i;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                    i += 1;
                }
                if i < c.len()
                    && matches!(c[i], 'e' | 'E')
                    && c.get(i + 1)
                        .is_some_and(|d| d.is_ascii_digit() || matches!(d, '+' | '-'))
                {
                    i += 2;
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                let t: String = c[ini..i].iter().collect();
                v.push(Tk::Num(
                    t.parse().map_err(|_| format!("Número no válido: {t}"))?,
                ));
            }
            '(' => {
                v.push(Tk::Abre);
                i += 1;
            }
            ')' => {
                v.push(Tk::Cierra);
                i += 1;
            }
            ',' | ';' => {
                v.push(Tk::Sep);
                i += 1;
            }
            '+' | '-' | '*' | '/' | '^' | '&' | '%' | ':' => {
                v.push(Tk::Op(x));
                i += 1;
            }
            '=' => {
                v.push(Tk::Cmp(Op::Igual));
                i += 1;
            }
            '<' => match c.get(i + 1) {
                Some('>') => {
                    v.push(Tk::Cmp(Op::Distinto));
                    i += 2;
                }
                Some('=') => {
                    v.push(Tk::Cmp(Op::MenorIgual));
                    i += 2;
                }
                _ => {
                    v.push(Tk::Cmp(Op::Menor));
                    i += 1;
                }
            },
            '>' => {
                if c.get(i + 1) == Some(&'=') {
                    v.push(Tk::Cmp(Op::MayorIgual));
                    i += 2;
                } else {
                    v.push(Tk::Cmp(Op::Mayor));
                    i += 1;
                }
            }
            y if es_id(y) => {
                let ini = i;
                while i < c.len() && es_id(c[i]) {
                    i += 1;
                }
                let t: String = c[ini..i].iter().collect();
                if c.get(i) == Some(&'!') {
                    i += 1;
                    v.push(Tk::Hoja(t));
                } else {
                    v.push(Tk::Id(t));
                }
            }
            y => return Err(format!("Carácter no válido: «{y}».")),
        }
    }
    v.push(Tk::Fin);
    Ok(v)
}

/// Nombre canónico (en inglés, como se guarda) de una función; admite los nombres en español más usados.
pub(super) fn canonica(n: &str) -> String {
    let mut u = n.to_uppercase();
    // las funciones posteriores a Excel 2007 se guardan con el prefijo `_xlfn.`
    for pre in ["_XLFN._XLWS.", "_XLFN."] {
        if let Some(r) = u.strip_prefix(pre) {
            u = r.to_string();
            break;
        }
    }
    match u.as_str() {
        "INDICE" => "INDEX",
        "COINCIDIR" => "MATCH",
        "SUBTOTALES" => "SUBTOTAL",
        "CONTAR.SI.CONJUNTO" => "COUNTIFS",
        "SUMAR.SI.CONJUNTO" => "SUMIFS",
        "PROMEDIO.SI" => "AVERAGEIF",
        "PROMEDIO.SI.CONJUNTO" => "AVERAGEIFS",
        "HOY" => "TODAY",
        "AHORA" => "NOW",
        "FECHA" => "DATE",
        "AÑO" | "ANO" => "YEAR",
        "MES" => "MONTH",
        "DIA" => "DAY",
        "FIN.MES" => "EOMONTH",
        "DIAS" => "DAYS",
        "ENTERO" => "INT",
        "RESIDUO" => "MOD",
        "REDONDEAR.MAS" => "ROUNDUP",
        "REDONDEAR.MENOS" => "ROUNDDOWN",
        "PRODUCTO" => "PRODUCT",
        "CONTAR.BLANCO" => "COUNTBLANK",
        "ESBLANCO" => "ISBLANK",
        "ESNUMERO" => "ISNUMBER",
        "ESTEXTO" => "ISTEXT",
        "ESERROR" => "ISERROR",
        "VALOR" => "VALUE",
        "ELEGIR" => "CHOOSE",
        "SUMA" => "SUM",
        "PROMEDIO" => "AVERAGE",
        "SI" => "IF",
        "BUSCARV" => "VLOOKUP",
        "CONTAR" => "COUNT",
        "CONTARA" => "COUNTA",
        "MAX" | "MIN" | "ABS" => return u,
        "Y" => "AND",
        "O" => "OR",
        "NO" => "NOT",
        "REDONDEAR" => "ROUND",
        "LARGO" => "LEN",
        "MAYUSC" => "UPPER",
        "MINUSC" => "LOWER",
        "CONCATENAR" => "CONCATENATE",
        "SI.ERROR" | "SIERROR" => "IFERROR",
        "SUMAR.SI" => "SUMIF",
        "CONTAR.SI" => "COUNTIF",
        "ESPACIOS" => "TRIM",
        "IZQUIERDA" => "LEFT",
        "DERECHA" => "RIGHT",
        "VERDADERO" => "TRUE",
        "FALSO" => "FALSE",
        "RAIZ" => "SQRT",
        _ => return u,
    }
    .to_string()
}

/// Nombre en español con que se muestra una función (el canónico en inglés si no tiene uno propio). Debe coincidir con lo que acepta `canonica`.
pub(super) const NOMBRES_ES: &[(&str, &str)] = &[
    ("INDEX", "INDICE"),
    ("MATCH", "COINCIDIR"),
    ("SUBTOTAL", "SUBTOTALES"),
    ("COUNTIFS", "CONTAR.SI.CONJUNTO"),
    ("SUMIFS", "SUMAR.SI.CONJUNTO"),
    ("AVERAGEIF", "PROMEDIO.SI"),
    ("AVERAGEIFS", "PROMEDIO.SI.CONJUNTO"),
    ("TODAY", "HOY"),
    ("NOW", "AHORA"),
    ("DATE", "FECHA"),
    ("YEAR", "AÑO"),
    ("MONTH", "MES"),
    ("DAY", "DIA"),
    ("EOMONTH", "FIN.MES"),
    ("DAYS", "DIAS"),
    ("INT", "ENTERO"),
    ("MOD", "RESIDUO"),
    ("ROUNDUP", "REDONDEAR.MAS"),
    ("ROUNDDOWN", "REDONDEAR.MENOS"),
    ("PRODUCT", "PRODUCTO"),
    ("COUNTBLANK", "CONTAR.BLANCO"),
    ("ISBLANK", "ESBLANCO"),
    ("ISNUMBER", "ESNUMERO"),
    ("ISTEXT", "ESTEXTO"),
    ("ISERROR", "ESERROR"),
    ("VALUE", "VALOR"),
    ("CHOOSE", "ELEGIR"),
    ("SUM", "SUMA"),
    ("AVERAGE", "PROMEDIO"),
    ("IF", "SI"),
    ("VLOOKUP", "BUSCARV"),
    ("COUNT", "CONTAR"),
    ("COUNTA", "CONTARA"),
    ("AND", "Y"),
    ("OR", "O"),
    ("NOT", "NO"),
    ("ROUND", "REDONDEAR"),
    ("LEN", "LARGO"),
    ("UPPER", "MAYUSC"),
    ("LOWER", "MINUSC"),
    ("CONCATENATE", "CONCATENAR"),
    ("IFERROR", "SI.ERROR"),
    ("SUMIF", "SUMAR.SI"),
    ("COUNTIF", "CONTAR.SI"),
    ("TRIM", "ESPACIOS"),
    ("LEFT", "IZQUIERDA"),
    ("RIGHT", "DERECHA"),
    ("SQRT", "RAIZ"),
];

pub(super) fn nombre_es(en: &str) -> &str {
    NOMBRES_ES
        .iter()
        .find(|(e, _)| *e == en)
        .map_or(en, |(_, es)| es)
}

pub(super) struct P {
    t: Vec<Tk>,
    i: usize,
}

impl P {
    pub(super) fn ver(&self) -> &Tk {
        &self.t[self.i]
    }
    pub(super) fn tomar(&mut self) -> Tk {
        let t = self.t[self.i].clone();
        if self.i + 1 < self.t.len() {
            self.i += 1;
        }
        t
    }

    pub(super) fn comparacion(&mut self) -> Result<Expr, String> {
        let mut a = self.concat()?;
        while let Tk::Cmp(o) = self.ver().clone() {
            self.tomar();
            a = Expr::Bin(o, a.into(), self.concat()?.into());
        }
        Ok(a)
    }
    pub(super) fn concat(&mut self) -> Result<Expr, String> {
        let mut a = self.suma()?;
        while *self.ver() == Tk::Op('&') {
            self.tomar();
            a = Expr::Bin(Op::Concat, a.into(), self.suma()?.into());
        }
        Ok(a)
    }
    pub(super) fn suma(&mut self) -> Result<Expr, String> {
        let mut a = self.mult()?;
        loop {
            let o = match self.ver() {
                Tk::Op('+') => Op::Suma,
                Tk::Op('-') => Op::Resta,
                _ => break,
            };
            self.tomar();
            a = Expr::Bin(o, a.into(), self.mult()?.into());
        }
        Ok(a)
    }
    pub(super) fn mult(&mut self) -> Result<Expr, String> {
        let mut a = self.pot()?;
        loop {
            let o = match self.ver() {
                Tk::Op('*') => Op::Mult,
                Tk::Op('/') => Op::Div,
                _ => break,
            };
            self.tomar();
            a = Expr::Bin(o, a.into(), self.pot()?.into());
        }
        Ok(a)
    }
    /// En Excel el signo unario liga más que `^` (`-2^2` es 4) y `^` se asocia por la izquierda.
    pub(super) fn pot(&mut self) -> Result<Expr, String> {
        let mut a = self.unario()?;
        while *self.ver() == Tk::Op('^') {
            self.tomar();
            a = Expr::Bin(Op::Pot, a.into(), self.unario()?.into());
        }
        Ok(a)
    }
    pub(super) fn unario(&mut self) -> Result<Expr, String> {
        match self.ver() {
            Tk::Op('-') => {
                self.tomar();
                Ok(Expr::Neg(self.unario()?.into()))
            }
            Tk::Op('+') => {
                self.tomar();
                Ok(Expr::Mas(self.unario()?.into()))
            }
            _ => self.porcentaje(),
        }
    }
    pub(super) fn porcentaje(&mut self) -> Result<Expr, String> {
        let mut a = self.primario()?;
        while *self.ver() == Tk::Op('%') {
            self.tomar();
            a = Expr::Pct(a.into());
        }
        Ok(a)
    }
    pub(super) fn primario(&mut self) -> Result<Expr, String> {
        match self.tomar() {
            Tk::Num(n) => Ok(Expr::Num(n)),
            Tk::Cad(s) => Ok(Expr::Texto(s)),
            Tk::Err(e) => Ok(Expr::Error(e)),
            Tk::Abre => {
                let e = self.comparacion()?;
                if self.tomar() != Tk::Cierra {
                    return Err("Falta cerrar un paréntesis.".into());
                }
                Ok(e)
            }
            Tk::Hoja(h) => {
                let id = match self.tomar() {
                    Tk::Id(i) => i,
                    _ => return Err("Después de la hoja va una celda o un rango.".into()),
                };
                self.celda(Some(h), &id)
            }
            Tk::Id(id) => {
                if *self.ver() == Tk::Abre {
                    self.tomar();
                    let mut args = Vec::new();
                    if *self.ver() == Tk::Cierra {
                        self.tomar();
                        return Ok(Expr::Func(canonica(&id), args));
                    }
                    loop {
                        // argumento vacío (p. ej. SI(A1;;2)): se toma como vacío
                        if matches!(self.ver(), Tk::Sep | Tk::Cierra) {
                            args.push(Expr::Error("#EMPTY".into()));
                        } else {
                            args.push(self.comparacion()?);
                        }
                        match self.tomar() {
                            Tk::Sep => continue,
                            Tk::Cierra => break,
                            _ => {
                                return Err(
                                    "Faltan un separador o un paréntesis en los argumentos.".into(),
                                )
                            }
                        }
                    }
                    return Ok(Expr::Func(canonica(&id), args));
                }
                match canonica(&id).as_str() {
                    "TRUE" => return Ok(Expr::Bool(true)),
                    "FALSE" => return Ok(Expr::Bool(false)),
                    _ => {}
                }
                self.celda(None, &id)
            }
            Tk::Fin => Err("La fórmula está incompleta.".into()),
            _ => Err("Expresión no válida.".into()),
        }
    }
    /// Una celda (`B3`, `$B$3`) o un rango (`A1:B5`) que ya empezó con `id`.
    pub(super) fn celda(&mut self, hoja: Option<String>, id: &str) -> Result<Expr, String> {
        let (a, f0, c0) = ref_con_marcas(id)
            .ok_or_else(|| format!("«{id}» no es una celda ni una función válida (#NAME?)."))?;
        if *self.ver() == Tk::Op(':') {
            self.tomar();
            let Tk::Id(id2) = self.tomar() else {
                return Err("Después de «:» va otra celda.".into());
            };
            let (b, f1, c1) =
                ref_con_marcas(&id2).ok_or_else(|| format!("«{id2}» no es una celda."))?;
            let (fa, fb, ca, cb) = (f0.min(f1), f0.max(f1), c0.min(c1), c0.max(c1));
            return Ok(Expr::Rango {
                hoja,
                f0: fa,
                c0: ca,
                f1: fb,
                c1: cb,
                abs: [a.0, a.1, b.0, b.1],
            });
        }
        Ok(Expr::Ref {
            hoja,
            fila: f0,
            col: c0,
            abs_fila: a.0,
            abs_col: a.1,
        })
    }
}

/// `$B$3` → ((fila absoluta, columna absoluta), fila, columna)
pub(super) fn ref_con_marcas(id: &str) -> Option<((bool, bool), u32, u32)> {
    let (abs_c, r) = match id.strip_prefix('$') {
        Some(r) => (true, r),
        None => (false, id),
    };
    let letras = r.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (l, resto) = r.split_at(letras);
    let (abs_f, n) = match resto.strip_prefix('$') {
        Some(n) => (true, n),
        None => (false, resto),
    };
    let (f, c) = referencia(&format!("{}{}", l.to_uppercase(), n))?;
    Some(((abs_f, abs_c), f, c))
}

/// Analiza el texto de una fórmula (con o sin el «=» inicial).
pub fn analizar(texto: &str) -> Result<Expr, String> {
    let t = texto.trim();
    let t = t.strip_prefix('=').unwrap_or(t);
    if t.trim().is_empty() {
        return Err("La fórmula está vacía.".into());
    }
    let mut p = P {
        t: tokenizar(t)?,
        i: 0,
    };
    let e = p.comparacion()?;
    if *p.ver() != Tk::Fin {
        return Err("Sobra algo al final de la fórmula.".into());
    }
    Ok(e)
}
