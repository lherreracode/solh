//! Piezas mínimas que comparten `solh/solhd`, `solh/comun` y los complementos de SOLH (`solh-complemento` y los servicios de la Tienda).
//!
//! Antes estaban copiadas en cada proyecto y un arreglo había que repetirlo a mano (PLAN-MEJORAS, C5). Solo depende de `libc` (el cifrado de `seguridad` va
//! aparte, con la característica `secretos`): sin `serde` y sin `catch_unwind`, porque la usan programas con `panic=abort` (los complementos) y con `panic=unwind` (`solhd`).
pub mod entorno;
pub mod espacio;
pub mod ordenes;
pub mod procesos;
pub mod rutas;
/// Secretos cifrados en disco: solo con la característica `secretos`, que es la única que trae cifrado (ChaCha20-Poly1305) y azar.
#[cfg(feature = "secretos")]
pub mod seguridad;

use std::sync::{Mutex, MutexGuard};

/// Bloquea un `Mutex` aunque otro hilo haya fallado con él tomado.
pub fn bloquear<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
