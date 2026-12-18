//! Allocator propio sobre `VkDeviceMemory`: bloques grandes por tipo de memoria, repartidos con [`SubAsignador`]. Lo que pasa de la mitad
//! de un bloque va en una asignación dedicada. Un bloque que queda vacío se devuelve al controlador.
//!
//! Antes de pedirle memoria al controlador se mira un **presupuesto** por heap: el tamaño del heap (o lo que informa
//! `VK_EXT_memory_budget`, que descuenta lo que usan otros procesos, como el escritorio) menos un margen. Así el motor falla con
//! [`Error::SinMemoria`] en vez de dejar sin VRAM a `solh-visor` o a Chromium (PLAN-IA §7).
use ash::vk;

use crate::error::{Error, Resultado};
use crate::subasignador::SubAsignador;

const MIB: u64 = 1 << 20;

/// Para qué se usa un buffer: decide el tipo de memoria.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Uso {
    /// En la VRAM. Pesos, activaciones, KV cache.
    Dispositivo,
    /// Visible por el host para escribir (staging de subida).
    Subida,
    /// Visible por el host para leer, con caché si se puede (staging de bajada).
    Bajada,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Asignacion {
    pub bloque: usize,
    pub offset: u64,
    pub tamano: u64,
}

struct Bloque {
    memoria: vk::DeviceMemory,
    tipo: u32,
    heap: u32,
    sub: SubAsignador,
    dedicado: bool,
    /// Mapeo persistente si la memoria es visible por el host.
    mapeo: *mut u8,
}

/// Uso de memoria de un heap, en bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EstadoHeap {
    pub tamano: u64,
    pub local: bool,
    /// Lo que el motor tiene pedido al controlador (bloques enteros).
    pub reservado: u64,
    /// Lo que ocupan los buffers vivos.
    pub usado: u64,
    /// Hasta dónde puede llegar `reservado`.
    pub limite: u64,
}

pub(crate) struct Asignador {
    propiedades: vk::PhysicalDeviceMemoryProperties,
    bloques: Vec<Option<Bloque>>,
    reservado: Vec<u64>,
    limite: Vec<u64>,
    bloque_dispositivo: u64,
    bloque_host: u64,
    max_asignacion: u64,
}

/// El tipo de memoria para `uso` entre los que acepta el recurso (`bits`): el primero con lo necesario, prefiriendo el que no tiene
/// lo que no hace falta (en la RTX 3070, la VRAM sin la ventana BAR de 256 MiB; para el host, la RAM y no la VRAM visible).
pub(crate) fn elegir_tipo(
    propiedades: &vk::PhysicalDeviceMemoryProperties,
    bits: u32,
    uso: Uso,
) -> Option<u32> {
    use vk::MemoryPropertyFlags as F;
    let (necesario, preferido, evitar) = match uso {
        Uso::Dispositivo => (F::DEVICE_LOCAL, F::empty(), F::HOST_VISIBLE),
        Uso::Subida => (
            F::HOST_VISIBLE | F::HOST_COHERENT,
            F::empty(),
            F::DEVICE_LOCAL,
        ),
        Uso::Bajada => (
            F::HOST_VISIBLE | F::HOST_COHERENT,
            F::HOST_CACHED,
            F::DEVICE_LOCAL,
        ),
    };
    let tipos = &propiedades.memory_types[..propiedades.memory_type_count as usize];
    let candidatos = || {
        (0..tipos.len() as u32).filter(|&i| {
            bits & (1 << i) != 0 && tipos[i as usize].property_flags.contains(necesario)
        })
    };
    let puntaje = |i: u32| {
        let f = tipos[i as usize].property_flags;
        u32::from(f.contains(preferido)) * 2 + u32::from(!f.intersects(evitar))
    };
    candidatos().max_by_key(|&i| (puntaje(i), std::cmp::Reverse(i)))
}

/// Límite de cada heap: `min(tamaño, presupuesto del controlador)`, menos `margen` en los heaps locales del dispositivo.
pub(crate) fn limites(
    propiedades: &vk::PhysicalDeviceMemoryProperties,
    presupuesto: Option<&[u64]>,
    margen: u64,
) -> Vec<u64> {
    (0..propiedades.memory_heap_count as usize)
        .map(|i| {
            let h = propiedades.memory_heaps[i];
            let base = presupuesto
                .and_then(|p| p.get(i).copied())
                .filter(|&p| p > 0)
                .map_or(h.size, |p| p.min(h.size));
            if h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL) {
                base.saturating_sub(margen)
            } else {
                base
            }
        })
        .collect()
}

impl Asignador {
    pub fn nuevo(
        propiedades: vk::PhysicalDeviceMemoryProperties,
        limite: Vec<u64>,
        max_asignacion: u64,
    ) -> Self {
        Self {
            reservado: vec![0; propiedades.memory_heap_count as usize],
            propiedades,
            bloques: Vec::new(),
            limite,
            bloque_dispositivo: 256 * MIB,
            bloque_host: 64 * MIB,
            max_asignacion,
        }
    }

    pub fn actualizar_limites(&mut self, limite: Vec<u64>) {
        self.limite = limite;
    }

    pub fn estado(&self) -> Vec<EstadoHeap> {
        (0..self.propiedades.memory_heap_count as usize)
            .map(|i| {
                let h = self.propiedades.memory_heaps[i];
                EstadoHeap {
                    tamano: h.size,
                    local: h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL),
                    reservado: self.reservado[i],
                    usado: self
                        .bloques
                        .iter()
                        .flatten()
                        .filter(|b| b.heap as usize == i)
                        .map(|b| b.sub.usado())
                        .sum(),
                    limite: self.limite.get(i).copied().unwrap_or(0),
                }
            })
            .collect()
    }

    /// Puntero al inicio de `a` si su memoria está mapeada.
    pub fn puntero(&self, a: &Asignacion) -> Option<*mut u8> {
        let b = self.bloques.get(a.bloque)?.as_ref()?;
        // SAFETY: `offset` está dentro del bloque, que está mapeado entero mientras viva.
        (!b.mapeo.is_null()).then(|| unsafe { b.mapeo.add(a.offset as usize) })
    }

    pub fn memoria(&self, a: &Asignacion) -> Option<vk::DeviceMemory> {
        self.bloques.get(a.bloque)?.as_ref().map(|b| b.memoria)
    }

    pub fn reservar(
        &mut self,
        dispositivo: &ash::Device,
        requisitos: vk::MemoryRequirements,
        uso: Uso,
    ) -> Resultado<Asignacion> {
        let tipo =
            elegir_tipo(&self.propiedades, requisitos.memory_type_bits, uso).ok_or_else(|| {
                Error::SinMemoria(format!("ningún tipo de memoria sirve para {uso:?}"))
            })?;
        let (tamano, alineacion) = (requisitos.size, requisitos.alignment.max(1));
        if tamano > self.max_asignacion {
            return Err(Error::SinMemoria(format!(
                "{} MiB pasa el máximo de una asignación ({} MiB)",
                tamano / MIB,
                self.max_asignacion / MIB
            )));
        }
        let bloque_normal = if uso == Uso::Dispositivo {
            self.bloque_dispositivo
        } else {
            self.bloque_host
        };
        if tamano <= bloque_normal / 2 {
            for (i, b) in self.bloques.iter_mut().enumerate() {
                if let Some(b) = b.as_mut().filter(|b| b.tipo == tipo && !b.dedicado) {
                    if let Some(offset) = b.sub.reservar(tamano, alineacion) {
                        return Ok(Asignacion {
                            bloque: i,
                            offset,
                            tamano,
                        });
                    }
                }
            }
        }
        // Un bloque nuevo: el normal si entra en el presupuesto; si no, uno justo (múltiplo de 1 MiB) para no rechazar lo que entra.
        let heap = self.propiedades.memory_types[tipo as usize].heap_index;
        let libre = self
            .limite
            .get(heap as usize)
            .copied()
            .unwrap_or(0)
            .saturating_sub(self.reservado[heap as usize]);
        let dedicado = tamano > bloque_normal / 2;
        let justo = tamano
            .div_ceil(MIB)
            .saturating_mul(MIB)
            .min(self.max_asignacion)
            .max(tamano);
        let tamano_bloque = if dedicado {
            tamano
        } else if bloque_normal <= libre {
            bloque_normal
        } else {
            justo
        };
        if tamano_bloque > libre {
            return Err(Error::SinMemoria(format!(
                "hacen falta {} MiB y quedan {} MiB del presupuesto del heap {heap}",
                tamano.div_ceil(MIB),
                libre / MIB
            )));
        }
        let info = vk::MemoryAllocateInfo::default()
            .allocation_size(tamano_bloque)
            .memory_type_index(tipo);
        // SAFETY: `info` es válido; la memoria se libera en `liberar` o en `destruir`.
        let memoria = unsafe { dispositivo.allocate_memory(&info, None) }
            .map_err(|e| Error::desde_vk("vkAllocateMemory", e))?;
        let visible = self.propiedades.memory_types[tipo as usize]
            .property_flags
            .contains(vk::MemoryPropertyFlags::HOST_VISIBLE);
        let mapeo = if visible {
            // SAFETY: memoria visible por el host recién reservada y sin mapear.
            match unsafe {
                dispositivo.map_memory(memoria, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
            } {
                Ok(p) => p.cast::<u8>(),
                Err(e) => {
                    // SAFETY: `memoria` está recién reservada, sin mapear ni enlazar; se libera una sola vez.
                    unsafe { dispositivo.free_memory(memoria, None) };
                    return Err(Error::desde_vk("vkMapMemory", e));
                }
            }
        } else {
            std::ptr::null_mut()
        };
        let mut sub = SubAsignador::nuevo(tamano_bloque);
        // En un bloque vacío el offset es 0 y `tamano <= tamano_bloque`: siempre entra. Igual no se deja el bloque perdido.
        let Some(offset) = sub.reservar(tamano, alineacion) else {
            // SAFETY: `memoria` está recién reservada y sin enlazar; liberarla también la desmapea. Se libera una sola vez.
            unsafe { dispositivo.free_memory(memoria, None) };
            return Err(Error::SinMemoria("el bloque nuevo no alcanzó".into()));
        };
        self.reservado[heap as usize] += tamano_bloque;
        let b = Bloque {
            memoria,
            tipo,
            heap,
            sub,
            dedicado,
            mapeo,
        };
        log::debug!(
            "bloque de {} MiB en el tipo {tipo} (heap {heap}){}",
            tamano_bloque / MIB,
            if dedicado { ", dedicado" } else { "" }
        );
        let i = match self.bloques.iter().position(Option::is_none) {
            Some(i) => {
                self.bloques[i] = Some(b);
                i
            }
            None => {
                self.bloques.push(Some(b));
                self.bloques.len() - 1
            }
        };
        Ok(Asignacion {
            bloque: i,
            offset,
            tamano,
        })
    }

    /// Devuelve la asignación; si el bloque queda vacío, lo libera.
    pub fn liberar(&mut self, dispositivo: &ash::Device, a: Asignacion) {
        let Some(b) = self.bloques.get_mut(a.bloque).and_then(Option::as_mut) else {
            return;
        };
        if !b.sub.liberar(a.offset, a.tamano) {
            log::error!("liberación inválida en el bloque {}: {a:?}", a.bloque);
            return;
        }
        if b.sub.vacio() {
            if let Some(b) = self.bloques[a.bloque].take() {
                self.reservado[b.heap as usize] -= b.sub.tamano();
                // SAFETY: ningún buffer vivo usa el bloque (está vacío); `free_memory` también desmapea.
                unsafe { dispositivo.free_memory(b.memoria, None) };
            }
        }
    }

    /// Libera todos los bloques. Solo al destruir el contexto, con el dispositivo ocioso.
    pub fn destruir(&mut self, dispositivo: &ash::Device) {
        for b in self.bloques.drain(..).flatten() {
            // SAFETY: lo llama `Contexto::drop` después de destruir todos los buffers.
            unsafe { dispositivo.free_memory(b.memoria, None) };
        }
        self.reservado.iter_mut().for_each(|r| *r = 0);
    }
}

