//! usa: preludio
// Atención por bloques de claves con softmax en línea, GQA y máscara causal (M8). Un workgroup de 128 hilos por (token, cabeza).
//   q: f32 [tq, hq, d]   k, v: f32 o f16 (dt_kv, la KV cache de M9) [tk, hkv, d]   salida: f32 [tq, hq, d]   (d ≤ 256)
//   La cabeza h usa la cabeza de k/v h / (hq / hkv). Con causal, el token t (en la posición pos0 + t) ve las claves j ≤ pos0 + t.
//   Con `ventana` > 0 (ventana deslizante de Gemma), además solo las de los últimos `ventana` lugares: j > pos0 + t − ventana.
// Por cada bloque de 128 claves: cada hilo calcula el puntaje de una clave (q está en memoria compartida), se reducen el máximo y la
// suma del bloque, y cada hilo acumula las dimensiones l y l + 128 de la salida leyendo V coalescido. Así hay unas 16 barreras por
// bloque y no por clave.
// Con `partes` > 1 (decode: pocas filas, muchas claves), las claves se reparten en z: la parte z toma `bloques` bloques seguidos y
// escribe en `parcial` [tq · hq, partes, d + 2] su máximo, su suma y el acumulado sin normalizar; `atencion_juntar` los combina.
struct Parametros {
    tq: u32,
    tk: u32,
    hq: u32,
    hkv: u32,
    d: u32,
    pos0: u32,
    causal: u32,
    escala: f32,
    partes: u32,
    bloques: u32,
    ventana: u32,
    // tipo de k y v: DT_F32 o DT_F16
    dt_kv: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> q: array<u32>;
@group(0) @binding(1) var<storage, read> k: array<u32>;
@group(0) @binding(2) var<storage, read> v: array<u32>;
@group(0) @binding(3) var<storage, read_write> salida: array<u32>;
@group(0) @binding(4) var<storage, read_write> parcial: array<u32>;

const H: u32 = 128u;
var<workgroup> qs: array<f32, 256>;
var<workgroup> pesos: array<f32, 128>;
var<workgroup> red: array<f32, 128>;

// El elemento i de k o de v, en f32 o en f16.
fn kv_k(i: u32) -> f32 {
    if (p.dt_kv == DT_F16) {
        return unpack2x16float(k[i >> 1u])[i & 1u];
    }
    return bitcast<f32>(k[i]);
}

fn kv_v(i: u32) -> f32 {
    if (p.dt_kv == DT_F16) {
        return unpack2x16float(v[i >> 1u])[i & 1u];
    }
    return bitcast<f32>(v[i]);
}

fn menos_infinito() -> f32 {
    return bitcast<f32>(0xff800000u);
}

// Reduce `red` (128 valores) a red[0]: máximo si `maximo`, si no suma. Un NaN se propaga en los dos casos.
fn reducir(l: u32, maximo: bool) -> f32 {
    workgroupBarrier();
    for (var s = H / 2u; s > 0u; s = s >> 1u) {
        if (l < s) {
            let a = red[l];
            let b = red[l + s];
            if (maximo) {
                // max() de WGSL no garantiza propagar NaN
                if (a != a || b != b) {
                    red[l] = nan();
                } else {
                    red[l] = max(a, b);
                }
            } else {
                red[l] = a + b;
            }
        }
        workgroupBarrier();
    }
    let r = red[0];
    workgroupBarrier();
    return r;
}

@compute @workgroup_size(128)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let id = lineal(g, ng);
    // uniforme en el workgroup: todos los hilos salen juntos
    if (id >= p.tq * p.hq) {
        return;
    }
    let t = id / p.hq;
    let h = id % p.hq;
    let hk = h / (p.hq / p.hkv);
    let base_q = (t * p.hq + h) * p.d;
    let d0 = l;
    let d1 = l + H;
    if (d0 < p.d) { qs[d0] = bitcast<f32>(q[base_q + d0]) * p.escala; }
    if (d1 < p.d) { qs[d1] = bitcast<f32>(q[base_q + d1]) * p.escala; }
    workgroupBarrier();
    var limite = p.tk;
    if (p.causal != 0u) {
        limite = min(p.tk, p.pos0 + t + 1u);
    }
    let paso_k = p.hkv * p.d;
    var m = menos_infinito();
    var suma = 0.0;
    var acc0 = 0.0;
    var acc1 = 0.0;
    // La primera clave visible con ventana; los bloques enteros antes de ella ni se recorren.
    var primera = 0u;
    if (p.ventana > 0u && p.pos0 + t + 1u > p.ventana) {
        primera = p.pos0 + t + 1u - p.ventana;
    }
    // La parte z cubre [z · bloques · H, (z + 1) · bloques · H); con ventana, empieza más tarde pero termina donde termina.
    let inicio_parte = g.z * p.bloques * H;
    let desde = max(inicio_parte, (primera / H) * H);
    let hasta = min(limite, inicio_parte + p.bloques * H);
    for (var inicio = desde; inicio < hasta; inicio = inicio + H) {
        let n = min(H, hasta - inicio);
        // puntaje de la clave inicio + l
        var s = menos_infinito();
        if (l < n && inicio + l >= primera) {
            let base_k = (inicio + l) * paso_k + hk * p.d;
            var punto = 0.0;
            for (var i = 0u; i < p.d; i = i + 1u) {
                punto = punto + qs[i] * kv_k(base_k + i);
            }
            s = punto;
        }
        red[l] = s;
        let m_bloque = reducir(l, true);
        let m_nuevo = max(m, m_bloque);
        // una clave fuera de la ventana pesa 0 (con un bloque todo afuera, exp(-inf - -inf) sería NaN)
        var peso = 0.0;
        if (l < n && s != menos_infinito()) {
            peso = exp(s - m_nuevo);
        }
        pesos[l] = peso;
        red[l] = peso;
        let suma_bloque = reducir(l, false);
        // m = -inf solo antes del primer bloque, con acc y suma en 0
        var factor = 0.0;
        if (m != menos_infinito()) {
            factor = exp(m - m_nuevo);
        }
        suma = suma * factor + suma_bloque;
        var b0 = 0.0;
        var b1 = 0.0;
        for (var j = 0u; j < n; j = j + 1u) {
            let base_v = (inicio + j) * paso_k + hk * p.d;
            let w = pesos[j];
            if (d0 < p.d) { b0 = b0 + w * kv_v(base_v + d0); }
            if (d1 < p.d) { b1 = b1 + w * kv_v(base_v + d1); }
        }
        acc0 = acc0 * factor + b0;
        acc1 = acc1 * factor + b1;
        m = m_nuevo;
        // nadie vuelve a escribir `pesos` hasta que todos lo leyeron
        workgroupBarrier();
    }
    if (p.partes == 1u) {
        if (d0 < p.d) { salida[base_q + d0] = bitcast<u32>(acc0 / suma); }
        if (d1 < p.d) { salida[base_q + d1] = bitcast<u32>(acc1 / suma); }
        return;
    }
    // sin claves en esta parte (causal): m = -inf y suma 0
    let base_p = (id * p.partes + g.z) * (p.d + 2u);
    if (l == 0u) {
        parcial[base_p] = bitcast<u32>(m);
        parcial[base_p + 1u] = bitcast<u32>(suma);
    }
    if (d0 < p.d) { parcial[base_p + 2u + d0] = bitcast<u32>(acc0); }
    if (d1 < p.d) { parcial[base_p + 2u + d1] = bitcast<u32>(acc1); }
}
