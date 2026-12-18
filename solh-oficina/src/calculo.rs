//! Recálculo de un libro: valores de celdas, fórmulas analizadas, grafo de dependencias y recálculo incremental. Al cambiar una celda solo
//! se vuelven a evaluar las que dependen de ella (directa o indirectamente), en orden topológico; lo que forma un ciclo (o depende de él)
//! queda con el error `#CICLO!`. Las fórmulas que no se pueden analizar conservan el valor que traían en el archivo.
use crate::formula::{analizar, Evaluador, Expr, Origen};
use crate::hoja::{Celda, Libro, Valor};
use std::collections::{HashMap, HashSet, VecDeque};

pub type Pos = (usize, u32, u32);
const CICLO: &str = "#CICLO!";

/// Región que lee una fórmula: hoja y esquinas (fila 0, col 0, fila 1, col 1).
type Region = (usize, u32, u32, u32, u32);

/// Rangos más anchos que esto (p. ej. una fila entera) no se reparten por columna: van a una lista que se recorre entera.
const ANCHO_INDEXADO: u32 = 64;

/// Qué fórmulas leen cada celda a través de un rango (`SUMA(A1:A100)`). Antes era una lista que se recorría entera por cada celda que cambiaba, así que un libro con
/// muchos rangos (una columna de sumas acumuladas) recalculaba en tiempo cuadrático. Ahora cada rango se anota en un casillero por (hoja, columna) y la consulta mira solo
/// el casillero de la columna de la celda (más los pocos rangos muy anchos).
#[derive(Default)]
struct IndiceRangos {
    por_columna: HashMap<(usize, u32), Vec<(Region, Pos)>>,
    anchos: Vec<(Region, Pos)>,
}

impl IndiceRangos {
    fn agregar(&mut self, r: Region, p: Pos) {
        if r.4 - r.2 < ANCHO_INDEXADO {
            for c in r.2..=r.4 {
                self.por_columna.entry((r.0, c)).or_default().push((r, p));
            }
        } else {
            self.anchos.push((r, p));
        }
    }

    /// Quita los rangos de la fórmula `p` (sus regiones son `regs`).
    fn quitar(&mut self, p: Pos, regs: &[Region]) {
        for r in regs.iter().filter(|r| (r.1, r.2) != (r.3, r.4)) {
            if r.4 - r.2 < ANCHO_INDEXADO {
                for c in r.2..=r.4 {
                    if let Some(v) = self.por_columna.get_mut(&(r.0, c)) {
                        v.retain(|(_, f)| *f != p);
                        if v.is_empty() {
                            self.por_columna.remove(&(r.0, c));
                        }
                    }
                }
            } else {
                self.anchos.retain(|(_, f)| *f != p);
            }
        }
    }

    /// Las fórmulas que leen la celda `y` por un rango.
    fn que_leen(&self, y: Pos) -> impl Iterator<Item = Pos> + '_ {
        let dentro = move |(r, _): &&(Region, Pos)| {
            r.0 == y.0 && (r.1..=r.3).contains(&y.1) && (r.2..=r.4).contains(&y.2)
        };
        self.por_columna
            .get(&(y.0, y.2))
            .into_iter()
            .flatten()
            .filter(dentro)
            .chain(self.anchos.iter().filter(dentro))
            .map(|(_, f)| *f)
    }
}

pub struct Calculadora {
    pub libro: Libro,
    formulas: HashMap<Pos, (Expr, Vec<Region>)>,
    /// celda → fórmulas que la leen directamente
    dependientes: HashMap<Pos, Vec<Pos>>,
    /// fórmulas que leen un rango de más de una celda: (rango, fórmula)
    rangos: IndiceRangos,
    /// fórmulas que el motor no entiende: se conserva su valor
    sin_analizar: HashSet<Pos>,
    /// Fecha y hora (serie de Excel) que ven `TODAY` y `NOW`; por omisión la hora universal. Quien llama puede darla en hora local.
    pub ahora: Option<f64>,
}

/// Qué escribió el usuario en una celda.
#[derive(Debug, PartialEq)]
pub enum Entrada {
    Vacio,
    Valor(Valor),
    Formula(String),
}

/// Interpreta lo escrito en una celda: «=…» es una fórmula; un número (con coma o punto decimal), «50%», un lógico o texto; vacío la borra.
/// Un apóstrofo inicial fuerza texto.
pub fn interpretar(t: &str) -> Result<Entrada, String> {
    let s = t.trim_end_matches(['\r', '\n']);
    if s.trim().is_empty() {
        return Ok(Entrada::Vacio);
    }
    if let Some(r) = s.strip_prefix('\'') {
        return Ok(Entrada::Valor(Valor::Texto(r.to_string())));
    }
    if s.trim_start().starts_with('=') {
        let e = analizar(s).map_err(|m| format!("Fórmula no válida: {m}"))?;
        return Ok(Entrada::Formula(e.texto()));
    }
    let c = s.trim();
    let num = |x: &str| -> Option<f64> {
        let ok = !x.is_empty()
            && x.bytes().all(|b| {
                b.is_ascii_digit() || matches!(b, b'.' | b',' | b'-' | b'+' | b'e' | b'E')
            })
            && x.bytes().any(|b| b.is_ascii_digit());
        ok.then(|| x.replace(',', "."))
            .and_then(|y| y.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    };
    if let Some(n) = num(c) {
        return Ok(Entrada::Valor(Valor::Num(n)));
    }
    if let Some(n) = c.strip_suffix('%').and_then(|x| num(x.trim())) {
        return Ok(Entrada::Valor(Valor::Num(n / 100.0)));
    }
    match c.to_uppercase().as_str() {
        "TRUE" | "VERDADERO" => return Ok(Entrada::Valor(Valor::Bool(true))),
        "FALSE" | "FALSO" => return Ok(Entrada::Valor(Valor::Bool(false))),
        _ => {}
    }
    Ok(Entrada::Valor(Valor::Texto(s.to_string())))
}

impl Origen for Calculadora {
    fn valor(&self, h: usize, f: u32, c: u32) -> Valor {
        self.libro
            .hojas
            .get(h)
            .and_then(|x| x.celdas.get(&(f, c)))
            .map_or(Valor::Vacio, |x| x.valor.clone())
    }
    fn indice_hoja(&self, nombre: &str) -> Option<usize> {
        self.libro
            .hojas
            .iter()
            .position(|h| h.nombre.eq_ignore_ascii_case(nombre))
    }
    fn es_subtotal(&self, h: usize, f: u32, c: u32) -> bool {
        matches!(self.formulas.get(&(h, f, c)), Some((Expr::Func(n, _), _)) if n == "SUBTOTAL")
    }
    fn ahora(&self) -> f64 {
        self.ahora.unwrap_or_else(|| {
            let s = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |d| d.as_secs_f64());
            s / 86400.0 + 25569.0
        })
    }
}

impl Calculadora {
    pub fn nueva(libro: Libro) -> Calculadora {
        let mut c = Calculadora {
            libro,
            formulas: HashMap::new(),
            dependientes: HashMap::new(),
            rangos: IndiceRangos::default(),
            sin_analizar: HashSet::new(),
            ahora: None,
        };
        let pos: Vec<Pos> = c
            .libro
            .hojas
            .iter()
            .enumerate()
            .flat_map(|(h, hoja)| {
                hoja.celdas
                    .iter()
                    .filter_map(move |((f, col), x)| x.formula.as_ref().map(|_| (h, *f, *col)))
            })
            .collect();
        for p in pos {
            let Some(t) = c.libro.hojas[p.0]
                .celdas
                .get(&(p.1, p.2))
                .and_then(|x| x.formula.clone())
            else {
                continue;
            };
            match analizar(&t) {
                Ok(e) => c.registrar(p, e),
                Err(_) => {
                    c.sin_analizar.insert(p);
                }
            }
        }
        c
    }

    fn regiones(&self, h: usize, e: &Expr) -> Vec<Region> {
        let mut d = Vec::new();
        e.dependencias(&mut d);
        d.into_iter()
            .filter_map(|(hoja, f0, c0, f1, c1)| {
                let i = match hoja {
                    None => h,
                    Some(n) => self.indice_hoja(&n)?,
                };
                Some((i, f0, c0, f1, c1))
            })
            .collect()
    }

    fn registrar(&mut self, p: Pos, e: Expr) {
        let regs = self.regiones(p.0, &e);
        for r in &regs {
            if (r.1, r.2) == (r.3, r.4) {
                self.dependientes
                    .entry((r.0, r.1, r.2))
                    .or_default()
                    .push(p);
            } else {
                self.rangos.agregar(*r, p);
            }
        }
        self.formulas.insert(p, (e, regs));
    }

    fn olvidar(&mut self, p: Pos) {
        if let Some((_, regs)) = self.formulas.remove(&p) {
            for r in &regs {
                if (r.1, r.2) == (r.3, r.4) {
                    if let Some(v) = self.dependientes.get_mut(&(r.0, r.1, r.2)) {
                        v.retain(|x| *x != p);
                    }
                }
            }
            self.rangos.quitar(p, &regs);
        }
        self.sin_analizar.remove(&p);
    }

    fn leen(&self, y: Pos) -> Vec<Pos> {
        let mut v: Vec<Pos> = self.dependientes.get(&y).cloned().unwrap_or_default();
        v.extend(self.rangos.que_leen(y));
        v.sort_unstable();
        v.dedup();
        v
    }

    fn poner(&mut self, p: Pos, v: Valor) {
        let hoja = &mut self.libro.hojas[p.0].celdas;
        match hoja.get_mut(&(p.1, p.2)) {
            Some(c) => c.valor = v,
            None => {
                hoja.insert(
                    (p.1, p.2),
                    Celda {
                        valor: v,
                        formula: None,
                    },
                );
            }
        }
    }

    /// Recalcula las celdas que dependen de `semillas` (y las propias semillas que son fórmulas). Devuelve las que cambiaron de valor.
    fn recalcular(&mut self, semillas: &[Pos]) -> Vec<Pos> {
        let mut vistos: HashSet<Pos> = semillas.iter().copied().collect();
        let mut cola: VecDeque<Pos> = semillas.iter().copied().collect();
        let mut sucesores: HashMap<Pos, Vec<Pos>> = HashMap::new();
        while let Some(y) = cola.pop_front() {
            for x in self.leen(y) {
                sucesores.entry(y).or_default().push(x);
                if vistos.insert(x) {
                    cola.push_back(x);
                }
            }
        }
        let mut grado: HashMap<Pos, usize> = vistos.iter().map(|p| (*p, 0)).collect();
        for xs in sucesores.values() {
            for x in xs {
                *grado.get_mut(x).unwrap() += 1;
            }
        }
        let mut listos: VecDeque<Pos> = {
            let mut v: Vec<Pos> = grado
                .iter()
                .filter(|(_, g)| **g == 0)
                .map(|(p, _)| *p)
                .collect();
            v.sort_unstable();
            v.into()
        };
        let mut hechos = HashSet::new();
        let mut cambiadas = Vec::new();
        while let Some(p) = listos.pop_front() {
            hechos.insert(p);
            if let Some((e, _)) = self.formulas.get(&p) {
                // una fórmula que apunta a una celda vacía vale 0, como en Excel
                let calculado = Evaluador {
                    origen: &*self,
                    hoja: p.0,
                }
                .evaluar(e);
                let nuevo = if calculado == Valor::Vacio {
                    Valor::Num(0.0)
                } else {
                    calculado
                };
                if self.valor(p.0, p.1, p.2) != nuevo {
                    cambiadas.push(p);
                }
                self.poner(p, nuevo);
            }
            for x in sucesores.get(&p).into_iter().flatten() {
                let g = grado.get_mut(x).unwrap();
                *g -= 1;
                if *g == 0 {
                    listos.push_back(*x);
                }
            }
        }
        // lo que quedó sin evaluar forma un ciclo o depende de uno
        let mut atrapadas: Vec<Pos> = vistos.difference(&hechos).copied().collect();
        atrapadas.sort_unstable();
        for p in atrapadas {
            if self.formulas.contains_key(&p) {
                if self.valor(p.0, p.1, p.2) != Valor::Error(CICLO.into()) {
                    cambiadas.push(p);
                }
                self.poner(p, Valor::Error(CICLO.into()));
            }
        }
        cambiadas
    }

    /// Recalcula todas las fórmulas del libro, descartando los valores guardados. Sirve para comprobar el motor contra un archivo.
    pub fn recalcular_todo(&mut self) -> Vec<Pos> {
        // las hojas de partida son las celdas que ninguna fórmula lee por derivar; se recalcula desde todas las celdas con fórmula
        let mut todas: Vec<Pos> = self.formulas.keys().copied().collect();
        todas.sort_unstable();
        // se siembran todas las fórmulas: las que dependen de otras reciben el orden correcto por el grafo
        let semillas: Vec<Pos> = todas.clone();
        self.recalcular(&semillas)
    }

    /// Escribe `entrada` en una celda (como la tipearía el usuario) y recalcula lo que depende de ella. Devuelve todas las celdas cuyo
    /// valor cambió, empezando por la editada.
    pub fn establecer(
        &mut self,
        hoja: usize,
        fila: u32,
        col: u32,
        entrada: &str,
    ) -> Result<Vec<Pos>, String> {
        if hoja >= self.libro.hojas.len() {
            return Err("No existe esa hoja.".into());
        }
        if fila >= 1_048_576 || col >= 16_384 {
            return Err("La celda está fuera de la hoja.".into());
        }
        let e = interpretar(entrada)?;
        let p = (hoja, fila, col);
        self.olvidar(p);
        match e {
            Entrada::Vacio => {
                self.libro.hojas[hoja].celdas.remove(&(fila, col));
            }
            Entrada::Valor(v) => {
                self.libro.hojas[hoja].celdas.insert(
                    (fila, col),
                    Celda {
                        valor: v,
                        formula: None,
                    },
                );
            }
            Entrada::Formula(t) => {
                let expr = analizar(&t).map_err(|m| format!("Fórmula no válida: {m}"))?;
                self.libro.hojas[hoja].celdas.insert(
                    (fila, col),
                    Celda {
                        valor: Valor::Vacio,
                        formula: Some(t),
                    },
                );
                self.registrar(p, expr);
            }
        }
        let mut cambiadas = self.recalcular(&[p]);
        cambiadas.retain(|x| *x != p);
        cambiadas.insert(0, p);
        Ok(cambiadas)
    }
}



