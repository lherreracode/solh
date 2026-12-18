//! NVML (la biblioteca de NVIDIA para leer el estado de la placa) cargada en tiempo de ejecución con `dlopen`: solhd no depende de ella y en un equipo sin NVIDIA
//! no se carga nunca (solo se intenta si hay una placa con el driver `nvidia`). Se inicia una sola vez; las consultas son baratas (no lanzan `nvidia-smi`).
use serde_json::{json, Value};
use std::ffi::{c_char, c_int, c_uint, c_ulonglong, c_void, CStr};
use std::sync::OnceLock;

type Dispositivo = *mut c_void;
#[repr(C)]
struct Uso {
    gpu: c_uint,
    memoria: c_uint,
}
#[repr(C)]
struct Memoria {
    total: c_ulonglong,
    libre: c_ulonglong,
    usada: c_ulonglong,
}
#[repr(C)]
struct InfoPci {
    bus_id_legacy: [c_char; 16],
    dominio: c_uint,
    bus: c_uint,
    dispositivo: c_uint,
    pci_device_id: c_uint,
    pci_subsystem_id: c_uint,
    bus_id: [c_char; 32],
}

struct Nvml {
    cantidad: unsafe extern "C" fn(*mut c_uint) -> c_int,
    por_indice: unsafe extern "C" fn(c_uint, *mut Dispositivo) -> c_int,
    pci: unsafe extern "C" fn(Dispositivo, *mut InfoPci) -> c_int,
    uso: unsafe extern "C" fn(Dispositivo, *mut Uso) -> c_int,
    memoria: unsafe extern "C" fn(Dispositivo, *mut Memoria) -> c_int,
    nombre: unsafe extern "C" fn(Dispositivo, *mut c_char, c_uint) -> c_int,
}

fn cargar() -> Option<Nvml> {
    // SAFETY: dlopen y dlsym reciben cadenas C literales. Cada símbolo de NVML se convierte al tipo exacto de su firma, y la biblioteca no se descarga: los punteros siguen siendo válidos.
    unsafe {
        let lib = libc::dlopen(
            c"libnvidia-ml.so.1".as_ptr(),
            libc::RTLD_NOW | libc::RTLD_LOCAL,
        );
        if lib.is_null() {
            return None;
        }
        let f = |n: &CStr| {
            let p = libc::dlsym(lib, n.as_ptr());
            (!p.is_null()).then_some(p)
        };
        let iniciar: unsafe extern "C" fn() -> c_int = std::mem::transmute(f(c"nvmlInit_v2")?);
        if iniciar() != 0 {
            return None;
        }
        // Cada símbolo se convierte al tipo exacto de su campo: escrito explícito, un cambio en `Nvml` no puede reinterpretar en silencio otro puntero.
        Some(Nvml {
            cantidad: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_uint) -> c_int>(
                f(c"nvmlDeviceGetCount_v2")?,
            ),
            por_indice: std::mem::transmute::<
                *mut c_void,
                unsafe extern "C" fn(c_uint, *mut Dispositivo) -> c_int,
            >(f(c"nvmlDeviceGetHandleByIndex_v2")?),
            pci: std::mem::transmute::<
                *mut c_void,
                unsafe extern "C" fn(Dispositivo, *mut InfoPci) -> c_int,
            >(
                f(c"nvmlDeviceGetPciInfo_v3").or_else(|| f(c"nvmlDeviceGetPciInfo_v2"))?
            ),
            uso: std::mem::transmute::<
                *mut c_void,
                unsafe extern "C" fn(Dispositivo, *mut Uso) -> c_int,
            >(f(c"nvmlDeviceGetUtilizationRates")?),
            memoria: std::mem::transmute::<
                *mut c_void,
                unsafe extern "C" fn(Dispositivo, *mut Memoria) -> c_int,
            >(f(c"nvmlDeviceGetMemoryInfo")?),
            nombre: std::mem::transmute::<
                *mut c_void,
                unsafe extern "C" fn(Dispositivo, *mut c_char, c_uint) -> c_int,
            >(f(c"nvmlDeviceGetName")?),
        })
    }
}

fn nvml() -> Option<&'static Nvml> {
    static NVML: OnceLock<Option<Nvml>> = OnceLock::new();
    NVML.get_or_init(cargar).as_ref()
}

/// ¿Es el mismo bus PCI? NVML lo escribe en mayúsculas y con 8 dígitos de dominio («00000000:01:00.0»); sysfs, con 4 («0000:01:00.0»).
pub fn mismo_bus(nvml: &str, sysfs: &str) -> bool {
    let normal = |t: &str| {
        let t = t.trim().to_ascii_lowercase();
        match t.split_once(':') {
            Some((dom, resto)) => format!(
                "{:x}:{resto}",
                u32::from_str_radix(dom, 16).unwrap_or(u32::MAX)
            ),
            None => t,
        }
    };
    !sysfs.is_empty() && normal(nvml) == normal(sysfs)
}

/// Uso y memoria de vídeo de la placa en ese bus, o `None` si NVML no está o no la encuentra.
pub fn datos(bus: &str) -> Option<Value> {
    let n = nvml()?;
    // SAFETY: Los punteros de función se cargaron con su firma exacta y la biblioteca sigue cargada. Cada llamada recibe punteros a variables locales válidas, y `bus_id` y `buf` son cadenas C terminadas en nulo que NVML escribe dentro de su tamaño.
    unsafe {
        let mut cantidad: c_uint = 0;
        if (n.cantidad)(&mut cantidad) != 0 {
            return None;
        }
        for i in 0..cantidad {
            let mut d: Dispositivo = std::ptr::null_mut();
            if (n.por_indice)(i, &mut d) != 0 {
                continue;
            }
            let mut info: InfoPci = std::mem::zeroed();
            if (n.pci)(d, &mut info) != 0 {
                continue;
            }
            let id = CStr::from_ptr(info.bus_id.as_ptr()).to_string_lossy();
            if !mismo_bus(&id, bus) && cantidad > 1 {
                continue;
            }
            let mut u = Uso { gpu: 0, memoria: 0 };
            let uso = ((n.uso)(d, &mut u) == 0).then_some(u.gpu.min(100) as u64);
            let mut m = Memoria {
                total: 0,
                libre: 0,
                usada: 0,
            };
            let (usada, total) = if (n.memoria)(d, &mut m) == 0 {
                (Some(m.usada), Some(m.total))
            } else {
                (None, None)
            };
            let mut buf = [0 as c_char; 96];
            let nombre = ((n.nombre)(d, buf.as_mut_ptr(), buf.len() as c_uint) == 0)
                .then(|| CStr::from_ptr(buf.as_ptr()).to_string_lossy().into_owned());
            if uso.is_none() && total.is_none() {
                return None;
            }
            return Some(
                json!({"origen": "nvidia", "nombre": nombre, "uso": uso, "vram_usada": usada, "vram_total": total}),
            );
        }
        None
    }
}
