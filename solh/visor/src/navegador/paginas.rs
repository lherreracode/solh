//! Lo que el Navegador SOLH pone en todas las páginas y las páginas que muestra cuando una no carga. Es lógica pura (sin GTK): `navegador.rs` decide
//! qué falló y carga el HTML con `load_alternate_html` (la barra de direcciones conserva la dirección que falló).
use url::Url;

/// Hoja de estilo de nivel «usuario» para todas las páginas del navegador: barras de desplazamiento finas y la selección con el acento de SOLH.
/// Al ser de usuario, cualquier página que defina las suyas manda (la cascada de CSS pone las del autor por encima).
pub(crate) const ESTILO: &str = "
:root { scrollbar-width: thin; scrollbar-color: rgba(128, 140, 160, 0.55) transparent; }
::selection { background-color: rgba(107, 169, 255, 0.38); }
";

/// Por qué no se muestra la página.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Falla {
    /// El equipo no tiene conexión.
    SinConexion,
    /// Hay conexión, pero el nombre del sitio no existe (o el DNS no responde).
    SinSitio,
    /// El sitio no respondió a tiempo.
    Tiempo,
    /// El sitio rechazó la conexión.
    Rechazada,
    /// El certificado del sitio no es válido: los motivos, ya en castellano.
    Certificado(Vec<&'static str>),
    /// El proceso de la página se cayó otra vez enseguida (o se quedó sin memoria): ya no se recarga solo.
    Caida { memoria: bool },
    /// Cualquier otro error, con el mensaje de WebKit.
    Otra(String),
}

/// Escapa texto para HTML: todo lo que viene de afuera (la dirección, el mensaje de error) entra como texto, nunca como marcado.
fn escapar(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len());
    for c in texto.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            '\'' => s.push_str("&#39;"),
            _ => s.push(c),
        }
    }
    s
}

/// El nombre del sitio para el texto («ejemplo.com»); sin host, la dirección entera.
fn sitio(url: &str) -> String {
    Url::parse(url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_else(|| url.to_string())
}

/// Ícono, título, explicación, detalle opcional y si se ofrece «Reintentar» (al certificado no: reintentar no lo arregla, y no se ofrece seguir igual).
fn textos(falla: &Falla, sitio: &str) -> (&'static str, String, String, Option<String>, bool) {
    match falla {
        Falla::SinConexion => ("red", "No hay conexión a internet".into(),
            "Revisá el wifi o el cable de red. Cuando vuelva la conexión, reintentá.".into(), None, true),
        Falla::SinSitio => ("buscar", format!("No se encontró {sitio}"),
            "Puede que la dirección esté mal escrita o que el sitio ya no exista.".into(), None, true),
        Falla::Tiempo => ("reloj", format!("{sitio} tardó demasiado en responder"),
            "El sitio puede estar saturado o caído. Probá de nuevo en unos minutos.".into(), None, true),
        Falla::Rechazada => ("bloqueo", format!("{sitio} rechazó la conexión"),
            "El sitio no está aceptando conexiones en este momento.".into(), None, true),
        Falla::Certificado(motivos) => ("escudo", "La conexión no es privada".into(),
            format!("Es posible que un atacante esté intentando robarte la información de {sitio} (por ejemplo, contraseñas, mensajes o tarjetas de crédito). Por eso la página no se abrió."),
            (!motivos.is_empty()).then(|| motivos.join(" · ")), false),
        Falla::Caida { memoria: true } => ("alerta", "La página usó demasiada memoria".into(),
            "Se cerró para que el resto del sistema siga andando. Podés reintentar, o cerrar otras pestañas antes.".into(), None, true),
        Falla::Caida { memoria: false } => ("alerta", "La página dejó de funcionar".into(),
            "Se cerró inesperadamente varias veces seguidas, así que no se volvió a abrir sola.".into(), None, true),
        Falla::Otra(mensaje) => ("alerta", format!("No se pudo abrir {sitio}"),
            "Ocurrió un error al cargar la página.".into(), (!mensaje.is_empty()).then(|| mensaje.clone()), true),
    }
}

/// Íconos en línea (trazos de 24×24, como los del shell).
fn icono(nombre: &str) -> &'static str {
    match nombre {
        "red" => {
            r#"<path d="M2 8.5a15 15 0 0 1 20 0M5 12a10 10 0 0 1 14 0M8.5 15.5a5 5 0 0 1 7 0"/><path d="M12 19h.01"/><path d="M3 3l18 18"/>"#
        }
        "buscar" => {
            r#"<circle cx="11" cy="11" r="7"/><path d="M21 21l-4.3-4.3"/><path d="M9 9l4 4M13 9l-4 4"/>"#
        }
        "reloj" => r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#,
        "bloqueo" => r#"<circle cx="12" cy="12" r="9"/><path d="M5.6 5.6l12.8 12.8"/>"#,
        "escudo" => {
            r#"<path d="M12 3l8 3v6c0 4.5-3.4 8.3-8 9-4.6-.7-8-4.5-8-9V6z"/><path d="M12 8v5M12 16h.01"/>"#
        }
        _ => r#"<path d="M12 3L2 20h20z"/><path d="M12 10v4M12 17h.01"/>"#,
    }
}

/// La página de error completa (HTML autocontenido, claro u oscuro según el tema del escritorio).
pub(crate) fn pagina(falla: &Falla, url: &str) -> String {
    let nombre = sitio(url);
    let (ico, titulo, texto, detalle, reintentar) = textos(falla, &nombre);
    let detalle = detalle
        .map(|d| format!(r#"<p class="detalle">{}</p>"#, escapar(&d)))
        .unwrap_or_default();
    let boton = if reintentar {
        r#"<button id="reintentar" type="button" autofocus>Reintentar</button>"#
    } else {
        r#"<button id="volver" type="button" autofocus>Volver</button>"#
    };
    format!(
        r#"<!DOCTYPE html>
<html lang="es"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>{titulo_html}</title>
<style>
:root {{ color-scheme: dark light; --bg: #111923; --panel: #192332; --borde: #2c3a4d; --texto: #e3ecf7; --suave: #a0b0c5; --acento: #6ba9ff; --acento-texto: #10213b; }}
@media (prefers-color-scheme: light) {{ :root {{ --bg: #f5f7fa; --panel: #fff; --borde: #c7d2df; --texto: #202e40; --suave: #4e627b; --acento: #2567aa; --acento-texto: #fff; }} }}
* {{ box-sizing: border-box; }}
html, body {{ height: 100%; margin: 0; }}
body {{ display: grid; place-items: center; padding: 24px; background: var(--bg); color: var(--texto);
  font: 14px/1.55 "Noto Sans", system-ui, sans-serif; }}
main {{ width: min(520px, 100%); padding: 32px 32px 28px; border: 1px solid var(--borde); border-radius: 14px; background: var(--panel);
  box-shadow: 0 14px 40px rgba(0, 0, 0, .25); }}
svg {{ width: 44px; height: 44px; color: var(--acento); fill: none; stroke: currentColor; stroke-width: 1.6; stroke-linecap: round; stroke-linejoin: round; }}
h1 {{ margin: 14px 0 8px; font-size: 20px; font-weight: 600; line-height: 1.3; overflow-wrap: anywhere; }}
p {{ margin: 0 0 10px; color: var(--suave); }}
.detalle {{ font-size: 12px; }}
.url {{ margin: 16px 0 22px; padding: 8px 10px; border-radius: 8px; background: var(--bg); color: var(--suave); font: 12px ui-monospace, "Noto Sans Mono", monospace;
  overflow-wrap: anywhere; }}
button {{ min-height: 34px; padding: 0 18px; border: 0; border-radius: 8px; background: var(--acento); color: var(--acento-texto); font: inherit; font-weight: 600; cursor: pointer; }}
button:hover {{ filter: brightness(1.08); }}
button:focus-visible {{ outline: 2px solid var(--acento); outline-offset: 2px; }}
</style></head>
<body><main data-url="{url_html}">
<svg viewBox="0 0 24 24" aria-hidden="true">{svg}</svg>
<h1>{titulo_html}</h1>
<p>{texto_html}</p>
{detalle}
<div class="url">{url_html}</div>
{boton}
</main>
<script>
(() => {{
  const url = document.querySelector('main').dataset.url;
  document.getElementById('reintentar')?.addEventListener('click', () => location.replace(url));
  document.getElementById('volver')?.addEventListener('click', () => history.length > 1 ? history.back() : location.replace('about:blank'));
}})();
</script>
</body></html>
"#,
        titulo_html = escapar(&titulo),
        texto_html = escapar(&texto),
        url_html = escapar(url),
        svg = icono(ico),
    )
}
