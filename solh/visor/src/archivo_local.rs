//! Abre archivos HTML, XHTML y PDF locales en una ventana de CEF con sesión efímera (`vistas::contexto(None, …)`: caché en memoria, nada queda en disco).
//!
//! El perfil raíz de CEF es una carpeta temporal propia (`$XDG_RUNTIME_DIR/solh-archivo-local-<pid>`), que se borra al salir: así este proceso no choca con el
//! escritorio (que bloquea su propia carpeta de datos) y puede convivir con él. CEF no deja que un archivo `file://` lea otros archivos locales
//! (`file_access_from_file_urls` y `universal_access_from_file_urls` quedan desactivados, como en el visor de WebKit).
use crate::motor::{self, Arranque};
use crate::vistas::{self, Rol};
use cef::*;
use std::ffi::OsString;
use std::path::PathBuf;

/// Identificador de la ventana (era el `application_id` de GTK).
const APP_ID: &str = "ar.com.solh.ArchivoLocal";

/// `file://` absoluta del archivo, o `None` si no es un archivo regular.
fn url_del_archivo(ruta: &OsString) -> Option<String> {
    let absoluta = std::fs::canonicalize(ruta).ok().filter(|p| p.is_file())?;
    url::Url::from_file_path(absoluta)
        .ok()
        .map(|u| u.to_string())
}

/// Carpeta temporal de CEF para esta ejecución.
fn carpeta_temporal() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("solh-archivo-local-{}", std::process::id()))
}

wrap_browser_process_handler! {
    struct Principal {
        url: String,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            let url = self.url.clone();
            let creado = vistas::contexto(None, move |mut ctx| match vistas::nueva_vista(Rol::Archivo, &url, Some(&mut ctx), 0xFFFF_FFFF, None) {
                Some(vista) => vistas::ventana_propia(&vista, "Archivo local", 1000, 700, APP_ID, true),
                None => quit_message_loop(),
            });
            if !creado {
                eprintln!("solh-visor: no se pudo crear la sesión efímera.");
                quit_message_loop();
            }
        }
    }
}

pub fn ejecutar(args: &[OsString]) -> i32 {
    let [ruta] = args else {
        eprintln!("Uso: solh-visor --archivo-local ARCHIVO");
        return 2;
    };
    let Some(url) = url_del_archivo(ruta) else {
        eprintln!("No se pudo abrir el archivo: {}", ruta.to_string_lossy());
        return 2;
    };
    let datos = carpeta_temporal();
    let r = motor::ejecutar(
        Principal::new(url),
        Arranque {
            datos: datos.clone(),
            cache_global: None,
            sin_ventana: false,
            fondo: 0xFFFF_FFFF,
        },
    );
    let _ = std::fs::remove_dir_all(&datos);
    r
}

