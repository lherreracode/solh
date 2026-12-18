//! usa: preludio
// Un workgroup de 256 hilos por fila de `columnas` elementos f32 (contiguas, desde off_x).
//   op 0: RMSNorm   y = x / sqrt(mean(x²) + eps) * w     (w de dtype dt_w, desde off_w; salida: una fila)
//   op 1: softmax   y = exp(x - max) / Σ exp(x - max)    (salida: una fila)
//   op 2: suma      op 3: máximo                          (salida: un f32 por fila)
//   op 4: argmax                                          (salida: un u32 por fila; el primero, y un NaN gana)
// Los NaN se propagan en máximo y softmax, como en PyTorch.
struct Parametros {
    filas: u32,
    columnas: u32,
    op: u32,
    dt_w: u32,
    off_x: u32,
    off_w: u32,
    eps: f32,
    _r: u32,
}

var<immediate> p: Parametros;
@group(0) @binding(0) var<storage, read> x: array<u32>;
@group(0) @binding(1) var<storage, read> w: array<u32>;
@group(0) @binding(2) var<storage, read_write> salida: array<u32>;

const H: u32 = 256u;
var<workgroup> red: array<f32, 256>;
var<workgroup> pos: array<u32, 256>;

fn es_nan(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7fffffffu) > 0x7f800000u;
}

// ¿(va, ia) gana a (vb, ib) en argmax/máximo? NaN gana; empate, el índice menor.
fn gana(va: f32, ia: u32, vb: f32, ib: u32) -> bool {
    if (es_nan(va) != es_nan(vb)) {
        return es_nan(va);
    }
    if (es_nan(va) || va == vb) {
        return ia < ib;
    }
    return va > vb;
}

fn leer(fila: u32, j: u32) -> f32 {
    return bitcast<f32>(x[p.off_x + fila * p.columnas + j]);
}

fn reducir_suma(l: u32) {
    var s = H / 2u;
    while (s > 0u) {
        if (l < s) {
            red[l] = red[l] + red[l + s];
        }
        workgroupBarrier();
        s = s / 2u;
    }
}

fn reducir_maximo(l: u32) {
    var s = H / 2u;
    while (s > 0u) {
        if (l < s && gana(red[l + s], pos[l + s], red[l], pos[l])) {
            red[l] = red[l + s];
            pos[l] = pos[l + s];
        }
        workgroupBarrier();
        s = s / 2u;
    }
}

@compute @workgroup_size(256)
fn principal(@builtin(workgroup_id) g: vec3<u32>, @builtin(num_workgroups) ng: vec3<u32>, @builtin(local_invocation_index) l: u32) {
    let fila = lineal(g, ng);
    if (fila >= p.filas) {
        return;
    }
    let n = p.columnas;
    let base = fila * n;
    // máximo y argmax (también lo usa softmax)
    if (p.op == 1u || p.op == 3u || p.op == 4u) {
        var mv = bitcast<f32>(0xff800000u);
        var mi = 0xffffffffu;
        for (var j = l; j < n; j = j + H) {
            let v = leer(fila, j);
            if (mi == 0xffffffffu || gana(v, j, mv, mi)) {
                mv = v;
                mi = j;
            }
        }
        red[l] = mv;
        pos[l] = mi;
        workgroupBarrier();
        reducir_maximo(l);
        let maximo = red[0];
        if (p.op == 3u) {
            if (l == 0u) { salida[fila] = bitcast<u32>(maximo); }
            return;
        }
        if (p.op == 4u) {
            if (l == 0u) { salida[fila] = pos[0]; }
            return;
        }
        workgroupBarrier();
        var s = 0.0;
        for (var j = l; j < n; j = j + H) {
            s = s + exp(leer(fila, j) - maximo);
        }
        red[l] = s;
        workgroupBarrier();
        reducir_suma(l);
        let total = red[0];
        for (var j = l; j < n; j = j + H) {
            salida[base + j] = bitcast<u32>(exp(leer(fila, j) - maximo) / total);
        }
        return;
    }
    // suma y RMSNorm
    var s = 0.0;
    for (var j = l; j < n; j = j + H) {
        let v = leer(fila, j);
        if (p.op == 0u) { s = s + v * v; } else { s = s + v; }
    }
    red[l] = s;
    workgroupBarrier();
    reducir_suma(l);
    let total = red[0];
    if (p.op == 2u) {
        if (l == 0u) { salida[fila] = bitcast<u32>(total); }
        return;
    }
    let r = inverseSqrt(total / f32(n) + p.eps);
    for (var j = l; j < n; j = j + H) {
        let iw = p.off_w + j;
        let peso = decodificar(w[palabra(iw, p.dt_w)], iw, p.dt_w);
        salida[base + j] = bitcast<u32>(leer(fila, j) * r * peso);
    }
}
