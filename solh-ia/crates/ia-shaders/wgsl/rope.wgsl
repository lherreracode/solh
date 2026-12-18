//! usa: preludio
// RoPE de mitades rotadas (rotate_half, como Qwen2/Llama en transformers), con tablas de coseno y seno precalculadas en el host:
//   x: f32 [tokens, cabezas, d]   cos, sen: f32 [max_pos, d/2]   posiciones: u32 [tokens]   salida: f32 [tokens, cabezas, d]
//   salida[i] = x[i]·cos − x[i+d/2]·sen      salida[i+d/2] = x[i+d/2]·cos + x[i]·sen      (i < d/2)
// Una posición fuera de la tabla da NaN en vez de leer fuera del buffer.
struct Parametros {
    tokens: u32,
    cabezas: u32,
    d: u32,
    max_pos: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> x: array<u32>;
@group(0) @binding(1) var<storage, read> cosenos: array<u32>;
@group(0) @binding(2) var<storage, read> senos: array<u32>;
@group(0) @binding(3) var<storage, read> posiciones: array<u32>;
@group(0) @binding(4) var<storage, read_write> salida: array<u32>;

@compute @workgroup_size(64)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let mitad_d = p.d / 2u;
    let id = lineal(g, ng) * 64u + l;
    if (id >= p.tokens * p.cabezas * mitad_d) {
        return;
    }
    let i = id % mitad_d;
    let fila = id / mitad_d; // token * cabezas + cabeza
    let token = fila / p.cabezas;
    let base = fila * p.d;
    let posicion = posiciones[token];
    if (posicion >= p.max_pos) {
        salida[base + i] = bitcast<u32>(nan());
        salida[base + i + mitad_d] = bitcast<u32>(nan());
        return;
    }
    let c = bitcast<f32>(cosenos[posicion * mitad_d + i]);
    let s = bitcast<f32>(senos[posicion * mitad_d + i]);
    let x1 = bitcast<f32>(x[base + i]);
    let x2 = bitcast<f32>(x[base + i + mitad_d]);
    salida[base + i] = bitcast<u32>(x1 * c + (-x2) * s);
    salida[base + i + mitad_d] = bitcast<u32>(x2 * c + x1 * s);
}
