//! Estado del entorno inyectado.
//!
//! Producción construye un `Estado` una vez (`Estado::del_entorno`) y lo instala en el hilo.
//! Las pruebas (también las de los complementos que usan esta biblioteca) usan [`con_vars`] para aislar `HOME` o XDG sin tocar el entorno
//! del proceso: cada hilo de test tiene su propio estado y no necesita locks globales.
//!
//! Con la característica `aislar-pruebas` (la activa `solhd` solo para sus pruebas, en `[dev-dependencies]`), un hilo sin estado ve una carpeta
//! personal y una de ejecución temporales y ninguna sesión gráfica: ninguna prueba puede tocar la carpeta personal de quien las corre aunque se
//! olvide de aislarse. Sin la característica, el comportamiento es el de siempre.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;

/// Variables que se leen del proceso al construir el estado de producción.
const VARIABLES: [&str; 13] = [
    "HOME",
    "DOCKER_HOST",
    "XDG_CONFIG_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
    "XDG_RUNTIME_DIR",
    "XDG_DOWNLOAD_DIR",
    "DISPLAY",
    "WAYLAND_DISPLAY",
    "XAUTHORITY",
    "SOLH_BIN",
    "GIT_CONFIG_GLOBAL",
    "USER",
];

#[derive(Clone, Debug, Default)]
pub struct Estado {
    vars: HashMap<String, OsString>,
}

thread_local! {
    static ESTADO: RefCell<Option<Estado>> = const { RefCell::new(None) };
}

impl Estado {
    /// Captura el entorno del proceso. Se llama al arrancar y al entrar en cada hilo HTTP.
    pub fn del_entorno() -> Self {
        #[cfg_attr(not(feature = "aislar-pruebas"), allow(unused_mut))]
        let mut vars: HashMap<String, OsString> = VARIABLES
            .iter()
            .filter_map(|k| std::env::var_os(k).map(|v| ((*k).to_string(), v)))
            .collect();
        #[cfg(feature = "aislar-pruebas")]
        {
            for k in [
                "XDG_CONFIG_HOME",
                "XDG_DATA_HOME",
                "XDG_CACHE_HOME",
                "XDG_DOWNLOAD_DIR",
                "DISPLAY",
                "WAYLAND_DISPLAY",
                "XAUTHORITY",
                "GIT_CONFIG_GLOBAL",
            ] {
                vars.remove(k);
            }
            vars.insert("HOME".into(), carpeta_de_pruebas("casa"));
            vars.insert("XDG_RUNTIME_DIR".into(), carpeta_de_pruebas("ejecucion"));
        }
        Self { vars }
    }

    /// Instala el estado en el hilo actual para el resto de su vida.
    pub fn instalar(self) {
        ESTADO.with(|e| *e.borrow_mut() = Some(self));
    }

    /// El estado del hilo actual: el instalado o, si no hay, el del proceso.
    pub fn actual() -> Self {
        ESTADO
            .with(|e| e.borrow().clone())
            .unwrap_or_else(Estado::del_entorno)
    }

    /// Ejecuta `f` con este estado y restaura el anterior al terminar.
    pub fn con<T>(self, f: impl FnOnce() -> T) -> T {
        ESTADO.with(|e| {
            let anterior = e.borrow_mut().replace(self);
            let resultado = f();
            *e.borrow_mut() = anterior;
            resultado
        })
    }
}

/// Carpeta temporal de este proceso de pruebas (`casa`, `ejecucion`…), creada si hace falta.
#[cfg(feature = "aislar-pruebas")]
fn carpeta_de_pruebas(nombre: &str) -> OsString {
    let d = std::env::temp_dir()
        .join(format!("solh-pruebas-{}", std::process::id()))
        .join(nombre);
    let _ = std::fs::create_dir_all(&d);
    d.into_os_string()
}

/// Lanza un hilo con el mismo entorno que el hilo que lo pide. Un hilo nuevo no hereda el estado inyectado: sin esto, en las pruebas
/// (que aíslan `HOME` y XDG con [`con_vars`]) un trabajo en segundo plano escribiría en la carpeta personal de verdad.
pub fn hilo<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> std::thread::JoinHandle<T> {
    let estado = Estado::actual();
    std::thread::spawn(move || estado.con(f))
}

/// Devuelve una variable del estado inyectado y, si no está, del proceso. Con `aislar-pruebas`, un hilo sin estado usa el de
/// [`Estado::del_entorno`] (carpetas temporales), nunca el `HOME` real.
pub fn var_os(clave: &str) -> Option<OsString> {
    #[cfg(feature = "aislar-pruebas")]
    if ESTADO.with(|e| e.borrow().is_none()) {
        return Estado::del_entorno().vars.get(clave).cloned().or_else(|| {
            if VARIABLES.contains(&clave) {
                None
            } else {
                std::env::var_os(clave)
            }
        });
    }
    match ESTADO.with(|e| e.borrow().as_ref().and_then(|s| s.vars.get(clave).cloned())) {
        Some(v) => Some(v),
        None => std::env::var_os(clave),
    }
}

pub fn var(clave: &str) -> Option<String> {
    var_os(clave).and_then(|v| v.into_string().ok())
}

pub fn casa() -> Option<PathBuf> {
    var_os("HOME").map(PathBuf::from)
}

pub fn casa_texto() -> Option<String> {
    casa()?.into_os_string().into_string().ok()
}

/// Ámbito de prueba: sustituye variables concretas sin modificar el entorno del proceso. Parte del estado del hilo, así un ámbito dentro de
/// otro conserva lo de afuera.
pub fn con_vars<K, V, T>(pares: impl IntoIterator<Item = (K, V)>, f: impl FnOnce() -> T) -> T
where
    K: Into<String>,
    V: Into<OsString>,
{
    let mut estado = Estado::actual();
    for (k, v) in pares {
        estado.vars.insert(k.into(), v.into());
    }
    estado.con(f)
}

/// Ámbito de prueba con una carpeta personal aislada (equivale a cambiar `HOME`).
pub fn con_casa<T>(casa: &std::path::Path, f: impl FnOnce() -> T) -> T {
    con_vars([("HOME", casa.as_os_str().to_os_string())], f)
}

/// Como [`con_casa`], pero sin `XDG_CONFIG_HOME`: así `~/.config` manda en la prueba.
pub fn con_casa_sin_config<T>(casa: &std::path::Path, f: impl FnOnce() -> T) -> T {
    let mut estado = Estado::actual();
    estado
        .vars
        .insert("HOME".into(), casa.as_os_str().to_os_string());
    estado.vars.remove("XDG_CONFIG_HOME");
    estado.con(f)
}

