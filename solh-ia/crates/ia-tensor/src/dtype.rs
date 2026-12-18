//! Tipos de dato y conversiones. Las conversiones a f16 y bf16 redondean **al par más cercano** con operaciones enteras: son las mismas
//! que el preludio de los kernels (`ia-shaders/wgsl/comun/preludio.wgsl`), así el host y la GPU dan exactamente los mismos bits.
use crate::error::{Error, Resultado};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DType {
    F32,
    F16,
    BF16,
    /// Ids de token y posiciones.
    U32,
}

impl DType {
    /// El código que usan los kernels (`DT_*` del preludio).
    pub fn codigo(self) -> u32 {
        match self {
            DType::F32 => 0,
            DType::F16 => 1,
            DType::BF16 => 2,
            DType::U32 => 3,
        }
    }

    pub fn es_flotante(self) -> bool {
        self != DType::U32
    }

    pub fn es_16(self) -> bool {
        matches!(self, DType::F16 | DType::BF16)
    }

    pub fn bytes_por_elemento(self) -> usize {
        if self.es_16() {
            2
        } else {
            4
        }
    }

    /// Bytes del buffer para `n` elementos: los kernels leen palabras de 4 bytes, así que se redondea hacia arriba.
    pub fn bytes_buffer(self, n: usize) -> Resultado<u64> {
        n.checked_mul(self.bytes_por_elemento())
            .map(|b| b.div_ceil(4) * 4)
            .and_then(|b| u64::try_from(b).ok())
            .ok_or_else(|| Error::Forma(format!("{n} elementos de {self:?} no entran en memoria")))
    }
}

pub fn f16_a_f32(h: u16) -> f32 {
    let h = u32::from(h);
    let signo = (h & 0x8000) << 16;
    let exp = (h >> 10) & 0x1f;
    let man = h & 0x3ff;
    let bits = match (exp, man) {
        (0x1f, 0) => signo | 0x7f80_0000,
        (0x1f, m) => signo | 0x7fc0_0000 | (m << 13),
        (0, 0) => signo,
        (0, m) => {
            let e = m.leading_zeros() - 21; // corrimientos hasta que el bit 10 queda en 1
            let m = m << e;
            signo | ((127 - 15 + 1 - e) << 23) | ((m & 0x3ff) << 13)
        }
        (e, m) => signo | ((e + 112) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

pub fn f32_a_f16(x: f32) -> u16 {
    let b = x.to_bits();
    let signo = (b >> 16) & 0x8000;
    let exp = (b >> 23) & 0xff;
    let man = b & 0x7f_ffff;
    if exp == 0xff {
        return (if man == 0 {
            signo | 0x7c00
        } else {
            signo | 0x7e00 | (man >> 13)
        }) as u16;
    }
    let e = exp as i32 - 127 + 15;
    if e >= 31 {
        return (signo | 0x7c00) as u16;
    }
    if e <= 0 {
        if 14 - e > 24 {
            return signo as u16;
        }
        let m = man | 0x80_0000;
        let corrimiento = (14 - e) as u32;
        let mut h = m >> corrimiento;
        let bit = 1u32 << (corrimiento - 1);
        if m & bit != 0 && m & (3 * bit - 1) != 0 {
            h += 1;
        }
        return (signo | h) as u16;
    }
    let h = signo | ((e as u32) << 10) | (man >> 13);
    (if man & 0x1000 != 0 && man & 0x2fff != 0 {
        h + 1
    } else {
        h
    }) as u16
}

pub fn bf16_a_f32(h: u16) -> f32 {
    f32::from_bits(u32::from(h) << 16)
}

pub fn f32_a_bf16(x: f32) -> u16 {
    let b = x.to_bits();
    if b & 0x7fff_ffff > 0x7f80_0000 {
        return ((b >> 16) | 0x40) as u16;
    }
    (b.wrapping_add(0x7fff + ((b >> 16) & 1)) >> 16) as u16
}

/// Los bytes de `valores` en `dtype` (little-endian, como en el buffer), con relleno hasta múltiplo de 4.
pub fn codificar(valores: &[f32], dtype: DType) -> Resultado<Vec<u8>> {
    let mut b = Vec::new();
    let total = dtype.bytes_buffer(valores.len())?;
    b.try_reserve_exact(total as usize)
        .map_err(|_| Error::SinMemoria(format!("{total} bytes")))?;
    match dtype {
        DType::F32 => valores
            .iter()
            .for_each(|v| b.extend_from_slice(&v.to_le_bytes())),
        DType::F16 => valores
            .iter()
            .for_each(|v| b.extend_from_slice(&f32_a_f16(*v).to_le_bytes())),
        DType::BF16 => valores
            .iter()
            .for_each(|v| b.extend_from_slice(&f32_a_bf16(*v).to_le_bytes())),
        DType::U32 => return Err(Error::Tipo("codificar: U32 no es un tipo flotante".into())),
    }
    b.resize(total as usize, 0);
    Ok(b)
}

/// Los primeros `n` elementos de `bytes` (en `dtype`) como f32.
pub fn decodificar(bytes: &[u8], n: usize, dtype: DType) -> Resultado<Vec<f32>> {
    let ancho = dtype.bytes_por_elemento();
    if n.checked_mul(ancho).is_none_or(|t| t > bytes.len()) {
        return Err(Error::Forma(format!(
            "{} bytes no alcanzan para {n} elementos de {dtype:?}",
            bytes.len()
        )));
    }
    let mut v = Vec::new();
    v.try_reserve_exact(n)
        .map_err(|_| Error::SinMemoria(format!("{n} elementos")))?;
    for c in bytes.chunks_exact(ancho).take(n) {
        v.push(match dtype {
            DType::F32 => f32::from_le_bytes([c[0], c[1], c[2], c[3]]),
            DType::F16 => f16_a_f32(u16::from_le_bytes([c[0], c[1]])),
            DType::BF16 => bf16_a_f32(u16::from_le_bytes([c[0], c[1]])),
            DType::U32 => {
                return Err(Error::Tipo(
                    "decodificar: U32 no es un tipo flotante".into(),
                ))
            }
        });
    }
    Ok(v)
}

