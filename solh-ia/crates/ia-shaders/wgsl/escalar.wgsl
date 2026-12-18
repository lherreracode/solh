// Prueba de push constants y de grupos incompletos: x[i] = x[i] * k + c para i < n.
struct Parametros {
    n: u32,
    k: f32,
    c: f32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read_write> x: array<f32>;

@compute @workgroup_size(64)
fn principal(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if (i < p.n) {
        x[i] = x[i] * p.k + p.c;
    }
}
