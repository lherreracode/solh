//! Lista de direcciones en una capa superpuesta: no mueve ni redimensiona la página CEF.
//! Es una vista web propia y mínima (una página `data:` sin red ni puente): así las esquinas de abajo pueden ser redondeadas, cosa que
//! los controles nativos de CEF Views no permiten. El clic en una fila sale como una navegación a una dirección que `pulsada` intercepta y cancela.
use super::{emitir, orden::Sugerencias};
use crate::vistas::{self, Rol};
use cef::*;
use serde_json::json;
use std::cell::{Cell, RefCell};

/// Dirección a la que navega la página al pulsar una fila: `https://sugerencia.invalid/<indice>/<version>`. Nunca se carga: `pulsada` la cancela.
const ANFITRION: &str = "sugerencia.invalid";

const PAGINA: &str = r#"<!doctype html><meta charset="utf-8"><style>
html,body{margin:0;height:100%;background:transparent;overflow:hidden;font:13px sans-serif}
#l{box-sizing:border-box;height:100%;padding:6px;display:flex;flex-direction:column;gap:2px;
 background:var(--f);color:var(--t);border-radius:0 0 12px 12px}
.o{flex:1;min-height:0;display:flex;align-items:center;padding:0 8px;border-radius:6px;cursor:default;
 white-space:nowrap;overflow:hidden;text-overflow:ellipsis;user-select:none}
.o:hover,.o.s{background:var(--h)}
</style><div id="l"></div><script>
window.__v = 0;
window.__p = d => {
  const r = document.documentElement.style;
  r.setProperty('--f', d.fondo); r.setProperty('--t', d.texto); r.setProperty('--h', d.resalte);
  window.__v = d.version;
  document.getElementById('l').replaceChildren(...d.entradas.map((u, i) => {
    const f = document.createElement('div');
    f.className = i === d.seleccion ? 'o s' : 'o';
    f.textContent = u;
    f.title = u;
    f.onclick = () => { location.href = 'https://sugerencia.invalid/' + i + '/' + window.__v; };
    return f;
  }));
};
</script>"#;

struct Capa {
    ctl: OverlayController,
    vista: BrowserView,
}

thread_local! {
    static CAPA: RefCell<Option<Capa>> = const { RefCell::new(None) };
    /// La pestaña a la que pertenece la lista que se ve.
    static PESTANA: RefCell<String> = const { RefCell::new(String::new()) };
    /// Mientras la página no termina de cargar, lo último que hay que pintar.
    static PENDIENTE: RefCell<Option<String>> = const { RefCell::new(None) };
    static CARGADA: Cell<bool> = const { Cell::new(false) };
}

fn codificar(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len() * 2);
    for b in texto.bytes() {
        if b.is_ascii_alphanumeric() {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

fn css(argb: u32) -> String {
    format!(
        "rgb({} {} {})",
        (argb >> 16) & 255,
        (argb >> 8) & 255,
        argb & 255
    )
}

fn pintar(js: String) {
    CAPA.with(|c| {
        if let Some(b) = c.borrow().as_ref().and_then(|c| c.vista.browser()) {
            if CARGADA.with(Cell::get) {
                crate::motor::ejecutar_js(&b, &js);
                return;
            }
        }
        PENDIENTE.with(|p| *p.borrow_mut() = Some(js));
    });
}

/// La página terminó de cargar (marco principal): se pinta lo que esperaba.
pub(crate) fn cargada() {
    CARGADA.with(|c| c.set(true));
    if let Some(js) = PENDIENTE.with(|p| p.borrow_mut().take()) {
        pintar(js);
    }
}

/// Oculta la lista sin destruirla (la vista web queda lista para la próxima).
pub(super) fn ocultar() {
    PENDIENTE.with(|p| *p.borrow_mut() = None);
    CAPA.with(|c| {
        if let Some(capa) = c.borrow().as_ref() {
            if capa.ctl.is_visible() != 0 {
                capa.ctl.set_visible(0);
                pintar(
                    "window.__p({entradas:[],seleccion:-1,version:0,fondo:'',texto:'',resalte:''})"
                        .into(),
                );
            }
        }
    });
}

/// Quita la capa de la ventana y suelta la vista (al cerrar el escritorio).
pub(crate) fn soltar() {
    if let Some(capa) = CAPA.with(|c| c.borrow_mut().take()) {
        capa.ctl.destroy();
    }
}

/// ¿Ya terminó de cerrarse el navegador de la lista? (Pide el cierre si no.)
pub(crate) fn cerrada() -> bool {
    CAPA.with(|c| vistas::cerrado(c.borrow().as_ref().map(|c| &c.vista)))
}

/// Dirección a la que navega la página de la lista al pulsar una fila, si `destino` lo es: emite el aviso al shell. Devuelve si lo era.
pub(crate) fn pulsada(destino: &str) -> bool {
    let Ok(url) = url::Url::parse(destino) else {
        return false;
    };
    if url.scheme() != "https" || url.host_str() != Some(ANFITRION) {
        return false;
    }
    let mut partes = url.path().trim_start_matches('/').split('/');
    let indice = partes.next().and_then(|n| n.parse::<u32>().ok());
    let version = partes.next().and_then(|n| n.parse::<u32>().ok());
    if let (Some(indice), Some(version)) = (indice, version) {
        let pestana = PESTANA.with(|p| p.borrow().clone());
        emitir(json!({"tipo":"sugerencia", "pestana":pestana, "version":version, "indice":indice}));
    }
    true
}

/// Crea la vista web de la lista la primera vez que hace falta.
fn asegurar_capa() -> bool {
    if CAPA.with(|c| c.borrow().is_some()) {
        return true;
    }
    let Some(ventana) = vistas::ventana() else {
        return false;
    };
    let url = format!("data:text/html;charset=utf-8,{}", codificar(PAGINA));
    // Fondo transparente: así se ven las esquinas redondeadas de la página, sin un cuadro detrás.
    let Some(vista) = vistas::nueva_vista(Rol::Sugerencias, &url, None, 0x0000_0000, None) else {
        return false;
    };
    let Some(ctl) = ventana.add_overlay_view(Some(&mut View::from(&vista)), DockingMode::CUSTOM, 0)
    else {
        return false;
    };
    ctl.set_visible(0);
    CARGADA.with(|c| c.set(false));
    CAPA.with(|c| *c.borrow_mut() = Some(Capa { ctl, vista }));
    true
}

pub(super) fn mostrar(pestana: &str, lista: &Sugerencias) {
    if lista.entradas.is_empty() {
        ocultar();
        return;
    }
    if !asegurar_capa() {
        return;
    }
    PESTANA.with(|p| *p.borrow_mut() = pestana.to_string());
    let [fondo, texto, resalte] = lista.colores;
    let datos = json!({
        "entradas": lista.entradas, "seleccion": lista.seleccion, "version": lista.version,
        "fondo": css(fondo), "texto": css(texto), "resalte": css(resalte),
    });
    pintar(format!("window.__p({datos})"));
    let [x, y, width, height] = lista.rect;
    CAPA.with(|c| {
        if let Some(capa) = c.borrow().as_ref() {
            capa.ctl.set_bounds(Some(&Rect {
                x,
                y,
                width,
                height,
            }));
            capa.ctl.set_visible(1);
        }
    });
}

