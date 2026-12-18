//! Buffers de memoria compartida (`wl_shm`) para dibujar en superficies: lo que usan el bloqueo, el splash y la selección de región.
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{Dispatch, QueueHandle};

use crate::R;

/// Un archivo en memoria (`memfd`) de `largo` bytes, mapeado para escribir. Se desmapea al soltarlo.
pub struct Memoria {
    fd: std::os::fd::OwnedFd,
    ptr: *mut u8,
    pub largo: usize,
}

// SAFETY: el mapeo es de esta estructura y de nadie más en este proceso: puede cambiar de hilo (la conexión que lo guarda se usa de a un hilo por
// vez). No es `Sync`.
unsafe impl Send for Memoria {}

impl Memoria {
    pub fn nueva(largo: usize) -> R<Memoria> {
        use std::os::fd::FromRawFd;
        // SAFETY: el nombre es un C string literal; el descriptor de `memfd_create` se comprueba y pasa a ser de `OwnedFd` (nadie más lo cierra);
        // `mmap` se comprueba antes de guardar el puntero, que queda válido para `largo` bytes hasta el `munmap` de `Drop`.
        unsafe {
            let fd = libc::memfd_create(c"solh-shm".as_ptr(), libc::MFD_CLOEXEC);
            if fd < 0 {
                return Err(format!("memfd_create: {}", std::io::Error::last_os_error()));
            }
            let fd = std::os::fd::OwnedFd::from_raw_fd(fd);
            if libc::ftruncate(std::os::fd::AsRawFd::as_raw_fd(&fd), largo as i64) != 0 {
                return Err(format!("ftruncate: {}", std::io::Error::last_os_error()));
            }
            let p = libc::mmap(
                std::ptr::null_mut(),
                largo,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                std::os::fd::AsRawFd::as_raw_fd(&fd),
                0,
            );
            if p == libc::MAP_FAILED {
                return Err(format!("mmap: {}", std::io::Error::last_os_error()));
            }
            Ok(Memoria {
                fd,
                ptr: p as *mut u8,
                largo,
            })
        }
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: `ptr` apunta a `largo` bytes mapeados para leer y escribir mientras viva `self`, y `&mut self` impide otro préstamo a la vez.
        // El compositor lee la misma memoria desde otro proceso: solo se escribe un buffer que él no está usando (recién creado, o liberado con
        // `wl_buffer.release`, ver `Lienzo`).
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.largo) }
    }

    pub fn leer(&self) -> &[u8] {
        // SAFETY: `ptr` apunta a `largo` bytes mapeados mientras viva `self`; con `&self` no puede haber un préstamo mutable a la vez.
        unsafe { std::slice::from_raw_parts(self.ptr, self.largo) }
    }

    pub fn fd(&self) -> std::os::fd::BorrowedFd<'_> {
        std::os::fd::AsFd::as_fd(&self.fd)
    }
}

impl Drop for Memoria {
    fn drop(&mut self) {
        // SAFETY: `ptr` y `largo` son los del `mmap` de `nueva`; `Drop` corre una vez y ningún préstamo de `bytes`/`leer` puede seguir vivo.
        unsafe { libc::munmap(self.ptr as *mut _, self.largo) };
    }
}

/// Un `wl_buffer` XRGB8888/ARGB8888 de `ancho`×`alto` con su memoria.
pub struct Cuadro {
    pub buffer: WlBuffer,
    pub memoria: Memoria,
    pub ancho: u32,
    pub alto: u32,
    pub paso: u32,
}

impl Cuadro {
    pub fn nuevo<D>(
        shm: &WlShm,
        qh: &QueueHandle<D>,
        ancho: u32,
        alto: u32,
        formato: Format,
    ) -> R<Cuadro>
    where
        D: Dispatch<WlShmPool, ()> + Dispatch<WlBuffer, ()> + 'static,
    {
        Self::con_paso(shm, qh, ancho, alto, ancho * 4, formato)
    }

    pub fn con_paso<D>(
        shm: &WlShm,
        qh: &QueueHandle<D>,
        ancho: u32,
        alto: u32,
        paso: u32,
        formato: Format,
    ) -> R<Cuadro>
    where
        D: Dispatch<WlShmPool, ()> + Dispatch<WlBuffer, ()> + 'static,
    {
        if ancho == 0 || alto == 0 || paso < ancho * 4 {
            return Err(format!(
                "Tamaño de buffer no válido: {ancho}×{alto}, paso {paso}"
            ));
        }
        let largo = paso as usize * alto as usize;
        let memoria = Memoria::nueva(largo)?;
        let pool = shm.create_pool(memoria.fd(), largo as i32, qh, ());
        let buffer = pool.create_buffer(0, ancho as i32, alto as i32, paso as i32, formato, qh, ());
        pool.destroy();
        Ok(Cuadro {
            buffer,
            memoria,
            ancho,
            alto,
            paso,
        })
    }

    /// Rellena todo el cuadro con un color 0xAARRGGBB.
    pub fn pintar(&mut self, argb: u32) {
        for px in self.memoria.bytes().as_chunks_mut::<4>().0 {
            px.copy_from_slice(&argb.to_le_bytes());
        }
    }
}

// ------------------------------------------------------------------ lienzo: cuadros reutilizables y daño mínimo

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use wayland_client::protocol::wl_buffer;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::Connection;

/// Un rectángulo (x, y, ancho, alto) en píxeles.
pub type Zona = (usize, usize, usize, usize);

/// Avisa cuándo el compositor terminó de usar un buffer (`wl_buffer.release`): recién ahí se lo puede volver a escribir.
impl Dispatch<WlBuffer, Arc<AtomicBool>> for crate::Estado {
    fn event(
        _: &mut Self,
        _: &WlBuffer,
        ev: wl_buffer::Event,
        libre: &Arc<AtomicBool>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = ev {
            libre.store(true, Ordering::Release);
        }
    }
}

/// Copia las `zonas` de `desde` a `hacia` (dos cuadros BGRX de `ancho` píxeles por fila). Lo que no está en ninguna zona no se toca.
pub fn copiar_zonas(hacia: &mut [u8], desde: &[u8], ancho: usize, zonas: &[Zona]) {
    for &(x, y, w, h) in zonas {
        for fila in y..y + h {
            let o = (fila * ancho + x) * 4;
            hacia[o..o + w * 4].copy_from_slice(&desde[o..o + w * 4]);
        }
    }
}

/// Recorta una zona al tamaño del cuadro (una zona que se sale se acota en vez de fallar).
pub fn acotar(z: Zona, ancho: usize, alto: usize) -> Option<Zona> {
    let (x, y) = (z.0.min(ancho), z.1.min(alto));
    let (w, h) = (z.2.min(ancho - x), z.3.min(alto - y));
    (w > 0 && h > 0).then_some((x, y, w, h))
}

struct Hoja {
    cuadro: Cuadro,
    libre: Arc<AtomicBool>,
    /// `None` = hay que copiarle el cuadro entero; si no, las zonas que cambiaron desde que se escribió por última vez.
    pendiente: Option<Vec<Zona>>,
}

/// Lo que se ve en una superficie, con hasta tres buffers que se reutilizan. Un cambio chico (un cursor que parpadea, la barra del splash) copia solo esa zona al buffer
/// libre y le dice al compositor que solo cambió eso: con dibujo por software (labwc con pixman, QEMU sin GPU) es la diferencia entre mover unos KB y varios MB por cuadro.
pub struct Lienzo {
    pub ancho: usize,
    pub alto: usize,
    /// El cuadro vigente, en memoria del proceso.
    actual: Vec<u8>,
    hojas: Vec<Hoja>,
    /// Lo que cambió desde la última vez que se presentó (`None` = todo).
    dano: Option<Vec<Zona>>,
}

const MAX_HOJAS: usize = 3;

impl Lienzo {
    pub fn nuevo(ancho: usize, alto: usize) -> Lienzo {
        Lienzo {
            ancho,
            alto,
            actual: vec![0; ancho * alto * 4],
            hojas: Vec::new(),
            dano: None,
        }
    }

    /// Reemplaza el cuadro entero.
    pub fn todo(&mut self, bgrx: &[u8]) {
        let largo = self.actual.len();
        self.actual.copy_from_slice(&bgrx[..largo]);
        for h in &mut self.hojas {
            h.pendiente = None;
        }
        self.dano = None;
    }

    /// Cambia una zona: `datos` son `w * h * 4` bytes BGRX de esa zona.
    pub fn zona(&mut self, z: Zona, datos: &[u8]) {
        let Some((x, y, w, h)) = acotar(z, self.ancho, self.alto) else {
            return;
        };
        for fila in 0..h {
            let o = ((y + fila) * self.ancho + x) * 4;
            self.actual[o..o + w * 4]
                .copy_from_slice(&datos[fila * z.2 * 4..fila * z.2 * 4 + w * 4]);
        }
        for hoja in &mut self.hojas {
            if let Some(p) = hoja.pendiente.as_mut() {
                p.push((x, y, w, h));
            }
        }
        if let Some(d) = self.dano.as_mut() {
            d.push((x, y, w, h));
        }
    }

    /// El cuadro vigente (para componer encima sin guardar otra copia).
    pub fn actual(&self) -> &[u8] {
        &self.actual
    }

    /// Muestra el cuadro vigente en `sup`: lo copia (todo o solo lo que cambió) a un buffer que el compositor no esté usando y avisa el daño. Devuelve `false` si no había
    /// nada nuevo o si los buffers están todos ocupados (el cambio sale en la próxima llamada).
    pub fn presentar<D>(&mut self, shm: &WlShm, qh: &QueueHandle<D>, sup: &WlSurface) -> R<bool>
    where
        D: Dispatch<WlShmPool, ()> + Dispatch<WlBuffer, Arc<AtomicBool>> + 'static,
    {
        if self.dano.as_ref().is_some_and(|d| d.is_empty()) {
            return Ok(false);
        }
        let i = match self
            .hojas
            .iter()
            .position(|h| h.libre.load(Ordering::Acquire))
        {
            Some(i) => i,
            None if self.hojas.len() < MAX_HOJAS => {
                let libre = Arc::new(AtomicBool::new(true));
                let paso = (self.ancho * 4) as u32;
                let largo = paso as usize * self.alto;
                let memoria = Memoria::nueva(largo)?;
                let pool = shm.create_pool(memoria.fd(), largo as i32, qh, ());
                let buffer = pool.create_buffer(
                    0,
                    self.ancho as i32,
                    self.alto as i32,
                    paso as i32,
                    Format::Xrgb8888,
                    qh,
                    libre.clone(),
                );
                pool.destroy();
                self.hojas.push(Hoja {
                    cuadro: Cuadro {
                        buffer,
                        memoria,
                        ancho: self.ancho as u32,
                        alto: self.alto as u32,
                        paso,
                    },
                    libre,
                    pendiente: None,
                });
                self.hojas.len() - 1
            }
            None => return Ok(false),
        };
        let hoja = &mut self.hojas[i];
        match hoja.pendiente.take() {
            None => hoja.cuadro.memoria.bytes().copy_from_slice(&self.actual),
            Some(zonas) => copiar_zonas(
                hoja.cuadro.memoria.bytes(),
                &self.actual,
                self.ancho,
                &zonas,
            ),
        }
        hoja.pendiente = Some(Vec::new());
        hoja.libre.store(false, Ordering::Release);
        sup.attach(Some(&hoja.cuadro.buffer), 0, 0);
        match self.dano.take() {
            None => sup.damage_buffer(0, 0, self.ancho as i32, self.alto as i32),
            Some(zonas) => {
                for (x, y, w, h) in zonas {
                    sup.damage_buffer(x as i32, y as i32, w as i32, h as i32)
                }
            }
        }
        self.dano = Some(Vec::new());
        sup.commit();
        Ok(true)
    }

    /// Libera los buffers (al quitar la superficie).
    pub fn destruir(self) {
        for h in self.hojas {
            h.cuadro.buffer.destroy();
        }
    }
}

