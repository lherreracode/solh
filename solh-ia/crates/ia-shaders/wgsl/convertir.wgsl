//! usa: preludio
// Convierte n elementos contiguos (desde off_x) de dt_x a dt_salida, redondeando al par más cercano. Cada hilo escribe una palabra
// de la salida: un elemento f32, o dos f16/bf16 (la mitad alta de la última palabra queda en 0 si n es impar).
struct Parametros {
    n: u32,
    dt_x: u32,
    dt_salida: u32,
    off_x: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> x: array<u32>;
@group(0) @binding(1) var<storage, read_write> salida: array<u32>;

fn leer(i: u32) -> f32 {
    let e = p.off_x + i;
    return decodificar(x[palabra(e, p.dt_x)], e, p.dt_x);
}

@compute @workgroup_size(64)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let w = lineal(g, ng) * 64u + l;
    if (p.dt_salida == DT_F32) {
        if (w < p.n) {
            salida[w] = bitcast<u32>(leer(w));
        }
        return;
    }
    let i = w * 2u;
    if (i >= p.n) {
        return;
    }
    var palabra_salida = codificar16(leer(i), p.dt_salida);
    if (i + 1u < p.n) {
        palabra_salida = palabra_salida | (codificar16(leer(i + 1u), p.dt_salida) << 16u);
    }
    salida[w] = palabra_salida;
}
