//! Fusiones BPE de un trozo pre-tokenizado. En cada paso se fusiona el par vecino de menor rango y, a igual rango, el de más a la
//! izquierda: la misma regla que `tokenizers`. Con un montículo y una lista enlazada cuesta O(n log n), así un trozo largo (una
//! racha de símbolos, por ejemplo) no se vuelve cuadrático.
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Para cada par de ids que se puede fusionar: su rango (menor = antes) y el id del token resultante.
pub type Fusiones = HashMap<(u32, u32), (u32, u32)>;

const NINGUNO: usize = usize::MAX;

struct Simbolo {
    id: u32,
    anterior: usize,
    siguiente: usize,
    vivo: bool,
}

/// Aplica las fusiones a los ids iniciales (uno por byte) y devuelve los ids finales.
pub fn fusionar(ids: &[u32], fusiones: &Fusiones) -> Vec<u32> {
    if ids.len() < 2 {
        return ids.to_vec();
    }
    let mut simbolos: Vec<Simbolo> = ids
        .iter()
        .enumerate()
        .map(|(k, &id)| Simbolo {
            id,
            anterior: if k == 0 { NINGUNO } else { k - 1 },
            siguiente: if k + 1 == ids.len() { NINGUNO } else { k + 1 },
            vivo: true,
        })
        .collect();

    // (rango, posición del símbolo izquierdo, ids esperados): una entrada vieja se descarta si los ids ya no coinciden.
    let mut cola = BinaryHeap::new();
    let proponer = |cola: &mut BinaryHeap<_>, izq: usize, simbolos: &[Simbolo]| {
        let der = simbolos[izq].siguiente;
        if der == NINGUNO {
            return;
        }
        let par = (simbolos[izq].id, simbolos[der].id);
        if let Some(&(rango, _)) = fusiones.get(&par) {
            cola.push(Reverse((rango, izq, par)));
        }
    };
    for k in 0..simbolos.len() - 1 {
        proponer(&mut cola, k, &simbolos);
    }

    while let Some(Reverse((_, izq, par))) = cola.pop() {
        let der = simbolos[izq].siguiente;
        if !simbolos[izq].vivo || der == NINGUNO || (simbolos[izq].id, simbolos[der].id) != par {
            continue;
        }
        let Some(&(_, nuevo)) = fusiones.get(&par) else {
            continue;
        };
        simbolos[izq].id = nuevo;
        simbolos[der].vivo = false;
        let despues = simbolos[der].siguiente;
        simbolos[izq].siguiente = despues;
        if despues != NINGUNO {
            simbolos[despues].anterior = izq;
        }
        let antes = simbolos[izq].anterior;
        if antes != NINGUNO {
            proponer(&mut cola, antes, &simbolos);
        }
        proponer(&mut cola, izq, &simbolos);
    }

    simbolos.iter().filter(|s| s.vivo).map(|s| s.id).collect()
}
