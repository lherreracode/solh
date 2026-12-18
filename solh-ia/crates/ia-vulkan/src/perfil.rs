//! Perfil de la GPU (M8): con [`Contexto::perfilar`] activo, cada `despachar` escribe un timestamp antes y otro después del kernel, y
//! [`Contexto::tomar_perfil`] devuelve cuánto tardó cada uno. Sirve para saber en qué se va el tiempo antes de optimizar.
//!
//! El timestamp de inicio se escribe cuando terminó todo lo anterior en la cola y el de fin cuando terminó el kernel, así que la
//! diferencia es lo que ocupó ese kernel en la GPU. La suma de todos, frente al tiempo de reloj, muestra cuánto se pierde fuera de la
//! GPU (grabar, enviar, esperar al host).
use ash::vk;

use crate::contexto::Contexto;
use crate::error::{Error, Resultado};

/// Timestamps por pool: dos por despacho. Si se llena antes de `tomar_perfil`, los despachos siguientes no se miden y se cuentan.
const CAPACIDAD: u32 = 1 << 15;

pub(crate) struct Perfil {
    pub(crate) pool: vk::QueryPool,
    /// Próximo timestamp libre.
    pub(crate) usados: u32,
    /// Despachos enviados: kernel y su primer timestamp.
    pub(crate) marcas: Vec<(&'static str, u32)>,
    pub(crate) sin_medir: u64,
}

impl Perfil {
    /// Reserva dos timestamps, o `None` si no quedan.
    pub(crate) fn reservar(&mut self) -> Option<u32> {
        if self.usados + 2 > CAPACIDAD {
            self.sin_medir += 1;
            return None;
        }
        self.usados += 2;
        Some(self.usados - 2)
    }
}

/// Lo que tardó cada despacho, en el orden en que se enviaron.
#[derive(Debug, Clone, Default)]
pub struct Medicion {
    pub kernels: Vec<(&'static str, f64)>,
    /// Despachos que no se midieron porque se llenó el pool.
    pub sin_medir: u64,
}

impl Medicion {
    /// Total por kernel (nanosegundos y cantidad), de mayor a menor.
    pub fn por_kernel(&self) -> Vec<(&'static str, f64, usize)> {
        let mut total: Vec<(&'static str, f64, usize)> = Vec::new();
        for &(k, ns) in &self.kernels {
            match total.iter_mut().find(|t| t.0 == k) {
                Some(t) => {
                    t.1 += ns;
                    t.2 += 1;
                }
                None => total.push((k, ns, 1)),
            }
        }
        total.sort_by(|a, b| b.1.total_cmp(&a.1));
        total
    }

    pub fn total_ns(&self) -> f64 {
        self.kernels.iter().map(|k| k.1).sum()
    }
}

impl Contexto {
    /// Activa o desactiva la medición de cada despacho. Activarla cuesta dos timestamps por kernel; apagada no cuesta nada.
    pub fn perfilar(&mut self, activo: bool) -> Resultado<()> {
        self.vivo()?;
        if !activo {
            self.esperar_todo(std::time::Duration::from_secs(60))?;
            if let Some(p) = self.perfil.take() {
                // SAFETY: no queda ningún envío en vuelo que use el pool.
                unsafe { self.dispositivo.destroy_query_pool(p.pool, None) };
            }
            return Ok(());
        }
        if self.perfil.is_some() {
            return Ok(());
        }
        if self.bits_timestamp == 0 || self.periodo_timestamp <= 0.0 {
            return Err(Error::Argumento(
                "la cola de cómputo no tiene timestamps".into(),
            ));
        }
        let info = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(CAPACIDAD);
        // SAFETY: dispositivo vivo; `info` vive durante la llamada.
        let r = unsafe { self.dispositivo.create_query_pool(&info, None) };
        let pool = self.vk("vkCreateQueryPool", r)?;
        self.perfil = Some(Perfil {
            pool,
            usados: 0,
            marcas: Vec::new(),
            sin_medir: 0,
        });
        Ok(())
    }

    /// Espera lo enviado y devuelve lo que tardó cada despacho desde la última llamada. Vacío si no se está midiendo.
    pub fn tomar_perfil(&mut self) -> Resultado<Medicion> {
        if self.perfil.is_none() {
            return Ok(Medicion::default());
        }
        self.esperar_todo(std::time::Duration::from_secs(60))?;
        let Some(p) = self.perfil.as_mut() else {
            return Ok(Medicion::default());
        };
        let marcas = std::mem::take(&mut p.marcas);
        let sin_medir = std::mem::take(&mut p.sin_medir);
        let pool = p.pool;
        p.usados = 0;
        let mascara = if self.bits_timestamp >= 64 {
            u64::MAX
        } else {
            (1u64 << self.bits_timestamp) - 1
        };
        let mut kernels = Vec::with_capacity(marcas.len());
        for (k, i) in marcas {
            let mut t = [0u64; 2];
            // SAFETY: las dos consultas se escribieron en un envío que ya terminó.
            let r = unsafe {
                self.dispositivo.get_query_pool_results(
                    pool,
                    i,
                    &mut t,
                    vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
                )
            };
            self.vk("vkGetQueryPoolResults", r)?;
            let ticks = (t[1] & mascara).wrapping_sub(t[0] & mascara) & mascara;
            kernels.push((k, ticks as f64 * f64::from(self.periodo_timestamp)));
        }
        Ok(Medicion { kernels, sin_medir })
    }
}
