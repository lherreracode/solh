//! `Motor` (dueño del contexto Vulkan) y `Tensor` (vista sobre un almacenamiento compartido en la GPU).
//!
//! Cada operación graba un lote y lo envía sin esperar: el resultado queda en la GPU y las siguientes operaciones se ordenan con
//! las barreras de `ia-vulkan`. Solo `a_f32`, `a_u32` y `a_bytes` esperan, porque traen los datos al host.
//!
//! Todo el cálculo es en f32. Los pesos pueden estar en f16 o bf16 (matmul, RMSNorm y embedding los decodifican al leer); M8 agrega
//! kernels en f16 nativo.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use ia_shaders::Shader;
use ia_vulkan::{BufferId, Contexto, Kernel, Opciones, Uso};

use crate::dtype::{self, DType};
use crate::error::{Error, Resultado};
use crate::forma::{Forma, MAX_RANGO_GPU};

static MOTORES: AtomicU64 = AtomicU64::new(1);

/// Buffer de la GPU compartido por las vistas. Al soltar la última, el buffer vuelve al motor (que lo libera en la próxima operación).
struct Almacen {
    id: Option<BufferId>,
    /// Elementos que entran en el buffer.
    capacidad: usize,
    motor: u64,
    soltados: Rc<RefCell<Vec<BufferId>>>,
}

impl Drop for Almacen {
    fn drop(&mut self) {
        if let Some(id) = self.id.take() {
            self.soltados.borrow_mut().push(id);
        }
    }
}

/// Un tensor: almacenamiento compartido, forma y tipo. Clonarlo es barato (comparte los datos).
/// Los pesos de una capa lineal en 4 bits (formato q4, `docs/cuantizacion.md`), en la GPU.
#[derive(Clone)]
pub struct PesoQ4 {
    pub n: usize,
    pub k: usize,
    pub grupo: usize,
    /// U32 [n, k / 8]: 8 valores de 4 bits por palabra.
    valores: Tensor,
    /// F16 [n, k / grupo].
    escalas: Tensor,
    minimos: Tensor,
}

impl PesoQ4 {
    /// Bytes que ocupa en la VRAM.
    pub fn bytes(&self) -> usize {
        self.n * self.k / 2 + 2 * self.n * (self.k / self.grupo) * 2
    }
}

#[derive(Clone)]
pub struct Tensor {
    almacen: Rc<Almacen>,
    forma: Forma,
    dtype: DType,
}

impl std::fmt::Debug for Tensor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tensor({:?}, {:?})", self.dtype, self.forma)
    }
}

impl Tensor {
    pub fn dims(&self) -> &[usize] {
        self.forma.dims()
    }

    pub fn forma(&self) -> &Forma {
        &self.forma
    }

    pub fn dtype(&self) -> DType {
        self.dtype
    }

    pub fn numel(&self) -> usize {
        self.forma.numel()
    }

    fn vista(&self, forma: Forma) -> Self {
        Self {
            almacen: self.almacen.clone(),
            forma,
            dtype: self.dtype,
        }
    }

    pub fn transponer(&self, a: usize, b: usize) -> Resultado<Self> {
        Ok(self.vista(self.forma.transponer(a, b)?))
    }

    pub fn recortar(&self, dim: usize, desde: usize, hasta: usize) -> Resultado<Self> {
        Ok(self.vista(self.forma.recortar(dim, desde, hasta)?))
    }

    pub fn expandir(&self, dims: &[usize]) -> Resultado<Self> {
        Ok(self.vista(self.forma.expandir(dims)?))
    }

    /// Mismos datos con otras dimensiones (la forma tiene que ser contigua; si no, usar `Motor::contiguo` antes).
    pub fn redimensionar(&self, dims: &[usize]) -> Resultado<Self> {
        Ok(self.vista(self.forma.redimensionar(dims)?))
    }

    fn id(&self) -> Option<BufferId> {
        self.almacen.id
    }
}

fn u(x: usize, que: &str) -> Resultado<u32> {
    u32::try_from(x).map_err(|_| Error::Forma(format!("{que} ({x}) no entra en 32 bits")))
}

fn kernel(s: &Shader) -> Kernel {
    Kernel {
        nombre: s.nombre,
        spirv: s.spirv,
        entrada: s.entrada,
        buffers: s.buffers,
        push_constants: s.push_constants,
    }
}

fn push(valores: &[u32]) -> Vec<u8> {
    valores.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Workgroups para `n`: si pasa de 65535 se reparte en y (los kernels usan `lineal`).
fn grilla(n: u32) -> [u32; 3] {
    const MAX: u32 = 65_535;
    if n <= MAX {
        [n.max(1), 1, 1]
    } else {
        [MAX, n.div_ceil(MAX), 1]
    }
}

fn exigir(t: &Tensor, dtype: DType, que: &str) -> Resultado<()> {
    if t.dtype != dtype {
        return Err(Error::Tipo(format!(
            "{que}: hace falta {dtype:?} y es {:?}",
            t.dtype
        )));
    }
    Ok(())
}

fn exigir_flotante(t: &Tensor, que: &str) -> Resultado<()> {
    if !t.dtype.es_flotante() {
        return Err(Error::Tipo(format!(
            "{que}: hace falta un tipo flotante y es {:?}",
            t.dtype
        )));
    }
    Ok(())
}

/// Operación de `elemental.wgsl`.
#[derive(Clone, Copy)]
enum OpElemental {
    Suma = 0,
    Producto = 1,
    Copia = 2,
    SwiGlu = 3,
    Silu = 4,
    GeGlu = 5,
}

#[derive(Clone, Copy, PartialEq)]
enum OpFila {
    RmsNorm = 0,
    Softmax = 1,
    Suma = 2,
    Maximo = 3,
    Argmax = 4,
}

/// Atención: con menos filas (tokens × cabezas) que esto, las claves se reparten entre workgroups (split-K), en hasta `MAX_PARTES`.
const FILAS_SPLIT_K: usize = 128;
const MAX_PARTES: usize = 64;
/// Atención: desde cuántos tokens de q se usa el kernel por tiles (`atencion_tiles`, de a 32 tokens).
const MIN_TQ_TILES: usize = 16;
/// Operaciones del lote diferido antes de enviarlo sin esperar a una lectura.
const MAX_DIFERIDAS: usize = 32;

pub struct Motor {
    ctx: Contexto,
    id: u64,
    soltados: Rc<RefCell<Vec<BufferId>>>,
}

impl Motor {
    pub fn nuevo(ctx: Contexto) -> Self {
        Self {
            ctx,
            id: MOTORES.fetch_add(1, Ordering::Relaxed),
            soltados: Rc::default(),
        }
    }

    pub fn abrir(opciones: &Opciones) -> Resultado<Self> {
        Ok(Self::nuevo(Contexto::abrir(opciones)?))
    }

    pub fn contexto(&mut self) -> &mut Contexto {
        &mut self.ctx
    }

    /// Libera los buffers de los tensores que se soltaron.
    fn recoger(&mut self) -> Resultado<()> {
        let soltados: Vec<BufferId> = self.soltados.borrow_mut().drain(..).collect();
        for id in soltados {
            self.ctx.liberar(id)?;
        }
        Ok(())
    }

    fn propio(&self, t: &Tensor) -> Resultado<()> {
        if t.almacen.motor != self.id {
            return Err(Error::Forma("el tensor es de otro motor".into()));
        }
        // por construcción la forma entra en el almacenamiento; se comprueba igual antes de pasarle offsets a un kernel
        if t.forma.alcance() > t.almacen.capacidad {
            return Err(Error::Forma(format!(
                "la vista {:?} se sale de su almacenamiento ({} elementos)",
                t.forma, t.almacen.capacidad
            )));
        }
        Ok(())
    }

    fn nuevo_tensor(&mut self, dims: &[usize], dtype: DType) -> Resultado<Tensor> {
        self.recoger()?;
        let forma = Forma::contigua(dims)?;
        let n = forma.numel();
        let id = if n == 0 {
            None
        } else {
            Some(
                self.ctx
                    .crear_buffer(dtype.bytes_buffer(n)?, Uso::Dispositivo)?,
            )
        };
        Ok(Tensor {
            almacen: Rc::new(Almacen {
                id,
                capacidad: n,
                motor: self.id,
                soltados: self.soltados.clone(),
            }),
            forma,
            dtype,
        })
    }

    fn lanzar(
        &mut self,
        s: &Shader,
        buffers: &[BufferId],
        p: &[u32],
        grupos: [u32; 3],
    ) -> Resultado<()> {
        let k = kernel(s);
        self.grabar(|lote| lote.despachar(&k, buffers, &push(p), grupos))
    }

    /// Graba en el lote diferido del contexto: las operaciones se acumulan y salen juntas cuando hay que leer o esperar, o cada
    /// `MAX_DIFERIDAS` para que la GPU empiece mientras se graba el resto (M8: un envío por operación costaba más que los kernels).
    fn grabar(
        &mut self,
        f: impl FnOnce(&mut ia_vulkan::Lote) -> ia_vulkan::Resultado<()>,
    ) -> Resultado<()> {
        let mut lote = self.ctx.diferido()?;
        f(&mut lote)?;
        if lote.operaciones() >= MAX_DIFERIDAS {
            lote.enviar()?;
        }
        Ok(())
    }

    // ---- crear y leer ----

    /// Tensor a partir de valores f32, guardado en `dtype` (f32, f16 o bf16; la conversión redondea al par más cercano).
    pub fn desde(&mut self, dims: &[usize], dtype: DType, valores: &[f32]) -> Resultado<Tensor> {
        let t = self.nuevo_tensor(dims, dtype)?;
        if valores.len() != t.numel() {
            return Err(Error::Forma(format!(
                "{} valores para {dims:?} ({} elementos)",
                valores.len(),
                t.numel()
            )));
        }
        if let Some(id) = t.id() {
            let bytes = dtype::codificar(valores, dtype)?;
            self.ctx.subir(id, 0, &bytes)?;
        }
        Ok(t)
    }

    pub fn desde_f32(&mut self, dims: &[usize], valores: &[f32]) -> Resultado<Tensor> {
        self.desde(dims, DType::F32, valores)
    }

    pub fn desde_u32(&mut self, dims: &[usize], valores: &[u32]) -> Resultado<Tensor> {
        let t = self.nuevo_tensor(dims, DType::U32)?;
        if valores.len() != t.numel() {
            return Err(Error::Forma(format!(
                "{} valores para {dims:?} ({} elementos)",
                valores.len(),
                t.numel()
            )));
        }
        if let Some(id) = t.id() {
            let bytes: Vec<u8> = valores.iter().flat_map(|v| v.to_le_bytes()).collect();
            self.ctx.subir(id, 0, &bytes)?;
        }
        Ok(t)
    }

    /// Tensor con los bytes tal cual (por ejemplo, pesos f16 leídos de un safetensors). `bytes` tiene `numel × tamaño del elemento`.
    pub fn desde_bytes(&mut self, dims: &[usize], dtype: DType, bytes: &[u8]) -> Resultado<Tensor> {
        let t = self.nuevo_tensor(dims, dtype)?;
        let esperado = t.numel() * dtype.bytes_por_elemento();
        if bytes.len() != esperado {
            return Err(Error::Forma(format!(
                "{} bytes para {dims:?} en {dtype:?} ({esperado})",
                bytes.len()
            )));
        }
        if let Some(id) = t.id() {
            self.ctx.subir(id, 0, bytes)?;
        }
        Ok(t)
    }

    pub fn ceros(&mut self, dims: &[usize], dtype: DType) -> Resultado<Tensor> {
        let t = self.nuevo_tensor(dims, dtype)?;
        if let Some(id) = t.id() {
            let bytes = dtype.bytes_buffer(t.numel())?;
            self.grabar(|lote| lote.llenar(id, 0, bytes, 0))?;
        }
        Ok(t)
    }

    /// Los bytes de un tensor contiguo, como están en la GPU (sin relleno).
    pub fn a_bytes(&mut self, t: &Tensor) -> Resultado<Vec<u8>> {
        self.propio(t)?;
        if !t.forma.es_contigua() {
            return Err(Error::Forma("a_bytes necesita un tensor contiguo".into()));
        }
        let Some(id) = t.id() else {
            return Ok(Vec::new());
        };
        let ancho = t.dtype.bytes_por_elemento() as u64;
        Ok(self.ctx.bajar(
            id,
            t.forma.offset() as u64 * ancho,
            t.numel() as u64 * ancho,
        )?)
    }

    /// Los valores de un tensor flotante como f32, en orden (cualquier vista).
    pub fn a_f32(&mut self, t: &Tensor) -> Resultado<Vec<f32>> {
        exigir_flotante(t, "a_f32")?;
        let t = if t.dtype == DType::F32 {
            self.contiguo(t)?
        } else {
            self.convertir(t, DType::F32)?
        };
        let bytes = self.a_bytes(&t)?;
        dtype::decodificar(&bytes, t.numel(), DType::F32)
    }

    pub fn a_u32(&mut self, t: &Tensor) -> Resultado<Vec<u32>> {
        exigir(t, DType::U32, "a_u32")?;
        if !t.forma.es_contigua() {
            return Err(Error::Forma("a_u32 necesita un tensor contiguo".into()));
        }
        let bytes = self.a_bytes(t)?;
        Ok(bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect())
    }

    // ---- elemento a elemento ----

    fn elemental(&mut self, op: OpElemental, a: &Tensor, b: &Tensor) -> Resultado<Tensor> {
        self.propio(a)?;
        self.propio(b)?;
        exigir(a, DType::F32, "operación elemento a elemento")?;
        exigir(b, DType::F32, "operación elemento a elemento")?;
        if a.dims() != b.dims() {
            return Err(Error::Forma(format!(
                "{:?} y {:?} no coinciden (el broadcast es explícito: usar expandir)",
                a.dims(),
                b.dims()
            )));
        }
        if a.forma.rango() > MAX_RANGO_GPU {
            return Err(Error::Forma(format!(
                "rango {} (los kernels aceptan hasta {MAX_RANGO_GPU})",
                a.forma.rango()
            )));
        }
        let salida = self.nuevo_tensor(a.dims(), DType::F32)?;
        let (Some(ia), Some(ib), Some(is)) = (a.id(), b.id(), salida.id()) else {
            return Ok(salida);
        };
        let relleno = MAX_RANGO_GPU - a.forma.rango();
        let completar = |v: &[usize], uno: usize| -> Vec<usize> {
            std::iter::repeat_n(uno, relleno)
                .chain(v.iter().copied())
                .collect()
        };
        let dims = completar(a.dims(), 1);
        let (pa, pb) = (completar(a.forma.pasos(), 0), completar(b.forma.pasos(), 0));
        let n = u(a.numel(), "elementos")?;
        let mut p = vec![
            n,
            op as u32,
            u(a.forma.offset(), "offset")?,
            u(b.forma.offset(), "offset")?,
            0,
            0,
            0,
            0,
        ];
        for v in [&dims, &pa, &pb] {
            for &x in v.iter() {
                p.push(u(x, "dimensión o stride")?);
            }
        }
        self.lanzar(
            &ia_shaders::ELEMENTAL,
            &[ia, ib, is],
            &p,
            grilla(n.div_ceil(64)),
        )?;
        Ok(salida)
    }

    pub fn sumar(&mut self, a: &Tensor, b: &Tensor) -> Resultado<Tensor> {
        self.elemental(OpElemental::Suma, a, b)
    }

    pub fn multiplicar(&mut self, a: &Tensor, b: &Tensor) -> Resultado<Tensor> {
        self.elemental(OpElemental::Producto, a, b)
    }

    pub fn silu(&mut self, x: &Tensor) -> Resultado<Tensor> {
        self.elemental(OpElemental::Silu, x, x)
    }

    /// `silu(compuerta) * arriba`: el MLP de Qwen2 es `down(swiglu(gate(x), up(x)))`.
    pub fn swiglu(&mut self, compuerta: &Tensor, arriba: &Tensor) -> Resultado<Tensor> {
        self.elemental(OpElemental::SwiGlu, compuerta, arriba)
    }

    /// `gelu_tanh(compuerta) * arriba` (`gelu_pytorch_tanh`): el MLP de Gemma.
    pub fn geglu(&mut self, compuerta: &Tensor, arriba: &Tensor) -> Resultado<Tensor> {
        self.elemental(OpElemental::GeGlu, compuerta, arriba)
    }

    /// Una copia contigua (sin offset). Si ya lo es, devuelve la misma vista. Solo f32: f16/bf16 tienen que estar contiguos.
    pub fn contiguo(&mut self, t: &Tensor) -> Resultado<Tensor> {
        if t.forma.es_contigua() && t.forma.offset() == 0 {
            self.propio(t)?;
            return Ok(t.clone());
        }
        if t.dtype != DType::F32 {
            return Err(Error::Tipo(format!(
                "contiguo solo copia f32 (es {:?})",
                t.dtype
            )));
        }
        self.elemental(OpElemental::Copia, t, t)
    }

    /// Copia `origen` sobre la región que cubre la vista `destino`, en su almacenamiento: todas las vistas de ese almacenamiento ven
    /// el cambio. Es la única operación que modifica un tensor existente; la usa la KV cache para agregar posiciones. Las dos vistas
    /// tienen que ser contiguas, con la misma forma y el mismo tipo.
    pub fn copiar_en(&mut self, destino: &Tensor, origen: &Tensor) -> Resultado<()> {
        self.propio(destino)?;
        self.propio(origen)?;
        if destino.dtype != origen.dtype || destino.dims() != origen.dims() {
            return Err(Error::Forma(format!(
                "copiar_en: {:?} {:?} sobre {:?} {:?}",
                origen.dtype,
                origen.dims(),
                destino.dtype,
                destino.dims()
            )));
        }
        if !destino.forma.es_contigua() || !origen.forma.es_contigua() {
            return Err(Error::Forma("copiar_en necesita vistas contiguas".into()));
        }
        let (Some(io), Some(id)) = (origen.id(), destino.id()) else {
            return Ok(());
        };
        let b = destino.dtype.bytes_por_elemento() as u64;
        self.grabar(|lote| {
            lote.copiar(
                io,
                origen.forma.offset() as u64 * b,
                id,
                destino.forma.offset() as u64 * b,
                origen.numel() as u64 * b,
            )
        })
    }

    // ---- conversiones ----

    /// Convierte entre f32, f16 y bf16 redondeando al par más cercano. La entrada tiene que ser contigua (f32 se vuelve contigua sola).
    pub fn convertir(&mut self, t: &Tensor, dtype: DType) -> Resultado<Tensor> {
        exigir_flotante(t, "convertir")?;
        if !dtype.es_flotante() {
            return Err(Error::Tipo(
                "convertir: el destino tiene que ser flotante".into(),
            ));
        }
        let t = if t.dtype == DType::F32 {
            self.contiguo(t)?
        } else {
            t.clone()
        };
        self.propio(&t)?;
        if !t.forma.es_contigua() {
            return Err(Error::Forma(
                "convertir necesita un tensor f16/bf16 contiguo".into(),
            ));
        }
        let salida = self.nuevo_tensor(t.dims(), dtype)?;
        let (Some(ie), Some(is)) = (t.id(), salida.id()) else {
            return Ok(salida);
        };
        let n = u(t.numel(), "elementos")?;
        let palabras = if dtype.es_16() { n.div_ceil(2) } else { n };
        let p = [
            n,
            t.dtype.codigo(),
            dtype.codigo(),
            u(t.forma.offset(), "offset")?,
        ];
        self.lanzar(
            &ia_shaders::CONVERTIR,
            &[ie, is],
            &p,
            grilla(palabras.div_ceil(64)),
        )?;
        Ok(salida)
    }

    // ---- por filas ----

    fn filas(&mut self, op: OpFila, x: &Tensor, w: Option<&Tensor>, eps: f32) -> Resultado<Tensor> {
        exigir(x, DType::F32, "operación por filas")?;
        let x = self.contiguo(x)?;
        let Some((&columnas, resto)) = x.dims().split_last() else {
            return Err(Error::Forma("hace falta al menos una dimensión".into()));
        };
        if columnas == 0 && x.numel() == 0 && resto.iter().product::<usize>() > 0 {
            return Err(Error::Forma(
                "filas vacías: la última dimensión es 0".into(),
            ));
        }
        let filas = x.numel().checked_div(columnas).unwrap_or(0);
        let (dims_salida, dtype_salida) = match op {
            OpFila::RmsNorm | OpFila::Softmax => (x.dims().to_vec(), DType::F32),
            OpFila::Suma | OpFila::Maximo => (resto.to_vec(), DType::F32),
            OpFila::Argmax => (resto.to_vec(), DType::U32),
        };
        let (dt_w, off_w, iw) = match w {
            Some(w) => {
                self.propio(w)?;
                exigir_flotante(w, "peso")?;
                if w.dims() != [columnas] || !w.forma.es_contigua() {
                    return Err(Error::Forma(format!(
                        "el peso tiene que ser contiguo [{columnas}] y es {:?}",
                        w.dims()
                    )));
                }
                (w.dtype.codigo(), u(w.forma.offset(), "offset")?, w.id())
            }
            None => (0, 0, None),
        };
        let salida = self.nuevo_tensor(&dims_salida, dtype_salida)?;
        let (Some(ix), Some(is)) = (x.id(), salida.id()) else {
            return Ok(salida);
        };
        let p = [
            u(filas, "filas")?,
            u(columnas, "columnas")?,
            op as u32,
            dt_w,
            u(x.forma.offset(), "offset")?,
            off_w,
            eps.to_bits(),
            0,
        ];
        self.lanzar(
            &ia_shaders::FILAS,
            &[ix, iw.unwrap_or(ix), is],
            &p,
            grilla(u(filas, "filas")?),
        )?;
        Ok(salida)
    }

    /// `x / sqrt(mean(x²) + eps) * w` sobre la última dimensión (como `Qwen2RMSNorm`). `w` puede ser f32, f16 o bf16.
    pub fn rmsnorm(&mut self, x: &Tensor, w: &Tensor, eps: f32) -> Resultado<Tensor> {
        self.filas(OpFila::RmsNorm, x, Some(w), eps)
    }

    /// Softmax estable (resta el máximo) sobre la última dimensión.
    pub fn softmax(&mut self, x: &Tensor) -> Resultado<Tensor> {
        self.filas(OpFila::Softmax, x, None, 0.0)
    }

    /// Suma sobre la última dimensión.
    pub fn suma(&mut self, x: &Tensor) -> Resultado<Tensor> {
        self.filas(OpFila::Suma, x, None, 0.0)
    }

    /// Máximo sobre la última dimensión (un NaN se propaga).
    pub fn maximo(&mut self, x: &Tensor) -> Resultado<Tensor> {
        self.filas(OpFila::Maximo, x, None, 0.0)
    }

    /// Índice del máximo sobre la última dimensión (U32; el primero; un NaN gana, como en PyTorch).
    pub fn argmax(&mut self, x: &Tensor) -> Resultado<Tensor> {
        self.filas(OpFila::Argmax, x, None, 0.0)
    }

    // ---- matmul ----

    /// `a · b` en f32. `a`: [m, k] o [lotes, m, k] (f32). `b`: [k, n] o [lotes, k, n], en f32, f16 o bf16; puede ser la vista transpuesta
    /// de una matriz [n, k] (así se usan los pesos de las capas lineales: `x · Wᵀ` es `matmul(x, w.transponer(0, 1))`). Un `b` de rango 2
    /// con `a` de rango 3 se usa para todos los lotes. Resultado: [m, n] o [lotes, m, n].
    pub fn matmul(&mut self, a: &Tensor, b: &Tensor) -> Resultado<Tensor> {
        Ok(self.producto(a, b, None)?.0)
    }

    /// Capa lineal `x · Wᵀ + b`: `w` [salida, entrada] como está en el modelo (f32, f16 o bf16) y `sesgo` f32 [salida]. Con una sola
    /// fila el bias se suma dentro de la GEMV (M8); si no, con una suma aparte.
    pub fn lineal(&mut self, x: &Tensor, w: &Tensor, sesgo: Option<&Tensor>) -> Resultado<Tensor> {
        if w.forma.rango() != 2 {
            return Err(Error::Forma(format!(
                "lineal: el peso es {:?} (tiene que ser [salida, entrada])",
                w.dims()
            )));
        }
        if let Some(s) = sesgo {
            self.propio(s)?;
            exigir(s, DType::F32, "lineal: sesgo")?;
            if s.dims() != [w.dims()[0]] || !s.forma.es_contigua() {
                return Err(Error::Forma(format!(
                    "lineal: sesgo {:?} para un peso {:?} (contiguo, [salida])",
                    s.dims(),
                    w.dims()
                )));
            }
        }
        let (y, sumado) = self.producto(x, &w.transponer(0, 1)?, sesgo)?;
        match sesgo {
            Some(s) if !sumado => {
                let s = s.expandir(y.dims())?;
                self.sumar(&y, &s)
            }
            _ => Ok(y),
        }
    }

    /// Sube una matriz cuantizada en el host ([`crate::cuantizar::Q4`]).
    pub fn subir_q4(&mut self, q: &crate::cuantizar::Q4) -> Resultado<PesoQ4> {
        self.subir_q4_bytes(q.n, q.k, q.grupo, &q.valores, &q.escalas, &q.minimos)
    }

    /// Sube los tres arreglos del formato q4 (`docs/cuantizacion.md`): `valores` [n, k/2] bytes y `escalas`, `minimos` [n, k/grupo]
    /// f16. Los valores quedan como palabras de 8 valores (U32 [n, k/8]).
    pub fn subir_q4_bytes(
        &mut self,
        n: usize,
        k: usize,
        grupo: usize,
        valores: &[u8],
        escalas: &[u8],
        minimos: &[u8],
    ) -> Resultado<PesoQ4> {
        if n == 0 || !crate::cuantizar::grupo_valido(k, grupo) {
            return Err(Error::Forma(format!(
                "q4: [{n}, {k}] con grupos de {grupo} (n > 0; grupos múltiplos de 8 que dividan a k)"
            )));
        }
        Ok(PesoQ4 {
            n,
            k,
            grupo,
            valores: self.desde_bytes(&[n, k / 8], DType::U32, valores)?,
            escalas: self.desde_bytes(&[n, k / grupo], DType::F16, escalas)?,
            minimos: self.desde_bytes(&[n, k / grupo], DType::F16, minimos)?,
        })
    }

    /// Capa lineal `x · Wᵀ + b` con W de 4 bits: GEMV con hasta 8 filas (el decode), tiles con más (el prefill). `x`: f32 [m, k];
    /// `sesgo`: f32 [n].
    pub fn lineal_q4(
        &mut self,
        x: &Tensor,
        w: &PesoQ4,
        sesgo: Option<&Tensor>,
    ) -> Resultado<Tensor> {
        self.propio(x)?;
        self.propio(&w.valores)?;
        exigir(x, DType::F32, "lineal_q4: x")?;
        let [m, k] = x.dims() else {
            return Err(Error::Forma(format!(
                "lineal_q4: x {:?} (tiene que ser [m, k])",
                x.dims()
            )));
        };
        let (m, k) = (*m, *k);
        if k != w.k {
            return Err(Error::Forma(format!(
                "lineal_q4: x {:?} con pesos [{}, {}]",
                x.dims(),
                w.n,
                w.k
            )));
        }
        if let Some(s) = sesgo {
            self.propio(s)?;
            exigir(s, DType::F32, "lineal_q4: sesgo")?;
            if s.dims() != [w.n] || !s.forma.es_contigua() || s.forma.offset() != 0 {
                return Err(Error::Forma(format!(
                    "lineal_q4: sesgo {:?} para {} salidas",
                    s.dims(),
                    w.n
                )));
            }
        }
        // Los kernels leen x desde el principio de su buffer.
        let x = if x.forma.es_contigua() && x.forma.offset() == 0 {
            x.clone()
        } else {
            self.elemental(OpElemental::Copia, x, x)?
        };
        let salida = self.nuevo_tensor(&[m, w.n], DType::F32)?;
        let ids = (
            x.id(),
            w.valores.id(),
            salida.id(),
            w.escalas.id(),
            w.minimos.id(),
        );
        let (Some(ia), Some(iq), Some(is), Some(ie), Some(im)) = ids else {
            return Ok(salida);
        };
        let max = self.ctx.info().max_grupos;
        if m <= 8 {
            // 16 filas de W por workgroup (4 grupos de hilos × 4 filas cada uno)
            let filas = w.n.div_ceil(16);
            let gx = filas.min(65_535);
            let grupos = [
                u(gx, "columnas")?,
                u(filas.div_ceil(gx), "columnas")?,
                u(m, "filas")?,
            ];
            if grupos.iter().zip(max).any(|(g, m)| *g > m) {
                return Err(Error::Forma(format!(
                    "lineal_q4: {grupos:?} workgroups pasan el máximo {max:?}"
                )));
            }
            let (con_sesgo, is_) = match sesgo.and_then(|t| t.id()) {
                Some(id) => (1, id),
                None => (0, ia),
            };
            let p = [
                u(m, "m")?,
                u(w.n, "n")?,
                u(k, "k")?,
                u(w.grupo, "grupo")?,
                con_sesgo,
            ];
            // q se enlaza dos veces: como palabras y de a 4 (camino rápido)
            self.lanzar(
                &ia_shaders::GEMV_Q4,
                &[ia, iq, is, ie, im, is_, iq],
                &p,
                grupos,
            )?;
            return Ok(salida);
        }
        let grupos = [
            u(w.n.div_ceil(64), "columnas")?,
            u(m.div_ceil(64), "filas")?,
            1,
        ];
        if grupos.iter().zip(max).any(|(g, m)| *g > m) {
            return Err(Error::Forma(format!(
                "lineal_q4: {grupos:?} workgroups pasan el máximo {max:?}"
            )));
        }
        let p = [u(m, "m")?, u(w.n, "n")?, u(k, "k")?, u(w.grupo, "grupo")?];
        self.lanzar(&ia_shaders::MATMUL_Q4, &[ia, iq, is, ie, im], &p, grupos)?;
        match sesgo {
            Some(s) => {
                let s = s.expandir(&[m, w.n])?;
                self.sumar(&salida, &s)
            }
            None => Ok(salida),
        }
    }

    /// `a · b`, y si la GEMV pudo sumar `sesgo` (ya validado), `true`.
    fn producto(
        &mut self,
        a: &Tensor,
        b: &Tensor,
        sesgo: Option<&Tensor>,
    ) -> Resultado<(Tensor, bool)> {
        self.propio(a)?;
        self.propio(b)?;
        exigir(a, DType::F32, "matmul: a")?;
        exigir_flotante(b, "matmul: b")?;
        let (ra, rb) = (a.forma.rango(), b.forma.rango());
        if !(2..=3).contains(&ra) || !(2..=3).contains(&rb) || (ra == 2 && rb == 3) {
            return Err(Error::Forma(format!(
                "matmul: {:?} · {:?} (rangos 2 o 3; b de rango 3 necesita a de rango 3)",
                a.dims(),
                b.dims()
            )));
        }
        let (m, k) = (a.dims()[ra - 2], a.dims()[ra - 1]);
        let (kb, n) = (b.dims()[rb - 2], b.dims()[rb - 1]);
        let lotes = if ra == 3 { a.dims()[0] } else { 1 };
        if k != kb || (rb == 3 && b.dims()[0] != lotes) {
            return Err(Error::Forma(format!(
                "matmul: {:?} · {:?} no cierran",
                a.dims(),
                b.dims()
            )));
        }
        // a: filas contiguas; el lote puede tener cualquier paso (0 con expandir)
        let pa = a.forma.pasos();
        let a = if pa[ra - 1] == 1 || k <= 1 {
            if pa[ra - 2] == k || m <= 1 {
                a.clone()
            } else {
                self.contiguo(a)?
            }
        } else {
            self.contiguo(a)?
        };
        let pb = b.forma.pasos();
        let (sb_k, sb_n) = (pb[rb - 2], pb[rb - 1]);
        let transpuesta = if (sb_n == 1 || n <= 1) && (sb_k == n || k <= 1) {
            false
        } else if (sb_k == 1 || k <= 1) && (sb_n == k || n <= 1) {
            true
        } else if b.dtype == DType::F32 {
            let b = self.contiguo(b)?;
            return self.producto(&a, &b, sesgo);
        } else {
            return Err(Error::Forma(format!(
                "matmul: b en {:?} tiene que ser [k, n] o la transpuesta de un [n, k] contiguo",
                b.dtype
            )));
        };
        let mut dims = if ra == 3 { vec![lotes] } else { vec![] };
        dims.extend([m, n]);
        let salida = self.nuevo_tensor(&dims, DType::F32)?;
        let (Some(ia), Some(ib), Some(is)) = (a.id(), b.id(), salida.id()) else {
            // k = 0: la salida es de ceros
            if let Some(is) = salida.id() {
                let bytes = DType::F32.bytes_buffer(salida.numel())?;
                self.grabar(|lote| lote.llenar(is, 0, bytes, 0))?;
            }
            return Ok((salida, false));
        };
        let paso_a = if ra == 3 { a.forma.pasos()[0] } else { 0 };
        let paso_b = if rb == 3 { b.forma.pasos()[0] } else { 0 };
        let max = self.ctx.info().max_grupos;
        if m == 1 && transpuesta {
            // Decode: una fila por pesos [n, k]. La GEMV lee los pesos coalescidos y usa todos los hilos (M8).
            let filas = n.div_ceil(8);
            let x = filas.min(65_535);
            let grupos = [
                u(x, "columnas")?,
                u(filas.div_ceil(x), "columnas")?,
                u(lotes, "lotes")?,
            ];
            if grupos.iter().zip(max).any(|(g, m)| *g > m) {
                return Err(Error::Forma(format!(
                    "matmul: {grupos:?} workgroups pasan el máximo {max:?}"
                )));
            }
            // sin sesgo se enlaza `a` en su lugar (no se lee)
            let (con_sesgo, is_, off_s) =
                match sesgo.and_then(|t| t.id().map(|id| (id, t.forma.offset()))) {
                    Some((id, off)) => (1, id, off),
                    None => (0, ia, 0),
                };
            let p = [
                1,
                u(n, "n")?,
                u(k, "k")?,
                b.dtype.codigo(),
                u(a.forma.offset(), "offset")?,
                u(b.forma.offset(), "offset")?,
                u(paso_a, "paso")?,
                u(paso_b, "paso")?,
                con_sesgo,
                u(off_s, "offset")?,
            ];
            // a y b se enlazan dos veces: como palabras y como vec4 (camino rápido)
            self.lanzar(&ia_shaders::GEMV, &[ia, ib, is, ia, ib, is_], &p, grupos)?;
            return Ok((salida, con_sesgo == 1));
        }
        // tiles de 64 × 64 (matmul.wgsl)
        let grupos = [
            u(n.div_ceil(64), "columnas")?,
            u(m.div_ceil(64), "filas")?,
            u(lotes, "lotes")?,
        ];
        if grupos.iter().zip(max).any(|(g, m)| *g > m) {
            return Err(Error::Forma(format!(
                "matmul: {grupos:?} workgroups pasan el máximo {max:?}"
            )));
        }
        let p = [
            u(m, "m")?,
            u(n, "n")?,
            u(k, "k")?,
            b.dtype.codigo(),
            u32::from(transpuesta),
            u(a.forma.offset(), "offset")?,
            u(b.forma.offset(), "offset")?,
            u(paso_a, "paso")?,
            u(paso_b, "paso")?,
            0,
            0,
            0,
        ];
        self.lanzar(&ia_shaders::MATMUL, &[ia, ib, is], &p, grupos)?;
        Ok((salida, false))
    }

    // ---- transformer ----

    /// Filas de `tabla` ([vocab, d], f32/f16/bf16, contigua) para cada id de `ids` (U32 [tokens]). Un id fuera del vocabulario da NaN.
    pub fn embedding(&mut self, tabla: &Tensor, ids: &Tensor) -> Resultado<Tensor> {
        self.propio(tabla)?;
        self.propio(ids)?;
        exigir_flotante(tabla, "embedding: tabla")?;
        exigir(ids, DType::U32, "embedding: ids")?;
        if tabla.forma.rango() != 2
            || !tabla.forma.es_contigua()
            || ids.forma.rango() != 1
            || !ids.forma.es_contigua()
            || ids.forma.offset() != 0
        {
            return Err(Error::Forma(format!(
                "embedding: tabla [vocab, d] y ids [tokens] contiguos; son {:?} y {:?}",
                tabla.dims(),
                ids.dims()
            )));
        }
        let (vocab, d) = (tabla.dims()[0], tabla.dims()[1]);
        let tokens = ids.dims()[0];
        let salida = self.nuevo_tensor(&[tokens, d], DType::F32)?;
        let (Some(it), Some(ii), Some(is)) = (tabla.id(), ids.id(), salida.id()) else {
            return Ok(salida);
        };
        let n = u(tokens * d, "elementos")?;
        let p = [
            u(tokens, "tokens")?,
            u(d, "d")?,
            u(vocab, "vocab")?,
            tabla.dtype.codigo(),
            u(tabla.forma.offset(), "offset")?,
            0,
            0,
            0,
        ];
        self.lanzar(
            &ia_shaders::EMBEDDING,
            &[it, ii, is],
            &p,
            grilla(n.div_ceil(64)),
        )?;
        Ok(salida)
    }

    /// `embedding` con los ids desde el host; se comprueban contra el vocabulario antes de subirlos.
    pub fn embedding_ids(&mut self, tabla: &Tensor, ids: &[u32]) -> Resultado<Tensor> {
        let vocab = *tabla
            .dims()
            .first()
            .ok_or_else(|| Error::Forma("tabla sin dimensiones".into()))?;
        if let Some(malo) = ids.iter().find(|&&i| i as usize >= vocab) {
            return Err(Error::Forma(format!(
                "el id {malo} está fuera del vocabulario ({vocab})"
            )));
        }
        let t = self.desde_u32(&[ids.len()], ids)?;
        self.embedding(tabla, &t)
    }

    /// Las tablas de coseno y seno de RoPE en la GPU ([max_pos, d/2], f32), calculadas como `transformers` (ver `referencia::tablas_rope`).
    pub fn tablas_rope(
        &mut self,
        max_pos: usize,
        d: usize,
        theta: f32,
    ) -> Resultado<(Tensor, Tensor)> {
        if d == 0 || !d.is_multiple_of(2) {
            return Err(Error::Forma(format!(
                "RoPE necesita una dimensión par (es {d})"
            )));
        }
        let (cos, sen) = crate::referencia::tablas_rope(max_pos, d, theta);
        Ok((
            self.desde_f32(&[max_pos, d / 2], &cos)?,
            self.desde_f32(&[max_pos, d / 2], &sen)?,
        ))
    }

    /// Como [`Motor::tablas_rope`], con las frecuencias (`inv_freq`, d/2 valores) ya calculadas: así el escalado de RoPE de cada
    /// arquitectura no necesita otro kernel.
    pub fn tablas_rope_frecuencias(
        &mut self,
        max_pos: usize,
        frecuencias: &[f32],
    ) -> Resultado<(Tensor, Tensor)> {
        let h = frecuencias.len();
        if h == 0 {
            return Err(Error::Forma("RoPE necesita al menos una frecuencia".into()));
        }
        let (cos, sen) = crate::referencia::tablas_rope_frecuencias(max_pos, frecuencias);
        Ok((
            self.desde_f32(&[max_pos, h], &cos)?,
            self.desde_f32(&[max_pos, h], &sen)?,
        ))
    }

    /// RoPE de mitades rotadas. `x`: [tokens, cabezas, d] f32; `cos`/`sen`: [max_pos, d/2]; `posiciones`: U32 [tokens].
    /// Una posición fuera de la tabla da NaN.
    pub fn rope(
        &mut self,
        x: &Tensor,
        cos: &Tensor,
        sen: &Tensor,
        posiciones: &Tensor,
    ) -> Resultado<Tensor> {
        exigir(x, DType::F32, "rope: x")?;
        exigir(cos, DType::F32, "rope: cos")?;
        exigir(sen, DType::F32, "rope: sen")?;
        exigir(posiciones, DType::U32, "rope: posiciones")?;
        let x = self.contiguo(x)?;
        let (cos, sen) = (self.contiguo(cos)?, self.contiguo(sen)?);
        self.propio(posiciones)?;
        let [tokens, cabezas, d] = x.dims() else {
            return Err(Error::Forma(format!(
                "rope: x tiene que ser [tokens, cabezas, d] y es {:?}",
                x.dims()
            )));
        };
        let (tokens, cabezas, d) = (*tokens, *cabezas, *d);
        if d % 2 != 0
            || cos.forma.rango() != 2
            || cos.dims()[1] != d / 2
            || sen.dims() != cos.dims()
            || posiciones.dims() != [tokens]
            || !posiciones.forma.es_contigua()
            || posiciones.forma.offset() != 0
        {
            return Err(Error::Forma(format!(
                "rope: x {:?}, cos {:?}, sen {:?}, posiciones {:?} no cierran",
                x.dims(),
                cos.dims(),
                sen.dims(),
                posiciones.dims()
            )));
        }
        let salida = self.nuevo_tensor(x.dims(), DType::F32)?;
        let (Some(ix), Some(ic), Some(isn), Some(ip), Some(is)) =
            (x.id(), cos.id(), sen.id(), posiciones.id(), salida.id())
        else {
            return Ok(salida);
        };
        let hilos = u(tokens * cabezas * (d / 2), "elementos")?;
        let p = [
            u(tokens, "tokens")?,
            u(cabezas, "cabezas")?,
            u(d, "d")?,
            u(cos.dims()[0], "max_pos")?,
        ];
        self.lanzar(
            &ia_shaders::ROPE,
            &[ix, ic, isn, ip, is],
            &p,
            grilla(hilos.div_ceil(64)),
        )?;
        Ok(salida)
    }

    /// Atención `softmax(q·kᵀ / √d) · v` con GQA (la cabeza h usa la de k/v `h / (hq / hkv)`) y, con `causal`, el token t (en la
    /// posición `pos0 + t`) ve solo las claves j ≤ pos0 + t. q: [tq, hq, d]; k, v: [tk, hkv, d]; d ≤ 256.
    pub fn atencion(
        &mut self,
        q: &Tensor,
        k: &Tensor,
        v: &Tensor,
        pos0: usize,
        causal: bool,
    ) -> Resultado<Tensor> {
        self.atencion_con(q, k, v, pos0, causal, None, None)
    }

    /// Como [`Motor::atencion`], con ventana deslizante (cada token ve solo las últimas `ventana` posiciones, contándose) y con
    /// la escala de los puntajes (por omisión, 1/√d).
    #[allow(clippy::too_many_arguments)]
    pub fn atencion_con(
        &mut self,
        q: &Tensor,
        k: &Tensor,
        v: &Tensor,
        pos0: usize,
        causal: bool,
        ventana: Option<usize>,
        escala: Option<f32>,
    ) -> Resultado<Tensor> {
        if ventana == Some(0) {
            return Err(Error::Forma("atencion: una ventana de 0 posiciones".into()));
        }
        exigir(q, DType::F32, "q")?;
        // k y v: f32, o f16 (la KV cache de M9), los dos del mismo tipo; en f16 tienen que venir contiguos desde el principio.
        if !matches!(k.dtype, DType::F32 | DType::F16) || v.dtype != k.dtype {
            return Err(Error::Tipo(format!(
                "atencion: k y v en f32 o en f16, del mismo tipo (son {:?} y {:?})",
                k.dtype, v.dtype
            )));
        }
        let (q, k, v) = (self.contiguo(q)?, self.contiguo(k)?, self.contiguo(v)?);
        if k.dtype == DType::F16
            && (k.forma.offset() != 0 || v.forma.offset() != 0 || k.dims()[2] % 2 != 0)
        {
            return Err(Error::Forma(
                "atencion: k y v en f16 desde el principio de su buffer y con d par".into(),
            ));
        }
        let dt_kv = k.dtype.codigo();
        let ([tq, hq, d], [tk, hkv, dk]) = (q.dims(), k.dims()) else {
            return Err(Error::Forma(format!(
                "atencion: q [tq, hq, d] y k [tk, hkv, d]; son {:?} y {:?}",
                q.dims(),
                k.dims()
            )));
        };
        let (tq, hq, d, tk, hkv) = (*tq, *hq, *d, *tk, *hkv);
        if *dk != d
            || v.dims() != k.dims()
            || hkv == 0
            || hq % hkv != 0
            || d > 256
            || d == 0
            || tk == 0
        {
            return Err(Error::Forma(format!("atencion: q {:?}, k {:?}, v {:?} no cierran (hq múltiplo de hkv, 0 < d ≤ 256, tk > 0)", q.dims(), k.dims(), v.dims())));
        }
        let salida = self.nuevo_tensor(q.dims(), DType::F32)?;
        let (Some(iq), Some(ik), Some(iv), Some(is)) = (q.id(), k.id(), v.id(), salida.id()) else {
            return Ok(salida);
        };
        let escala = escala.unwrap_or(1.0 / (d as f32).sqrt());
        // Prefill: tiles de 32 tokens que comparten cada bloque de claves (sin ventana).
        if ventana.is_none()
            && tq >= MIN_TQ_TILES
            && d % 16 == 0
            && d <= 128
            && tq * hq >= FILAS_SPLIT_K
        {
            let p = [
                u(tq, "tq")?,
                u(tk, "tk")?,
                u(hq, "hq")?,
                u(hkv, "hkv")?,
                u(d, "d")?,
                u(pos0, "pos0")?,
                u32::from(causal),
                escala.to_bits(),
                dt_kv,
            ];
            let grupos = [u(tq.div_ceil(32), "workgroups")?, u(hq, "hq")?, 1];
            self.lanzar(&ia_shaders::ATENCION_TILES, &[iq, ik, iv, is], &p, grupos)?;
            return Ok(salida);
        }
        // Con pocas filas (decode) un workgroup por fila deja la GPU casi vacía: las claves se reparten en partes de a bloques de 128
        // y `atencion_juntar` las combina (split-K). Con muchas filas (prefill) alcanza con una parte.
        let filas = tq * hq;
        let bloques_total = tk.div_ceil(128);
        let partes_max = if filas < FILAS_SPLIT_K {
            bloques_total.min(MAX_PARTES)
        } else {
            1
        };
        let bloques = bloques_total.div_ceil(partes_max.max(1));
        let partes = bloques_total.div_ceil(bloques);
        let parcial = if partes > 1 {
            Some(self.nuevo_tensor(&[filas, partes, d + 2], DType::F32)?)
        } else {
            None
        };
        // con una parte el buffer intermedio no se usa: se enlaza la salida
        let ip = parcial.as_ref().and_then(|t| t.id()).unwrap_or(is);
        let p = [
            u(tq, "tq")?,
            u(tk, "tk")?,
            u(hq, "hq")?,
            u(hkv, "hkv")?,
            u(d, "d")?,
            u(pos0, "pos0")?,
            u32::from(causal),
            escala.to_bits(),
            u(partes, "partes")?,
            u(bloques, "bloques")?,
            u(ventana.unwrap_or(0), "ventana")?,
            dt_kv,
        ];
        let mut grupos = grilla(u(filas, "workgroups")?);
        grupos[2] = u(partes, "partes")?;
        self.lanzar(&ia_shaders::ATENCION, &[iq, ik, iv, is, ip], &p, grupos)?;
        if partes > 1 {
            let p = [u(filas, "filas")?, u(partes, "partes")?, u(d, "d")?];
            self.lanzar(
                &ia_shaders::ATENCION_JUNTAR,
                &[ip, is],
                &p,
                grilla(u(filas, "workgroups")?),
            )?;
        }
        Ok(salida)
    }
}
