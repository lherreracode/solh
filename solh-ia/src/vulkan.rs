//! Enumeración de Vulkan con `ash` (carga `libvulkan` en tiempo de ejecución: sin el cargador instalado no falla el programa, solo informa).
//!
//! Solo informa lo que el controlador dice; no ejecuta cómputo. Qué hace falta del controlador para el motor (Tensor Cores con
//! `VK_KHR_cooperative_matrix`, f16, memoria compartida) se decide leyendo esto en la RTX 3070, no se asume.

use std::ffi::CStr;

use ash::vk;
use serde_json::{json, Value};

const COOPERATIVE_MATRIX: &str = "VK_KHR_cooperative_matrix";

/// Lo que se sabe de cada dispositivo Vulkan.
#[derive(Debug, Clone, PartialEq)]
pub struct Dispositivo {
    pub nombre: String,
    pub tipo: &'static str,
    pub vendor_id: u32,
    pub device_id: u32,
    pub api: String,
    pub controlador: String,
    pub shader_float16: bool,
    pub cooperative_matrix: bool,
    pub memoria_compartida_maxima: u32,
    pub subgrupo: u32,
    /// Tamaño en bytes de cada heap, y si es local al dispositivo.
    pub heaps: Vec<(u64, bool)>,
}

impl Dispositivo {
    pub fn a_json(&self) -> Value {
        json!({
            "nombre": self.nombre,
            "tipo": self.tipo,
            "vendor_id": format!("{:#06x}", self.vendor_id),
            "device_id": format!("{:#06x}", self.device_id),
            "rtx_3070": crate::diagnostico::es_rtx_3070(self.vendor_id, self.device_id),
            "api": self.api,
            "controlador": self.controlador,
            "shader_float16": self.shader_float16,
            "cooperative_matrix": self.cooperative_matrix,
            "memoria_compartida_maxima": self.memoria_compartida_maxima,
            "subgrupo": self.subgrupo,
            "heaps": self.heaps.iter().map(|(b, local)| json!({ "bytes": b, "local": local })).collect::<Vec<_>>(),
        })
    }
}

/// `{ "disponible": bool, "dispositivos": [...], "error": null | texto }`: nunca falla; si Vulkan no está, lo dice.
pub fn informe() -> Value {
    match enumerar() {
        Ok(d) => {
            json!({ "disponible": true, "dispositivos": d.iter().map(Dispositivo::a_json).collect::<Vec<_>>(), "error": null })
        }
        Err(e) => json!({ "disponible": false, "dispositivos": [], "error": e }),
    }
}

fn tipo_de(t: vk::PhysicalDeviceType) -> &'static str {
    match t {
        vk::PhysicalDeviceType::DISCRETE_GPU => "discreta",
        vk::PhysicalDeviceType::INTEGRATED_GPU => "integrada",
        vk::PhysicalDeviceType::VIRTUAL_GPU => "virtual",
        vk::PhysicalDeviceType::CPU => "cpu",
        _ => "otro",
    }
}

fn version(v: u32) -> String {
    format!(
        "{}.{}.{}",
        vk::api_version_major(v),
        vk::api_version_minor(v),
        vk::api_version_patch(v)
    )
}

fn texto(c: &[std::ffi::c_char]) -> String {
    // SAFETY: Vulkan garantiza una cadena terminada en NUL dentro del arreglo de tamaño fijo.
    unsafe { CStr::from_ptr(c.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

pub fn enumerar() -> Result<Vec<Dispositivo>, String> {
    // SAFETY: carga el cargador de Vulkan del sistema; ash exige `unsafe` por la carga dinámica.
    let entrada =
        unsafe { ash::Entry::load() }.map_err(|e| format!("No se pudo cargar libvulkan: {e}"))?;
    let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
    let info = vk::InstanceCreateInfo::default().application_info(&app);
    // SAFETY: `info` y `app` viven hasta que termina la llamada; la instancia se destruye antes de salir.
    let instancia = unsafe { entrada.create_instance(&info, None) }
        .map_err(|e| format!("No se pudo crear la instancia de Vulkan: {e}"))?;
    // SAFETY: `instancia` es válida y vive durante la llamada (se destruye después), que es lo que pide `describir`.
    let resultado = unsafe { describir(&instancia) };
    // SAFETY: ya no se usa ningún objeto derivado de la instancia.
    unsafe { instancia.destroy_instance(None) };
    resultado
}

/// # Safety
/// `instancia` debe ser válida mientras dure la llamada.
pub(crate) unsafe fn describir(instancia: &ash::Instance) -> Result<Vec<Dispositivo>, String> {
    let fisicos = instancia
        .enumerate_physical_devices()
        .map_err(|e| format!("No se pudieron listar los dispositivos: {e}"))?;
    fisicos
        .iter()
        .map(|&fisico| describir_uno(instancia, fisico))
        .collect()
}

pub(crate) unsafe fn describir_uno(
    instancia: &ash::Instance,
    f: vk::PhysicalDevice,
) -> Result<Dispositivo, String> {
    let mut subgrupos = vk::PhysicalDeviceSubgroupProperties::default();
    let mut driver = vk::PhysicalDeviceDriverProperties::default();
    let mut props = vk::PhysicalDeviceProperties2::default()
        .push_next(&mut subgrupos)
        .push_next(&mut driver);
    instancia.get_physical_device_properties2(f, &mut props);
    let p = props.properties;
    let mut f16 = vk::PhysicalDeviceShaderFloat16Int8Features::default();
    let mut feats = vk::PhysicalDeviceFeatures2::default().push_next(&mut f16);
    instancia.get_physical_device_features2(f, &mut feats);
    let extensiones = instancia
        .enumerate_device_extension_properties(f)
        .unwrap_or_default();
    let cooperative_matrix = extensiones
        .iter()
        .any(|e| texto(&e.extension_name) == COOPERATIVE_MATRIX);
    let memoria = instancia.get_physical_device_memory_properties(f);
    let heaps = memoria.memory_heaps[..memoria.memory_heap_count as usize]
        .iter()
        .map(|h| (h.size, h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL)))
        .collect();
    Ok(Dispositivo {
        nombre: texto(&p.device_name),
        tipo: tipo_de(p.device_type),
        vendor_id: p.vendor_id,
        device_id: p.device_id,
        api: version(p.api_version),
        controlador: format!(
            "{} {}",
            texto(&driver.driver_name),
            texto(&driver.driver_info)
        )
        .trim()
        .to_owned(),
        shader_float16: f16.shader_float16 == vk::TRUE,
        cooperative_matrix,
        memoria_compartida_maxima: p.limits.max_compute_shared_memory_size,
        subgrupo: subgrupos.subgroup_size,
        heaps,
    })
}

