// Preludio común de los kernels del motor: tipos de dato y conversiones. El generador lo antepone a cada kernel que tenga la línea
// `//! usa: preludio`. Todos los buffers se enlazan como array<u32>: f32 y u32 ocupan una palabra; f16 y bf16, media palabra (el
// elemento i está en la palabra i/2, mitad baja si i es par). Las conversiones son con enteros, así el redondeo (al par más cercano)
// no depende del controlador; las mismas están en Rust (`ia-tensor/src/dtype.rs`).

const DT_F32: u32 = 0u;
const DT_F16: u32 = 1u;
const DT_BF16: u32 = 2u;
const DT_U32: u32 = 3u;

fn palabra(i: u32, dt: u32) -> u32 {
    if (dt == DT_F16 || dt == DT_BF16) {
        return i >> 1u;
    }
    return i;
}

fn mitad(w: u32, i: u32) -> u32 {
    return (w >> ((i & 1u) * 16u)) & 0xffffu;
}

fn f16_a_f32(h: u32) -> f32 {
    let signo = (h & 0x8000u) << 16u;
    let exp = (h >> 10u) & 0x1fu;
    let man = h & 0x3ffu;
    if (exp == 0x1fu) {
        if (man == 0u) {
            return bitcast<f32>(signo | 0x7f800000u);
        }
        return bitcast<f32>(signo | 0x7fc00000u | (man << 13u));
    }
    if (exp == 0u) {
        if (man == 0u) {
            return bitcast<f32>(signo);
        }
        // subnormal: se normaliza
        var e = 0u;
        var m = man;
        while ((m & 0x400u) == 0u) {
            m = m << 1u;
            e = e + 1u;
        }
        return bitcast<f32>(signo | ((127u - 15u + 1u - e) << 23u) | ((m & 0x3ffu) << 13u));
    }
    return bitcast<f32>(signo | ((exp + 112u) << 23u) | (man << 13u));
}

fn f32_a_f16(x: f32) -> u32 {
    let b = bitcast<u32>(x);
    let signo = (b >> 16u) & 0x8000u;
    let exp = (b >> 23u) & 0xffu;
    let man = b & 0x7fffffu;
    if (exp == 0xffu) {
        if (man == 0u) {
            return signo | 0x7c00u;
        }
        return signo | 0x7e00u | (man >> 13u);
    }
    let e = i32(exp) - 127 + 15;
    if (e >= 31) {
        return signo | 0x7c00u;
    }
    if (e <= 0) {
        if (14 - e > 24) {
            return signo;
        }
        let m = man | 0x800000u;
        let corrimiento = u32(14 - e);
        var h = m >> corrimiento;
        let bit = 1u << (corrimiento - 1u);
        if ((m & bit) != 0u && (m & (3u * bit - 1u)) != 0u) {
            h = h + 1u;
        }
        return signo | h;
    }
    let h = signo | (u32(e) << 10u) | (man >> 13u);
    if ((man & 0x1000u) != 0u && (man & 0x2fffu) != 0u) {
        return h + 1u;
    }
    return h;
}

fn bf16_a_f32(h: u32) -> f32 {
    return bitcast<f32>(h << 16u);
}

fn f32_a_bf16(x: f32) -> u32 {
    let b = bitcast<u32>(x);
    if ((b & 0x7fffffffu) > 0x7f800000u) {
        return (b >> 16u) | 0x40u;
    }
    return (b + 0x7fffu + ((b >> 16u) & 1u)) >> 16u;
}

/// El elemento i (ya leída su palabra w) como f32.
fn decodificar(w: u32, i: u32, dt: u32) -> f32 {
    if (dt == DT_F16) {
        return f16_a_f32(mitad(w, i));
    }
    if (dt == DT_BF16) {
        return bf16_a_f32(mitad(w, i));
    }
    return bitcast<f32>(w);
}

fn codificar16(x: f32, dt: u32) -> u32 {
    if (dt == DT_F16) {
        return f32_a_f16(x);
    }
    return f32_a_bf16(x);
}

/// Índice lineal de un workgroup en una grilla 2D (las grillas grandes se parten en y: no todos los controladores aceptan más de 65535 en x).
fn lineal(id: vec3<u32>, n: vec3<u32>) -> u32 {
    return id.x + id.y * n.x;
}

fn nan() -> f32 {
    return bitcast<f32>(0x7fc00000u);
}
