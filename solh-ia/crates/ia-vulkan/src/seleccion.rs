//! Qué dispositivo Vulkan usa el motor. Es lógica pura sobre lo que informa cada dispositivo, así se prueba sin GPU.
//!
//! El motor solo corre en una **GeForce RTX 3070** (por fabricante e ID PCI) con Vulkan ≥ 1.2, cola de cómputo y timeline semaphores.
//! Si hay más de una compatible, `SOLH_IA_GPU` elige: la dirección PCI (`0000:01:00.0`) o el número entre las compatibles (`0`, `1`…).
//! `Eleccion::Indice` acepta cualquier dispositivo que cumpla los requisitos técnicos: es para desarrollo y pruebas (RADV, llvmpipe).
use crate::error::{Error, Resultado};

pub const NVIDIA: u32 = 0x10de;
pub const VARIABLE: &str = "SOLH_IA_GPU";

/// IDs PCI aceptados como RTX 3070 (GA104). Es la misma lista que usaba `diagnostico.rs`; la de escritorio verificada es `10de:2484`.
pub fn es_rtx_3070(fabricante: u32, dispositivo: u32) -> bool {
    fabricante == NVIDIA && matches!(dispositivo, 0x2484 | 0x2488 | 0x248d | 0x24c8)
}

/// Lo que hace falta saber de un dispositivo para elegirlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidato {
    pub nombre: String,
    pub vendor_id: u32,
    pub device_id: u32,
    /// `dddd:bb:dd.f`, si el controlador tiene `VK_EXT_pci_bus_info`.
    pub pci: Option<String>,
    pub api: u32,
    pub computo: bool,
    pub timeline: bool,
}

impl Candidato {
    pub fn es_rtx_3070(&self) -> bool {
        es_rtx_3070(self.vendor_id, self.device_id)
    }

    /// Por qué no sirve para el motor, aunque sea la placa correcta.
    pub fn falta(&self) -> Option<&'static str> {
        if ash::vk::api_version_major(self.api) == 1 && ash::vk::api_version_minor(self.api) < 2 {
            Some("necesita Vulkan 1.2 o más nuevo")
        } else if !self.computo {
            Some("no tiene una cola de cómputo")
        } else if !self.timeline {
            Some("no tiene timeline semaphores")
        } else {
            None
        }
    }

    fn describir(&self) -> String {
        match &self.pci {
            Some(pci) => format!("{} ({pci})", self.nombre),
            None => self.nombre.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Eleccion {
    /// La RTX 3070; con `Some`, la que indica `SOLH_IA_GPU`.
    Rtx3070 { preferencia: Option<String> },
    /// Cualquier dispositivo compatible por su índice en Vulkan (desarrollo y pruebas).
    Indice(usize),
}

impl Eleccion {
    pub fn desde_entorno() -> Self {
        let preferencia = std::env::var(VARIABLE)
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        Eleccion::Rtx3070 { preferencia }
    }
}

/// Índice (en la lista de Vulkan) del dispositivo elegido.
pub fn elegir(candidatos: &[Candidato], eleccion: &Eleccion) -> Resultado<usize> {
    match eleccion {
        Eleccion::Indice(i) => {
            let c = candidatos.get(*i).ok_or_else(|| {
                Error::SinDispositivo(format!(
                    "No hay dispositivo Vulkan {i}: hay {}.",
                    candidatos.len()
                ))
            })?;
            match c.falta() {
                Some(motivo) => Err(Error::SinDispositivo(format!(
                    "{} {motivo}.",
                    c.describir()
                ))),
                None => Ok(*i),
            }
        }
        Eleccion::Rtx3070 { preferencia } => {
            let compatibles: Vec<usize> = (0..candidatos.len())
                .filter(|&i| candidatos[i].es_rtx_3070() && candidatos[i].falta().is_none())
                .collect();
            if compatibles.is_empty() {
                return Err(Error::SinDispositivo(sin_rtx(candidatos)));
            }
            let Some(p) = preferencia else {
                return Ok(compatibles[0]);
            };
            if let Some(&i) = compatibles.iter().find(|&&i| {
                candidatos[i]
                    .pci
                    .as_deref()
                    .is_some_and(|pci| pci.eq_ignore_ascii_case(p))
            }) {
                return Ok(i);
            }
            if let Some(&i) = p.parse::<usize>().ok().and_then(|n| compatibles.get(n)) {
                return Ok(i);
            }
            let hay: Vec<String> = compatibles
                .iter()
                .enumerate()
                .map(|(n, &i)| format!("{n}: {}", candidatos[i].describir()))
                .collect();
            Err(Error::SinDispositivo(format!(
                "{VARIABLE}={p} no corresponde a ninguna RTX 3070 compatible. Hay: {}.",
                hay.join(", ")
            )))
        }
    }
}

fn sin_rtx(candidatos: &[Candidato]) -> String {
    if let Some(c) = candidatos.iter().find(|c| c.es_rtx_3070()) {
        if let Some(motivo) = c.falta() {
            return format!("La {} está en Vulkan, pero {motivo}. Revisá el controlador NVIDIA en Ajustes → Drivers.", c.describir());
        }
    }
    if candidatos.is_empty() {
        return "Vulkan no encontró ningún dispositivo. El motor necesita una NVIDIA GeForce RTX 3070.".into();
    }
    let vistos: Vec<String> = candidatos.iter().map(Candidato::describir).collect();
    format!("No hay una RTX 3070 en Vulkan (se ven: {}). Si la placa está instalada, revisá el controlador NVIDIA en Ajustes → Drivers.", vistos.join(", "))
}

