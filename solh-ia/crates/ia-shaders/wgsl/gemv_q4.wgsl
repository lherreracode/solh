//! usa: preludio
// GEMV con pesos de 4 bits (M9, formato q4 de docs/cuantizacion.md): C[f, col] = Σ_k A[f, k] · W[col, k], con
// W[col, k] = q · escala + mínimo, por grupos de `grupo` valores seguidos de k (múltiplo de 8).
//   A: f32 [m, k] contigua (k múltiplo de 8) desde 0.
//   q: u32 [n, k / 8]: 8 valores de 4 bits por palabra, el j-ésimo en los bits 4j..4j+3.
//   escalas, minimos: f16 [n, k / grupo], de a dos por palabra.
//   C: f32 [m, n].
// 64 hilos recorren k y cada hilo hace 4 filas de W con lo que lee de A: con pesos de 4 bits, leer A por cada fila cuesta más
// que los pesos mismos. 4 grupos de hilos por workgroup: 16 filas (con más filas por workgroup quedan pocos workgroups y la GPU
// no se llena: el `down` de un 3B tiene 2048 filas y k = 11 008). Medido en la RTX 3070 con el 3B: 6,1 ms por token contra 7,7
// (32 hilos × 4 filas), 7,3 (64 × 2 filas) y 7,6 (128 × 4 filas). Σ x·q y Σ x se juntan y la escala y el mínimo del grupo se
// aplican una vez: escala · Σ x·q + mínimo · Σ x. Los pesos no pasan nunca a f16 en memoria.
// Camino rápido (k y grupo múltiplos de 32): cada hilo toma 32 valores seguidos de cada fila (una lectura de 16 bytes, q4v) con
// una sola escala y un solo mínimo.
struct Parametros {
    m: u32,
    n: u32,
    k: u32,
    grupo: u32,
    // con sesgo != 0 se suma sesgo[columna] (f32)
    sesgo: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> a4: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> q: array<u32>;
@group(0) @binding(2) var<storage, read_write> c: array<u32>;
@group(0) @binding(3) var<storage, read> escalas: array<u32>;
@group(0) @binding(4) var<storage, read> minimos: array<u32>;
@group(0) @binding(5) var<storage, read> s: array<u32>;
// q visto de a 4 palabras (el mismo buffer que q)
@group(0) @binding(6) var<storage, read> q4v: array<vec4<u32>>;

const HILOS: u32 = 64u;
const FILAS: u32 = 4u;
const POR_HILO: u32 = 4u;
var<workgroup> parcial: array<array<vec4<f32>, 64>, 4>;

// Los valores de 4 bits como f32 de a 4: con el exponente de 2²³, los bits bajos de la mantisa son el valor (2²³ + q − 2²³).
const DESPL_LO: vec4<u32> = vec4<u32>(0u, 4u, 8u, 12u);
const DESPL_HI: vec4<u32> = vec4<u32>(16u, 20u, 24u, 28u);
fn nibbles(v: u32, despl: vec4<u32>) -> vec4<f32> {
    let b = ((vec4<u32>(v) >> despl) & vec4<u32>(15u)) | vec4<u32>(0x4B000000u);
    return bitcast<vec4<f32>>(b) - vec4<f32>(8388608.0);
}

// Σ x·q de los 8 valores de una palabra.
fn xq8(v: u32, x0: vec4<f32>, x1: vec4<f32>) -> f32 {
    return dot(x0, nibbles(v, DESPL_LO)) + dot(x1, nibbles(v, DESPL_HI));
}

// Σ x·q de los 8 valores de una palabra, y Σ x.
fn palabra8(v: u32, x0: vec4<f32>, x1: vec4<f32>) -> vec2<f32> {
    return vec2<f32>(xq8(v, x0, x1), dot(x0 + x1, vec4<f32>(1.0)));
}

// La mitad i % 2 de una palabra con dos f16, convertida por hardware.
fn mitad16(w: u32, i: u32) -> f32 {
    return unpack2x16float(w)[i & 1u];
}

// escala · Σ x·q + mínimo · Σ x del grupo gi
fn aplicar(gi: u32, r: vec2<f32>) -> f32 {
    return mitad16(escalas[gi >> 1u], gi) * r.x + mitad16(minimos[gi >> 1u], gi) * r.y;
}

// Los 32 valores del bloque b de la fila col; sx = Σ x del bloque (el mismo para todas las filas).
fn bloque32(col: u32, b: u32, x: array<vec4<f32>, 8>, sx: f32) -> f32 {
    if (col >= p.n) {
        return 0.0;
    }
    let v = q4v[col * (p.k >> 5u) + b];
    let xq = xq8(v.x, x[0], x[1]) + xq8(v.y, x[2], x[3]) + xq8(v.z, x[4], x[5]) + xq8(v.w, x[6], x[7]);
    return aplicar(col * (p.k / p.grupo) + (32u * b) / p.grupo, vec2<f32>(xq, sx));
}

// Los 8 valores de la palabra w de la fila col.
fn palabra_fila(col: u32, w: u32, x0: vec4<f32>, x1: vec4<f32>) -> f32 {
    if (col >= p.n) {
        return 0.0;
    }
    let r = palabra8(q[col * (p.k >> 3u) + w], x0, x1);
    return aplicar(col * (p.k / p.grupo) + (8u * w) / p.grupo, r);
}

@compute @workgroup_size(64, 4)
fn principal(
    @builtin(workgroup_id) g: vec3<u32>,
    @builtin(num_workgroups) ng: vec3<u32>,
    @builtin(local_invocation_id) l: vec3<u32>,
) {
    let c0 = (lineal(g, ng) * FILAS + l.y) * POR_HILO;
    let fila = g.z;
    let base_a = fila * (p.k >> 2u);
    var acc = vec4<f32>(0.0);
    if (c0 < p.n) {
        if ((p.grupo & 31u) == 0u && (p.k & 31u) == 0u) {
            let bloques = p.k >> 5u;
            for (var b = l.x; b < bloques; b = b + HILOS) {
                let xa = base_a + 8u * b;
                let x = array<vec4<f32>, 8>(a4[xa], a4[xa + 1u], a4[xa + 2u], a4[xa + 3u], a4[xa + 4u], a4[xa + 5u], a4[xa + 6u], a4[xa + 7u]);
                let sx = dot(x[0] + x[1] + x[2] + x[3] + x[4] + x[5] + x[6] + x[7], vec4<f32>(1.0));
                acc = acc + vec4<f32>(bloque32(c0, b, x, sx), bloque32(c0 + 1u, b, x, sx), bloque32(c0 + 2u, b, x, sx), bloque32(c0 + 3u, b, x, sx));
            }
        } else {
            let palabras = p.k >> 3u;
            for (var w = l.x; w < palabras; w = w + HILOS) {
                let x0 = a4[base_a + 2u * w];
                let x1 = a4[base_a + 2u * w + 1u];
                acc = acc + vec4<f32>(
                    palabra_fila(c0, w, x0, x1),
                    palabra_fila(c0 + 1u, w, x0, x1),
                    palabra_fila(c0 + 2u, w, x0, x1),
                    palabra_fila(c0 + 3u, w, x0, x1)
                );
            }
        }
    }
    parcial[l.y][l.x] = acc;
    workgroupBarrier();
    for (var r = HILOS / 2u; r > 0u; r = r >> 1u) {
        if (l.x < r) {
            parcial[l.y][l.x] = parcial[l.y][l.x] + parcial[l.y][l.x + r];
        }
        workgroupBarrier();
    }
    if (l.x < POR_HILO) {
        let col = c0 + l.x;
        if (col < p.n) {
            var res = parcial[l.y][0][l.x];
            if (p.sesgo != 0u) {
                res = res + bitcast<f32>(s[col]);
            }
            c[fila * p.n + col] = bitcast<u32>(res);
        }
    }
}
