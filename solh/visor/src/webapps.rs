//! Aplicaciones web dentro del escritorio (WhatsApp Web, Teams, Google Meet y, en el Reproductor, YouTube). No se dejan incrustar en el shell (no admiten iframes), así que el
//! shell dibuja la ventana (barra, esquinas, botones, mover y cambiar de tamaño, como cualquier otra) y deja vacío su contenido; el visor pone **encima de ese hueco** una vista
//! de CEF propia de cada aplicación (`add_overlay_view`, ver `vistas.rs`).
//! El shell le dice dónde con mensajes JSON (canal `solh` del puente): `{"app":"whatsapp","orden":"mostrar","x":…,"y":…,"ancho":…,"alto":…,"redondo":bool,"enfocar":bool}`,
//! `{"app":…,"orden":"ocultar"}` y `{"app":…,"orden":"cerrar"}` (cerrar destruye el navegador y su memoria).
//!
//! Cada aplicación tiene su perfil (`RequestContext` con la caché en `~/.local/share/solh/<id>`, la misma carpeta que usaba el visor de WebKit: la sesión queda guardada y no
//! se mezcla con la de las demás ni con la del escritorio). User-Agent: el propio de Chromium (ya no hace falta disfrazar el de WebKitGTK: WhatsApp acepta Chrome).
//! Los enlaces que el usuario activa hacia fuera de la aplicación (http o https) se abren en el Navegador SOLH. Micrófono y cámara solo se conceden a las que lo declaran
//! (`medios`) y solo a sus orígenes exactos (Teams y Meet, para sus llamadas y reuniones), igual que las notificaciones; la captura de pantalla y lo demás (ubicación…)
//! se deniegan. Medidas: las del shell son píxeles CSS, que son los DIP de las vistas (el factor de escala lo fija `--force-device-scale-factor`).
use crate::motor::{self, cs};
use crate::politica::web as url_editor;
use crate::soltar;
use crate::vistas::{self, Popup, Rol};
use cef::*;
use std::cell::RefCell;
use std::collections::HashMap;

/// Qué es cada aplicación web.
pub struct Def {
    pub id: &'static str,
    pub inicio: &'static str,
    /// Dominios propios: se navega dentro de la vista (https solamente), con sus subdominios.
    pub dominios: &'static [&'static str],
    /// Hosts exactos (sin subdominios) de la aplicación: solo ellos reciben notificaciones y, si `medios`, micrófono y cámara. No sirven los de navegación:
    /// bajo `google.com` o `sharepoint.com` hay páginas de cualquiera.
    pub origenes: &'static [&'static str],
    /// ¿Puede usar micrófono y cámara (llamadas y reuniones)?
    pub medios: bool,
    /// ¿Acepta navegaciones del mismo marco a cualquier https? Para el inicio de sesión con el proveedor de identidad de la empresa; un enlace que se abre en ventana nueva sigue yendo al Navegador SOLH.
    pub acceso_libre: bool,
    /// Hosts de inicio de sesión que la aplicación abre en una ventana emergente (MSAL de Microsoft): se abren en una ventana de acceso relacionada con la vista,
    /// no en el Navegador SOLH. Vacío: la aplicación no tiene ventanas de acceso.
    pub accesos: &'static [&'static str],
}

pub const WHATSAPP: Def = Def {
    id: "whatsapp",
    inicio: "https://web.whatsapp.com/",
    dominios: &["whatsapp.com"],
    origenes: &["web.whatsapp.com"],
    medios: false,
    acceso_libre: false,
    accesos: &[],
};

/// Teams: chat, archivos, calendario, llamadas y reuniones (con micrófono y cámara). El acceso libre deja pasar el inicio de sesión con el proveedor de identidad de la
/// empresa (ADFS, Okta…) en el mismo marco; los dominios cubren el acceso de Microsoft y los marcos de Office y SharePoint que Teams carga dentro de la página.
pub const TEAMS: Def = Def {
    id: "teams",
    inicio: "https://teams.microsoft.com/",
    dominios: &[
        "microsoft.com",
        "cloud.microsoft",
        "microsoftonline.com",
        "live.com",
        "office.com",
        "office.net",
        "sharepoint.com",
        "skype.com",
    ],
    origenes: &[
        "teams.microsoft.com",
        "teams.cloud.microsoft",
        "teams.live.com",
    ],
    medios: true,
    acceso_libre: true,
    // «Iniciar sesión» (al vencer la sesión) usa MSAL con ventana emergente: abre `about:blank` durante el clic y después la lleva al acceso de Microsoft.
    accesos: &[
        "login.microsoftonline.com",
        "login.microsoft.com",
        "login.live.com",
    ],
};

/// Google Meet: reuniones con micrófono y cámara. `google.com` cubre `meet.google.com` y el inicio de sesión de Google (`accounts.google.com`).
pub const MEET: Def = Def {
    id: "meet",
    inicio: "https://meet.google.com/",
    dominios: &["google.com", "gstatic.com", "googleusercontent.com"],
    origenes: &["meet.google.com"],
    medios: true,
    acceso_libre: false,
    accesos: &[],
};

/// YouTube dentro del Reproductor (la vista se pone sobre el área de reproducción). Los dominios incluyen el inicio de sesión de Google; todo lo demás va al Navegador SOLH.
pub const YOUTUBE: Def = Def {
    id: "youtube",
    inicio: "https://www.youtube.com/",
    dominios: &[
        "youtube.com",
        "youtu.be",
        "google.com",
        "gstatic.com",
        "googleusercontent.com",
    ],
    origenes: &["www.youtube.com"],
    medios: false,
    acceso_libre: false,
    accesos: &[],
};

/// Vista de navegación del Editor, con perfil aislado de las aplicaciones y del escritorio.
const EDITOR_WEB: Def = Def {
    id: "editor-web",
    inicio: "about:blank",
    dominios: &[],
    // Micrófono y cámara, provisionales, solo en los orígenes exactos de Teams, WhatsApp Web y Meet (los botones de la barra del Editor), hasta probar que las llamadas
    // andan ahí. Sin notificaciones (`permiso_permitido`). Teams screen sharing uses a separate, portal-gated policy in vistas.rs.
    origenes: &[
        "teams.microsoft.com",
        "teams.cloud.microsoft",
        "teams.live.com",
        "web.whatsapp.com",
        "meet.google.com",
    ],
    medios: true,
    acceso_libre: true,
    accesos: &[],
};

fn definicion(id: &str) -> Option<&'static Def> {
    [&WHATSAPP, &TEAMS, &MEET, &YOUTUBE, &EDITOR_WEB]
        .into_iter()
        .find(|d| d.id == id)
}

/// ¿`url` es https y su host es uno de `hosts` o un subdominio?
fn https_en(url: &str, hosts: &[&str]) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str().is_some_and(|h| {
                hosts
                    .iter()
                    .any(|x| h == *x || h.ends_with(&format!(".{x}")))
            })
    })
}

fn es_de(d: &Def, url: &str) -> bool {
    url == "about:blank" || https_en(url, d.dominios)
}

/// Qué hacer cuando la página de una aplicación pide una ventana nueva (`window.open`).
#[derive(Debug, PartialEq)]
enum VentanaNueva {
    /// Ventana de acceso relacionada con la vista (la aplicación la controla con `window.opener`).
    Acceso,
    /// Un enlace: se abre en el Navegador SOLH.
    Navegador,
    Nada,
}

/// Una aplicación con accesos abre en su ventana los de sus hosts y las ventanas en blanco que después lleva al acceso (MSAL); un enlace http(s) que pidió el usuario
/// va al Navegador SOLH. La ventana de acceso no exige gesto: Teams la abre después de una espera, así que el filtro es este: sin gesto, solo `about:blank` o un host de
/// acceso; nunca un enlace. En la vista web del Editor, solo Teams (`pagina`, la dirección de quien la pide) puede abrir ventanas en blanco: la de la llamada en curso.
fn ventana_nueva(
    d: &Def,
    pagina: &str,
    destino: &str,
    gesto: bool,
    principal: bool,
) -> VentanaNueva {
    let en_blanco = destino.is_empty() || destino == "about:blank";
    let acceso = !d.accesos.is_empty() && (en_blanco || https_en(destino, d.accesos));
    // Solo el marco principal: un complemento de terceros dentro de Teams no debe poder abrir una ventana que parezca de Teams.
    let llamada =
        d.id == EDITOR_WEB.id && en_blanco && principal && https_en(pagina, TEAMS.origenes);
    if acceso || llamada {
        VentanaNueva::Acceso
    } else if enlace_externo(d, destino, gesto, principal) {
        VentanaNueva::Navegador
    } else {
        VentanaNueva::Nada
    }
}

/// Decisión de `on_before_popup` y `on_open_urlfrom_tab` de una aplicación (`en_acceso`: la ventana que pide otra es la propia ventana de acceso, que solo manda enlaces
/// con gesto al Navegador SOLH).
pub fn ventana_nueva_de(
    d: &'static Def,
    pagina: &str,
    destino: &str,
    gesto: bool,
    en_acceso: bool,
    principal: bool,
) -> Popup {
    if en_acceso {
        if gesto && es_http(destino) {
            vistas::abrir_en_navegador(destino);
        }
        return Popup::Cancelar;
    }
    match ventana_nueva(d, pagina, destino, gesto, principal) {
        VentanaNueva::Acceso => {
            motor::registrar(format!("{}: ventana auxiliar abierta.", d.id));
            Popup::Permitir(Rol::Acceso(d))
        }
        VentanaNueva::Navegador => {
            vistas::abrir_en_navegador(destino);
            Popup::Cancelar
        }
        VentanaNueva::Nada => {
            motor::registrar(format!(
                "{}: se descartó una ventana nueva hacia {}.",
                d.id,
                crate::politica::resumen(destino)
            ));
            Popup::Cancelar
        }
    }
}

/// La ventana de acceso (MSAL): una ventana normal con la vista que creó la página (comparte perfil y proceso, y la página tiene su `window.opener`). Navega por https
/// (el acceso puede pasar por el proveedor de identidad de la empresa); la página la cierra al volver (`window.close()`, ver `DelegadoVista::on_browser_destroyed`).
pub fn montar_acceso(d: &'static Def, vista: &BrowserView) {
    // En la vista web del Editor la única ventana auxiliar es la de una llamada de Teams.
    let (titulo, ancho, alto) = if d.id == EDITOR_WEB.id {
        ("Teams", 480, 360)
    } else {
        ("Iniciar sesión", 520, 720)
    };
    vistas::ventana_propia(vista, titulo, ancho, alto, "ar.com.solh.AccesoWeb", false);
}

fn blob_del_origen(actual: &str, destino: &str) -> bool {
    let Some(actual) = url_editor(actual) else {
        return false;
    };
    url::Url::parse(destino).is_ok_and(|u| u.scheme() == "blob" && u.origin() == actual.origin())
}

fn es_http(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
}

fn enlace_externo(d: &Def, destino: &str, gesto: bool, principal: bool) -> bool {
    if !gesto || (d.id == YOUTUBE.id && !principal) {
        return false;
    }
    let Ok(url) = url::Url::parse(destino) else {
        return false;
    };
    // El documento auxiliar de publicidad no es un destino que el usuario haya elegido abrir.
    matches!(url.scheme(), "http" | "https")
        && !(d.id == YOUTUBE.id
            && url.host_str() == Some("tpc.googlesyndication.com")
            && url.path().starts_with("/sodar/"))
}

pub fn es_https(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some())
}

pub(crate) fn url_de(b: &Browser) -> String {
    b.main_frame()
        .map(|f| CefString::from(&f.url()).to_string())
        .unwrap_or_default()
}

/// `on_before_browse` de una aplicación: `true` cancela. Lo propio se queda en la vista; un enlace que el usuario activó hacia fuera va al Navegador SOLH.
pub fn antes_de_navegar(
    d: &Def,
    b: &Browser,
    destino: &str,
    gesto: bool,
    redireccion: bool,
    principal: bool,
) -> bool {
    let libre = if d.id == EDITOR_WEB.id {
        url_editor(destino).is_some()
    } else {
        d.acceso_libre && es_https(destino)
    };
    // Los adjuntos generados en la página pueden usar una URL blob del mismo origen.
    let propia = es_de(d, destino) || libre || blob_del_origen(&url_de(b), destino);
    if propia {
        return false;
    }
    if !redireccion && enlace_externo(d, destino, gesto, principal) {
        vistas::abrir_en_navegador(destino);
    }
    true
}

/// El proceso de dibujo cayó (poca memoria): se vuelve a cargar en vez de dejar el hueco en blanco.
pub fn proceso_cayo(d: &Def, b: &Browser) {
    eprintln!(
        "solh-visor: {}: cayó el proceso de dibujo; se recarga.",
        d.id
    );
    if d.id == EDITOR_WEB.id {
        b.reload();
    } else if let Some(f) = b.main_frame() {
        f.load_url(Some(&cs(d.inicio)));
    }
}

/// ¿`url` es https, en su puerto habitual, y de uno de los hosts exactos de la aplicación?
fn de_un_origen(d: &Def, url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && u.host_str().is_some_and(|h| d.origenes.contains(&h))
    })
}

/// Sin esto `navigator.permissions.query` dice "prompt" aunque [`medios_permitidos`] los conceda, y páginas como Teams no los piden (botones grises).
/// Solo cambia lo que la página lee: quién recibe micrófono y cámara lo sigue decidiendo `Permisos` (vistas.rs) con [`medios_permitidos`]. Si la aplicación
/// deja de declarar `medios`, sus orígenes vuelven al valor por omisión (el perfil guarda el permiso en disco).
fn permitir_medios_en_perfil(d: &Def, ctx: &RequestContext) {
    let valor = if d.medios {
        ContentSettingValues::ALLOW
    } else {
        ContentSettingValues::DEFAULT
    };
    for o in d.origenes {
        let o = cs(&format!("https://{o}/"));
        for t in [
            ContentSettingTypes::MEDIASTREAM_CAMERA,
            ContentSettingTypes::MEDIASTREAM_MIC,
        ] {
            ctx.set_content_setting(Some(&o), Some(&o), t, valor);
        }
    }
}

/// Micrófono y cámara: solo si la aplicación lo declara, y tanto la página como quien lo pide (puede ser un marco de otro sitio) son de sus orígenes.
pub fn medios_permitidos(d: &Def, pagina: &str, pide: &str) -> bool {
    d.medios && de_un_origen(d, pagina) && de_un_origen(d, pide)
}

/// Permisos que pregunta Chromium (`on_show_permission_prompt`): notificaciones, para los orígenes de la aplicación, y micrófono y cámara con la regla de
/// [`medios_permitidos`]. Lo demás, no.
pub fn permiso_permitido(d: &Def, pagina: &str, pide: &str, pedidos: u32) -> bool {
    use sys::cef_permission_request_types_t as P;
    let mut permitido = 0u32;
    if d.id != EDITOR_WEB.id && de_un_origen(d, pide) {
        permitido |= P::CEF_PERMISSION_TYPE_NOTIFICATIONS as u32;
    }
    if medios_permitidos(d, pagina, pide) {
        permitido |=
            P::CEF_PERMISSION_TYPE_MIC_STREAM as u32 | P::CEF_PERMISSION_TYPE_CAMERA_STREAM as u32;
    }
    pedidos != 0 && pedidos & !permitido == 0
}

/// Dice al shell la dirección actual de una vista: evento `solh:webapp-uri` con `{app, instancia, url}` (la dirección va escapada como texto JSON; el shell la trata como dato, nunca como código).
/// `instancia` es `null` salvo en las varias solapas web del Editor.
pub fn direccion(d: &Def, b: &Browser, url: &str) {
    let instancia = vistas::clave_de(b).and_then(|k| instancia_de_clave(d, &k));
    vistas::evento(
        "webapp-uri",
        &serde_json::json!({"app": d.id, "instancia": instancia, "url": url}),
        false,
    );
}

/// Tells the shell the page title of a view: event `solh:webapp-titulo` with `{app, instancia, titulo}` (escaped as JSON text; the shell treats it as data,
/// never as code). The Editor reads the unread count that Teams and WhatsApp Web put in the title («(3) WhatsApp»).
pub fn titulo(d: &Def, b: &Browser, titulo: &str) {
    let instancia = vistas::clave_de(b).and_then(|k| instancia_de_clave(d, &k));
    vistas::evento(
        "webapp-titulo",
        &serde_json::json!({"app": d.id, "instancia": instancia, "titulo": titulo}),
        false,
    );
}

thread_local! {
    /// Esquinas (redondo, solo_derecha) de cada vista (por clave), para volver a aplicarlas cuando la página termina de cargar.
    static ESQUINAS: RefCell<HashMap<String, (bool, bool)>> = RefCell::new(HashMap::new());
    /// Perfil de cada aplicación abierta, compartido por todas sus vistas (se suelta al cerrar la última).
    static PERFILES: RefCell<HashMap<&'static str, RequestContext>> = RefCell::new(HashMap::new());
    /// Última carga pedida por el shell para cada vista del Editor (por clave).
    static SOLICITADA: RefCell<HashMap<String, Navegacion>> = RefCell::new(HashMap::new());
    static ZOOM: RefCell<HashMap<String, f64>> = RefCell::new(HashMap::new());
}

/// Outlook hosts (work, new and personal): the same list as `esOutlook` in the Editor (`apps/editor/editor/actividad.js`).
const OUTLOOK: [&str; 4] = [
    "outlook.office.com",
    "outlook.office365.com",
    "outlook.cloud.microsoft",
    "outlook.live.com",
];

fn es_outlook(url: &str) -> bool {
    url::Url::parse(url)
        .is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some_and(|h| OUTLOOK.contains(&h)))
}

/// Outlook does not put its unread count in the page title, as Teams and WhatsApp do («(3) WhatsApp»). This reads it every 5 s from the Inbox entry
/// of the folder list (`data-folder-name="inbox"`, the number shown next to it) and writes «(N) » before the title, so the Editor's counter reads
/// it like the others. It only touches the title. If Outlook changes its markup, the counter just stays hidden.
const JS_NO_LEIDOS_OUTLOOK: &str = r#"(() => {
  if (window.__solhNoLeidos) return;
  window.__solhNoLeidos = true;
  const contar = () => {
    const bandeja = document.querySelector('[data-folder-name="inbox" i]');
    if (!bandeja) return null;
    for (const s of bandeja.querySelectorAll('span')) {
      const t = s.textContent.trim();
      if (/^\d{1,5}$/.test(t)) return Number(t);
    }
    return 0;
  };
  setInterval(() => {
    const n = contar();
    if (n === null) return;
    const base = document.title.replace(/^\(\d+\)\s*/, '');
    const nuevo = n > 0 ? `(${n}) ${base}` : base;
    if (document.title !== nuevo) document.title = nuevo;
  }, 5000);
})();"#;

/// La página terminó de cargar: se vuelven a aplicar las esquinas redondeadas (la página nueva es otro documento) y, en una solapa del Editor en
/// Outlook, se agrega el contador de no leídos al título ([`JS_NO_LEIDOS_OUTLOOK`]).
pub fn pagina_cargada(d: &Def, b: &Browser, f: &Frame) {
    if d.id == EDITOR_WEB.id
        && f.is_main() != 0
        && es_outlook(&CefString::from(&f.url()).to_string())
    {
        f.execute_java_script(Some(&cs(JS_NO_LEIDOS_OUTLOOK)), None, 0);
    }
    let clave = vistas::clave_de(b).unwrap_or_else(|| clave(d, None));
    let (redondo, derecha) = ESQUINAS
        .with(|e| e.borrow().get(&clave).copied())
        .unwrap_or_default();
    if redondo && f.is_main() != 0 {
        motor::ejecutar_js(b, &vistas::js_esquinas(redondo, derecha));
    }
}

#[derive(Debug, PartialEq)]
pub(crate) struct Navegacion {
    url: url::Url,
    carga: u64,
}

/// Lo que el shell pide con un mensaje, ya validado.
#[derive(Debug, PartialEq)]
pub(crate) enum Orden {
    Mostrar {
        x: f64,
        y: f64,
        ancho: f64,
        alto: f64,
        redondo: bool,
        solo_derecha: bool,
        enfocar: bool,
        navegacion: Option<Navegacion>,
        escala: f64,
    },
    Ocultar,
    Cerrar,
    Atras,
    /// Captura la página completa y la guarda en Descargas (solo la vista web del Editor).
    Captura,
    /// Archivos que el usuario soltó (con el arrastre propio del shell) sobre el hueco de la vista; `x` e `y`, en píxeles de la vista.
    Soltar {
        rutas: Vec<std::path::PathBuf>,
        x: i32,
        y: i32,
    },
    /// A drag from the shell is over the view: the badge inside the page follows it (`n` files).
    Arrastre {
        x: f64,
        y: f64,
        n: u64,
    },
    /// The drag left the view or ended: the badge goes away.
    ArrastreFin,
}

/// Cuántos archivos se entregan como máximo en un solo arrastre.
const MAX_SOLTADOS: usize = 10;

/// Rutas que el shell dice haber soltado: solo archivos normales existentes con ruta absoluta (nada de carpetas, enlaces rotos ni rutas relativas).
fn archivos_soltados(v: &serde_json::Value) -> Option<Vec<std::path::PathBuf>> {
    let lista = v.get("rutas")?.as_array()?;
    let rutas: Vec<std::path::PathBuf> = lista
        .iter()
        .filter_map(|r| r.as_str())
        .filter(|r| r.len() < 4096 && !r.contains('\0'))
        .map(std::path::PathBuf::from)
        .filter(|r| r.is_absolute() && r.is_file())
        .take(MAX_SOLTADOS)
        .collect();
    (!rutas.is_empty()).then_some(rutas)
}

/// Interpreta el mensaje del shell: la aplicación (solo las conocidas), la orden permitida y medidas razonables. El shell es la única página que carga el visor, pero no se confía en el contenido.
pub(crate) fn interpretar(texto: &str) -> Option<(&'static Def, Orden)> {
    let v: serde_json::Value = serde_json::from_str(texto).ok()?;
    let d = definicion(v.get("app")?.as_str()?)?;
    let orden = match v.get("orden")?.as_str()? {
        "ocultar" => Orden::Ocultar,
        "cerrar" => Orden::Cerrar,
        // YouTube (Reproductor) y la vista web del Editor tienen botón de «volver a la página anterior»; las demás aplicaciones no.
        "atras" if d.id == YOUTUBE.id || d.id == EDITOR_WEB.id => Orden::Atras,
        "captura" if d.id == EDITOR_WEB.id => Orden::Captura,
        "soltar" => {
            let n = |k: &str| {
                v.get(k)
                    .and_then(|x| x.as_f64())
                    .filter(|x| x.is_finite() && (-20000.0..=20000.0).contains(x))
            };
            Orden::Soltar {
                rutas: archivos_soltados(&v)?,
                x: n("x")?.round() as i32,
                y: n("y")?.round() as i32,
            }
        }
        "arrastre" => {
            let n = |k: &str| {
                v.get(k)
                    .and_then(|x| x.as_f64())
                    .filter(|x| x.is_finite() && (-20000.0..=20000.0).contains(x))
            };
            Orden::Arrastre {
                x: n("x")?,
                y: n("y")?,
                n: v.get("n")?.as_u64()?.clamp(1, 999),
            }
        }
        "arrastre-fin" => Orden::ArrastreFin,
        "mostrar" => {
            let n = |k: &str, min: f64, max: f64| {
                v.get(k)
                    .and_then(|x| x.as_f64())
                    .filter(|x| x.is_finite() && (min..=max).contains(x))
            };
            Orden::Mostrar {
                x: n("x", -20000.0, 20000.0)?,
                y: n("y", -20000.0, 20000.0)?,
                ancho: n("ancho", 50.0, 20000.0)?,
                alto: n("alto", 50.0, 20000.0)?,
                navegacion: if d.id == EDITOR_WEB.id {
                    Some(Navegacion {
                        url: url_editor(v.get("url")?.as_str()?)?,
                        carga: v.get("carga")?.as_u64()?,
                    })
                } else {
                    None
                },
                escala: if d.id == EDITOR_WEB.id && v.get("escala").is_some() {
                    n("escala", 0.03, 1.0)?
                } else {
                    1.0
                },
                redondo: v.get("redondo").and_then(|x| x.as_bool()).unwrap_or(false),
                solo_derecha: v
                    .get("solo_derecha")
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false),
                enfocar: v.get("enfocar").and_then(|x| x.as_bool()).unwrap_or(false),
            }
        }
        _ => return None,
    };
    Some((d, orden))
}

/// Cuántas vistas del mismo tipo puede haber a la vez (las solapas web del Editor): cada una es un navegador completo.
const MAX_INSTANCIAS: usize = 8;

/// La instancia que pide el mensaje: `Some(None)` si no trae (la vista única de siempre), `Some(Some(id))` si trae una válida y `None` si no se admite. Solo la vista del
/// Editor tiene varias instancias; el id son hasta 32 letras minúsculas, dígitos o guiones (va en la clave de la vista).
pub(crate) fn instancia_del_mensaje(texto: &str, d: &Def) -> Option<Option<String>> {
    let v: serde_json::Value = serde_json::from_str(texto).ok()?;
    let Some(i) = v.get("instancia") else {
        return Some(None);
    };
    let i = i.as_str()?;
    let valida = d.id == EDITOR_WEB.id
        && (1..=32).contains(&i.len())
        && i.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    valida.then(|| Some(i.to_owned()))
}

/// La instancia de una vista según su clave (`app:editor-web:<instancia>`), si la tiene.
fn instancia_de_clave(d: &Def, clave: &str) -> Option<String> {
    clave
        .strip_prefix(&format!("app:{}:", d.id))
        .map(str::to_owned)
}

/// Nivel de zoom de CEF (cada nivel es ×1,2) para un factor de zoom.
pub(crate) fn nivel_de_zoom(factor: f64) -> f64 {
    factor.ln() / 1.2f64.ln()
}

/// La clave de una vista: una por aplicación, o una por instancia en las solapas web del Editor.
fn clave(d: &Def, instancia: Option<&str>) -> String {
    match instancia {
        Some(i) => format!("app:{}:{i}", d.id),
        None => format!("app:{}", d.id),
    }
}

thread_local! {
    /// Claves de las vistas que se están creando (la vista se crea cuando el perfil está listo).
    static CREANDO: RefCell<std::collections::HashSet<String>> = RefCell::new(std::collections::HashSet::new());
    /// La última orden `mostrar` que llegó para cada vista mientras se creaba.
    static PENDIENTE: RefCell<HashMap<String, Orden>> = RefCell::new(HashMap::new());
    /// Las vistas (por clave) que cada aplicación tiene o está creando: mientras haya alguna, el perfil se conserva.
    static VISTAS: RefCell<HashMap<&'static str, std::collections::HashSet<String>>> = RefCell::new(HashMap::new());
    /// Aplicaciones cuyo perfil se está iniciando.
    static PERFIL_EN_CURSO: RefCell<std::collections::HashSet<&'static str>> = RefCell::new(std::collections::HashSet::new());
}

fn instancias_de(d: &Def) -> usize {
    VISTAS.with(|v| v.borrow().get(d.id).map_or(0, |s| s.len()))
}

/// La vista ya no existe ni se va a crear: si era la última de su aplicación, se suelta el perfil.
fn quitar_vista(d: &'static Def, k: &str) {
    let vacia = VISTAS.with(|v| {
        let mut v = v.borrow_mut();
        let Some(s) = v.get_mut(d.id) else {
            return true;
        };
        s.remove(k);
        if s.is_empty() {
            v.remove(d.id);
            true
        } else {
            false
        }
    });
    if vacia && !PERFIL_EN_CURSO.with(|p| p.borrow().contains(d.id)) {
        if let Some(c) = PERFILES.with(|p| p.borrow_mut().remove(d.id)) {
            vistas::olvidar_contexto(&c);
        }
    }
}

fn cerrar(d: &'static Def, k: &str) {
    CREANDO.with(|c| c.borrow_mut().remove(k));
    PENDIENTE.with(|p| p.borrow_mut().remove(k));
    vistas::cerrar(k);
    quitar_vista(d, k);
    ESQUINAS.with(|e| e.borrow_mut().remove(k));
    SOLICITADA.with(|s| s.borrow_mut().remove(k));
    ZOOM.with(|z| z.borrow_mut().remove(k));
    if d.id != EDITOR_WEB.id {
        vistas::enfocar_shell();
    }
}

/// Crea la vista `k` con el perfil ya listo y le aplica el último `mostrar` que llegó.
fn crear_vista(d: &'static Def, k: &str, mut ctx: RequestContext) {
    // Si el shell la cerró mientras tanto, no se crea nada.
    if !CREANDO.with(|c| c.borrow_mut().remove(k)) {
        return;
    }
    match vistas::crear(k, d.inicio, Rol::App(d), Some(&mut ctx)) {
        Some(s) => {
            if let Some(o) = PENDIENTE.with(|p| p.borrow_mut().remove(k)) {
                aplicar(d, k, &s, o);
            }
        }
        None => {
            eprintln!("solh-visor: {}: no se pudo crear la vista.", d.id);
            PENDIENTE.with(|p| p.borrow_mut().remove(k));
            quitar_vista(d, k);
        }
    }
}

/// Empieza a crear la vista `k` de una aplicación (perfil propio, navegación limitada). Todas las vistas de una aplicación comparten el perfil: el primero tarda en iniciarse y
/// las que lleguen mientras tanto se crean cuando está listo.
fn crear(d: &'static Def, k: String) {
    VISTAS.with(|v| v.borrow_mut().entry(d.id).or_default().insert(k.clone()));
    CREANDO.with(|c| c.borrow_mut().insert(k.clone()));
    if let Some(ctx) = PERFILES.with(|p| p.borrow().get(d.id).cloned()) {
        crear_vista(d, &k, ctx);
        return;
    }
    if PERFIL_EN_CURSO.with(|p| p.borrow().contains(d.id)) {
        return;
    }
    let datos = vistas::datos_dir().with_file_name(d.id);
    if !vistas::carpeta_privada(&datos) {
        eprintln!(
            "solh-visor: {}: no se pudieron crear las carpetas de datos; la sesión no persistirá.",
            d.id
        );
    }
    PERFIL_EN_CURSO.with(|p| p.borrow_mut().insert(d.id));
    let ok = vistas::contexto(Some(&datos), move |ctx| {
        PERFIL_EN_CURSO.with(|p| p.borrow_mut().remove(d.id));
        // Las vistas que siguen esperando (el shell pudo cerrar alguna mientras tanto).
        let esperan: Vec<String> = VISTAS.with(|v| {
            v.borrow()
                .get(d.id)
                .map(|s| {
                    s.iter()
                        .filter(|k| CREANDO.with(|c| c.borrow().contains(*k)))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default()
        });
        if esperan.is_empty() {
            vistas::olvidar_contexto(&ctx);
            return;
        }
        // El acceso (MSAL) renueva el token en silencio desde un iframe oculto al proveedor de identidad (un tercero): con las cookies de terceros bloqueadas la renovación
        // falla y la aplicación vuelve a pedir el inicio de sesión al día siguiente. El perfil es propio de la aplicación: aceptarlas no las mezcla con las de nadie más.
        if !d.accesos.is_empty() {
            if let Some(mut v) = value_create() {
                v.set_int(0);
                let mut error = CefString::default();
                ctx.set_preference(
                    Some(&cs("profile.cookie_controls_mode")),
                    Some(&mut v),
                    Some(&mut error),
                );
            }
        }
        permitir_medios_en_perfil(d, &ctx);
        PERFILES.with(|p| p.borrow_mut().insert(d.id, ctx.clone()));
        for k in esperan {
            crear_vista(d, &k, ctx.clone());
        }
    });
    if !ok {
        eprintln!("solh-visor: {}: no se pudo crear el perfil.", d.id);
        PERFIL_EN_CURSO.with(|p| p.borrow_mut().remove(d.id));
        // Ninguna vista de esta aplicación llegó a existir: no queda nada que esperar.
        let ks = VISTAS
            .with(|v| v.borrow_mut().remove(d.id))
            .unwrap_or_default();
        for k in ks {
            CREANDO.with(|c| c.borrow_mut().remove(&k));
            PENDIENTE.with(|p| p.borrow_mut().remove(&k));
        }
    }
}

/// Pone la vista en el hueco que dijo el shell (`Orden::Mostrar`).
fn aplicar(d: &'static Def, k: &str, s: &vistas::Superpuesta, orden: Orden) {
    let Orden::Mostrar {
        x,
        y,
        ancho,
        alto,
        redondo,
        solo_derecha,
        enfocar,
        navegacion,
        escala,
    } = orden
    else {
        return;
    };
    if d.id == EDITOR_WEB.id {
        let cambio = ZOOM.with(|z| {
            z.borrow()
                .get(k)
                .is_none_or(|a| (a - escala).abs() > 0.0001)
        });
        if cambio {
            ZOOM.with(|z| z.borrow_mut().insert(k.to_owned(), escala));
            if let Some(h) = s.vista.browser().and_then(|b| b.host()) {
                h.set_zoom_level(nivel_de_zoom(escala));
            }
        }
    }
    if let Some(nueva) = navegacion {
        // Solo una carga explícita cambia la página, aunque el hueco se mueva o se vuelva a mostrar.
        let cargar = SOLICITADA.with(|s| {
            let mut s = s.borrow_mut();
            if s.get(k) != Some(&nueva) {
                let uri = nueva.url.to_string();
                s.insert(k.to_owned(), nueva);
                Some(uri)
            } else {
                None
            }
        });
        if let (Some(uri), Some(f)) = (cargar, s.vista.browser().and_then(|b| b.main_frame())) {
            f.load_url(Some(&cs(&uri)));
        }
    }
    let trace_bounds =
        std::env::var_os("SOLH_TRACE_WEBAPP_BOUNDS").is_some_and(|value| value == "1");
    let was_visible = trace_bounds && s.ctl.is_visible() != 0;
    vistas::ubicar(s, x, y, ancho, alto);
    if trace_bounds {
        let bounds = s.ctl.bounds();
        let visible = s.ctl.is_visible() != 0;
        eprintln!(
            "solh-visor: webapp bounds app={} requested=({x},{y},{ancho},{alto}) actual=({},{},{},{}) visible={was_visible}->{visible}",
            d.id, bounds.x, bounds.y, bounds.width, bounds.height
        );
    }
    let nuevas = (redondo, redondo && solo_derecha);
    let anteriores = ESQUINAS.with(|e| e.borrow_mut().insert(k.to_owned(), nuevas));
    if anteriores.unwrap_or_default() != nuevas {
        vistas::js_en(s, &vistas::js_esquinas(nuevas.0, nuevas.1));
    }
    if enfocar {
        vistas::enfocar(s);
    }
}

/// Lo que manda el shell por el canal `solh`.
pub fn mensaje(texto: &str) {
    let Some((d, orden)) = interpretar(texto) else {
        return;
    };
    let Some(instancia) = instancia_del_mensaje(texto, d) else {
        return;
    };
    let k = clave(d, instancia.as_deref());
    match orden {
        Orden::Mostrar { .. } => match vistas::buscar(&k) {
            Some(s) => aplicar(d, &k, &s, orden),
            None => {
                let creando = CREANDO.with(|c| c.borrow().contains(&k));
                if !creando && instancias_de(d) >= MAX_INSTANCIAS {
                    eprintln!("solh-visor: {}: demasiadas vistas abiertas.", d.id);
                    return;
                }
                PENDIENTE.with(|p| p.borrow_mut().insert(k.clone(), orden));
                if !creando {
                    crear(d, k);
                }
            }
        },
        Orden::Ocultar => {
            PENDIENTE.with(|p| p.borrow_mut().remove(&k));
            if let Some(s) = vistas::buscar(&k) {
                vistas::ocultar(&s);
                if d.id != EDITOR_WEB.id {
                    vistas::enfocar_shell();
                }
            }
        }
        Orden::Cerrar => cerrar(d, &k),
        Orden::Atras => {
            if let Some(b) = vistas::buscar(&k).and_then(|s| s.vista.browser()) {
                if b.can_go_back() != 0 {
                    b.go_back();
                }
            }
        }
        Orden::Captura => {
            if let Some(b) = vistas::buscar(&k).and_then(|s| s.vista.browser()) {
                vistas::capturar_pagina(&Rol::App(d), &b);
            }
        }
        Orden::Soltar { rutas, x, y } => {
            if let Some(b) = vistas::buscar(&k).and_then(|s| s.vista.browser()) {
                let omitidos =
                    soltar::entregar(&b, &rutas, f64::from(x), f64::from(y), escala_de(&k));
                if !omitidos.is_empty() {
                    vistas::evento(
                        "webapp-soltar",
                        &serde_json::json!({"app": d.id, "omitidos": omitidos, "maximo": soltar::MAX_BYTES}),
                        false,
                    );
                }
            }
        }
        Orden::Arrastre { x, y, n } => {
            if let Some(b) = vistas::buscar(&k).and_then(|s| s.vista.browser()) {
                soltar::indicador(&b, x, y, n, escala_de(&k));
            }
        }
        Orden::ArrastreFin => {
            if let Some(b) = vistas::buscar(&k).and_then(|s| s.vista.browser()) {
                soltar::sin_indicador(&b);
            }
        }
    }
}

/// Zoom factor of a view (only the Editor's web views have one): drop points arrive in view pixels and the page works in CSS pixels.
fn escala_de(k: &str) -> f64 {
    ZOOM.with(|z| z.borrow().get(k).copied()).unwrap_or(1.0)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_vista_web_solo_deja_a_teams_abrir_ventanas_en_blanco() {
        let abrir = |pagina, destino| ventana_nueva(&EDITOR_WEB, pagina, destino, false, true);
        let teams = "https://teams.microsoft.com/v2/";
        assert_eq!(abrir(teams, "about:blank"), VentanaNueva::Acceso);
        assert_eq!(abrir(teams, ""), VentanaNueva::Acceso);
        assert_eq!(abrir(teams, "https://example.com/"), VentanaNueva::Nada);
        assert_eq!(
            abrir("https://example.com/", "about:blank"),
            VentanaNueva::Nada
        );
        assert_eq!(abrir("", "about:blank"), VentanaNueva::Nada);
        // Un marco incrustado en Teams tampoco.
        assert_eq!(
            ventana_nueva(&EDITOR_WEB, teams, "about:blank", false, false),
            VentanaNueva::Nada
        );
    }
}
