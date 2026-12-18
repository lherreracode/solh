//! usa: preludio
// Operaciones elemento a elemento en f32 sobre vistas con strides (rango ≤ 4; un stride 0 es broadcast). La salida es contigua.
//   op 0: a + b   1: a * b   2: a (copia: vuelve contigua una vista)   3: silu(a) * b (SwiGLU)   4: silu(a)
//   5: gelu_tanh(a) * b (GeGLU de Gemma, `gelu_pytorch_tanh`)
struct Parametros {
    n: u32,
    op: u32,
    off_a: u32,
    off_b: u32,
    _r0: u32,
    _r1: u32,
    _r2: u32,
    _r3: u32,
    dims: vec4<u32>,
    pasos_a: vec4<u32>,
    pasos_b: vec4<u32>,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> a: array<u32>;
@group(0) @binding(1) var<storage, read> b: array<u32>;
@group(0) @binding(2) var<storage, read_write> salida: array<u32>;

fn silu(x: f32) -> f32 {
    return x / (1.0 + exp(-x));
}

// 0.5 · x · (1 + tanh(√(2/π) · (x + 0.044715 · x³))). tanh de WGSL da NaN con argumentos grandes en algunos controladores: se
// acota, y desde |u| = 10 tanh(u) ya es ±1 en f32.
fn gelu_tanh(x: f32) -> f32 {
    let u = clamp(0.7978845608028654 * (x + 0.044715 * x * x * x), -10.0, 10.0);
    return 0.5 * x * (1.0 + tanh(u));
}

@compute @workgroup_size(64)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let i = lineal(g, ng) * 64u + l;
    if (i >= p.n) {
        return;
    }
    var r = i;
    var ia = p.off_a;
    var ib = p.off_b;
    let c3 = r % p.dims.w;
    r = r / p.dims.w;
    let c2 = r % p.dims.z;
    r = r / p.dims.z;
    let c1 = r % p.dims.y;
    let c0 = r / p.dims.y;
    ia = ia + c0 * p.pasos_a.x + c1 * p.pasos_a.y + c2 * p.pasos_a.z + c3 * p.pasos_a.w;
    ib = ib + c0 * p.pasos_b.x + c1 * p.pasos_b.y + c2 * p.pasos_b.z + c3 * p.pasos_b.w;
    let x = bitcast<f32>(a[ia]);
    var y: f32;
    switch p.op {
        case 0u: { y = x + bitcast<f32>(b[ib]); }
        case 1u: { y = x * bitcast<f32>(b[ib]); }
        case 3u: { y = silu(x) * bitcast<f32>(b[ib]); }
        case 4u: { y = silu(x); }
        case 5u: { y = gelu_tanh(x) * bitcast<f32>(b[ib]); }
        default: { y = x; }
    }
    salida[i] = bitcast<u32>(y);
}
