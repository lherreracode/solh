//! Captura de página completa por DevTools: una a la vez, con el aviso al shell y el archivo guardado en la carpeta de descargas.
//! Todo corre en el hilo de interfaz de CEF.
use super::descargas::{aviso, carpeta_descargas, ruta_libre};
use super::*;

thread_local! {
    /// Observadores de DevTools de las capturas de página completa: mientras el registro viva, el observador recibe las respuestas.
    pub(super) static CAPTURAS: RefCell<HashMap<i32, Registration>> = RefCell::new(HashMap::new());
    /// Capturas ya terminadas cuyo registro falta soltar. No se suelta dentro de la propia respuesta (destruiría al observador que está ejecutándose): se suelta en la
    /// captura siguiente.
    pub(super) static CAPTURAS_TERMINADAS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
    /// Cuándo empezó la captura en curso (una a la vez; pasado `EXPIRA_CAPTURA` se da por perdida y se admite otra).
    pub(super) static CAPTURA_EN_CURSO: Cell<Option<Instant>> = const { Cell::new(None) };
    /// La página de la captura en curso era más alta de lo que se puede capturar: el aviso al shell lo dice.
    pub(super) static CAPTURA_RECORTADA: Cell<bool> = const { Cell::new(false) };
    pub(super) static CAPTURA_ID: Cell<i32> = const { Cell::new(1) };
}

pub(super) const EXPIRA_CAPTURA: Duration = Duration::from_secs(60);

/// `AAAAMMDD-HHMMSS` en hora local.
pub(super) fn fecha_hora() -> String {
    // SAFETY: `time` acepta un puntero nulo y `localtime_r` solo escribe en el `tm` propio, que está inicializado en cero.
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            return t.to_string();
        }
        format!(
            "{:04}{:02}{:02}-{:02}{:02}{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }
}

/// Guarda el PNG en Descargas sin pisar nada (`create_new`) y con permisos 0600.
pub(super) fn guardar_captura(png: &[u8], direccion: &str) -> Result<PathBuf, String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let carpeta = carpeta_descargas().ok_or("No se encontró la carpeta personal")?;
    std::fs::create_dir_all(&carpeta).map_err(|e| format!("No se pudo crear Descargas: {e}"))?;
    let nombre = captura::nombre(direccion, &fecha_hora());
    let ruta =
        ruta_libre(&carpeta, &nombre, |_| false).ok_or("No se pudo elegir un nombre libre")?;
    let mut archivo = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&ruta)
        .map_err(|e| format!("No se pudo guardar la captura: {e}"))?;
    archivo
        .write_all(png)
        .map_err(|e| format!("No se pudo guardar la captura: {e}"))?;
    Ok(ruta)
}

/// Dice al shell cómo terminó la captura, con el mismo aviso que una descarga: así el Navegador la lista en su panel de Descargas y el Editor la notifica.
pub(super) fn avisar_captura(rol: &Rol, base: i32, resultado: &Result<PathBuf, String>) {
    let (evento_nombre, app) = match rol {
        Rol::Pestana(_) => ("navegador", None),
        Rol::App(d) if d.id == "editor-web" => ("tewha-descarga", Some(d.id)),
        _ => return,
    };
    // Lejos de los identificadores de CEF, para no pisar una descarga del panel.
    let id = 0x4000_0000u32.wrapping_add(base as u32);
    let mut datos = match resultado {
        Ok(ruta) => {
            let bytes = std::fs::metadata(ruta).map_or(0, |m| m.len());
            aviso(id, ruta.to_str(), "terminada", None, bytes, bytes)
        }
        Err(motivo) => aviso(
            id,
            Some("Captura de la página completa"),
            "fallida",
            Some(motivo.as_str()),
            0,
            0,
        ),
    };
    // Para que el shell la titule «Captura guardada» y avise si se recortó.
    datos["captura"] = json!(true);
    if resultado.is_ok() && CAPTURA_RECORTADA.with(Cell::get) {
        datos["recortada"] = json!(true);
    }
    if let Some(app) = app {
        datos["app"] = json!(app);
    }
    evento(evento_nombre, &datos, false);
}

pub(super) fn terminar_captura(rol: &Rol, base: i32, resultado: Result<PathBuf, String>) {
    if let Err(e) = &resultado {
        eprintln!("solh-visor: captura de página fallida: {e}");
    }
    CAPTURAS_TERMINADAS.with(|t| t.borrow_mut().push(base));
    CAPTURA_EN_CURSO.with(|c| c.set(None));
    avisar_captura(rol, base, &resultado);
}

pub(super) fn enviar_devtools(b: &Browser, mensaje: &str) -> bool {
    b.host()
        .is_some_and(|h| h.send_dev_tools_message(Some(mensaje.as_bytes())) != 0)
}

wrap_dev_tools_message_observer! {
    struct ObservadorCaptura {
        rol: Rol,
        base: i32,
        direccion: String,
    }

    impl DevToolsMessageObserver {
        // Dos respuestas: `base` (las medidas de la página) y `base + 1` (el PNG). Lo demás que pasa por DevTools no es de esta captura.
        fn on_dev_tools_message(&self, browser: Option<&mut Browser>, message: Option<&[u8]>) -> ::std::os::raw::c_int {
            let (Some(b), Some(m)) = (browser, message) else { return 0 };
            let Some(r) = captura::interpretar(m) else { return 0 };
            if r.id == self.base {
                let pedido = r.resultado.and_then(|v| captura::medidas(&v).ok_or_else(|| "No se pudo medir la página".to_owned()));
                match pedido {
                    Ok((ancho, alto, recortada)) => {
                        CAPTURA_RECORTADA.with(|c| c.set(recortada));
                        if !enviar_devtools(b, &captura::pedir_captura(self.base + 1, ancho, alto)) {
                            terminar_captura(&self.rol, self.base, Err("No se pudo pedir la captura".to_owned()));
                        }
                    }
                    Err(e) => terminar_captura(&self.rol, self.base, Err(e)),
                }
                return 1;
            }
            if r.id == self.base + 1 {
                let guardada = r
                    .resultado
                    .and_then(|v| captura::png(&v).ok_or_else(|| "La captura llegó dañada".to_owned()))
                    .and_then(|png| guardar_captura(&png, &self.direccion));
                terminar_captura(&self.rol, self.base, guardada);
                return 1;
            }
            0
        }
    }
}

/// Captura la página completa de la vista (no solo lo que se ve) y la guarda en Descargas como PNG. El aviso al shell llega cuando termina. Una captura a la vez.
pub fn capturar_pagina(rol: &Rol, b: &Browser) {
    if CAPTURA_EN_CURSO.with(|c| c.get().is_some_and(|t| t.elapsed() < EXPIRA_CAPTURA)) {
        return;
    }
    let Some(host) = b.host() else { return };
    for id in CAPTURAS_TERMINADAS.with(|t| std::mem::take(&mut *t.borrow_mut())) {
        CAPTURAS.with(|c| c.borrow_mut().remove(&id));
    }
    let base = CAPTURA_ID.with(|n| {
        let v = n.get();
        n.set(v.wrapping_add(2).max(1));
        v
    });
    let direccion = b
        .main_frame()
        .map(|f| CefString::from(&f.url()).to_string())
        .unwrap_or_default();
    let mut observador = ObservadorCaptura::new(rol.clone(), base, direccion);
    let Some(registro) = host.add_dev_tools_message_observer(Some(&mut observador)) else {
        avisar_captura(rol, base, &Err("No se pudo preparar la captura".to_owned()));
        return;
    };
    CAPTURAS.with(|c| c.borrow_mut().insert(base, registro));
    CAPTURA_EN_CURSO.with(|c| c.set(Some(Instant::now())));
    CAPTURA_RECORTADA.with(|c| c.set(false));
    if !enviar_devtools(b, &captura::pedir_medidas(base)) {
        terminar_captura(
            rol,
            base,
            Err("No se pudo pedir las medidas de la página".to_owned()),
        );
    }
}
