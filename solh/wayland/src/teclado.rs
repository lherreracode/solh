//! Teclado de Wayland: traduce los códigos de tecla (evdev) a símbolos y texto con `libxkbcommon`, que se carga al ejecutar (`xkbcommon-dl`).
//! El compositor manda su mapa de teclas por un descriptor (`wl_keyboard.keymap`) y los modificadores aparte (`modifiers`); aquí se guardan y se consultan.
use crate::R;
use std::ffi::CString;
use std::os::fd::{AsRawFd, OwnedFd};
use xkbcommon_dl::xkb_context_flags::XKB_CONTEXT_NO_FLAGS;
use xkbcommon_dl::xkb_keymap_compile_flags::XKB_KEYMAP_COMPILE_NO_FLAGS;
use xkbcommon_dl::xkb_keymap_format::XKB_KEYMAP_FORMAT_TEXT_V1;
use xkbcommon_dl::{xkb_context, xkb_keymap, xkb_state, xkbcommon_handle};

/// Un mapa de teclado cargado y su estado (modificadores).
pub struct Teclado {
    contexto: *mut xkb_context,
    mapa: *mut xkb_keymap,
    estado: *mut xkb_state,
}

// SAFETY: el `Teclado` tiene una referencia propia a cada objeto, que nadie más usa y que suelta `Drop`. Se puede mover de hilo; no es `Sync`,
// así que nunca se usa desde dos hilos a la vez.
unsafe impl Send for Teclado {}

/// Los códigos de evdev se desplazan 8 para llegar a los de xkb.
const DESPLAZAMIENTO: u32 = 8;

impl Teclado {
    fn contexto() -> R<*mut xkb_context> {
        let x = xkbcommon_handle();
        // SAFETY: `xkb_context_new` solo recibe banderas; el resultado se comprueba antes de usarlo.
        let c = unsafe { (x.xkb_context_new)(XKB_CONTEXT_NO_FLAGS) };
        if c.is_null() {
            Err("No se pudo iniciar libxkbcommon.".into())
        } else {
            Ok(c)
        }
    }

    /// Carga el mapa que manda el compositor: `fd` y `tamano` de `wl_keyboard.keymap` (formato `xkb_v1`).
    pub fn desde_fd(fd: OwnedFd, tamano: usize) -> R<Teclado> {
        // SAFETY: `fd` es el mapa que manda el compositor, de `tamano` bytes (`wl_keyboard.keymap`); se mapea solo para leer, se copia y se desmapea
        // enseguida, así que nada queda apuntando al mapeo. Si el compositor mintiera el tamaño, leer más allá del archivo daría SIGBUS: se confía en él.
        let texto = unsafe {
            let p = libc::mmap(
                std::ptr::null_mut(),
                tamano,
                libc::PROT_READ,
                libc::MAP_PRIVATE,
                fd.as_raw_fd(),
                0,
            );
            if p == libc::MAP_FAILED {
                return Err(format!(
                    "mmap del mapa de teclado: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let datos = std::slice::from_raw_parts(p as *const u8, tamano).to_vec();
            libc::munmap(p, tamano);
            datos
        };
        // El texto termina en NUL (va incluido en el tamaño).
        let fin = texto.iter().position(|b| *b == 0).unwrap_or(texto.len());
        let cadena = CString::new(&texto[..fin])
            .map_err(|_| "Mapa de teclado con un NUL dentro.".to_string())?;
        let x = xkbcommon_handle();
        let contexto = Self::contexto()?;
        // SAFETY: `contexto` es válido y `cadena` termina en NUL y vive durante la llamada.
        let mapa = unsafe {
            (x.xkb_keymap_new_from_string)(
                contexto,
                cadena.as_ptr(),
                XKB_KEYMAP_FORMAT_TEXT_V1,
                XKB_KEYMAP_COMPILE_NO_FLAGS,
            )
        };
        Self::armar(
            contexto,
            mapa,
            "El mapa de teclado del compositor no es válido.",
        )
    }

    /// Un mapa por nombres (`layout`, `variante`), por si el compositor no manda el suyo. También lo usan las pruebas.
    pub fn desde_nombres(layout: &str, variante: Option<&str>) -> R<Teclado> {
        use xkbcommon_dl::xkb_rule_names;
        let x = xkbcommon_handle();
        let layout = CString::new(layout).map_err(|_| "Distribución no válida.".to_string())?;
        let variante = variante
            .map(CString::new)
            .transpose()
            .map_err(|_| "Variante no válida.".to_string())?;
        // Después de validar los nombres: un error ahí ya no deja el contexto sin soltar.
        let contexto = Self::contexto()?;
        let nombres = xkb_rule_names {
            rules: std::ptr::null(),
            model: std::ptr::null(),
            layout: layout.as_ptr(),
            variant: variante.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            options: std::ptr::null(),
        };
        // SAFETY: `contexto` es válido; `nombres` y las cadenas a las que apunta (`layout`, `variante`) viven durante la llamada.
        let mapa = unsafe {
            (x.xkb_keymap_new_from_names)(contexto, &nombres, XKB_KEYMAP_COMPILE_NO_FLAGS)
        };
        Self::armar(contexto, mapa, "No existe esa distribución de teclado.")
    }

    /// Arma el teclado con el `mapa` recién creado en `contexto`. Si el mapa es nulo (`error`) o no se pudo crear el estado (sin memoria), suelta lo
    /// creado: un `Teclado` siempre tiene sus tres punteros válidos.
    fn armar(contexto: *mut xkb_context, mapa: *mut xkb_keymap, error: &str) -> R<Teclado> {
        let x = xkbcommon_handle();
        if mapa.is_null() {
            // SAFETY: `contexto` es válido; se suelta la referencia propia una sola vez y no se vuelve a usar.
            unsafe { (x.xkb_context_unref)(contexto) };
            return Err(error.into());
        }
        // SAFETY: `mapa` es válido (no nulo, recién creado).
        let estado = unsafe { (x.xkb_state_new)(mapa) };
        if estado.is_null() {
            // SAFETY: `mapa` y `contexto` son válidos; se suelta la referencia propia de cada uno una sola vez y no se vuelven a usar.
            unsafe {
                (x.xkb_keymap_unref)(mapa);
                (x.xkb_context_unref)(contexto);
            }
            return Err("No se pudo crear el estado del teclado.".into());
        }
        Ok(Teclado {
            contexto,
            mapa,
            estado,
        })
    }

    /// `wl_keyboard.modifiers`: los modificadores apretados, enclavados y el grupo.
    pub fn modificadores(&mut self, apretados: u32, latentes: u32, enclavados: u32, grupo: u32) {
        // SAFETY: `self.estado` es válido mientras viva `self` (ver `armar`).
        unsafe {
            (xkbcommon_handle().xkb_state_update_mask)(
                self.estado,
                apretados,
                latentes,
                enclavados,
                0,
                0,
                grupo,
            )
        };
    }

    /// El símbolo de una tecla (código de evdev) con los modificadores actuales; 0 si no tiene.
    pub fn simbolo(&self, tecla: u32) -> u32 {
        // SAFETY: `self.estado` es válido mientras viva `self` (ver `armar`); cualquier código de tecla es aceptable.
        unsafe {
            (xkbcommon_handle().xkb_state_key_get_one_sym)(self.estado, tecla + DESPLAZAMIENTO)
        }
    }

    /// El carácter imprimible de un símbolo, si lo tiene.
    pub fn a_caracter(simbolo: u32) -> Option<char> {
        // SAFETY: `xkb_keysym_to_utf32` solo recibe un número; con un símbolo desconocido devuelve 0.
        let u = unsafe { (xkbcommon_handle().xkb_keysym_to_utf32)(simbolo) };
        char::from_u32(u).filter(|c| u != 0 && !c.is_control())
    }

    /// ¿La tecla se repite al mantenerla apretada?
    pub fn repite(&self, tecla: u32) -> bool {
        // SAFETY: `self.mapa` es válido mientras viva `self` (ver `armar`); cualquier código de tecla es aceptable.
        unsafe {
            (xkbcommon_handle().xkb_keymap_key_repeats)(self.mapa, tecla + DESPLAZAMIENTO) != 0
        }
    }
}

impl Drop for Teclado {
    fn drop(&mut self) {
        let x = xkbcommon_handle();
        // SAFETY: los tres son válidos (ver `armar`) y `Drop` corre una sola vez: se suelta la referencia propia de cada uno.
        unsafe {
            (x.xkb_state_unref)(self.estado);
            (x.xkb_keymap_unref)(self.mapa);
            (x.xkb_context_unref)(self.contexto);
        }
    }
}

