//! El dispositivo abierto: instancia, cola de cómputo, allocator, buffers, kernels (pipelines en caché), lotes de comandos y un
//! timeline semaphore que numera cada envío.
//!
//! Los buffers se manejan por [`BufferId`] (índice + generación): el motor guarda IDs, no objetos de Vulkan, y un ID viejo se rechaza.
//! Si una llamada devuelve `VK_ERROR_DEVICE_LOST`, el contexto queda **perdido**: toda operación posterior devuelve
//! [`Error::DispositivoPerdido`] y lo único que queda es soltarlo (el `Drop` igual libera todo) y abrir otro.
use std::collections::HashMap;
use std::ffi::CStr;
use std::time::Duration;

use ash::vk;

use crate::error::{Error, Resultado};
use crate::memoria::{self, Asignacion, Asignador, EstadoHeap, Uso};
use crate::perfil::Perfil;
use crate::seleccion::{self, Candidato, Eleccion};

const MIB: u64 = 1 << 20;
/// VRAM que el motor deja sin usar por omisión, además de lo que ocupan otros procesos (`Opciones::margen_vram`).
pub const MARGEN_VRAM: u64 = 600 * MIB;
/// Tamaño de cada staging (subida y bajada). Las copias más grandes van por partes.
const STAGING: u64 = 64 * MIB;
/// Por cada pool de descriptores: conjuntos y storage buffers. Si un lote necesita más, se agrega otro pool.
const POOL_CONJUNTOS: u32 = 64;
const POOL_BUFFERS: u32 = 64 * 8;
const ESPERA_STAGING: Duration = Duration::from_secs(60);

/// Cómo abrir el contexto.
#[derive(Debug, Clone)]
pub struct Opciones {
    pub eleccion: Eleccion,
    /// VRAM que se deja libre para el escritorio (WebKit, Chromium). PLAN-IA §7: 600 MB por omisión.
    pub margen_vram: u64,
}

impl Default for Opciones {
    fn default() -> Self {
        Self {
            eleccion: Eleccion::desde_entorno(),
            margen_vram: MARGEN_VRAM,
        }
    }
}

/// Lo que el motor necesita saber del dispositivo elegido.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    pub nombre: String,
    pub vendor_id: u32,
    pub device_id: u32,
    pub pci: Option<String>,
    pub controlador: String,
    pub api: u32,
    pub rtx_3070: bool,
    pub shader_float16: bool,
    pub storage_16bit: bool,
    pub cooperative_matrix: bool,
    pub presupuesto_del_controlador: bool,
    pub subgrupo: u32,
    pub memoria_compartida: u32,
    pub max_grupos: [u32; 3],
    pub max_push_constants: u32,
    pub max_storage_buffer: u64,
}

/// Un kernel de cómputo: SPIR-V, punto de entrada y cómo se enlaza (storage buffers en `set 0`, bindings `0..buffers`).
#[derive(Debug, Clone, Copy)]
pub struct Kernel {
    pub nombre: &'static str,
    pub spirv: &'static [u8],
    pub entrada: &'static CStr,
    pub buffers: u32,
    pub push_constants: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BufferId {
    indice: u32,
    generacion: u32,
}

/// El número de un envío en el timeline. Está terminado cuando el semáforo llega a ese valor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticket(pub u64);

struct EntradaBuffer {
    buffer: vk::Buffer,
    bytes: u64,
    uso: Uso,
    asignacion: Asignacion,
    /// Último envío que lo usa: no se destruye hasta que termine.
    ultimo_uso: u64,
}

struct Ranura {
    generacion: u32,
    entrada: Option<EntradaBuffer>,
}

struct Tuberia {
    pipeline: vk::Pipeline,
    distribucion: vk::PipelineLayout,
    conjunto: vk::DescriptorSetLayout,
    modulo: vk::ShaderModule,
    kernel: Kernel,
}

/// Un lote diferido que todavía no se envió (ver [`Contexto::diferido`]).
struct Abierto {
    recursos: Recursos,
    pool_actual: usize,
    usados: Vec<BufferId>,
    operaciones: usize,
    marcas: Vec<(&'static str, u32)>,
}

/// Comandos y pools de descriptores de un lote. Se reciclan cuando el timeline pasa `valor`.
struct Recursos {
    comandos: vk::CommandBuffer,
    pools: Vec<vk::DescriptorPool>,
    valor: u64,
}

pub struct Contexto {
    _entrada: ash::Entry,
    instancia: ash::Instance,
    fisico: vk::PhysicalDevice,
    pub(crate) dispositivo: ash::Device,
    cola: vk::Queue,
    info: Info,
    asignador: Asignador,
    margen_vram: u64,
    ranuras: Vec<Ranura>,
    libres: Vec<u32>,
    /// Buffers soltados mientras un envío los usaba: se destruyen al terminar ese envío.
    pendientes: Vec<EntradaBuffer>,
    tuberias: HashMap<(&'static str, usize, usize), Tuberia>,
    grupo_comandos: vk::CommandPool,
    en_vuelo: Vec<Recursos>,
    reciclados: Vec<Recursos>,
    timeline: vk::Semaphore,
    enviado: u64,
    subida: Option<BufferId>,
    bajada: Option<BufferId>,
    perdido: bool,
    pub(crate) perfil: Option<Perfil>,
    abierto: Option<Abierto>,
    /// Bits válidos de los timestamps de la cola (0: no tiene) y nanosegundos por tick.
    pub(crate) bits_timestamp: u32,
    pub(crate) periodo_timestamp: f32,
}

/// Lo que se juntó de un dispositivo físico para elegirlo y abrirlo.
struct Fisico {
    handle: vk::PhysicalDevice,
    candidato: Candidato,
    familia: Option<u32>,
    extensiones: Vec<String>,
}

fn texto(c: &[std::ffi::c_char]) -> String {
    // SAFETY: Vulkan garantiza una cadena terminada en NUL dentro del arreglo de tamaño fijo.
    unsafe { CStr::from_ptr(c.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

unsafe fn describir(instancia: &ash::Instance, handle: vk::PhysicalDevice) -> Fisico {
    let extensiones: Vec<String> = instancia
        .enumerate_device_extension_properties(handle)
        .unwrap_or_default()
        .iter()
        .map(|e| texto(&e.extension_name))
        .collect();
    let tiene = |n: &CStr| extensiones.iter().any(|e| e.as_bytes() == n.to_bytes());
    let mut pci = vk::PhysicalDevicePCIBusInfoPropertiesEXT::default();
    let mut props = vk::PhysicalDeviceProperties2::default();
    if tiene(ash::ext::pci_bus_info::NAME) {
        props = props.push_next(&mut pci);
    }
    instancia.get_physical_device_properties2(handle, &mut props);
    let p = props.properties;
    let tiene_pci = tiene(ash::ext::pci_bus_info::NAME);
    let mut v12 = vk::PhysicalDeviceVulkan12Features::default();
    let api_12 =
        vk::api_version_minor(p.api_version) >= 2 || vk::api_version_major(p.api_version) > 1;
    if api_12 {
        let mut f = vk::PhysicalDeviceFeatures2::default().push_next(&mut v12);
        instancia.get_physical_device_features2(handle, &mut f);
    }
    let familia = instancia
        .get_physical_device_queue_family_properties(handle)
        .iter()
        .enumerate()
        // una cola solo de cómputo si hay (no compite con el escritorio); si no, cualquiera con cómputo
        .filter(|(_, f)| f.queue_flags.contains(vk::QueueFlags::COMPUTE) && f.queue_count > 0)
        .min_by_key(|(_, f)| f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
        .map(|(i, _)| i as u32);
    Fisico {
        handle,
        candidato: Candidato {
            nombre: texto(&p.device_name),
            vendor_id: p.vendor_id,
            device_id: p.device_id,
            pci: tiene_pci.then(|| {
                format!(
                    "{:04x}:{:02x}:{:02x}.{:x}",
                    pci.pci_domain, pci.pci_bus, pci.pci_device, pci.pci_function
                )
            }),
            api: p.api_version,
            computo: familia.is_some(),
            timeline: api_12 && v12.timeline_semaphore == vk::TRUE,
        },
        familia,
        extensiones,
    }
}

impl Contexto {
    /// Abre el dispositivo que corresponde a `opciones.eleccion`.
    pub fn abrir(opciones: &Opciones) -> Resultado<Self> {
        // SAFETY: carga el cargador de Vulkan del sistema.
        let entrada = unsafe { ash::Entry::load() }
            .map_err(|e| Error::SinVulkan(format!("no se pudo cargar libvulkan: {e}")))?;
        let app = vk::ApplicationInfo::default()
            .application_name(c"IA LH")
            .api_version(vk::API_VERSION_1_2);
        let info = vk::InstanceCreateInfo::default().application_info(&app);
        // SAFETY: `info` vive durante la llamada.
        let instancia = unsafe { entrada.create_instance(&info, None) }
            .map_err(|e| Error::SinVulkan(format!("vkCreateInstance: {e}")))?;
        // A partir de acá, un error tiene que destruir la instancia.
        // SAFETY: `instancia` es válida y vive durante la llamada; si falla, se destruye abajo y no queda nada creado a partir de ella.
        match unsafe { Self::abrir_en(entrada.clone(), &instancia, opciones) } {
            Ok(c) => Ok(c),
            Err(e) => {
                // SAFETY: `abrir_en` falló y no dejó vivo ningún objeto hijo de la instancia; se destruye una sola vez.
                unsafe { instancia.destroy_instance(None) };
                Err(e)
            }
        }
    }

    unsafe fn abrir_en(
        entrada: ash::Entry,
        instancia: &ash::Instance,
        opciones: &Opciones,
    ) -> Resultado<Self> {
        let fisicos = instancia
            .enumerate_physical_devices()
            .map_err(|e| Error::desde_vk("vkEnumeratePhysicalDevices", e))?;
        let descritos: Vec<Fisico> = fisicos.iter().map(|&f| describir(instancia, f)).collect();
        let candidatos: Vec<Candidato> = descritos.iter().map(|d| d.candidato.clone()).collect();
        let elegido = &descritos[seleccion::elegir(&candidatos, &opciones.eleccion)?];
        let familia = elegido.familia.ok_or_else(|| {
            Error::SinDispositivo("el dispositivo no tiene cola de cómputo".into())
        })?;
        let tiene = |n: &CStr| {
            elegido
                .extensiones
                .iter()
                .any(|e| e.as_bytes() == n.to_bytes())
        };

        let mut v11_disp = vk::PhysicalDeviceVulkan11Features::default();
        let mut v12_disp = vk::PhysicalDeviceVulkan12Features::default();
        let mut f_disp = vk::PhysicalDeviceFeatures2::default()
            .push_next(&mut v11_disp)
            .push_next(&mut v12_disp);
        instancia.get_physical_device_features2(elegido.handle, &mut f_disp);
        let (f16, s16) = (
            v12_disp.shader_float16 == vk::TRUE,
            v11_disp.storage_buffer16_bit_access == vk::TRUE,
        );

        let mut v11 =
            vk::PhysicalDeviceVulkan11Features::default().storage_buffer16_bit_access(s16);
        let mut v12 = vk::PhysicalDeviceVulkan12Features::default()
            .timeline_semaphore(true)
            .shader_float16(f16);
        let mut caracteristicas = vk::PhysicalDeviceFeatures2::default()
            .push_next(&mut v11)
            .push_next(&mut v12);
        let presupuesto = tiene(ash::ext::memory_budget::NAME);
        let mut extensiones = Vec::new();
        if presupuesto {
            extensiones.push(ash::ext::memory_budget::NAME.as_ptr());
        }
        let prioridad = [1.0];
        let colas = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(familia)
            .queue_priorities(&prioridad)];
        let crear = vk::DeviceCreateInfo::default()
            .queue_create_infos(&colas)
            .enabled_extension_names(&extensiones)
            .push_next(&mut caracteristicas);
        let dispositivo = instancia
            .create_device(elegido.handle, &crear, None)
            .map_err(|e| Error::desde_vk("vkCreateDevice", e))?;
        let cola = dispositivo.get_device_queue(familia, 0);

        let mut mant3 = vk::PhysicalDeviceMaintenance3Properties::default();
        let mut subgrupos = vk::PhysicalDeviceSubgroupProperties::default();
        let mut driver = vk::PhysicalDeviceDriverProperties::default();
        let mut props = vk::PhysicalDeviceProperties2::default()
            .push_next(&mut mant3)
            .push_next(&mut subgrupos)
            .push_next(&mut driver);
        instancia.get_physical_device_properties2(elegido.handle, &mut props);
        let l = props.properties.limits;
        let c = &elegido.candidato;
        let info = Info {
            nombre: c.nombre.clone(),
            vendor_id: c.vendor_id,
            device_id: c.device_id,
            pci: c.pci.clone(),
            controlador: format!(
                "{} {}",
                texto(&driver.driver_name),
                texto(&driver.driver_info)
            )
            .trim()
            .to_owned(),
            api: c.api,
            rtx_3070: c.es_rtx_3070(),
            shader_float16: f16,
            storage_16bit: s16,
            cooperative_matrix: tiene(ash::khr::cooperative_matrix::NAME),
            presupuesto_del_controlador: presupuesto,
            subgrupo: subgrupos.subgroup_size,
            memoria_compartida: l.max_compute_shared_memory_size,
            max_grupos: l.max_compute_work_group_count,
            max_push_constants: l.max_push_constants_size,
            max_storage_buffer: u64::from(l.max_storage_buffer_range),
        };

        // Desde acá, un error destruye el dispositivo con el `Drop` del contexto a medio armar.
        let propiedades = instancia.get_physical_device_memory_properties(elegido.handle);
        let mut ctx = Contexto {
            _entrada: entrada,
            instancia: instancia.clone(),
            fisico: elegido.handle,
            asignador: Asignador::nuevo(
                propiedades,
                Vec::new(),
                mant3.max_memory_allocation_size.max(MIB),
            ),
            dispositivo,
            cola,
            info,
            margen_vram: opciones.margen_vram,
            ranuras: Vec::new(),
            libres: Vec::new(),
            pendientes: Vec::new(),
            tuberias: HashMap::new(),
            grupo_comandos: vk::CommandPool::null(),
            en_vuelo: Vec::new(),
            reciclados: Vec::new(),
            timeline: vk::Semaphore::null(),
            enviado: 0,
            subida: None,
            bajada: None,
            perdido: false,
            perfil: None,
            abierto: None,
            bits_timestamp: instancia
                .get_physical_device_queue_family_properties(elegido.handle)
                .get(familia as usize)
                .map_or(0, |f| f.timestamp_valid_bits),
            periodo_timestamp: l.timestamp_period,
        };
        // El `Drop` de `ctx` destruiría la instancia, pero `abrir` también lo hace si esto falla: se evita el doble destroy.
        let preparar = (|| {
            ctx.actualizar_presupuesto();
            let grupo = vk::CommandPoolCreateInfo::default()
                .queue_family_index(familia)
                .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
            ctx.grupo_comandos = ctx
                .dispositivo
                .create_command_pool(&grupo, None)
                .map_err(|e| Error::desde_vk("vkCreateCommandPool", e))?;
            let mut tipo = vk::SemaphoreTypeCreateInfo::default()
                .semaphore_type(vk::SemaphoreType::TIMELINE)
                .initial_value(0);
            let sem = vk::SemaphoreCreateInfo::default().push_next(&mut tipo);
            ctx.timeline = ctx
                .dispositivo
                .create_semaphore(&sem, None)
                .map_err(|e| Error::desde_vk("vkCreateSemaphore", e))?;
            Ok(())
        })();
        if let Err(e) = preparar {
            ctx.destruir_dispositivo();
            std::mem::forget(ctx);
            return Err(e);
        }
        log::info!(
            "Vulkan: {} ({}), {}",
            ctx.info.nombre,
            ctx.info.pci.as_deref().unwrap_or("sin PCI"),
            ctx.info.controlador
        );
        Ok(ctx)
    }

    pub fn info(&self) -> &Info {
        &self.info
    }

    pub fn perdido(&self) -> bool {
        self.perdido
    }

    /// Uso de memoria por heap.
    pub fn memoria(&self) -> Vec<EstadoHeap> {
        self.asignador.estado()
    }

    /// Vuelve a leer el presupuesto del controlador (`VK_EXT_memory_budget`): otros procesos pueden haber tomado o soltado VRAM.
    pub fn actualizar_presupuesto(&mut self) {
        let mut presupuesto = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
        let mut props = vk::PhysicalDeviceMemoryProperties2::default();
        if self.info.presupuesto_del_controlador {
            props = props.push_next(&mut presupuesto);
        }
        // SAFETY: dispositivo físico válido mientras viva la instancia.
        unsafe {
            self.instancia
                .get_physical_device_memory_properties2(self.fisico, &mut props)
        };
        let propiedades = props.memory_properties;
        let lista = self
            .info
            .presupuesto_del_controlador
            .then_some(&presupuesto.heap_budget[..]);
        self.asignador
            .actualizar_limites(memoria::limites(&propiedades, lista, self.margen_vram));
    }

    /// Marca el contexto como perdido, como si el controlador hubiera devuelto `VK_ERROR_DEVICE_LOST`. Solo para probar ese camino.
    #[doc(hidden)]
    pub fn simular_perdida(&mut self) {
        self.perdido = true;
    }

    pub(crate) fn vivo(&self) -> Resultado<()> {
        if self.perdido {
            Err(Error::DispositivoPerdido)
        } else {
            Ok(())
        }
    }

    /// Pasa un resultado de Vulkan a `Error` y anota la pérdida del dispositivo.
    pub(crate) fn vk<T>(
        &mut self,
        operacion: &'static str,
        r: Result<T, vk::Result>,
    ) -> Resultado<T> {
        r.map_err(|codigo| {
            let e = Error::desde_vk(operacion, codigo);
            if e.es_fatal() {
                log::error!("{operacion}: se perdió el dispositivo");
                self.perdido = true;
            }
            e
        })
    }

    // ---- buffers ----

    pub fn crear_buffer(&mut self, bytes: u64, uso: Uso) -> Resultado<BufferId> {
        self.vivo()?;
        if bytes == 0 {
            return Err(Error::Argumento("un buffer no puede tener 0 bytes".into()));
        }
        self.recoger()?;
        let info = vk::BufferCreateInfo::default()
            .size(bytes)
            .usage(
                vk::BufferUsageFlags::STORAGE_BUFFER
                    | vk::BufferUsageFlags::TRANSFER_SRC
                    | vk::BufferUsageFlags::TRANSFER_DST,
            )
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        // SAFETY: `info` es válido; el buffer se destruye en `liberar` o en el `Drop`.
        let r = unsafe { self.dispositivo.create_buffer(&info, None) };
        let buffer = self.vk("vkCreateBuffer", r)?;
        // SAFETY: `buffer` es válido (recién creado).
        let requisitos = unsafe { self.dispositivo.get_buffer_memory_requirements(buffer) };
        let mut reserva = self.asignador.reservar(&self.dispositivo, requisitos, uso);
        if matches!(reserva, Err(Error::SinMemoria(_))) && !self.pendientes.is_empty() {
            // Lo soltado vuelve al asignador cuando la GPU termina de usarlo. En un pase largo (un prefill de miles de tokens) la CPU
            // graba muy por delante y lo soltado se acumula: se envía lo diferido, se espera y se reintenta una vez.
            if let Err(e) = self.esperar_todo(ESPERA_STAGING) {
                // SAFETY: `buffer` todavía no tiene memoria ni se usó en ningún comando; se destruye una sola vez.
                unsafe { self.dispositivo.destroy_buffer(buffer, None) };
                return Err(e);
            }
            reserva = self.asignador.reservar(&self.dispositivo, requisitos, uso);
        }
        let asignacion = match reserva {
            Ok(a) => a,
            Err(e) => {
                // SAFETY: `buffer` todavía no tiene memoria ni se usó en ningún comando; se destruye una sola vez.
                unsafe { self.dispositivo.destroy_buffer(buffer, None) };
                if e.es_fatal() {
                    self.perdido = true;
                }
                return Err(e);
            }
        };
        let memoria = self
            .asignador
            .memoria(&asignacion)
            .ok_or_else(|| Error::Argumento("asignación sin bloque".into()))?;
        // SAFETY: la asignación cumple tamaño y alineación de `requisitos`.
        let r = unsafe {
            self.dispositivo
                .bind_buffer_memory(buffer, memoria, asignacion.offset)
        };
        if let Err(e) = self.vk("vkBindBufferMemory", r) {
            // SAFETY: el enlace falló y `buffer` no se usó en ningún comando; se destruye antes de devolver su memoria al asignador.
            unsafe { self.dispositivo.destroy_buffer(buffer, None) };
            self.asignador.liberar(&self.dispositivo, asignacion);
            return Err(e);
        }
        let entrada = EntradaBuffer {
            buffer,
            bytes,
            uso,
            asignacion,
            ultimo_uso: 0,
        };
        let indice = match self.libres.pop() {
            Some(i) => i,
            None => {
                self.ranuras.push(Ranura {
                    generacion: 0,
                    entrada: None,
                });
                (self.ranuras.len() - 1) as u32
            }
        };
        let ranura = &mut self.ranuras[indice as usize];
        ranura.entrada = Some(entrada);
        Ok(BufferId {
            indice,
            generacion: ranura.generacion,
        })
    }

    fn entrada(&self, id: BufferId) -> Resultado<&EntradaBuffer> {
        self.ranuras
            .get(id.indice as usize)
            .filter(|r| r.generacion == id.generacion)
            .and_then(|r| r.entrada.as_ref())
            .ok_or_else(|| Error::Argumento(format!("el buffer {id:?} no existe (ya se liberó)")))
    }

    pub fn bytes(&self, id: BufferId) -> Resultado<u64> {
        Ok(self.entrada(id)?.bytes)
    }

    /// Suelta el buffer. Si un envío en curso lo usa, se destruye cuando ese envío termine.
    pub fn liberar(&mut self, id: BufferId) -> Resultado<()> {
        self.entrada(id)?;
        let ranura = &mut self.ranuras[id.indice as usize];
        let Some(e) = ranura.entrada.take() else {
            return Ok(());
        };
        ranura.generacion = ranura.generacion.wrapping_add(1);
        self.libres.push(id.indice);
        self.pendientes.push(e);
        if self.perdido {
            return Ok(());
        }
        self.recoger()
    }

    /// Recicla lo que ya terminó: recursos de lotes y buffers soltados.
    fn recoger(&mut self) -> Resultado<()> {
        let hecho = self.completado()?;
        let mut i = 0;
        while i < self.pendientes.len() {
            if self.pendientes[i].ultimo_uso <= hecho {
                let e = self.pendientes.swap_remove(i);
                // SAFETY: el semáforo ya pasó `ultimo_uso`: la GPU terminó con el buffer. Sale de `pendientes`, así que se destruye una sola vez.
                unsafe { self.dispositivo.destroy_buffer(e.buffer, None) };
                self.asignador.liberar(&self.dispositivo, e.asignacion);
            } else {
                i += 1;
            }
        }
        let mut i = 0;
        while i < self.en_vuelo.len() {
            if self.en_vuelo[i].valor <= hecho {
                let r = self.en_vuelo.swap_remove(i);
                // SAFETY: el semáforo ya pasó `valor`: el buffer de comandos terminó y no está pendiente; el pool se creó con `RESET_COMMAND_BUFFER`.
                let res = unsafe {
                    self.dispositivo
                        .reset_command_buffer(r.comandos, vk::CommandBufferResetFlags::empty())
                };
                self.vk("vkResetCommandBuffer", res)?;
                for &p in &r.pools {
                    // SAFETY: los conjuntos del pool solo los usaba ese buffer de comandos, que ya terminó.
                    let res = unsafe {
                        self.dispositivo
                            .reset_descriptor_pool(p, vk::DescriptorPoolResetFlags::empty())
                    };
                    self.vk("vkResetDescriptorPool", res)?;
                }
                self.reciclados.push(r);
            } else {
                i += 1;
            }
        }
        Ok(())
    }

    // ---- sincronización ----

    /// Último envío terminado.
    pub fn completado(&mut self) -> Resultado<u64> {
        self.vivo()?;
        // SAFETY: semáforo timeline válido.
        let r = unsafe { self.dispositivo.get_semaphore_counter_value(self.timeline) };
        self.vk("vkGetSemaphoreCounterValue", r)
    }

    /// Espera a que termine el envío `t`.
    pub fn esperar(&mut self, t: Ticket, plazo: Duration) -> Resultado<()> {
        self.vivo()?;
        if t.0 > self.enviado {
            // es el número que va a recibir el lote diferido
            self.vaciar()?;
        }
        let semaforos = [self.timeline];
        let valores = [t.0];
        let info = vk::SemaphoreWaitInfo::default()
            .semaphores(&semaforos)
            .values(&valores);
        let ns = u64::try_from(plazo.as_nanos()).unwrap_or(u64::MAX);
        // SAFETY: semáforo válido; `info` vive durante la llamada.
        match unsafe { self.dispositivo.wait_semaphores(&info, ns) } {
            Ok(()) => self.recoger(),
            Err(vk::Result::TIMEOUT) => Err(Error::Tiempo(format!(
                "el envío {} no terminó en {plazo:?}",
                t.0
            ))),
            Err(e) => self.vk("vkWaitSemaphores", Err(e)),
        }
    }

    /// Espera a que termine todo lo enviado.
    pub fn esperar_todo(&mut self, plazo: Duration) -> Resultado<()> {
        self.vaciar()?;
        self.esperar(Ticket(self.enviado), plazo)
    }

    // ---- kernels ----

    fn tuberia(&mut self, k: &Kernel) -> Resultado<&Tuberia> {
        let clave = (k.nombre, k.spirv.as_ptr() as usize, k.spirv.len());
        if !self.tuberias.contains_key(&clave) {
            let t = self.crear_tuberia(k)?;
            self.tuberias.insert(clave, t);
        }
        self.tuberias
            .get(&clave)
            .ok_or_else(|| Error::Argumento("tubería perdida".into()))
    }

    fn crear_tuberia(&mut self, k: &Kernel) -> Resultado<Tuberia> {
        if !k.spirv.len().is_multiple_of(4)
            || k.spirv.len() < 20
            || k.spirv[..4] != 0x0723_0203u32.to_le_bytes()
        {
            return Err(Error::Argumento(format!(
                "{}: el SPIR-V no es válido",
                k.nombre
            )));
        }
        if !k.push_constants.is_multiple_of(4) || k.push_constants > self.info.max_push_constants {
            return Err(Error::Argumento(format!(
                "{}: {} bytes de push constants (máximo {})",
                k.nombre, k.push_constants, self.info.max_push_constants
            )));
        }
        let palabras: Vec<u32> = k
            .spirv
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        let d = self.dispositivo.clone();
        let enlaces: Vec<_> = (0..k.buffers)
            .map(|i| {
                vk::DescriptorSetLayoutBinding::default()
                    .binding(i)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
            })
            .collect();
        // Cada objeto se destruye si falla el siguiente.
        // SAFETY: las estructuras de creación y lo que referencian (`palabras`, `enlaces`) viven durante cada llamada; ante un error se destruye
        // lo creado hasta ahí, en orden inverso, una sola vez.
        unsafe {
            let r = d
                .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&palabras), None);
            let modulo = self.vk("vkCreateShaderModule", r)?;
            let r = d.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&enlaces),
                None,
            );
            let conjunto = match self.vk("vkCreateDescriptorSetLayout", r) {
                Ok(c) => c,
                Err(e) => {
                    d.destroy_shader_module(modulo, None);
                    return Err(e);
                }
            };
            let conjuntos = [conjunto];
            let rangos = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .offset(0)
                .size(k.push_constants)];
            let mut info = vk::PipelineLayoutCreateInfo::default().set_layouts(&conjuntos);
            if k.push_constants > 0 {
                info = info.push_constant_ranges(&rangos);
            }
            let r = d.create_pipeline_layout(&info, None);
            let distribucion = match self.vk("vkCreatePipelineLayout", r) {
                Ok(l) => l,
                Err(e) => {
                    d.destroy_descriptor_set_layout(conjunto, None);
                    d.destroy_shader_module(modulo, None);
                    return Err(e);
                }
            };
            let etapa = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(modulo)
                .name(k.entrada);
            let crear = [vk::ComputePipelineCreateInfo::default()
                .stage(etapa)
                .layout(distribucion)];
            let r = d
                .create_compute_pipelines(vk::PipelineCache::null(), &crear, None)
                .map_err(|(_, e)| e);
            match self.vk("vkCreateComputePipelines", r).and_then(|p| {
                p.first()
                    .copied()
                    .ok_or(Error::Argumento("sin tubería".into()))
            }) {
                Ok(pipeline) => {
                    log::debug!("tubería {} creada", k.nombre);
                    Ok(Tuberia {
                        pipeline,
                        distribucion,
                        conjunto,
                        modulo,
                        kernel: *k,
                    })
                }
                Err(e) => {
                    d.destroy_pipeline_layout(distribucion, None);
                    d.destroy_descriptor_set_layout(conjunto, None);
                    d.destroy_shader_module(modulo, None);
                    Err(e)
                }
            }
        }
    }

    /// Cantidad de tuberías en la caché (para pruebas y métricas).
    pub fn tuberias_en_cache(&self) -> usize {
        self.tuberias.len()
    }

    // ---- lotes ----

    /// Empieza un lote de comandos. Se envía con [`Lote::enviar`]; si se suelta sin enviar, no se ejecuta nada.
    pub fn lote(&mut self) -> Resultado<Lote<'_>> {
        self.vaciar()?;
        self.nuevo_lote(false)
    }

    /// El lote diferido: lo que se graba en él se acumula entre llamadas (soltarlo no lo descarta) y se envía con [`Contexto::vaciar`],
    /// con [`Lote::enviar`] o antes de cualquier otro envío o espera, así el orden en la cola es el de las llamadas. Sirve para mandar
    /// un pase entero del modelo en pocos envíos. Un buffer que usa queda marcado con el número que va a recibir el envío, así
    /// `liberar` no lo destruye antes de que termine.
    pub fn diferido(&mut self) -> Resultado<Lote<'_>> {
        self.vivo()?;
        match self.abierto.take() {
            Some(a) => Ok(Lote {
                ctx: self,
                recursos: Some(a.recursos),
                pool_actual: a.pool_actual,
                usados: a.usados,
                operaciones: a.operaciones,
                marcas: a.marcas,
                diferido: true,
            }),
            None => self.nuevo_lote(true),
        }
    }

    /// Envía el lote diferido, si hay. No espera.
    pub fn vaciar(&mut self) -> Resultado<Option<Ticket>> {
        if self.abierto.is_none() {
            return Ok(None);
        }
        self.diferido()?.enviar().map(Some)
    }

    /// Operaciones grabadas en el lote diferido sin enviar.
    pub fn diferidas(&self) -> usize {
        self.abierto.as_ref().map_or(0, |a| a.operaciones)
    }

    fn nuevo_lote(&mut self, diferido: bool) -> Resultado<Lote<'_>> {
        self.vivo()?;
        self.recoger()?;
        let recursos = match self.reciclados.pop() {
            Some(r) => r,
            None => {
                let info = vk::CommandBufferAllocateInfo::default()
                    .command_pool(self.grupo_comandos)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1);
                // SAFETY: `info` vive durante la llamada y pide un buffer del pool de este contexto, que se usa desde un solo hilo (`&mut self`).
                let r = unsafe { self.dispositivo.allocate_command_buffers(&info) };
                let comandos = self
                    .vk("vkAllocateCommandBuffers", r)?
                    .first()
                    .copied()
                    .ok_or(Error::Argumento("sin buffer de comandos".into()))?;
                Recursos {
                    comandos,
                    pools: Vec::new(),
                    valor: 0,
                }
            }
        };
        let inicio = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        // SAFETY: el buffer es nuevo o se reinició (`reset_command_buffer`) y no está pendiente en la GPU; `inicio` vive durante la llamada.
        let r = unsafe {
            self.dispositivo
                .begin_command_buffer(recursos.comandos, &inicio)
        };
        if let Err(e) = self.vk("vkBeginCommandBuffer", r) {
            self.reciclados.push(recursos);
            return Err(e);
        }
        Ok(Lote {
            ctx: self,
            recursos: Some(recursos),
            pool_actual: 0,
            usados: Vec::new(),
            operaciones: 0,
            marcas: Vec::new(),
            diferido,
        })
    }

    // ---- staging ----

    fn staging(&mut self, subida: bool) -> Resultado<BufferId> {
        let actual = if subida { self.subida } else { self.bajada };
        if let Some(b) = actual {
            return Ok(b);
        }
        let b = self.crear_buffer(STAGING, if subida { Uso::Subida } else { Uso::Bajada })?;
        if subida {
            self.subida = Some(b);
        } else {
            self.bajada = Some(b);
        }
        Ok(b)
    }

    /// Escribe `datos` en el buffer desde `offset`. Si el buffer es visible por el host, copia directo; si no, por el staging de subida
    /// (en partes de 64 MiB). Vuelve cuando la copia terminó.
    pub fn subir(&mut self, id: BufferId, offset: u64, datos: &[u8]) -> Resultado<()> {
        self.vivo()?;
        let destino = self.entrada(id)?;
        let fin = offset
            .checked_add(datos.len() as u64)
            .filter(|&f| f <= destino.bytes);
        if fin.is_none() {
            return Err(Error::Argumento(format!(
                "subir {} bytes desde {offset} se pasa del buffer ({} bytes)",
                datos.len(),
                destino.bytes
            )));
        }
        if destino.uso != Uso::Dispositivo {
            // Que no lo esté leyendo la GPU.
            let ultimo = destino.ultimo_uso;
            self.esperar(Ticket(ultimo), ESPERA_STAGING)?;
            let destino = self.entrada(id)?;
            let p = self
                .asignador
                .puntero(&destino.asignacion)
                .ok_or(Error::Argumento("buffer del host sin mapear".into()))?;
            // SAFETY: el rango está dentro del buffer (comprobado arriba) y la memoria es coherente.
            unsafe {
                std::ptr::copy_nonoverlapping(datos.as_ptr(), p.add(offset as usize), datos.len())
            };
            return Ok(());
        }
        let staging = self.staging(true)?;
        let base = self
            .asignador
            .puntero(&self.entrada(staging)?.asignacion)
            .ok_or(Error::Argumento("staging sin mapear".into()))?;
        for (n, parte) in datos.chunks(STAGING as usize).enumerate() {
            let ultimo = self.entrada(staging)?.ultimo_uso;
            self.esperar(Ticket(ultimo), ESPERA_STAGING)?;
            // SAFETY: `parte` cabe en el staging (64 MiB) y la GPU ya no lo usa.
            unsafe { std::ptr::copy_nonoverlapping(parte.as_ptr(), base, parte.len()) };
            let mut lote = self.lote()?;
            lote.copiar(
                staging,
                0,
                id,
                offset + (n as u64) * STAGING,
                parte.len() as u64,
            )?;
            let t = lote.enviar()?;
            self.esperar(t, ESPERA_STAGING)?;
        }
        Ok(())
    }

    /// Lee `bytes` del buffer desde `offset`. Espera a que termine lo que estaba escribiéndolo.
    pub fn bajar(&mut self, id: BufferId, offset: u64, bytes: u64) -> Resultado<Vec<u8>> {
        self.vivo()?;
        let origen = self.entrada(id)?;
        if offset.checked_add(bytes).is_none_or(|f| f > origen.bytes) {
            return Err(Error::Argumento(format!(
                "bajar {bytes} bytes desde {offset} se pasa del buffer ({} bytes)",
                origen.bytes
            )));
        }
        let mut salida = Vec::new();
        salida
            .try_reserve_exact(bytes as usize)
            .map_err(|_| Error::SinMemoria(format!("no hay RAM para leer {bytes} bytes")))?;
        if origen.uso != Uso::Dispositivo {
            let ultimo = origen.ultimo_uso;
            self.esperar(Ticket(ultimo), ESPERA_STAGING)?;
            let origen = self.entrada(id)?;
            let p = self
                .asignador
                .puntero(&origen.asignacion)
                .ok_or(Error::Argumento("buffer del host sin mapear".into()))?;
            // SAFETY: rango comprobado; la GPU terminó de escribir (barrera a HOST al final de cada lote y espera al timeline).
            salida.extend_from_slice(unsafe {
                std::slice::from_raw_parts(p.add(offset as usize), bytes as usize)
            });
            return Ok(salida);
        }
        let staging = self.staging(false)?;
        let mut hecho = 0;
        while hecho < bytes {
            let parte = (bytes - hecho).min(STAGING);
            let mut lote = self.lote()?;
            lote.copiar(id, offset + hecho, staging, 0, parte)?;
            let t = lote.enviar()?;
            self.esperar(t, ESPERA_STAGING)?;
            let base = self
                .asignador
                .puntero(&self.entrada(staging)?.asignacion)
                .ok_or(Error::Argumento("staging sin mapear".into()))?;
            // SAFETY: el staging tiene al menos `parte` bytes y el envío terminó.
            salida.extend_from_slice(unsafe { std::slice::from_raw_parts(base, parte as usize) });
            hecho += parte;
        }
        Ok(salida)
    }

    fn destruir_dispositivo(&mut self) {
        let d = &self.dispositivo;
        // SAFETY: se espera a que el dispositivo quede ocioso (o perdido, que también permite destruir) y después se destruye cada objeto una
        // sola vez: los hijos antes que el dispositivo.
        unsafe {
            // Con el dispositivo perdido esto devuelve error, pero no hay nada en marcha que esperar.
            let _ = d.device_wait_idle();
            for e in self
                .ranuras
                .iter_mut()
                .filter_map(|r| r.entrada.take())
                .chain(self.pendientes.drain(..))
            {
                d.destroy_buffer(e.buffer, None);
            }
            self.asignador.destruir(d);
            for (_, t) in self.tuberias.drain() {
                d.destroy_pipeline(t.pipeline, None);
                d.destroy_pipeline_layout(t.distribucion, None);
                d.destroy_descriptor_set_layout(t.conjunto, None);
                d.destroy_shader_module(t.modulo, None);
            }
            let abierto = self.abierto.take().map(|a| a.recursos);
            for r in self
                .en_vuelo
                .drain(..)
                .chain(self.reciclados.drain(..))
                .chain(abierto)
            {
                for p in r.pools {
                    d.destroy_descriptor_pool(p, None);
                }
            }
            if self.grupo_comandos != vk::CommandPool::null() {
                d.destroy_command_pool(self.grupo_comandos, None);
            }
            if self.timeline != vk::Semaphore::null() {
                d.destroy_semaphore(self.timeline, None);
            }
            if let Some(p) = self.perfil.take() {
                d.destroy_query_pool(p.pool, None);
            }
            d.destroy_device(None);
        }
    }
}

impl Drop for Contexto {
    fn drop(&mut self) {
        self.destruir_dispositivo();
        // SAFETY: ya no queda ningún objeto del dispositivo.
        unsafe { self.instancia.destroy_instance(None) };
    }
}

/// Un lote de comandos en grabación. Entre operaciones se pone una barrera de memoria (cómputo y transferencia), así cada operación ve
/// lo que escribió la anterior; también al principio (contra envíos anteriores) y al final (para que el host lea). M8 las afina.
pub struct Lote<'a> {
    ctx: &'a mut Contexto,
    recursos: Option<Recursos>,
    pool_actual: usize,
    usados: Vec<BufferId>,
    operaciones: usize,
    /// Con el perfil activo: kernel y primer timestamp de cada despacho. Pasan al perfil solo si el lote se envía.
    marcas: Vec<(&'static str, u32)>,
    /// El lote diferido del contexto: al soltarlo sin enviar, vuelve al contexto.
    diferido: bool,
}

impl Lote<'_> {
    /// El buffer de comandos en grabación. Los recursos solo faltan dentro de `enviar` (después de sacarlos) y en el `Drop`.
    fn comandos(&self) -> vk::CommandBuffer {
        self.recursos
            .as_ref()
            .map_or(vk::CommandBuffer::null(), |r| r.comandos)
    }

    fn barrera(&self, comandos: vk::CommandBuffer, destino_host: bool) {
        use vk::AccessFlags as A;
        use vk::PipelineStageFlags as S;
        let origen = S::COMPUTE_SHADER | S::TRANSFER;
        let (etapas, acceso) = if destino_host {
            (S::HOST, A::HOST_READ | A::HOST_WRITE)
        } else {
            (
                S::COMPUTE_SHADER | S::TRANSFER,
                A::SHADER_READ | A::SHADER_WRITE | A::TRANSFER_READ | A::TRANSFER_WRITE,
            )
        };
        let b = [vk::MemoryBarrier::default()
            .src_access_mask(A::SHADER_WRITE | A::TRANSFER_WRITE)
            .dst_access_mask(acceso)];
        // SAFETY: buffer de comandos en grabación.
        unsafe {
            self.ctx.dispositivo.cmd_pipeline_barrier(
                comandos,
                origen,
                etapas,
                vk::DependencyFlags::empty(),
                &b,
                &[],
                &[],
            )
        };
    }

    fn usar(&mut self, id: BufferId) -> Resultado<(vk::Buffer, u64)> {
        let e = self.ctx.entrada(id)?;
        let r = (e.buffer, e.bytes);
        if self.diferido {
            // El próximo envío es este lote (todo otro envío o espera lo manda antes): hasta que termine, el buffer no se destruye
            // aunque se libere.
            let valor = self.ctx.enviado + 1;
            if let Some(e) = self
                .ctx
                .ranuras
                .get_mut(id.indice as usize)
                .and_then(|s| s.entrada.as_mut())
            {
                e.ultimo_uso = valor;
            }
        }
        self.usados.push(id);
        Ok(r)
    }

    /// Llena `bytes` de `destino` desde `desde` con la palabra `valor` repetida. `desde` y `bytes` tienen que ser múltiplos de 4.
    pub fn llenar(
        &mut self,
        destino: BufferId,
        desde: u64,
        bytes: u64,
        valor: u32,
    ) -> Resultado<()> {
        self.ctx.vivo()?;
        let (d, total) = self.usar(destino)?;
        if bytes == 0
            || !desde.is_multiple_of(4)
            || !bytes.is_multiple_of(4)
            || desde.checked_add(bytes).is_none_or(|f| f > total)
        {
            return Err(Error::Argumento(format!(
                "llenar {bytes} bytes desde {desde} (múltiplos de 4, dentro de {total} bytes)"
            )));
        }
        self.barrera(self.comandos(), false);
        // SAFETY: rango comprobado y alineado a 4.
        unsafe {
            self.ctx
                .dispositivo
                .cmd_fill_buffer(self.comandos(), d, desde, bytes, valor)
        };
        self.operaciones += 1;
        Ok(())
    }

    /// Copia `bytes` de `origen[desde..]` a `destino[hasta..]`.
    pub fn copiar(
        &mut self,
        origen: BufferId,
        desde: u64,
        destino: BufferId,
        hasta: u64,
        bytes: u64,
    ) -> Resultado<()> {
        self.ctx.vivo()?;
        let (o, o_bytes) = self.usar(origen)?;
        let (d, d_bytes) = self.usar(destino)?;
        let fuera = |off: u64, total: u64| off.checked_add(bytes).is_none_or(|f| f > total);
        if bytes == 0 || fuera(desde, o_bytes) || fuera(hasta, d_bytes) {
            return Err(Error::Argumento(format!("copia de {bytes} bytes ({desde} → {hasta}) fuera de los buffers ({o_bytes} y {d_bytes} bytes)")));
        }
        if origen == destino && desde < hasta + bytes && hasta < desde + bytes {
            return Err(Error::Argumento(
                "la copia se pisa dentro del mismo buffer".into(),
            ));
        }
        self.barrera(self.comandos(), false);
        let region = [vk::BufferCopy::default()
            .src_offset(desde)
            .dst_offset(hasta)
            .size(bytes)];
        // SAFETY: rangos comprobados; los dos buffers viven al menos hasta que termine el envío (`ultimo_uso`).
        unsafe {
            self.ctx
                .dispositivo
                .cmd_copy_buffer(self.comandos(), o, d, &region)
        };
        self.operaciones += 1;
        Ok(())
    }

    fn conjunto(&mut self, distribucion: vk::DescriptorSetLayout) -> Resultado<vk::DescriptorSet> {
        loop {
            let Some(r) = self.recursos.as_mut() else {
                return Err(Error::Argumento("lote ya enviado".into()));
            };
            if self.pool_actual == r.pools.len() {
                let tamanos = [vk::DescriptorPoolSize::default()
                    .ty(vk::DescriptorType::STORAGE_BUFFER)
                    .descriptor_count(POOL_BUFFERS)];
                let info = vk::DescriptorPoolCreateInfo::default()
                    .max_sets(POOL_CONJUNTOS)
                    .pool_sizes(&tamanos);
                // SAFETY: `info` y `tamanos` viven durante la llamada; el pool queda en los recursos del lote y se destruye con el contexto.
                let res = unsafe { self.ctx.dispositivo.create_descriptor_pool(&info, None) };
                let pool = self.ctx.vk("vkCreateDescriptorPool", res)?;
                if let Some(r) = self.recursos.as_mut() {
                    r.pools.push(pool);
                }
                continue;
            }
            let pool = r.pools[self.pool_actual];
            let distribuciones = [distribucion];
            let info = vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(&distribuciones);
            // SAFETY: `pool` es de este lote y `info`/`distribuciones` viven durante la llamada.
            match unsafe { self.ctx.dispositivo.allocate_descriptor_sets(&info) } {
                Ok(c) => {
                    return c
                        .first()
                        .copied()
                        .ok_or(Error::Argumento("sin conjunto de descriptores".into()))
                }
                Err(vk::Result::ERROR_OUT_OF_POOL_MEMORY | vk::Result::ERROR_FRAGMENTED_POOL) => {
                    self.pool_actual += 1
                }
                Err(e) => return self.ctx.vk("vkAllocateDescriptorSets", Err(e)),
            }
        }
    }

    /// Ejecuta `kernel` con `buffers` en los bindings `0..n`, `push` como push constants y `grupos` workgroups.
    pub fn despachar(
        &mut self,
        kernel: &Kernel,
        buffers: &[BufferId],
        push: &[u8],
        grupos: [u32; 3],
    ) -> Resultado<()> {
        self.ctx.vivo()?;
        if buffers.len() != kernel.buffers as usize {
            return Err(Error::Argumento(format!(
                "{} usa {} buffers y se pasaron {}",
                kernel.nombre,
                kernel.buffers,
                buffers.len()
            )));
        }
        if push.len() != kernel.push_constants as usize {
            return Err(Error::Argumento(format!(
                "{} usa {} bytes de push constants y se pasaron {}",
                kernel.nombre,
                kernel.push_constants,
                push.len()
            )));
        }
        let max = self.ctx.info.max_grupos;
        if grupos.contains(&0) || grupos.iter().zip(max).any(|(g, m)| *g > m) {
            return Err(Error::Argumento(format!(
                "{}: {grupos:?} workgroups (máximo {max:?}, ninguno en 0)",
                kernel.nombre
            )));
        }
        let mut vk_buffers = Vec::with_capacity(buffers.len());
        for &b in buffers {
            let (buffer, bytes) = self.usar(b)?;
            if bytes > self.ctx.info.max_storage_buffer {
                return Err(Error::Argumento(format!(
                    "{}: un buffer de {bytes} bytes pasa maxStorageBufferRange",
                    kernel.nombre
                )));
            }
            vk_buffers.push(buffer);
        }
        let t = self.ctx.tuberia(kernel)?;
        let (pipeline, distribucion, conjunto_layout) = (t.pipeline, t.distribucion, t.conjunto);
        debug_assert_eq!(t.kernel.buffers, kernel.buffers);
        let conjunto = self.conjunto(conjunto_layout)?;
        let infos: Vec<_> = vk_buffers
            .iter()
            .map(|&b| {
                vk::DescriptorBufferInfo::default()
                    .buffer(b)
                    .offset(0)
                    .range(vk::WHOLE_SIZE)
            })
            .collect();
        let escrituras: Vec<_> = infos
            .iter()
            .enumerate()
            .map(|(i, info)| {
                vk::WriteDescriptorSet::default()
                    .dst_set(conjunto)
                    .dst_binding(i as u32)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(std::slice::from_ref(info))
            })
            .collect();
        let c = self.comandos();
        self.barrera(c, false);
        let d = &self.ctx.dispositivo;
        // SAFETY: conjunto recién escrito con buffers vivos; push constants del tamaño declarado.
        unsafe {
            d.update_descriptor_sets(&escrituras, &[]);
            d.cmd_bind_pipeline(c, vk::PipelineBindPoint::COMPUTE, pipeline);
            d.cmd_bind_descriptor_sets(
                c,
                vk::PipelineBindPoint::COMPUTE,
                distribucion,
                0,
                &[conjunto],
                &[],
            );
            if !push.is_empty() {
                d.cmd_push_constants(c, distribucion, vk::ShaderStageFlags::COMPUTE, 0, push);
            }
        }
        let marca = self
            .ctx
            .perfil
            .as_mut()
            .and_then(|p| p.reservar().map(|i| (p.pool, i)));
        let d = &self.ctx.dispositivo;
        // SAFETY: buffer de comandos en grabación; el pool tiene las dos consultas reservadas para este despacho.
        unsafe {
            if let Some((pool, i)) = marca {
                d.cmd_reset_query_pool(c, pool, i, 2);
                d.cmd_write_timestamp(c, vk::PipelineStageFlags::COMPUTE_SHADER, pool, i);
            }
            d.cmd_dispatch(c, grupos[0], grupos[1], grupos[2]);
            if let Some((pool, i)) = marca {
                d.cmd_write_timestamp(c, vk::PipelineStageFlags::COMPUTE_SHADER, pool, i + 1);
            }
        }
        if let Some((_, i)) = marca {
            self.marcas.push((kernel.nombre, i));
        }
        self.operaciones += 1;
        Ok(())
    }

    /// Cierra el lote y lo manda a la cola. Devuelve el número de envío para [`Contexto::esperar`].
    pub fn enviar(mut self) -> Resultado<Ticket> {
        self.ctx.vivo()?;
        let Some(mut r) = self.recursos.take() else {
            return Err(Error::Argumento("lote ya enviado".into()));
        };
        self.barrera(r.comandos, true);
        // SAFETY: el buffer de este lote está grabando (lo abrió `begin_command_buffer`).
        let fin = unsafe { self.ctx.dispositivo.end_command_buffer(r.comandos) };
        if let Err(e) = self.ctx.vk("vkEndCommandBuffer", fin) {
            // El buffer quedó inválido: no se puede seguir grabando, se descarta aunque sea el diferido (el `Drop` lo reinicia sin volver a cerrarlo).
            self.diferido = false;
            self.recursos = Some(r);
            return Err(e);
        }
        let valor = self.ctx.enviado + 1;
        let comandos = [r.comandos];
        let semaforos = [self.ctx.timeline];
        let valores = [valor];
        let mut timeline =
            vk::TimelineSemaphoreSubmitInfo::default().signal_semaphore_values(&valores);
        let envio = [vk::SubmitInfo::default()
            .command_buffers(&comandos)
            .signal_semaphores(&semaforos)
            .push_next(&mut timeline)];
        // SAFETY: buffer de comandos cerrado; el semáforo se señala con un valor mayor que todos los anteriores.
        let res = unsafe {
            self.ctx
                .dispositivo
                .queue_submit(self.ctx.cola, &envio, vk::Fence::null())
        };
        if let Err(e) = self.ctx.vk("vkQueueSubmit", res) {
            // No se envió: el buffer de comandos se reinicia y vuelve a la reserva.
            // SAFETY: el envío falló, así que el buffer no está pendiente en la GPU; el pool se creó con `RESET_COMMAND_BUFFER`.
            unsafe {
                let _ = self
                    .ctx
                    .dispositivo
                    .reset_command_buffer(r.comandos, vk::CommandBufferResetFlags::empty());
            }
            self.ctx.reciclados.push(r);
            return Err(e);
        }
        self.ctx.enviado = valor;
        if let Some(p) = self.ctx.perfil.as_mut() {
            p.marcas.append(&mut self.marcas);
        }
        for id in self.usados.drain(..) {
            if let Some(e) = self
                .ctx
                .ranuras
                .get_mut(id.indice as usize)
                .and_then(|s| s.entrada.as_mut())
            {
                e.ultimo_uso = valor;
            }
        }
        r.valor = valor;
        self.ctx.en_vuelo.push(r);
        Ok(Ticket(valor))
    }

    /// Operaciones grabadas hasta ahora.
    pub fn operaciones(&self) -> usize {
        self.operaciones
    }
}

impl Drop for Lote<'_> {
    fn drop(&mut self) {
        if self.diferido {
            if let Some(recursos) = self.recursos.take() {
                self.ctx.abierto = Some(Abierto {
                    recursos,
                    pool_actual: self.pool_actual,
                    usados: std::mem::take(&mut self.usados),
                    operaciones: self.operaciones,
                    marcas: std::mem::take(&mut self.marcas),
                });
            }
            return;
        }
        // Soltado sin enviar: no se ejecuta nada y los recursos vuelven a la reserva.
        if let Some(r) = self.recursos.take() {
            // SAFETY: el lote no se envió, así que la GPU no usa el buffer ni los pools; el pool se creó con `RESET_COMMAND_BUFFER`. Se
            // reinicia sin cerrarlo antes: `vkResetCommandBuffer` solo pide que no esté pendiente, y acepta un buffer grabando o inválido (el que
            // deja un `vkEndCommandBuffer` fallido en `enviar`), al que no se le puede volver a llamar a `end`.
            unsafe {
                let _ = self
                    .ctx
                    .dispositivo
                    .reset_command_buffer(r.comandos, vk::CommandBufferResetFlags::empty());
                for &p in &r.pools {
                    let _ = self
                        .ctx
                        .dispositivo
                        .reset_descriptor_pool(p, vk::DescriptorPoolResetFlags::empty());
                }
            }
            self.ctx.reciclados.push(r);
        }
    }
}
