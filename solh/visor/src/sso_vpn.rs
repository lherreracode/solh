//! `solh-visor --sso-vpn URL_FINAL NOMBRE_COOKIE URL_INICIO`: la ventana del inicio de sesión SAML de una VPN Cisco (`sso-v2-login`). El servidor deja la ficha en una
//! cookie (`acSamlv2Token`) al terminar; este modo la espera, la escribe en la salida estándar (una línea) y cierra. Sesión efímera (nada queda en disco).
//! Salida: 0 con la ficha, 1 si se cerró la ventana sin ella, 2 si los argumentos no sirven.
use crate::motor::{self, cs, Arranque};
use crate::vistas::{self, Rol};
use cef::*;
use std::cell::RefCell;
use std::ffi::OsString;
use std::path::PathBuf;

const APP_ID: &str = "ar.com.solh.VpnAcceso";

struct Espera {
    ctx: RequestContext,
    url_final: String,
    cookie: String,
}

thread_local! {
    static ESPERA: RefCell<Option<Espera>> = const { RefCell::new(None) };
    static LISTO: RefCell<bool> = const { RefCell::new(false) };
}

fn carpeta_temporal() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("solh-vpn-acceso-{}", std::process::id()))
}

/// Solo https y sin espacios: es lo que se navega aquí.
pub fn es_https(u: &str) -> bool {
    url::Url::parse(u).is_ok_and(|x| x.scheme() == "https" && x.host_str().is_some())
}

wrap_cookie_visitor! {
    struct Buscador {
        nombre: String,
    }

    impl CookieVisitor {
        fn visit(
            &self,
            cookie: Option<&Cookie>,
            _count: ::std::os::raw::c_int,
            _total: ::std::os::raw::c_int,
            _delete_cookie: Option<&mut ::std::os::raw::c_int>,
        ) -> ::std::os::raw::c_int {
            if let Some(c) = cookie {
                let valor = c.value.to_string();
                if c.name.to_string() == self.nombre && !valor.is_empty() && !LISTO.with(|l| l.replace(true)) {
                    println!("{valor}");
                    quit_message_loop();
                }
            }
            1
        }
    }
}

/// Se llama al terminar de cargar cada página: mira si ya está la cookie.
pub fn pagina_cargada() {
    ESPERA.with(|e| {
        let e = e.borrow();
        let Some(e) = e.as_ref() else { return };
        if let Some(cm) = e.ctx.cookie_manager(None) {
            let mut v = Buscador::new(e.cookie.clone());
            cm.visit_url_cookies(Some(&cs(&e.url_final)), 1, Some(&mut v));
        }
    });
}

wrap_browser_process_handler! {
    struct Principal {
        inicio: String,
        url_final: String,
        cookie: String,
    }

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            let (inicio, url_final, cookie) = (self.inicio.clone(), self.url_final.clone(), self.cookie.clone());
            let creado = vistas::contexto(None, move |mut ctx| {
                ESPERA.with(|e| *e.borrow_mut() = Some(Espera { ctx: ctx.clone(), url_final, cookie }));
                match vistas::nueva_vista(Rol::Sso, &inicio, Some(&mut ctx), 0xFFFF_FFFF, None) {
                    Some(vista) => vistas::ventana_propia(&vista, "Iniciar sesión en la VPN", 900, 700, APP_ID, true),
                    None => quit_message_loop(),
                }
            });
            if !creado {
                eprintln!("solh-visor: no se pudo crear la sesión efímera.");
                quit_message_loop();
            }
        }
    }
}

pub fn ejecutar(args: &[OsString]) -> i32 {
    let [url_final, cookie, inicio] = args else {
        eprintln!("Uso: solh-visor --sso-vpn URL_FINAL NOMBRE_COOKIE URL_INICIO");
        return 2;
    };
    let (url_final, cookie, inicio) = (
        url_final.to_string_lossy().into_owned(),
        cookie.to_string_lossy().into_owned(),
        inicio.to_string_lossy().into_owned(),
    );
    if !es_https(&url_final)
        || !es_https(&inicio)
        || cookie.is_empty()
        || cookie.len() > 100
        || cookie
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
    {
        eprintln!("solh-visor --sso-vpn: argumentos no válidos.");
        return 2;
    }
    let datos = carpeta_temporal();
    let r = motor::ejecutar(
        Principal::new(inicio, url_final, cookie),
        Arranque {
            datos: datos.clone(),
            cache_global: None,
            sin_ventana: false,
            fondo: 0xFFFF_FFFF,
        },
    );
    let _ = std::fs::remove_dir_all(&datos);
    if r != 0 {
        return r;
    }
    if LISTO.with(|l| *l.borrow()) {
        0
    } else {
        1
    }
}

