//! usa: preludio
// C[l] = A[l] · B[l] por lotes, acumulando en f32. Cada workgroup (256 hilos) calcula un tile de 64×64 de C y cada hilo 4×4 en
// registros (filas ty + 16i, columnas tx + 16j; acc_i es la fila i, sin arreglos: naga los deja en memoria local); A y B pasan por memoria compartida de a 16 valores de k (M8). Las cargas son
// coalescidas: siguiendo k para A y para B transpuesta (los pesos), siguiendo n para B normal.
//   A: f32, filas contiguas [M, K] desde off_a + l * paso_a.
//   B: dtype dt_b (f32, f16 o bf16) desde off_b + l * paso_b (paso 0: los mismos pesos para todos los lotes);
//      [K, N] contigua, o, con b_transpuesta, guardada como [N, K] (los pesos de las capas lineales: y = x Wᵀ).
//   C: f32 contigua [lotes, M, N].
struct Parametros {
    m: u32,
    n: u32,
    k: u32,
    dt_b: u32,
    b_transpuesta: u32,
    off_a: u32,
    off_b: u32,
    paso_a: u32,
    paso_b: u32,
    _r0: u32,
    _r1: u32,
    _r2: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> a: array<u32>;
@group(0) @binding(1) var<storage, read> b: array<u32>;
@group(0) @binding(2) var<storage, read_write> c: array<u32>;

const TK: u32 = 16u;
const TM: u32 = 64u;
var<workgroup> ta: array<array<f32, 64>, 16>;
var<workgroup> tb: array<array<f32, 64>, 16>;

fn leer_b(lote: u32, fila_k: u32, col: u32) -> f32 {
    var i = p.off_b + lote * p.paso_b;
    if (p.b_transpuesta != 0u) {
        i = i + col * p.k + fila_k;
    } else {
        i = i + fila_k * p.n + col;
    }
    return decodificar(b[palabra(i, p.dt_b)], i, p.dt_b);
}

@compute @workgroup_size(16, 16)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let tx = l % 16u;
    let ty = l / 16u;
    let fila0 = g.y * TM;
    let col0 = g.x * TM;
    let lote = g.z;
    let base_a = p.off_a + lote * p.paso_a;
    var acc0 = vec4<f32>(0.0);
    var acc1 = vec4<f32>(0.0);
    var acc2 = vec4<f32>(0.0);
    var acc3 = vec4<f32>(0.0);
    let tiles = (p.k + TK - 1u) / TK;
    for (var t = 0u; t < tiles; t = t + 1u) {
        let k0 = t * TK;
        // 64 × 16 de A y de B: 4 elementos por hilo
        for (var r = 0u; r < 4u; r = r + 1u) {
            let e = l + 256u * r;
            let fila = e / TK;
            let kk = e % TK;
            var va = 0.0;
            if (fila0 + fila < p.m && k0 + kk < p.k) {
                va = bitcast<f32>(a[base_a + (fila0 + fila) * p.k + k0 + kk]);
            }
            ta[kk][fila] = va;
            var col: u32;
            var kb: u32;
            if (p.b_transpuesta != 0u) {
                col = e / TK;
                kb = e % TK;
            } else {
                col = e % TM;
                kb = e / TM;
            }
            var vb = 0.0;
            if (col0 + col < p.n && k0 + kb < p.k) {
                vb = leer_b(lote, k0 + kb, col0 + col);
            }
            tb[kb][col] = vb;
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
    escribir(lote, fila0 + ty, col0 + tx, acc0);
    escribir(lote, fila0 + ty + 16u, col0 + tx, acc1);
    escribir(lote, fila0 + ty + 32u, col0 + tx, acc2);
    escribir(lote, fila0 + ty + 48u, col0 + tx, acc3);
}

// Las 4 columnas col, col + 16, col + 32 y col + 48 de una fila.
fn escribir(lote: u32, fila: u32, col: u32, v: vec4<f32>) {
    if (fila >= p.m) {
        return;
    }
    let base = (lote * p.m + fila) * p.n;
    if (col < p.n) { c[base + col] = bitcast<u32>(v.x); }
    if (col + 16u < p.n) { c[base + col + 16u] = bitcast<u32>(v.y); }
    if (col + 32u < p.n) { c[base + col + 32u] = bitcast<u32>(v.z); }
    if (col + 48u < p.n) { c[base + col + 48u] = bitcast<u32>(v.w); }
}
