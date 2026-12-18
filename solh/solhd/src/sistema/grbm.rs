//! Uso de una GPU AMD integrada medido con su registro `GRBM_STATUS`, como hacen `radeontop` y `amdgpu_top`.
//!
//! El registro no da un porcentaje: su bit 31 (`GUI_ACTIVE`) dice si en ese instante el motor gráfico está trabajando. Se lee en ráfagas (10 lecturas separadas
//! por 20 ms, una ráfaga por segundo) desde un hilo, y el uso es la fracción de lecturas «ocupada» desde la consulta anterior. Cada lectura es un `ioctl`
//! (`AMDGPU_INFO_READ_MMR_REG`) sobre el nodo de render, que el usuario de la sesión ya puede abrir; el driver solo deja leer registros de una lista, y este está.
//!
//! Solo para integradas (`AMDGPU_IDS_FLAGS_FUSION`): una dedicada puede estar apagada para ahorrar energía y leer sus registros la despertaría; para esas basta
//! `gpu_busy_percent`. El hilo arranca con la primera consulta y termina solo cuando nadie pide datos durante `SIN_PEDIDOS` (el panel cerrado, la sesión
//! bloqueada…), así no gasta nada mientras no se mira.
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// `DRM_IOCTL_AMDGPU_INFO`: `_IOW('d', DRM_COMMAND_BASE + 0x05, struct drm_amdgpu_info)`, con la estructura de 32 bytes.
const IOCTL_INFO: u32 = 0x4020_6445;
const INFO_READ_MMR_REG: u32 = 0x15;
const INFO_DEV_INFO: u32 = 0x16;
/// Posición de `ids_flags` en `struct drm_amdgpu_info_device` y su bit de «integrada».
const IDS_FLAGS: usize = 136;
const FUSION: u64 = 1;
/// `GRBM_STATUS` en palabras de 32 bits; es el mismo de GFX9 (Vega, Raven) en adelante.
const GRBM_STATUS: u32 = 0x2004;
const GUI_ACTIVE: u32 = 1 << 31;
const LECTURAS_POR_RAFAGA: u32 = 10;
const ENTRE_LECTURAS: Duration = Duration::from_millis(20);
const ENTRE_RAFAGAS: Duration = Duration::from_millis(800);
const SIN_PEDIDOS: Duration = Duration::from_secs(10);

#[repr(C)]
struct Info {
    puntero: u64,
    tamano: u32,
    consulta: u32,
    datos: [u32; 4],
}

fn info(placa: &File, consulta: u32, datos: [u32; 4], salida: &mut [u8]) -> bool {
    let mut pedido = Info {
        puntero: salida.as_mut_ptr() as u64,
        tamano: salida.len() as u32,
        consulta,
        datos,
    };
    // SAFETY: `pedido` es repr(C) y su puntero y tamaño describen `salida`, escribible durante la llamada; el descriptor es el de `placa`, abierto.
    unsafe { libc::ioctl(placa.as_raw_fd(), IOCTL_INFO as _, &mut pedido as *mut Info) == 0 }
}

fn es_integrada(placa: &File) -> bool {
    let mut d = [0u8; 512]; // más grande que la estructura: el driver copia lo que tenga y el resto queda en cero
    info(placa, INFO_DEV_INFO, [0; 4], &mut d)
        && u64::from_ne_bytes(d[IDS_FLAGS..IDS_FLAGS + 8].try_into().unwrap()) & FUSION != 0
}

/// `instance` 0xffffffff: lectura «a todos» (sin elegir motor de sombreado), como la hacen radeontop y amdgpu_top.
fn ocupada(placa: &File) -> Option<bool> {
    let mut v = [0u8; 4];
    info(
        placa,
        INFO_READ_MMR_REG,
        [GRBM_STATUS, 1, u32::MAX, 0],
        &mut v,
    )
    .then(|| u32::from_ne_bytes(v) & GUI_ACTIVE != 0)
}

enum Estado {
    /// Dedicada, o no se pudo abrir ni leer: se usa sysfs.
    NoSirve,
    Midiendo {
        ultimo_pedido: Instant,
        ocupadas: u32,
        lecturas: u32,
        ultimo: Option<u64>,
        hilo: bool,
    },
}

static PLACAS: Mutex<Option<HashMap<PathBuf, Estado>>> = Mutex::new(None);

/// Porcentaje entero de lecturas ocupadas.
pub fn porcentaje(ocupadas: u32, lecturas: u32) -> Option<u64> {
    (lecturas > 0)
        .then(|| ((ocupadas as u64 * 100 + lecturas as u64 / 2) / lecturas as u64).min(100))
}

/// `None`: esta placa no se mide así (usar `gpu_busy_percent`). `Some(None)`: se mide pero todavía no hay valor (la primera consulta).
pub fn uso(render: &Path) -> Option<Option<u64>> {
    let mut guardia = PLACAS.lock().unwrap_or_else(|e| e.into_inner());
    let placas = guardia.get_or_insert_with(HashMap::new);
    if !placas.contains_key(render) {
        let placa = OpenOptions::new().read(true).write(true).open(render).ok();
        let sirve = placa
            .as_ref()
            .is_some_and(|p| es_integrada(p) && ocupada(p).is_some());
        placas.insert(
            render.to_path_buf(),
            if sirve {
                Estado::Midiendo {
                    ultimo_pedido: Instant::now(),
                    ocupadas: 0,
                    lecturas: 0,
                    ultimo: None,
                    hilo: false,
                }
            } else {
                Estado::NoSirve
            },
        );
    }
    let Some(Estado::Midiendo {
        ultimo_pedido,
        ocupadas,
        lecturas,
        ultimo,
        hilo,
    }) = placas.get_mut(render)
    else {
        return None;
    };
    *ultimo_pedido = Instant::now();
    if let Some(p) = porcentaje(*ocupadas, *lecturas) {
        *ultimo = Some(p);
        (*ocupadas, *lecturas) = (0, 0);
    }
    if !*hilo {
        *hilo = true;
        let ruta = render.to_path_buf();
        if std::thread::Builder::new()
            .name("solhd-grbm".into())
            .spawn(move || muestrear(ruta))
            .is_err()
        {
            *hilo = false;
        }
    }
    Some(*ultimo)
}

fn muestrear(render: PathBuf) {
    let placa = OpenOptions::new().read(true).write(true).open(&render).ok();
    loop {
        let (mut si, mut total) = (0, 0);
        if let Some(p) = &placa {
            for i in 0..LECTURAS_POR_RAFAGA {
                if i > 0 {
                    std::thread::sleep(ENTRE_LECTURAS);
                }
                match ocupada(p) {
                    Some(o) => {
                        total += 1;
                        si += o as u32;
                    }
                    None => break,
                }
            }
        }
        let mut guardia = PLACAS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(placas) = guardia.as_mut() else {
            return;
        };
        let Some(estado) = placas.get_mut(&render) else {
            return;
        };
        // La placa dejó de responder (se desconectó, se descargó el driver): de ahora en más, sysfs.
        if total == 0 {
            *estado = Estado::NoSirve;
            return;
        }
        let Estado::Midiendo {
            ultimo_pedido,
            ocupadas,
            lecturas,
            ultimo,
            hilo,
        } = estado
        else {
            return;
        };
        if ultimo_pedido.elapsed() > SIN_PEDIDOS {
            (*ocupadas, *lecturas, *ultimo, *hilo) = (0, 0, None, false);
            return;
        }
        *ocupadas += si;
        *lecturas += total;
        drop(guardia);
        std::thread::sleep(ENTRE_RAFAGAS);
    }
}
