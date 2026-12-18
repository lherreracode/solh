//! usa: preludio
// salida[t, j] = tabla[ids[t], j] como f32. La tabla es de dtype dt (f32, f16 o bf16), [vocab, d] contigua desde off_tabla.
// Un id fuera del vocabulario da una fila de NaN en vez de leer fuera del buffer.
struct Parametros {
    tokens: u32,
    d: u32,
    vocab: u32,
    dt: u32,
    off_tabla: u32,
    _r0: u32,
    _r1: u32,
    _r2: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> tabla: array<u32>;
@group(0) @binding(1) var<storage, read> ids: array<u32>;
@group(0) @binding(2) var<storage, read_write> salida: array<u32>;

@compute @workgroup_size(64)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let i = lineal(g, ng) * 64u + l;
    if (i >= p.tokens * p.d) {
        return;
    }
    let t = i / p.d;
    let j = i % p.d;
    let id = ids[t];
    if (id >= p.vocab) {
        salida[i] = bitcast<u32>(nan());
        return;
    }
    let e = p.off_tabla + id * p.d + j;
    salida[i] = bitcast<u32>(decodificar(tabla[palabra(e, p.dt)], e, p.dt));
}
