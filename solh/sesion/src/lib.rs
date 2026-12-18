//! Biblioteca de `solh-sesion` y `solh-admin`: los dos binarios comparten estos módulos y cada uno expone solo sus subcomandos.
//!
//! - `solh-sesion` (src/main.rs, en /usr/local/bin): lo que corre en la sesión del usuario (Wayland, kiosco, acceso, bloqueo, splash…).
//! - `solh-admin` (src/admin.rs, en /usr/local/sbin): lo que corre como root (Tienda, drivers, impresoras, instalador, initramfs y la
//!   partición EFI). Es el único binario de SOLH que aparece en sudoers.
pub mod acceso;
pub mod app;
pub mod bloquear;
pub mod carpeta_otro;
pub mod drivers;
pub mod enlace;
pub mod esp;
pub mod gpu;
pub mod grub;
pub mod hardware;
pub mod impresoras;
pub mod initramfs;
pub mod instalar;
pub mod kiosk;
pub mod lan_mouse;
pub mod navegador;
pub mod pantalla;
pub mod precarga;
pub mod puertos;
pub mod splash;
pub mod ssh;
pub mod tienda;
pub mod util;
pub mod vigia;
pub mod volumen;
pub mod wsession;
