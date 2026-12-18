//! Diff unificado de líneas (Myers), para mostrar al usuario lo que propone el agente antes de aplicarlo.
//!
//! Solo se usa para mostrar: aplicar un cambio nunca pasa por el diff (se escribe el contenido nuevo entero, después de comprobar
//! que el archivo sigue como estaba).

/// Líneas de contexto alrededor de cada cambio.
const CONTEXTO: usize = 3;
/// Si los archivos difieren en más líneas que esto, se muestra todo como reemplazado (Myers es O(N·D)).
const MAX_DISTANCIA: usize = 4000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Op {
    Igual,
    Quitar,
    Poner,
}

/// El diff unificado de `antes` a `despues` (`None`: el archivo no existe), con encabezados `a/ruta` y `b/ruta`. Vacío si son
/// iguales.
pub fn unificado(ruta: &str, antes: Option<&str>, despues: Option<&str>) -> String {
    let a: Vec<&str> = antes.map_or(Vec::new(), |t| t.lines().collect());
    let b: Vec<&str> = despues.map_or(Vec::new(), |t| t.lines().collect());
    if antes == despues {
        return String::new();
    }
    let ops = operaciones(&a, &b);
    let mut s = format!(
        "--- {}\n+++ {}\n",
        antes.map_or("/dev/null".to_owned(), |_| format!("a/{ruta}")),
        despues.map_or("/dev/null".to_owned(), |_| format!("b/{ruta}"))
    );
    // posición de cada op en a y en b
    let mut pos = Vec::with_capacity(ops.len());
    let (mut i, mut j) = (0, 0);
    for op in &ops {
        pos.push((i, j));
        match op {
            Op::Igual => {
                i += 1;
                j += 1;
            }
            Op::Quitar => i += 1,
            Op::Poner => j += 1,
        }
    }
    let cambios: Vec<usize> = (0..ops.len()).filter(|&k| ops[k] != Op::Igual).collect();
    let mut k = 0;
    while k < cambios.len() {
        // un trozo: cambios separados por menos de 2·CONTEXTO iguales van juntos
        let desde = cambios[k].saturating_sub(CONTEXTO);
        let mut ultimo = cambios[k];
        while k + 1 < cambios.len() && cambios[k + 1] - ultimo <= 2 * CONTEXTO {
            k += 1;
            ultimo = cambios[k];
        }
        let hasta = (ultimo + CONTEXTO + 1).min(ops.len());
        let n_a = ops[desde..hasta]
            .iter()
            .filter(|o| **o != Op::Poner)
            .count();
        let n_b = ops[desde..hasta]
            .iter()
            .filter(|o| **o != Op::Quitar)
            .count();
        let (ia, ib) = pos[desde];
        let inicio = |p: usize, n: usize| if n == 0 { p } else { p + 1 };
        s.push_str(&format!(
            "@@ -{},{n_a} +{},{n_b} @@\n",
            inicio(ia, n_a),
            inicio(ib, n_b)
        ));
        for (op, &(ia, ib)) in ops[desde..hasta].iter().zip(&pos[desde..hasta]) {
            match op {
                Op::Igual => s.push_str(&format!(" {}\n", a[ia])),
                Op::Quitar => s.push_str(&format!("-{}\n", a[ia])),
                Op::Poner => s.push_str(&format!("+{}\n", b[ib])),
            }
        }
        k += 1;
    }
    s
}

/// La secuencia mínima de operaciones de `a` a `b` (Myers, con las fronteras guardadas para volver).
fn operaciones(a: &[&str], b: &[&str]) -> Vec<Op> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = (n + m) as usize;
    let tope = max.min(MAX_DISTANCIA);
    let off = max as isize + 1;
    let mut v = vec![0isize; 2 * max + 3];
    let mut trazas: Vec<Vec<isize>> = Vec::new();
    let mut fin = None;
    'buscar: for d in 0..=tope as isize {
        trazas.push(v.clone());
        let mut k = -d;
        while k <= d {
            let mut x =
                if k == -d || (k != d && v[(off + k - 1) as usize] < v[(off + k + 1) as usize]) {
                    v[(off + k + 1) as usize]
                } else {
                    v[(off + k - 1) as usize] + 1
                };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[(off + k) as usize] = x;
            if x >= n && y >= m {
                fin = Some(d);
                break 'buscar;
            }
            k += 2;
        }
    }
    let Some(dmax) = fin else {
        // demasiado distintos: todo afuera y todo adentro
        let mut ops = vec![Op::Quitar; a.len()];
        ops.extend(std::iter::repeat_n(Op::Poner, b.len()));
        return ops;
    };
    let mut ops = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (0..=dmax).rev() {
        // trazas[d]: la frontera antes de la vuelta d
        let v = &trazas[d as usize];
        let k = x - y;
        let previo = if k == -d || (k != d && v[(off + k - 1) as usize] < v[(off + k + 1) as usize])
        {
            k + 1
        } else {
            k - 1
        };
        let px = v[(off + previo) as usize];
        let py = px - previo;
        while x > px && y > py {
            ops.push(Op::Igual);
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            ops.push(if previo == k + 1 {
                Op::Poner
            } else {
                Op::Quitar
            });
        }
        x = px;
        y = py;
    }
    ops.reverse();
    ops
}

