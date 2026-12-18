// Atención del prefill por tiles (M8): un workgroup de 128 hilos toma 32 tokens de una cabeza y recorre las claves de a bloques de 32,
// con q, k/v y los pesos en memoria compartida y softmax en línea. Cada bloque de k y v se lee una vez para los 32 tokens (en
// `atencion` cada token releía todas sus claves).
//   q: f32 [tq, hq, d]   k, v: f32 o f16 (dt_kv, la KV cache de M9) [tk, hkv, d]   salida: f32 [tq, hq, d]
//   (d múltiplo de 16, d ≤ 128)
//   Igual que `atencion`: la cabeza h usa la de k/v h / (hq / hkv) y, con causal, el token t ve las claves j ≤ pos0 + t.
// El hilo l trabaja en la fila r = l / 4 del tile y la columna c = l % 4: puntajes de las claves c, c + 4, …, c + 28 del bloque y,
// en la salida, los vec4 c, c + 4, …, c + 28 (dimensiones 4c…4c + 3 de cada grupo de 16). Los 4 hilos de una fila son vecinos y
// combinan máximo y suma en `red`. Con filas de 33 vec4 (y 36 f32 en `ps`) los accesos de un warp no chocan en los bancos.
struct Parametros {
    tq: u32,
    tk: u32,
    hq: u32,
    hkv: u32,
    d: u32,
    pos0: u32,
    causal: u32,
    escala: f32,
    // tipo de k y v: DT_F32 o DT_F16
    dt_kv: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> q: array<u32>;
@group(0) @binding(1) var<storage, read> k: array<u32>;
@group(0) @binding(2) var<storage, read> v: array<u32>;
@group(0) @binding(3) var<storage, read_write> salida: array<u32>;

// el mismo código que DT_F16 del preludio (este kernel no lo usa)
const DT_F16: u32 = 1u;
const BQ: u32 = 32u;
const BK: u32 = 32u;
// fila de q o k/v: hasta 32 vec4 (d ≤ 128) y uno de relleno
const FV: u32 = 33u;
const FP: u32 = 36u;
var<workgroup> qs: array<vec4<f32>, 1056>;
var<workgroup> kv: array<vec4<f32>, 1056>;
var<workgroup> ps: array<f32, 1152>;
var<workgroup> red: array<f32, 128>;

fn menos_infinito() -> f32 {
    return bitcast<f32>(0xff800000u);
}

// 4 valores desde el elemento b (múltiplo de 4): en f16 son dos palabras.
fn leer4(b: u32) -> vec4<f32> {
    if (p.dt_kv == DT_F16) {
        return vec4<f32>(unpack2x16float(k[b >> 1u]), unpack2x16float(k[(b >> 1u) + 1u]));
    }
    return vec4<f32>(bitcast<f32>(k[b]), bitcast<f32>(k[b + 1u]), bitcast<f32>(k[b + 2u]), bitcast<f32>(k[b + 3u]));
}

fn leer4_v(b: u32) -> vec4<f32> {
    if (p.dt_kv == DT_F16) {
        return vec4<f32>(unpack2x16float(v[b >> 1u]), unpack2x16float(v[(b >> 1u) + 1u]));
    }
    return vec4<f32>(bitcast<f32>(v[b]), bitcast<f32>(v[b + 1u]), bitcast<f32>(v[b + 2u]), bitcast<f32>(v[b + 3u]));
}

// Combina un valor por hilo entre los 4 hilos de la fila r: máximo si `maximo`, si no suma.
fn fila(l: u32, r: u32, x: f32, maximo: bool) -> f32 {
    red[l] = x;
    workgroupBarrier();
    let a = red[r * 4u];
    let b = red[r * 4u + 1u];
    let c = red[r * 4u + 2u];
    let e = red[r * 4u + 3u];
    workgroupBarrier();
    if (maximo) {
        return max(max(a, b), max(c, e));
    }
    return (a + b) + (c + e);
}

// -inf si la clave j no es visible (j ≥ limite)
fn visible(s: f32, j: u32, limite: u32) -> f32 {
    return select(menos_infinito(), s, j < limite);
}

fn peso(s: f32, m: f32) -> f32 {
    return select(exp(s - m), 0.0, s == menos_infinito());
}

@compute @workgroup_size(128)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let t0 = g.x * BQ;
    let h = g.y;
    let hk = h / (p.hq / p.hkv);
    let r = l / 4u;
    let c = l % 4u;
    let t = t0 + r;
    let n4 = p.d / 4u;
    let n16 = p.d / 16u;
    let paso_k = p.hkv * p.d;
    for (var e = l; e < BQ * n4; e = e + 128u) {
        let fq = e / n4;
        let x = e % n4;
        var val = vec4<f32>(0.0);
        if (t0 + fq < p.tq) {
            let b = ((t0 + fq) * p.hq + h) * p.d + 4u * x;
            val = vec4<f32>(bitcast<f32>(q[b]), bitcast<f32>(q[b + 1u]), bitcast<f32>(q[b + 2u]), bitcast<f32>(q[b + 3u])) * p.escala;
        }
        qs[fq * FV + x] = val;
    }
    // claves que ve la fila r y, para el workgroup, la última fila del tile
    var limite = p.tk;
    var hasta = p.tk;
    if (p.causal != 0u) {
        limite = min(p.tk, p.pos0 + t + 1u);
        hasta = min(p.tk, p.pos0 + min(p.tq, t0 + BQ));
    }
    var m = menos_infinito();
    var suma = 0.0;
    var o0 = vec4<f32>(0.0);
    var o1 = vec4<f32>(0.0);
    var o2 = vec4<f32>(0.0);
    var o3 = vec4<f32>(0.0);
    var o4 = vec4<f32>(0.0);
    var o5 = vec4<f32>(0.0);
    var o6 = vec4<f32>(0.0);
    var o7 = vec4<f32>(0.0);
    for (var j0 = 0u; j0 < hasta; j0 = j0 + BK) {
        let n = min(BK, hasta - j0);
        // k del bloque (las claves que faltan quedan en 0)
        for (var e = l; e < BK * n4; e = e + 128u) {
            let fk = e / n4;
            let x = e % n4;
            var val = vec4<f32>(0.0);
            if (fk < n) {
                val = leer4((j0 + fk) * paso_k + hk * p.d + 4u * x);
            }
            kv[fk * FV + x] = val;
        }
        workgroupBarrier();
        var s0 = 0.0;
        var s1 = 0.0;
        var s2 = 0.0;
        var s3 = 0.0;
        var s4 = 0.0;
        var s5 = 0.0;
        var s6 = 0.0;
        var s7 = 0.0;
        for (var x = 0u; x < n4; x = x + 1u) {
            let qv = qs[r * FV + x];
            s0 = s0 + dot(qv, kv[c * FV + x]);
            s1 = s1 + dot(qv, kv[(c + 4u) * FV + x]);
            s2 = s2 + dot(qv, kv[(c + 8u) * FV + x]);
            s3 = s3 + dot(qv, kv[(c + 12u) * FV + x]);
            s4 = s4 + dot(qv, kv[(c + 16u) * FV + x]);
            s5 = s5 + dot(qv, kv[(c + 20u) * FV + x]);
            s6 = s6 + dot(qv, kv[(c + 24u) * FV + x]);
            s7 = s7 + dot(qv, kv[(c + 28u) * FV + x]);
        }
        let jc = j0 + c;
        s0 = visible(s0, jc, limite);
        s1 = visible(s1, jc + 4u, limite);
        s2 = visible(s2, jc + 8u, limite);
        s3 = visible(s3, jc + 12u, limite);
        s4 = visible(s4, jc + 16u, limite);
        s5 = visible(s5, jc + 20u, limite);
        s6 = visible(s6, jc + 24u, limite);
        s7 = visible(s7, jc + 28u, limite);
        let mx = max(max(max(s0, s1), max(s2, s3)), max(max(s4, s5), max(s6, s7)));
        // las barreras de `fila` además separan la lectura de k de la escritura de v en `kv`
        let m_nuevo = max(m, fila(l, r, mx, true));
        let w0 = peso(s0, m_nuevo);
        let w1 = peso(s1, m_nuevo);
        let w2 = peso(s2, m_nuevo);
        let w3 = peso(s3, m_nuevo);
        let w4 = peso(s4, m_nuevo);
        let w5 = peso(s5, m_nuevo);
        let w6 = peso(s6, m_nuevo);
        let w7 = peso(s7, m_nuevo);
        let suma_bloque = fila(l, r, ((w0 + w1) + (w2 + w3)) + ((w4 + w5) + (w6 + w7)), false);
        let bp = r * FP + c;
        ps[bp] = w0;
        ps[bp + 4u] = w1;
        ps[bp + 8u] = w2;
        ps[bp + 12u] = w3;
        ps[bp + 16u] = w4;
        ps[bp + 20u] = w5;
        ps[bp + 24u] = w6;
        ps[bp + 28u] = w7;
        // m = -inf solo hasta la primera clave visible, con o y suma en 0
        var factor = 0.0;
        if (m != menos_infinito()) {
            factor = exp(m - m_nuevo);
        }
        suma = suma * factor + suma_bloque;
        m = m_nuevo;
        for (var e = l; e < BK * n4; e = e + 128u) {
            let fk = e / n4;
            let x = e % n4;
            var val = vec4<f32>(0.0);
            if (fk < n) {
                val = leer4_v((j0 + fk) * paso_k + hk * p.d + 4u * x);
            }
            kv[fk * FV + x] = val;
        }
        workgroupBarrier();
        o0 = o0 * factor;
        o1 = o1 * factor;
        o2 = o2 * factor;
        o3 = o3 * factor;
        o4 = o4 * factor;
        o5 = o5 * factor;
        o6 = o6 * factor;
        o7 = o7 * factor;
        for (var j = 0u; j < n; j = j + 1u) {
            let w = ps[r * FP + j];
            let b = j * FV + c;
            o0 = o0 + w * kv[b];
            if (n16 > 1u) { o1 = o1 + w * kv[b + 4u]; }
            if (n16 > 2u) { o2 = o2 + w * kv[b + 8u]; }
            if (n16 > 3u) { o3 = o3 + w * kv[b + 12u]; }
            if (n16 > 4u) { o4 = o4 + w * kv[b + 16u]; }
            if (n16 > 5u) { o5 = o5 + w * kv[b + 20u]; }
            if (n16 > 6u) { o6 = o6 + w * kv[b + 24u]; }
            if (n16 > 7u) { o7 = o7 + w * kv[b + 28u]; }
        }
        // nadie vuelve a escribir `kv` ni `ps` hasta que todos los leyeron
        workgroupBarrier();
    }
    if (t >= p.tq) {
        return;
    }
    let bs = (t * p.hq + h) * p.d + 4u * c;
    escribir(bs, o0 / suma);
    if (n16 > 1u) { escribir(bs + 16u, o1 / suma); }
    if (n16 > 2u) { escribir(bs + 32u, o2 / suma); }
    if (n16 > 3u) { escribir(bs + 48u, o3 / suma); }
    if (n16 > 4u) { escribir(bs + 64u, o4 / suma); }
    if (n16 > 5u) { escribir(bs + 80u, o5 / suma); }
    if (n16 > 6u) { escribir(bs + 96u, o6 / suma); }
    if (n16 > 7u) { escribir(bs + 112u, o7 / suma); }
}

fn escribir(b: u32, x: vec4<f32>) {
    salida[b] = bitcast<u32>(x.x);
    salida[b + 1u] = bitcast<u32>(x.y);
    salida[b + 2u] = bitcast<u32>(x.z);
    salida[b + 3u] = bitcast<u32>(x.w);
}
