//! Reparto de un bloque de memoria en rangos: free-list ordenada por offset, primer hueco que entra (con alineación) y fusión de huecos
//! vecinos al liberar. No toca Vulkan: el allocator de `memoria.rs` lo usa por cada bloque `VkDeviceMemory`.
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct SubAsignador {
    tamano: u64,
    /// Huecos libres: offset → largo. Nunca hay dos huecos contiguos (se fusionan).
    libres: BTreeMap<u64, u64>,
    usado: u64,
}

impl SubAsignador {
    pub fn nuevo(tamano: u64) -> Self {
        let mut libres = BTreeMap::new();
        if tamano > 0 {
            libres.insert(0, tamano);
        }
        Self {
            tamano,
            libres,
            usado: 0,
        }
    }

    pub fn tamano(&self) -> u64 {
        self.tamano
    }

    pub fn usado(&self) -> u64 {
        self.usado
    }

    pub fn vacio(&self) -> bool {
        self.usado == 0
    }

    /// El hueco libre más grande (sin contar alineación).
    pub fn mayor_hueco(&self) -> u64 {
        self.libres.values().copied().max().unwrap_or(0)
    }

    /// Reserva `tamano` bytes alineados a `alineacion` (potencia de dos). Devuelve el offset, o `None` si no entra en ningún hueco.
    pub fn reservar(&mut self, tamano: u64, alineacion: u64) -> Option<u64> {
        if tamano == 0 || alineacion == 0 || !alineacion.is_power_of_two() {
            return None;
        }
        let (hueco, largo, inicio) = self.libres.iter().find_map(|(&off, &largo)| {
            let inicio = off.checked_add(alineacion - 1)? & !(alineacion - 1);
            let fin = inicio.checked_add(tamano)?;
            (fin <= off + largo).then_some((off, largo, inicio))
        })?;
        self.libres.remove(&hueco);
        if inicio > hueco {
            self.libres.insert(hueco, inicio - hueco);
        }
        let fin = inicio + tamano;
        if fin < hueco + largo {
            self.libres.insert(fin, hueco + largo - fin);
        }
        self.usado += tamano;
        Some(inicio)
    }

    /// Devuelve un rango reservado. `false` (y no cambia nada) si el rango no está entero en uso: doble liberación o rango inventado.
    pub fn liberar(&mut self, offset: u64, tamano: u64) -> bool {
        let Some(fin) = offset.checked_add(tamano) else {
            return false;
        };
        if tamano == 0 || fin > self.tamano {
            return false;
        }
        let anterior = self
            .libres
            .range(..=offset)
            .next_back()
            .map(|(&o, &l)| (o, l));
        let siguiente = self.libres.range(offset..).next().map(|(&o, &l)| (o, l));
        if anterior.is_some_and(|(o, l)| o + l > offset) || siguiente.is_some_and(|(o, _)| o < fin)
        {
            return false;
        }
        let (mut inicio, mut largo) = (offset, tamano);
        if let Some((o, l)) = anterior.filter(|(o, l)| o + l == offset) {
            self.libres.remove(&o);
            inicio = o;
            largo += l;
        }
        if let Some((o, l)) = siguiente.filter(|&(o, _)| o == fin) {
            self.libres.remove(&o);
            largo += l;
        }
        self.libres.insert(inicio, largo);
        self.usado -= tamano;
        true
    }
}

