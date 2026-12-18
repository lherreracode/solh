//! Orden y filtro de filas de una hoja. El orden sigue el de Excel: números, textos, lógicos, errores y, siempre al final, las celdas
//! vacías (también al ordenar de mayor a menor, donde el resto se invierte). Los textos se comparan sin distinguir mayúsculas ni tildes
//! (la ñ se trata como n: es una aproximación de la intercalación del idioma, no la exacta).
use crate::hoja::Valor;
use std::cmp::Ordering;

fn clase(v: &Valor) -> u8 {
    match v {
        Valor::Num(_) => 0,
        Valor::Texto(_) => 1,
        Valor::Bool(_) => 2,
        Valor::Error(_) => 3,
        Valor::Vacio => 4,
    }
}

/// Texto sin mayúsculas ni tildes, para comparar.
fn base(t: &str) -> String {
    t.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// Orden ascendente de dos valores no vacíos.
fn comparar(a: &Valor, b: &Valor) -> Ordering {
    match (a, b) {
        (Valor::Num(x), Valor::Num(y)) => x.total_cmp(y),
        (Valor::Texto(x), Valor::Texto(y)) => base(x)
            .cmp(&base(y))
            .then_with(|| x.to_lowercase().cmp(&y.to_lowercase())),
        (Valor::Bool(x), Valor::Bool(y)) => x.cmp(y),
        (Valor::Error(x), Valor::Error(y)) => x.cmp(y),
        _ => clase(a).cmp(&clase(b)),
    }
}

/// Posiciones de `claves` en el orden pedido. Es estable: lo que empata conserva su orden original.
pub fn orden(claves: &[Valor], ascendente: bool) -> Vec<usize> {
    let mut v: Vec<usize> = (0..claves.len()).collect();
    v.sort_by(|&i, &j| match (&claves[i], &claves[j]) {
        (Valor::Vacio, Valor::Vacio) => Ordering::Equal,
        (Valor::Vacio, _) => Ordering::Greater,
        (_, Valor::Vacio) => Ordering::Less,
        (a, b) => {
            if ascendente {
                comparar(a, b)
            } else {
                comparar(a, b).reverse()
            }
        }
    });
    v
}

/// El texto con que una celda aparece en la lista de valores de un filtro (los números con coma decimal y sin separador de miles).
pub fn texto_de_filtro(v: &Valor) -> String {
    match v {
        Valor::Vacio => String::new(),
        Valor::Num(n) => {
            if n.fract() == 0.0 && n.abs() < 1e15 {
                format!("{}", *n as i64)
            } else {
                n.to_string().replace('.', ",")
            }
        }
        Valor::Texto(t) => t.clone(),
        Valor::Bool(b) => if *b { "VERDADERO" } else { "FALSO" }.into(),
        Valor::Error(e) => e.clone(),
    }
}

