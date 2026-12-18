//! Espacio libre del destino antes de escribir: avisa con un mensaje claro en vez de fallar a mitad de la escritura. El error con su mensaje lo arma
//! cada programa (`solh_complemento::espacio::comprobar_espacio`, `solhd`), porque cada uno tiene su propio tipo de error.
use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub fn espacio_libre(ruta: &Path) -> Option<u64> {
    let c = CString::new(ruta.as_os_str().as_bytes()).ok()?;
    // SAFETY: `statvfs` es una estructura de enteros: todo en cero es un valor válido.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` termina en NUL y `s` es nuestra; ambas viven durante la llamada.
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    Some(s.f_bavail.saturating_mul(s.f_frsize))
}

/// Dice cuánto falta para escribir `necesario` bytes más un margen para metadatos y archivos temporales.
pub fn falta_espacio(libre: u64, necesario: u64) -> Option<u64> {
    const MARGEN: u64 = 64 * 1024;
    let precisado = necesario.saturating_add(MARGEN.max(necesario / 100));
    (libre < precisado).then(|| precisado - libre)
}

