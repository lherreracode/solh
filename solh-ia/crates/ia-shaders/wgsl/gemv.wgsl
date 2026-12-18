//! usa: preludio
// GEMV para el decode (M8): C[f] = A[f] · Bᵀ con B guardada como [N, K] (los pesos de las capas lineales, y = x Wᵀ), acumulando en f32.
//   A: f32, filas contiguas; la fila f (de m por lote) empieza en off_a + lote * paso_a + fila * k.
//   B: dtype dt_b (f32, f16 o bf16) desde off_b + lote * paso_b (paso 0: los mismos pesos para todos los lotes), [N, K] contigua.
//   C: f32 contigua [lotes, m, N].
// Cada fila de B la recorren 32 hilos seguidos (lecturas coalescidas), 8 filas por workgroup, y se reduce en memoria compartida. Con
// f16/bf16 y la fila alineada a una palabra, cada hilo lee palabras enteras (dos elementos). Grilla: x·y workgroups cubren las
// ceil(N / 8) filas de B (`lineal`), z = lotes · m.
// Camino rápido (M8): con f16/bf16, la fila de B alineada a 8 elementos, k múltiplo de 8 y A alineada a 4, cada hilo lee 16 bytes de B
// (8 elementos) y 32 de A por vez. a4 y b4 son los mismos buffers que a y b, vistos de a vec4 (se enlazan dos veces).
struct Parametros {
    m: u32,
    n: u32,
    k: u32,
    dt_b: u32,
    off_a: u32,
    off_b: u32,
    paso_a: u32,
    paso_b: u32,
    // con sesgo != 0 se suma sesgo[off_s + columna] (f32): el bias de q, k y v sin otra operación
    sesgo: u32,
    off_s: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> a: array<u32>;
@group(0) @binding(1) var<storage, read> b: array<u32>;
@group(0) @binding(2) var<storage, read_write> c: array<u32>;
@group(0) @binding(3) var<storage, read> a4: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> b4: array<vec4<u32>>;
@group(0) @binding(5) var<storage, read> s: array<u32>;

const HILOS: u32 = 32u;
const FILAS: u32 = 8u;
var<workgroup> parcial: array<array<f32, 32>, 8>;

// Los 8 elementos de 16 bits de `w` por los 8 valores de `x0` y `x1`.
fn punto8(w: vec4<u32>, x0: vec4<f32>, x1: vec4<f32>, dt: u32) -> f32 {
    var lo: vec4<f32>;
    var hi: vec4<f32>;
    if (dt == DT_BF16) {
        lo = bitcast<vec4<f32>>(w << vec4<u32>(16u));
        hi = bitcast<vec4<f32>>(w & vec4<u32>(0xffff0000u));
    } else {
        lo = vec4<f32>(f16_a_f32(w.x & 0xffffu), f16_a_f32(w.y & 0xffffu), f16_a_f32(w.z & 0xffffu), f16_a_f32(w.w & 0xffffu));
        hi = vec4<f32>(f16_a_f32(w.x >> 16u), f16_a_f32(w.y >> 16u), f16_a_f32(w.z >> 16u), f16_a_f32(w.w >> 16u));
    }
    // elementos 0..7 = (w.x lo, w.x hi, w.y lo, w.y hi, ...)
    return dot(vec4<f32>(lo.x, hi.x, lo.y, hi.y), x0) + dot(vec4<f32>(lo.z, hi.z, lo.w, hi.w), x1);
}

fn av(i: u32) -> f32 {
    return bitcast<f32>(a[i]);
}

@compute @workgroup_size(32, 8)
fn principal(
    @builtin(workgroup_id) g: vec3<u32>,
    @builtin(num_workgroups) ng: vec3<u32>,
    @builtin(local_invocation_id) l: vec3<u32>,
) {
    let col = lineal(g, ng) * FILAS + l.y;
    let lote = g.z / p.m;
    let fila = g.z % p.m;
    let base_a = p.off_a + lote * p.paso_a + fila * p.k;
    var acc = 0.0;
    if (col < p.n) {
        let base_b = p.off_b + lote * p.paso_b + col * p.k;
        let corto = p.dt_b == DT_F16 || p.dt_b == DT_BF16;
        if (corto && (base_b & 7u) == 0u && (p.k & 7u) == 0u && (base_a & 3u) == 0u) {
            let v0 = base_b >> 3u;
            let a0 = base_a >> 2u;
            let octetos = p.k >> 3u;
            for (var o = l.x; o < octetos; o = o + HILOS) {
                acc = acc + punto8(b4[v0 + o], a4[a0 + 2u * o], a4[a0 + 2u * o + 1u], p.dt_b);
            }
        } else if (corto && (base_b & 1u) == 0u) {
            // palabras enteras: elementos 2w y 2w + 1
            let w0 = base_b >> 1u;
            let pares = p.k >> 1u;
            for (var w = l.x; w < pares; w = w + HILOS) {
                let v = b[w0 + w];
                acc = acc + av(base_a + 2u * w) * decodificar(v, 0u, p.dt_b)
                    + av(base_a + 2u * w + 1u) * decodificar(v, 1u, p.dt_b);
            }
            // k impar: el último elemento
            if ((p.k & 1u) == 1u && l.x == 0u) {
                let i = base_b + p.k - 1u;
                acc = acc + av(base_a + p.k - 1u) * decodificar(b[i >> 1u], i, p.dt_b);
            }
        } else {
            for (var j = l.x; j < p.k; j = j + HILOS) {
                let i = base_b + j;
                acc = acc + av(base_a + j) * decodificar(b[palabra(i, p.dt_b)], i, p.dt_b);
            }
        }
    }
    parcial[l.y][l.x] = acc;
    workgroupBarrier();
    for (var s = HILOS / 2u; s > 0u; s = s >> 1u) {
        if (l.x < s) {
            parcial[l.y][l.x] = parcial[l.y][l.x] + parcial[l.y][l.x + s];
        }
        workgroupBarrier();
    }
    if (l.x == 0u && col < p.n) {
        var r = parcial[l.y][0];
        if (p.sesgo != 0u) {
            r = r + bitcast<f32>(s[p.off_s + col]);
        }
        c[g.z * p.n + col] = bitcast<u32>(r);
    }
}
