//! usa: preludio
// Junta las partes de `atencion` (split-K en decode): por fila (token, cabeza), parcial [filas, partes, d + 2] con el máximo m, la
// suma y el acumulado sin normalizar de cada parte. salida = Σ acc_p · e^(m_p − M) / Σ suma_p · e^(m_p − M), con M el máximo de los
// m_p. Las partes sin claves (m = -inf) no aportan. Un workgroup de 128 hilos por fila: dimensiones l y l + 128 (d ≤ 256).
struct Parametros {
    filas: u32,
    partes: u32,
    d: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> parcial: array<u32>;
@group(0) @binding(1) var<storage, read_write> salida: array<u32>;

@compute @workgroup_size(128)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let fila = lineal(g, ng);
    if (fila >= p.filas) {
        return;
    }
    let ancho = p.d + 2u;
    let base = fila * p.partes * ancho;
    let menos_inf = bitcast<f32>(0xff800000u);
    var m = menos_inf;
    for (var i = 0u; i < p.partes; i = i + 1u) {
        m = max(m, bitcast<f32>(parcial[base + i * ancho]));
    }
    var suma = 0.0;
    var acc0 = 0.0;
    var acc1 = 0.0;
    let d0 = l;
    let d1 = l + 128u;
    for (var i = 0u; i < p.partes; i = i + 1u) {
        let b = base + i * ancho;
        let mi = bitcast<f32>(parcial[b]);
        if (mi == menos_inf) {
            continue;
        }
        let f = exp(mi - m);
        suma = suma + f * bitcast<f32>(parcial[b + 1u]);
        if (d0 < p.d) { acc0 = acc0 + f * bitcast<f32>(parcial[b + 2u + d0]); }
        if (d1 < p.d) { acc1 = acc1 + f * bitcast<f32>(parcial[b + 2u + d1]); }
    }
    let base_s = fila * p.d;
    if (d0 < p.d) { salida[base_s + d0] = bitcast<u32>(acc0 / suma); }
    if (d1 < p.d) { salida[base_s + d1] = bitcast<u32>(acc1 / suma); }
}
