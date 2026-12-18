//! Código compartido de SOLH. Cada crate de SOLH tiene su propio `Cargo.toml` (no hay workspace); este lo usan los demás por ruta (`path = "../comun"`).
pub mod captura;
pub mod clave;
pub mod drivers;
pub mod empaquetado;
pub mod impresoras;
pub mod motor_web;
pub mod navegador;
pub mod pantalla;
pub mod procesos;
pub mod sesion;
pub mod url_externa;
pub mod usuario;
