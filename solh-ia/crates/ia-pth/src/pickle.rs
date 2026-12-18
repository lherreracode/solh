//! Un intérprete de pickle **restringido**: solo entiende lo que `torch.save` escribe en un `state_dict` y nada más.
//!
//! Un pickle normal puede ejecutar código arbitrario (`GLOBAL` + `REDUCE` llaman a cualquier función de Python). Este intérprete no
//! ejecuta nada: construye valores de Rust y rechaza todo lo que no reconoce. Las defensas son:
//!
//! - Lista blanca de operaciones (`INST`, `OBJ`, `NEWOBJ`, `EXT*`, `PERSID`, `GET`… no existen) y de globales: `collections.OrderedDict`,
//!   `torch._utils._rebuild_tensor_v2`, `torch._utils._rebuild_parameter` y los `torch.*Storage`.
//! - `REDUCE` solo con esos tres callables y con la forma exacta de argumentos que usa PyTorch; `BUILD` solo sobre diccionarios.
//! - Límites duros: tamaño del pickle, profundidad (64), pila, memo, y un presupuesto de peso para las referencias del memo (frena las
//!   «bombas de referencias» que duplican un valor en cada paso).
//! - Los tensores deben ser contiguos y caber en su almacenamiento.
use std::collections::HashMap;

use crate::error::{pickle, Resultado};

pub const MAX_PICKLE: usize = 16 << 20;
const MAX_CADENA: usize = 1 << 20;
const MAX_MEMO: usize = 1 << 20;
const MAX_PILA: usize = 1 << 20;
const MAX_PROFUNDIDAD: u16 = 64;
const MAX_PESO: usize = 2 << 20;
const MAX_DIMENSIONES: usize = 16;
const MAX_ELEMENTOS: u64 = 1 << 40;

/// Tipo de los números de un almacenamiento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dtipo {
    F64,
    F32,
    F16,
    BF16,
    I64,
    I32,
    I16,
    I8,
    U8,
    Bool,
}

impl Dtipo {
    pub fn bytes(self) -> usize {
        match self {
            Self::F64 | Self::I64 => 8,
            Self::F32 | Self::I32 => 4,
            Self::F16 | Self::BF16 | Self::I16 => 2,
            Self::I8 | Self::U8 | Self::Bool => 1,
        }
    }

    fn de_almacen(nombre: &str) -> Option<Self> {
        Some(match nombre {
            "DoubleStorage" => Self::F64,
            "FloatStorage" => Self::F32,
            "HalfStorage" => Self::F16,
            "BFloat16Storage" => Self::BF16,
            "LongStorage" => Self::I64,
            "IntStorage" => Self::I32,
            "ShortStorage" => Self::I16,
            "CharStorage" => Self::I8,
            "ByteStorage" => Self::U8,
            "BoolStorage" => Self::Bool,
            _ => return None,
        })
    }
}

/// Los únicos globales que se aceptan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Global {
    DiccOrdenado,
    ReconstruirTensor,
    ReconstruirParametro,
    Almacen(Dtipo),
}

/// Un almacenamiento persistente: los bytes viven en `data/<clave>` del ZIP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Almacen {
    pub clave: String,
    pub dtype: Dtipo,
    pub numel: usize,
}

/// Un tensor tal como lo describe el pickle (los datos están en el ZIP).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TensorPickle {
    pub clave: String,
    pub dtype: Dtipo,
    /// Cuántos elementos tiene el almacenamiento completo.
    pub numel_almacen: usize,
    /// Desde qué elemento del almacenamiento empieza.
    pub offset: usize,
    pub forma: Vec<usize>,
}

impl TensorPickle {
    pub fn numel(&self) -> usize {
        self.forma.iter().product()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Valor {
    Nada,
    Bool(bool),
    Int(i64),
    Real(f64),
    Texto(String),
    Tupla(Vec<Valor>),
    Lista(Vec<Valor>),
    Dicc(Vec<(String, Valor)>),
    Tensor(TensorPickle),
    #[doc(hidden)]
    Global(Global),
    #[doc(hidden)]
    Almacen(Almacen),
}

impl Valor {
    /// Cuánto «pesa» al copiarlo del memo.
    fn peso(&self) -> usize {
        match self {
            Self::Texto(t) => 1 + t.len() / 64,
            Self::Tupla(v) | Self::Lista(v) => 1 + v.iter().map(Self::peso).sum::<usize>(),
            Self::Dicc(v) => {
                1 + v
                    .iter()
                    .map(|(k, v)| k.len() / 64 + v.peso())
                    .sum::<usize>()
            }
            Self::Tensor(t) => 1 + t.forma.len() + t.clave.len() / 64,
            Self::Almacen(a) => 1 + a.clave.len() / 64,
            _ => 1,
        }
    }
}

/// Un valor en la pila con su profundidad de anidado.
struct Elem {
    v: Valor,
    p: u16,
}

fn recortar(s: &str) -> String {
    s.chars().take(60).collect()
}

fn global_permitido(modulo: &str, nombre: &str) -> Resultado<Global> {
    match (modulo, nombre) {
        ("collections", "OrderedDict") => Ok(Global::DiccOrdenado),
        ("torch._utils", "_rebuild_tensor_v2") => Ok(Global::ReconstruirTensor),
        ("torch._utils", "_rebuild_parameter") => Ok(Global::ReconstruirParametro),
        ("torch", n) => Dtipo::de_almacen(n)
            .map(Global::Almacen)
            .ok_or_else(|| global_no(modulo, nombre)),
        _ => Err(global_no(modulo, nombre)),
    }
}

fn global_no(modulo: &str, nombre: &str) -> crate::Error {
    pickle(format!(
        "global no permitido: {}.{} (IA LH no ejecuta código de los modelos)",
        recortar(modulo),
        recortar(nombre)
    ))
}

struct Lector<'a> {
    datos: &'a [u8],
    pos: usize,
}

impl<'a> Lector<'a> {
    fn tomar(&mut self, n: usize) -> Resultado<&'a [u8]> {
        let fin = self.pos.checked_add(n).filter(|&f| f <= self.datos.len());
        let fin = fin.ok_or_else(|| pickle("pickle cortado"))?;
        let r = &self.datos[self.pos..fin];
        self.pos = fin;
        Ok(r)
    }

    fn u8(&mut self) -> Resultado<u8> {
        Ok(self.tomar(1)?[0])
    }

    fn u16(&mut self) -> Resultado<u16> {
        let b = self.tomar(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Resultado<u32> {
        let b = self.tomar(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// Hasta el próximo salto de línea (sin incluirlo), con tope de largo.
    fn linea(&mut self) -> Resultado<&'a str> {
        let resto = &self.datos[self.pos..];
        let n = resto
            .iter()
            .take(129)
            .position(|&b| b == b'\n')
            .ok_or_else(|| pickle("nombre de global sin terminar o demasiado largo"))?;
        self.pos += n + 1;
        std::str::from_utf8(&resto[..n]).map_err(|_| pickle("nombre de global que no es UTF-8"))
    }

    fn texto(&mut self, n: usize) -> Resultado<String> {
        if n > MAX_CADENA {
            return Err(pickle("texto demasiado largo"));
        }
        let b = self.tomar(n)?;
        std::str::from_utf8(b)
            .map(str::to_owned)
            .map_err(|_| pickle("texto que no es UTF-8"))
    }
}

struct Maquina<'a> {
    c: Lector<'a>,
    pila: Vec<Elem>,
    marcas: Vec<usize>,
    /// `None`: un contenedor mutable (no se puede copiar por referencia).
    memo: HashMap<usize, Option<Elem>>,
    peso: usize,
}

fn profundidad(p: u16) -> Resultado<u16> {
    let p = p.saturating_add(1);
    if p > MAX_PROFUNDIDAD {
        return Err(pickle("anidado demasiado profundo"));
    }
    Ok(p)
}

impl Maquina<'_> {
    fn empujar(&mut self, v: Valor, p: u16) -> Resultado<()> {
        if self.pila.len() >= MAX_PILA {
            return Err(pickle("pila demasiado grande"));
        }
        self.pila.push(Elem { v, p });
        Ok(())
    }

    /// Saca el tope, sin pasar de la marca abierta.
    fn sacar(&mut self) -> Resultado<Elem> {
        if self.marcas.last().is_some_and(|&m| self.pila.len() <= m) {
            return Err(pickle("la operación saca valores de más allá de su marca"));
        }
        self.pila.pop().ok_or_else(|| pickle("pila vacía"))
    }

    /// Todo lo apilado desde la última marca, y la marca se cierra.
    fn sacar_marca(&mut self) -> Resultado<Vec<Elem>> {
        let m = self.marcas.pop().ok_or_else(|| pickle("falta la marca"))?;
        Ok(self.pila.split_off(m))
    }

    fn tope(&mut self) -> Resultado<&mut Elem> {
        if self.marcas.last().is_some_and(|&m| self.pila.len() <= m) {
            return Err(pickle("la operación mira más allá de su marca"));
        }
        self.pila.last_mut().ok_or_else(|| pickle("pila vacía"))
    }

    fn tupla(items: Vec<Elem>) -> Resultado<(Valor, u16)> {
        let p = profundidad(items.iter().map(|e| e.p).max().unwrap_or(0))?;
        Ok((Valor::Tupla(items.into_iter().map(|e| e.v).collect()), p))
    }

    fn poner_memo(&mut self, idx: usize) -> Resultado<()> {
        if idx >= MAX_MEMO {
            return Err(pickle("memo fuera de rango"));
        }
        let t = self.tope()?;
        let (guardado, peso) = match &t.v {
            Valor::Dicc(_) | Valor::Lista(_) => (None, 0),
            v => (
                Some(Elem {
                    v: v.clone(),
                    p: t.p,
                }),
                v.peso(),
            ),
        };
        self.peso += peso;
        if self.peso > MAX_PESO {
            return Err(pickle("demasiadas referencias repetidas"));
        }
        self.memo.insert(idx, guardado);
        Ok(())
    }

    fn traer_memo(&mut self, idx: usize) -> Resultado<()> {
        let e = match self.memo.get(&idx) {
            Some(Some(e)) => Elem {
                v: e.v.clone(),
                p: e.p,
            },
            Some(None) => {
                return Err(pickle(
                    "referencia compartida a un diccionario o lista (no soportado)",
                ))
            }
            None => return Err(pickle("referencia a un valor que no existe")),
        };
        self.peso += e.v.peso();
        if self.peso > MAX_PESO {
            return Err(pickle("demasiadas referencias repetidas"));
        }
        self.empujar(e.v, e.p)
    }

    fn reducir(&mut self) -> Resultado<()> {
        let args = self.sacar()?;
        let f = self.sacar()?;
        let Valor::Tupla(args) = args.v else {
            return Err(pickle("REDUCE con argumentos que no son una tupla"));
        };
        let Valor::Global(g) = f.v else {
            return Err(pickle("REDUCE sobre algo que no es un global permitido"));
        };
        let r = match g {
            Global::DiccOrdenado if args.is_empty() => Valor::Dicc(Vec::new()),
            Global::ReconstruirTensor => Valor::Tensor(reconstruir(&args)?),
            Global::ReconstruirParametro => match args.as_slice() {
                [Valor::Tensor(t), Valor::Bool(_), Valor::Dicc(h)] if h.is_empty() => {
                    Valor::Tensor(t.clone())
                }
                _ => return Err(pickle("_rebuild_parameter con argumentos inesperados")),
            },
            _ => return Err(pickle("llamada a un global con argumentos inesperados")),
        };
        self.empujar(r, 1)
    }

    fn almacen_persistente(&mut self) -> Resultado<()> {
        let pid = self.sacar()?;
        let Valor::Tupla(pid) = pid.v else {
            return Err(pickle("identificador persistente que no es una tupla"));
        };
        let (tipo, clave, n) = match pid.as_slice() {
            [Valor::Texto(s), Valor::Global(Global::Almacen(d)), Valor::Texto(clave), Valor::Texto(_), Valor::Int(n)]
                if s == "storage" =>
            {
                (*d, clave, *n)
            }
            [Valor::Texto(s), Valor::Global(Global::Almacen(d)), Valor::Texto(clave), Valor::Texto(_), Valor::Int(n), Valor::Nada]
                if s == "storage" =>
            {
                (*d, clave, *n)
            }
            _ => return Err(pickle("identificador persistente inesperado")),
        };
        let numel = usize::try_from(n)
            .ok()
            .filter(|&n| n as u64 <= MAX_ELEMENTOS)
            .ok_or_else(|| pickle("tamaño de almacenamiento inválido"))?;
        self.empujar(
            Valor::Almacen(Almacen {
                clave: clave.clone(),
                dtype: tipo,
                numel,
            }),
            1,
        )
    }

    /// Ejecuta una operación; `Some` solo en STOP.
    fn paso(&mut self) -> Resultado<Option<Valor>> {
        let op = self.c.u8()?;
        match op {
            0x80 => {
                let v = self.c.u8()?;
                if !(2..=5).contains(&v) {
                    return Err(pickle(format!("protocolo {v} no soportado")));
                }
            }
            0x95 => {
                self.c.tomar(8)?;
            }
            b'.' => {
                let r = self.sacar()?;
                if !self.pila.is_empty() || !self.marcas.is_empty() {
                    return Err(pickle("sobran valores al terminar"));
                }
                return Ok(Some(r.v));
            }
            b'N' => self.empujar(Valor::Nada, 0)?,
            0x88 => self.empujar(Valor::Bool(true), 0)?,
            0x89 => self.empujar(Valor::Bool(false), 0)?,
            b'K' => {
                let n = self.c.u8()?;
                self.empujar(Valor::Int(i64::from(n)), 0)?;
            }
            b'M' => {
                let n = self.c.u16()?;
                self.empujar(Valor::Int(i64::from(n)), 0)?;
            }
            b'J' => {
                let n = self.c.u32()? as i32;
                self.empujar(Valor::Int(i64::from(n)), 0)?;
            }
            0x8a => {
                let n = self.c.u8()? as usize;
                if n > 8 {
                    return Err(pickle("entero demasiado grande"));
                }
                let b = self.c.tomar(n)?;
                let mut v = [0u8; 8];
                v[..n].copy_from_slice(b);
                if n > 0 && b[n - 1] & 0x80 != 0 {
                    v[n..].fill(0xFF);
                }
                self.empujar(Valor::Int(i64::from_le_bytes(v)), 0)?;
            }
            b'G' => {
                let b = self.c.tomar(8)?;
                let mut v = [0u8; 8];
                v.copy_from_slice(b);
                self.empujar(Valor::Real(f64::from_be_bytes(v)), 0)?;
            }
            b'X' => {
                let n = self.c.u32()? as usize;
                let t = self.c.texto(n)?;
                self.empujar(Valor::Texto(t), 0)?;
            }
            0x8c => {
                let n = self.c.u8()? as usize;
                let t = self.c.texto(n)?;
                self.empujar(Valor::Texto(t), 0)?;
            }
            b'(' => {
                self.marcas.push(self.pila.len());
            }
            b')' => self.empujar(Valor::Tupla(Vec::new()), 1)?,
            b']' => self.empujar(Valor::Lista(Vec::new()), 1)?,
            b'}' => self.empujar(Valor::Dicc(Vec::new()), 1)?,
            b't' => {
                let items = self.sacar_marca()?;
                let (v, p) = Self::tupla(items)?;
                self.empujar(v, p)?;
            }
            0x85..=0x87 => {
                let mut items = Vec::new();
                for _ in 0..(op - 0x84) {
                    items.push(self.sacar()?);
                }
                items.reverse();
                let (v, p) = Self::tupla(items)?;
                self.empujar(v, p)?;
            }
            b'a' => {
                let x = self.sacar()?;
                let p = profundidad(x.p)?;
                let t = self.tope()?;
                let Valor::Lista(l) = &mut t.v else {
                    return Err(pickle("APPEND sobre algo que no es una lista"));
                };
                l.push(x.v);
                t.p = t.p.max(p);
            }
            b'e' => {
                let items = self.sacar_marca()?;
                let p = items.iter().map(|e| e.p).max().map_or(Ok(0), profundidad)?;
                let t = self.tope()?;
                let Valor::Lista(l) = &mut t.v else {
                    return Err(pickle("APPENDS sobre algo que no es una lista"));
                };
                l.extend(items.into_iter().map(|e| e.v));
                t.p = t.p.max(p);
            }
            b's' => {
                let v = self.sacar()?;
                let k = self.sacar()?;
                self.poner_par(k, v)?;
            }
            b'u' => {
                let items = self.sacar_marca()?;
                if !items.len().is_multiple_of(2) {
                    return Err(pickle("SETITEMS con un número impar de elementos"));
                }
                let mut it = items.into_iter();
                while let (Some(k), Some(v)) = (it.next(), it.next()) {
                    self.poner_par(k, v)?;
                }
            }
            b'b' => {
                let estado = self.sacar()?;
                let t = self.tope()?;
                if !matches!((&t.v, &estado.v), (Valor::Dicc(_), Valor::Dicc(_))) {
                    return Err(pickle("BUILD solo se acepta sobre diccionarios"));
                }
            }
            b'q' => {
                let i = self.c.u8()? as usize;
                self.poner_memo(i)?;
            }
            b'r' => {
                let i = self.c.u32()? as usize;
                self.poner_memo(i)?;
            }
            0x94 => {
                let i = self.memo.len();
                self.poner_memo(i)?;
            }
            b'h' => {
                let i = self.c.u8()? as usize;
                self.traer_memo(i)?;
            }
            b'j' => {
                let i = self.c.u32()? as usize;
                self.traer_memo(i)?;
            }
            b'c' => {
                let modulo = self.c.linea()?;
                let nombre = self.c.linea()?;
                let g = global_permitido(modulo, nombre)?;
                self.empujar(Valor::Global(g), 0)?;
            }
            0x93 => {
                let nombre = self.sacar()?;
                let modulo = self.sacar()?;
                let (Valor::Texto(m), Valor::Texto(n)) = (&modulo.v, &nombre.v) else {
                    return Err(pickle("STACK_GLOBAL con algo que no es texto"));
                };
                let g = global_permitido(m, n)?;
                self.empujar(Valor::Global(g), 0)?;
            }
            b'R' => self.reducir()?,
            b'Q' => self.almacen_persistente()?,
            otro => {
                return Err(pickle(format!(
                    "operación no permitida (0x{otro:02x}): IA LH solo lee el formato de torch.save"
                )))
            }
        }
        Ok(None)
    }

    fn poner_par(&mut self, k: Elem, v: Elem) -> Resultado<()> {
        let Valor::Texto(clave) = k.v else {
            return Err(pickle("clave de diccionario que no es texto"));
        };
        let p = profundidad(v.p)?;
        let t = self.tope()?;
        let Valor::Dicc(d) = &mut t.v else {
            return Err(pickle("SETITEM sobre algo que no es un diccionario"));
        };
        d.push((clave, v.v));
        t.p = t.p.max(p);
        Ok(())
    }
}

/// Argumentos de `_rebuild_tensor_v2(storage, offset, size, stride, requires_grad, backward_hooks[, metadata])`.
fn reconstruir(args: &[Valor]) -> Resultado<TensorPickle> {
    let [Valor::Almacen(alm), Valor::Int(offset), Valor::Tupla(size), Valor::Tupla(stride), Valor::Bool(_), Valor::Dicc(hooks), resto @ ..] =
        args
    else {
        return Err(pickle("_rebuild_tensor_v2 con argumentos inesperados"));
    };
    if !hooks.is_empty()
        || resto.len() > 1
        || resto
            .iter()
            .any(|m| !matches!(m, Valor::Nada | Valor::Dicc(_)))
    {
        return Err(pickle("_rebuild_tensor_v2 con argumentos inesperados"));
    }
    let entero = |v: &Valor| match v {
        Valor::Int(n) if *n >= 0 => Ok(*n as u64),
        _ => Err(pickle("dimensión o paso inválido")),
    };
    if size.len() > MAX_DIMENSIONES || stride.len() != size.len() {
        return Err(pickle("forma del tensor inválida"));
    }
    let forma = size.iter().map(entero).collect::<Resultado<Vec<_>>>()?;
    let pasos = stride.iter().map(entero).collect::<Resultado<Vec<_>>>()?;
    let numel = forma
        .iter()
        .try_fold(1u64, |a, &d| a.checked_mul(d))
        .filter(|&n| n <= MAX_ELEMENTOS && usize::try_from(n).is_ok())
        .ok_or_else(|| pickle("tensor demasiado grande"))?;
    // Solo tensores contiguos: un paso distinto significaría una vista (transpuesta, recortada…) que no se copia a ciegas.
    let mut esperado = 1u64;
    for (&d, &p) in forma.iter().zip(&pasos).rev() {
        if d != 1 && p != esperado && numel != 0 {
            return Err(pickle(
                "tensor no contiguo (con pasos propios): no se soporta",
            ));
        }
        esperado = esperado.saturating_mul(d.max(1));
    }
    let offset = u64::try_from(*offset).map_err(|_| pickle("offset negativo"))?;
    if offset
        .checked_add(numel)
        .is_none_or(|fin| fin > alm.numel as u64)
    {
        return Err(pickle("el tensor se sale de su almacenamiento"));
    }
    Ok(TensorPickle {
        clave: alm.clave.clone(),
        dtype: alm.dtype,
        numel_almacen: alm.numel,
        offset: offset as usize,
        forma: forma
            .into_iter()
            .map(|d| usize::try_from(d).map_err(|_| pickle("dimensión demasiado grande")))
            .collect::<Resultado<_>>()?,
    })
}

/// Lee un pickle de `torch.save`. Devuelve el valor de más arriba; nunca ejecuta nada.
pub fn leer(datos: &[u8]) -> Resultado<Valor> {
    if datos.len() > MAX_PICKLE {
        return Err(pickle("el pickle es demasiado grande"));
    }
    let mut m = Maquina {
        c: Lector { datos, pos: 0 },
        pila: Vec::new(),
        marcas: Vec::new(),
        memo: HashMap::new(),
        peso: 0,
    };
    loop {
        if let Some(v) = m.paso()? {
            return Ok(v);
        }
    }
}
