//! usa: preludio
// C = A · Wᵀ con W de 4 bits (M9, formato q4 de docs/cuantizacion.md), para el prefill. Como matmul.wgsl (tiles de 64×64, 4×4
// por hilo, de a 16 valores de k): cada valor de W se desempaqueta al cargarlo en memoria compartida (q · escala + mínimo de su
// grupo), así los pesos no pasan nunca a f16 en la VRAM. Al cargar el tile de W, cada hilo toma una columna y 4 valores seguidos
// de k: una palabra y, con grupos múltiplos de 16, una sola escala y un solo mínimo.
//   A: f32 [m, k] contigua desde 0.
//   q: u32 [n, k / 8], el valor j de una palabra en los bits 4j..4j+3; escalas, minimos: f16 [n, k / grupo].
//   C: f32 [m, n].
struct Parametros {
    m: u32,
    n: u32,
    k: u32,
    grupo: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> a: array<u32>;
@group(0) @binding(1) var<storage, read> q: array<u32>;
@group(0) @binding(2) var<storage, read_write> c: array<u32>;
@group(0) @binding(3) var<storage, read> escalas: array<u32>;
@group(0) @binding(4) var<storage, read> minimos: array<u32>;

const TK: u32 = 16u;
const TM: u32 = 64u;
var<workgroup> ta: array<array<f32, 64>, 16>;
var<workgroup> tb: array<array<f32, 64>, 16>;

// La mitad i % 2 de una palabra con dos f16, convertida por hardware.
fn mitad16(w: u32, i: u32) -> f32 {
    return unpack2x16float(w)[i & 1u];
}

// W[col, kk] desempaquetado.
fn leer_w(col: u32, kk: u32) -> f32 {
    let v = q[col * (p.k >> 3u) + (kk >> 3u)];
    let nib = f32((v >> (4u * (kk & 7u))) & 15u);
    let gi = col * (p.k / p.grupo) + kk / p.grupo;
    return nib * mitad16(escalas[gi >> 1u], gi) + mitad16(minimos[gi >> 1u], gi);
}

@compute @workgroup_size(16, 16)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let tx = l % 16u;
    let ty = l / 16u;
    let fila0 = g.y * TM;
    let col0 = g.x * TM;
    var acc0 = vec4<f32>(0.0);
    var acc1 = vec4<f32>(0.0);
    var acc2 = vec4<f32>(0.0);
    var acc3 = vec4<f32>(0.0);
    let tiles = (p.k + TK - 1u) / TK;
    for (var t = 0u; t < tiles; t = t + 1u) {
        let k0 = t * TK;
        for (var r = 0u; r < 4u; r = r + 1u) {
            let e = l + 256u * r;
            let fila = e / TK;
            let kk = e % TK;
            var va = 0.0;
            if (fila0 + fila < p.m && k0 + kk < p.k) {
                va = bitcast<f32>(a[(fila0 + fila) * p.k + k0 + kk]);
            }
            ta[kk][fila] = va;
        }
        // W transpuesta: la columna `col` de B es la fila `col` de W. Hilo l: columna l / 4, valores k0 + 4·(l % 4) .. + 3.
        let col = l / 4u;
        let kb = 4u * (l % 4u);
        if (col0 + col < p.n && k0 + kb + 3u < p.k && (p.grupo & 15u) == 0u) {
            let fila = col0 + col;
            let kk = k0 + kb;
            let v = q[fila * (p.k >> 3u) + (kk >> 3u)] >> (4u * (kk & 7u));
            let gi = fila * (p.k / p.grupo) + kk / p.grupo;
            let esc = mitad16(escalas[gi >> 1u], gi);
            let mn = mitad16(minimos[gi >> 1u], gi);
            tb[kb][col] = f32(v & 15u) * esc + mn;
            tb[kb + 1u][col] = f32((v >> 4u) & 15u) * esc + mn;
            tb[kb + 2u][col] = f32((v >> 8u) & 15u) * esc + mn;
            tb[kb + 3u][col] = f32((v >> 12u) & 15u) * esc + mn;
        } else {
            for (var j = 0u; j < 4u; j = j + 1u) {
                var vb = 0.0;
                if (col0 + col < p.n && k0 + kb + j < p.k) {
                    vb = leer_w(col0 + col, k0 + kb + j);
                }
                tb[kb + j][col] = vb;
            }
        }
        workgroupBarrier();
        for (var kk = 0u; kk < TK; kk = kk + 1u) {
            let fa = vec4<f32>(ta[kk][ty], ta[kk][ty + 16u], ta[kk][ty + 32u], ta[kk][ty + 48u]);
            let fb = vec4<f32>(tb[kk][tx], tb[kk][tx + 16u], tb[kk][tx + 32u], tb[kk][tx + 48u]);
            acc0 = acc0 + fa.x * fb;
            acc1 = acc1 + fa.y * fb;
            acc2 = acc2 + fa.z * fb;
            acc3 = acc3 + fa.w * fb;
        }
        workgroupBarrier();
    }
    escribir(fila0 + ty, col0 + tx, acc0);
    escribir(fila0 + ty + 16u, col0 + tx, acc1);
    escribir(fila0 + ty + 32u, col0 + tx, acc2);
    escribir(fila0 + ty + 48u, col0 + tx, acc3);
}

fn escribir(fila: u32, col: u32, v: vec4<f32>) {
    if (fila >= p.m) {
        return;
    }
    let base = fila * p.n;
    if (col < p.n) { c[base + col] = bitcast<u32>(v.x); }
    if (col + 16u < p.n) { c[base + col + 16u] = bitcast<u32>(v.y); }
    if (col + 32u < p.n) { c[base + col + 32u] = bitcast<u32>(v.z); }
    if (col + 48u < p.n) { c[base + col + 48u] = bitcast<u32>(v.w); }
}
