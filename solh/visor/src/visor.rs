//! La ventana del escritorio sobre CEF (Views, Wayland): una ventana sin marco que abarca todos los monitores y muestra el shell que sirve `solhd`.
//!
//! Lo lanza `solh-sesion app` con la dirección de sesión (incluido el token en el fragmento) en `SOLH_VISOR_URL`; el visor la saca del entorno apenas la lee, para que no
//! la hereden los subprocesos de CEF ni el Navegador SOLH, y nunca la escribe en los registros (`politica::resumen` solo deja esquema y host).
//!
//! Qué abre el Navegador SOLH: solo un enlace externo (`http`/`https`) que activó el usuario, desde el marco principal o con `target="_blank"` y `window.open`. Una
//! redirección, un script sin gesto, una ventana emergente no solicitada o un recurso remoto no lo inician. La decisión es `politica::decidir`; aquí solo se conectan
//! `on_before_browse`, `on_before_popup` y `on_open_urlfrom_tab` (en `vistas.rs`). A diferencia de WebKitGTK, CEF dice si la navegación es del marco principal: el
//! contenido embebido (`iframe`) no se toca y lo gobiernan la CSP y el `sandbox` del shell.
//!
//! Datos: el perfil del shell (almacenamiento web, cookies) está en `~/.local/share/solh/visor`; los de las aplicaciones y el navegador, en carpetas hermanas
//! (`~/.local/share/solh/<id>`), todas bajo la raíz que CEF exige (`root_cache_path` = `~/.local/share/solh`).
//!
//! Tema (canal `tema`): un guion que el visor inyecta en el marco principal del shell (solo si su origen es el de `solhd`) observa `data-tema` y avisa por el puente
//! (`__solhVisor('tema', 'claro'|'oscuro')`); el visor lo traduce a `RequestContext::set_chrome_color_scheme`, de modo que `prefers-color-scheme` y los menús siguen al
//! shell, salvo LH: conserva la interfaz oscura y anuncia claro a las páginas. Es lo más simple que mantiene el tema sin un mundo de JavaScript aparte (CEF no lo tiene).
//!
//! Foco: el primer clic en el shell no le quita el teclado a una vista superpuesta (`medicion-cef.md`, problema 5). El mismo guion avisa cada `pointerdown` (canal
//! `foco-shell`) y el visor le pide el foco a la vista del shell.
use crate::motor::{self, cs, registrar, Arranque};
use crate::politica::{self, Accion, Clase, Contexto, Origen};
use crate::vistas::{self, Popup, Rol};
use crate::{navegador, webapps};
use cef::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

/// Color del arranque: el mismo del splash, de Plymouth y de la pantalla de acceso (así no hay un destello blanco antes del primer cuadro).
const AZUL: u32 = 0xFF0E_357A;
/// Identificador de la ventana: la regla de labwc (`profiles/kiosk/labwc/rc.xml`) la busca por este nombre (era el `application_id` de GTK).
const APP_ID: &str = "ar.com.solh.Escritorio";
/// Fallos seguidos al cargar el shell antes de rendirse (el supervisor reinicia la sesión y deja el motivo en kiosk.log).
const MAX_FALLOS_CARGA: u32 = 5;
/// Caídas del proceso de dibujo toleradas en `VENTANA_CAIDAS` antes de salir con error.
const MAX_CAIDAS: usize = 3;
const VENTANA_CAIDAS: Duration = Duration::from_secs(60);
/// Códigos de salida que el supervisor deja en kiosk.log.
const SALIDA_SIN_DIRECCION: i32 = 2;
const SALIDA_SIN_GRAFICOS: i32 = 3;
const SALIDA_CARGA: i32 = 69;
const SALIDA_PROCESO_WEB: i32 = 70;
/// `net::ERR_ABORTED`: la carga la canceló otra navegación o la política (no es un fallo).
const ERR_ABORTED: i32 = -3;

struct Estado {
    origen: Origen,
    token: String,
    inicio: String,
    fallos: Cell<u32>,
    caidas: RefCell<Vec<Instant>>,
    salida: Cell<i32>,
}

thread_local! {
    static ESTADO: RefCell<Option<std::rc::Rc<Estado>>> = const { RefCell::new(None) };
}

fn estado() -> Option<std::rc::Rc<Estado>> {
    ESTADO.with(|e| e.borrow().clone())
}

fn token_de(url: &str) -> String {
    url.split_once('#')
        .map(|(_, f)| f.to_string())
        .unwrap_or_default()
}

/// Aplica la política a una navegación o ventana nueva. Devuelve la acción para quien la llama.
fn evaluar(e: &Estado, actual: &str, destino: &str, c: Contexto) -> Accion {
    let clase = politica::clasificar(&e.origen, actual, destino, &e.token);
    if let Clase::Prohibido(m) = &clase {
        if c.principal || c.nueva_ventana {
            eprintln!(
                "solh-visor: navegación descartada a {}: {}.",
                politica::resumen(destino),
                m.texto()
            );
        }
    }
    let accion = politica::decidir(clase.clone(), c);
    if accion == Accion::Cancelar && matches!(clase, Clase::Externo(_)) {
        eprintln!("solh-visor: enlace externo a {} sin acción del usuario (redirección o ventana emergente): no se abre el Navegador SOLH.", politica::resumen(destino));
    }
    accion
}

/// `on_before_browse` del shell: `true` cancela la navegación.
pub fn antes_de_navegar(
    b: &Browser,
    destino: &str,
    principal: bool,
    gesto: bool,
    redireccion: bool,
) -> bool {
    let Some(e) = estado() else { return false };
    let actual = b
        .main_frame()
        .map(|f| CefString::from(&f.url()).to_string())
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| e.inicio.clone());
    registrar(format!("política navegación → {} (marco principal: {principal}, gesto: {gesto}, redirección: {redireccion})", politica::resumen(destino)));
    let c = Contexto {
        principal,
        nueva_ventana: false,
        gesto,
        redireccion,
    };
    match evaluar(&e, &actual, destino, c) {
        Accion::Permitir => false,
        Accion::Cancelar => true,
        Accion::Navegador(url) => {
            vistas::abrir_en_navegador(&url);
            true
        }
    }
}

/// `target="_blank"`, `window.open` y los enlaces con Ctrl o botón del medio: el escritorio no abre ventanas propias; con gesto y enlace externo, el Navegador SOLH.
pub fn ventana_nueva(destino: &str, gesto: bool) -> Popup {
    if let Some(e) = estado() {
        registrar(format!(
            "ventana nueva → {} (gesto: {gesto})",
            politica::resumen(destino)
        ));
        let c = Contexto {
            principal: false,
            nueva_ventana: true,
            gesto,
            redireccion: false,
        };
        if let Accion::Navegador(url) = evaluar(&e, &e.inicio, destino, c) {
            vistas::abrir_en_navegador(&url);
        }
    }
    Popup::Cancelar
}

/// El shell no cargó: se reintenta; si se repite, se sale con un código que queda en kiosk.log.
pub fn fallo_de_carga(b: &Browser, codigo: i32, url: &str, texto: &str) {
    let Some(e) = estado() else { return };
    if codigo == ERR_ABORTED
        || politica::clasificar(&e.origen, &e.inicio, url, "") != Clase::Interno
    {
        return; // lo canceló la política, o es otra cosa
    }
    let n = e.fallos.get() + 1;
    e.fallos.set(n);
    eprintln!("solh-visor: no se pudo cargar el shell desde {} (intento {n}/{MAX_FALLOS_CARGA}): {texto} ({codigo})", politica::resumen(url));
    if n >= MAX_FALLOS_CARGA {
        terminar_con(SALIDA_CARGA);
    } else {
        let b = b.clone();
        vistas::en_ui_despues(1000, move || b.reload());
    }
}

/// El proceso de dibujo del shell terminó mal: se recarga; si se repite, se sale con un código que queda en kiosk.log.
pub fn proceso_cayo(b: &Browser, status: TerminationStatus) {
    let Some(e) = estado() else { return };
    eprintln!(
        "solh-visor: el proceso de dibujo terminó ({}).",
        *status.as_ref() as i32
    );
    let ahora = Instant::now();
    let mut caidas = e.caidas.borrow_mut();
    caidas.retain(|t| ahora.duration_since(*t) < VENTANA_CAIDAS);
    caidas.push(ahora);
    if caidas.len() > MAX_CAIDAS {
        drop(caidas);
        eprintln!("solh-visor: el proceso de dibujo cae sin parar; se cierra el visor para que la sesión lo reinicie.");
        terminar_con(SALIDA_PROCESO_WEB);
    } else {
        drop(caidas);
        b.reload();
    }
}

/// Guion del shell, al empezar la carga: sin GPU el shell apaga los desenfoques (por software se recalculan en cada repintado sobre el único hilo de la página).
const SCRIPT_SIN_GPU: &str = "(() => { const marcar = () => document.documentElement?.setAttribute('data-gpu', '0'); marcar(); document.addEventListener('DOMContentLoaded', marcar, { once: true }); })();";

/// Empieza la carga del marco principal del shell.
pub fn empieza(f: &Frame) {
    // El shell empieza de cero (arranque o F5): las vistas superpuestas de la carga anterior se esconden hasta que pida mostrarlas.
    vistas::ocultar_todas();
    // Its open file pickers are gone too: the pages waiting on them get a cancel.
    crate::dialogo_archivos::cancelar_todos();
    crate::imprimir::cancelar_todos();
    crate::dialogo_salir::cancelar_todos();
    crate::dialogo_clave::cancelar_todos();
    if !crate::gpu::usar_gpu() && es_del_shell(f) {
        f.execute_java_script(Some(&cs(SCRIPT_SIN_GPU)), None, 0);
    }
}

/// El shell puede leer y escribir el portapapeles (menú «Pegar» de la Terminal y del Editor): solo ese permiso y solo desde el origen de la sesión.
pub fn permiso_permitido(origen: &str, pedidos: u32) -> bool {
    pedidos == sys::cef_permission_request_types_t::CEF_PERMISSION_TYPE_CLIPBOARD as u32
        && estado().is_some_and(|e| e.origen.es_de(origen))
}

/// Las versiones que denegaban el permiso dejaron el bloqueo guardado en el perfil, y con él Chromium rechaza sin preguntar: se vuelve al valor por omisión
/// para que decida [`permiso_permitido`].
fn olvidar_bloqueo_del_portapapeles(ctx: &RequestContext, origen: &Origen) {
    let url = cs(&origen.base());
    ctx.set_content_setting(
        Some(&url),
        Some(&url),
        ContentSettingTypes::CLIPBOARD_READ_WRITE,
        ContentSettingValues::DEFAULT,
    );
}

fn es_del_shell(f: &Frame) -> bool {
    let Some(e) = estado() else { return false };
    politica::clasificar(
        &e.origen,
        &e.inicio,
        &CefString::from(&f.url()).to_string(),
        "",
    ) == Clase::Interno
}

/// Terminó de cargar el marco principal del shell: se pone al día el contador de fallos y se inyecta el guion del tema y del foco.
pub fn cargado(f: &Frame) {
    let Some(e) = estado() else { return };
    e.fallos.set(0);
    let origen = f.url();
    let origen = CefString::from(&origen).to_string();
    let Ok(u) = url::Url::parse(&origen) else {
        return;
    };
    if !es_del_shell(f) {
        return;
    }
    let origen_js = motor::literal_js(&u.origin().ascii_serialization());
    let script = format!(
        r#"(() => {{
            if (location.origin !== {origen_js} || window.__solhVisorListo) return;
            window.__solhVisorListo = true;
            const enviar = (canal, datos) => {{ try {{ window.__solhVisor(canal, datos); }} catch {{}} }};
            const raiz = document.documentElement;
            const tema = () => enviar('tema', ['claro', 'lh'].includes(raiz.dataset.tema) ? 'claro' : 'oscuro');
            new MutationObserver(tema).observe(raiz, {{ attributes: true, attributeFilter: ['data-tema'] }});
            tema();
            addEventListener('pointerdown', () => enviar('foco-shell', ''), true);
        }})();"#
    );
    f.execute_java_script(Some(&cs(&script)), None, 0);
}

/// Teclas del visor: F5 y Ctrl+R recargan (en `--dev` es la forma de ver un cambio del shell); Ctrl+Mayús+R y Mayús+F5, sin caché. `true` si la tecla es del visor.
pub fn tecla(b: &Browser, tecla: i32, modificadores: u32) -> bool {
    const MAYUS: u32 = 1 << 1;
    const CTRL: u32 = 1 << 2;
    const F5: i32 = 0x74;
    const R: i32 = 0x52;
    let (ctrl, mayus) = (modificadores & CTRL != 0, modificadores & MAYUS != 0);
    if tecla == F5 || (ctrl && tecla == R) {
        if mayus && (ctrl || tecla == F5) {
            b.reload_ignore_cache();
        } else {
            b.reload();
        }
        return true;
    }
    false
}

/// Lo que el shell manda por el puente (ya verificado que viene de su marco principal).
pub fn puente(canal: &str, datos: &str) {
    match canal {
        "solh" => webapps::mensaje(datos),
        "navegador" => navegador::mensaje(datos),
        "archivos" => crate::dialogo_archivos::mensaje(datos),
        "imprimir" => crate::imprimir::mensaje(datos),
        "salir" => crate::dialogo_salir::mensaje(datos),
        "clave" => crate::dialogo_clave::mensaje(datos),
        "tema" => match datos {
            "oscuro" => vistas::tema(true),
            "claro" => vistas::tema(false),
            _ => {}
        },
        // El primer clic en el shell mientras una vista superpuesta tiene el teclado: el visor mueve el foco.
        "foco-shell" => {
            if !vistas::shell_tiene_foco() {
                vistas::enfocar_shell();
            }
        }
        _ => registrar(format!("puente: canal desconocido «{canal}»")),
    }
}

// ───────────────────────────── ventana ─────────────────────────────

/// Tamaño del rectángulo que abarcan los monitores, dados como (x, y, ancho, alto). Solo cuenta desde el origen: el acomodo de SOLH siempre empieza en 0,0.
fn tamano_total(monitores: &[(i32, i32, i32, i32)]) -> Option<(i32, i32)> {
    let ancho = monitores.iter().map(|(x, _, w, _)| x.max(&0) + w).max()?;
    let alto = monitores.iter().map(|(_, y, _, h)| y.max(&0) + h).max()?;
    (ancho > 0 && alto > 0).then_some((ancho, alto))
}

/// El tamaño de todos los monitores juntos (`tamano_total` con los de CEF).
fn tamano_de_todas_las_salidas() -> Option<Size> {
    let mut pantallas = vec![None; display_get_count()];
    display_get_alls(Some(&mut pantallas));
    let medidas: Vec<(i32, i32, i32, i32)> = pantallas
        .iter()
        .flatten()
        .map(|d| d.bounds())
        .map(|b| (b.x, b.y, b.width, b.height))
        .collect();
    tamano_total(&medidas).map(|(width, height)| Size { width, height })
}

/// Cuánto se espera a que los monitores dejen de cambiar antes de volver a mostrar la ventana: el servicio de pantallas los acomoda en 2 s como mucho.
const ESPERA_REUBICAR: Duration = Duration::from_millis(2500);
/// Veces seguidas que se vuelve a mostrar la ventana sin conseguir el tamaño total (para no parpadear sin fin si el compositor no lo permite).
const MAX_REUBICAR: u32 = 4;

thread_local! {
    static INICIO: Instant = Instant::now();
    static GENERACION: Cell<u32> = const { Cell::new(0) };
    static REINTENTOS: Cell<u32> = const { Cell::new(0) };
}

/// La ventana cambió de tamaño: si ya no abarca todos los monitores (labwc la achica cuando desaparece la salida donde estaba, o al despertar un monitor que vuelve
/// como nuevo), se pide el tamaño total y, cuando pasan [`ESPERA_REUBICAR`] sin cambios, se la oculta y se vuelve a mostrar: labwc la trata como nueva y le aplica la regla
/// de `rc.xml` (en 0,0 y al fondo).
fn ventana_cambio(w: &Window) {
    // Oculta por el bloqueo: mostrarla para reubicarla la destaparía antes de tiempo. Al desbloquear se vuelve a llamar.
    if OCULTA_POR_BLOQUEO.with(Cell::get) {
        return;
    }
    let Some(total) = tamano_de_todas_las_salidas() else {
        return;
    };
    let tam = w.bounds();
    if (tam.width, tam.height) == (total.width, total.height) {
        REINTENTOS.with(|r| r.set(0));
        return;
    }
    w.set_size(Some(&total));
    if INICIO.with(|i| i.elapsed()) < ESPERA_REUBICAR
        || REINTENTOS.with(|r| r.get()) >= MAX_REUBICAR
    {
        return;
    }
    reubicar_despues(w);
}

/// Cuando pasan [`ESPERA_REUBICAR`] sin otro pedido, oculta la ventana y la vuelve a mostrar: labwc la trata como nueva y la pone en 0,0 abarcando todos los
/// monitores. Un pedido nuevo reemplaza al anterior (solo cuenta el último).
fn reubicar_despues(w: &Window) {
    let g = GENERACION.with(|g| {
        g.set(g.get() + 1);
        g.get()
    });
    let w = w.clone();
    vistas::en_ui_despues(ESPERA_REUBICAR.as_millis() as i64, move || {
        if GENERACION.with(|x| x.get()) == g
            && w.is_closed() == 0
            && !OCULTA_POR_BLOQUEO.with(Cell::get)
        {
            REINTENTOS.with(|r| r.set(r.get() + 1));
            w.hide();
            w.show();
        }
    });
}

/// Cada cuánto se revisan los monitores. CEF Views no avisa cuando se conecta uno, y labwc no agranda la ventana cuando vuelve un monitor que se había ido (el de la
/// AMD por HDMI se desconecta al apagarse por inactividad): sin esta revisión `ventana_cambio` no se entera y ese monitor queda en negro.
const REVISAR_MONITORES_MS: i64 = 2000;

/// Cada cuánto se revisa mientras la pantalla está bloqueada: es lo que tarda, como mucho, en volver a verse el escritorio al desbloquear. Solo lee `/proc/locks`.
const REVISAR_BLOQUEADA_MS: i64 = 300;

thread_local! {
    static ULTIMO_TOTAL: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    /// La ventana está oculta porque la pantalla está bloqueada (ver [`vigilar_monitores`]).
    static OCULTA_POR_BLOQUEO: Cell<bool> = const { Cell::new(false) };
    /// Durante el bloqueo en curso, los monitores se durmieron o cambiaron (ver [`salidas_tocadas`]).
    static TOCADAS_EN_BLOQUEO: Cell<bool> = const { Cell::new(false) };
}

/// ¿Hay un bloqueo de pantalla en curso? `solh-sesion` tiene tomado `acceso.lock` (flock exclusivo) mientras dura (`bloquear`, en `sesion/src/acceso.rs`). Se mira
/// en `/proc/locks` en vez de intentar tomarlo: aunque fuera un instante, un bloqueo que empezara justo entonces creería que ya hay otro y no se mostraría.
fn pantalla_bloqueada() -> bool {
    use std::os::unix::fs::MetadataExt;
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let Ok(m) = std::fs::metadata(dir.join("acceso.lock")) else {
        return false;
    };
    std::fs::read_to_string("/proc/locks").is_ok_and(|l| tomado_con_flock(&l, m.dev(), m.ino()))
}

/// Número mayor y menor de un `st_dev` (la codificación de glibc, la misma que `major()` y `minor()`).
fn mayor_menor(dispositivo: u64) -> (u64, u64) {
    let mayor = ((dispositivo >> 32) & 0xffff_f000) | ((dispositivo >> 8) & 0x0fff);
    let menor = ((dispositivo >> 12) & 0xffff_ff00) | (dispositivo & 0xff);
    (mayor, menor)
}

/// ¿Alguna línea de `/proc/locks` es un `FLOCK` sobre ese archivo? Cada línea es «n: [->] FLOCK ADVISORY WRITE pid mayor:menor:inodo …», con mayor y menor en
/// hexadecimal; `->` marca a quien espera el cerrojo.
fn tomado_con_flock(locks: &str, dispositivo: u64, inodo: u64) -> bool {
    let (mayor, menor) = mayor_menor(dispositivo);
    let archivo = format!("{mayor:02x}:{menor:02x}:{inodo}");
    locks.lines().any(|l| {
        let mut c = l.split_whitespace().skip(1).filter(|c| *c != "->");
        c.next() == Some("FLOCK") && c.nth(3) == Some(archivo.as_str())
    })
}

/// ¿Es `actual` distinto del último tamaño total visto? Lo guarda como el último. Sin monitores (todos dormidos) no hay a qué ajustar la ventana: no cuenta como cambio.
fn total_nuevo(ultimo: &Cell<Option<(i32, i32)>>, actual: Option<(i32, i32)>) -> bool {
    let Some(actual) = actual else { return false };
    ultimo.replace(Some(actual)) != Some(actual)
}

/// Mientras la pantalla está bloqueada, ¿los monitores dejaron de verse como antes? Quedarse sin ninguno (todos dormidos) cuenta, a diferencia de
/// [`total_nuevo`]: al despertar vuelve el mismo total, pero labwc dejó la ventana en un solo monitor y hay que reubicarla al desbloquear.
fn salidas_tocadas(ultimo: Option<(i32, i32)>, actual: Option<(i32, i32)>) -> bool {
    actual != ultimo
}

/// Revisa los monitores y, solo si cambiaron, vuelve a ajustar la ventana. Llamar a `ventana_cambio` en cada vuelta renovaría su espera y nunca la reubicaría.
///
/// También oculta la ventana mientras la pantalla está bloqueada: Chromium marca ocultas sus páginas, deja de dibujar y se pausan los sondeos que respetan la
/// visibilidad (el panel pide `/api/sistema` cada 2 s, y con eso `solhd` mide la GPU). Al desbloquear la vuelve a mostrar; labwc la trata como nueva y la
/// reubica con la regla de `rc.xml`, como en `ventana_cambio`.
fn vigilar_monitores() {
    let total = tamano_de_todas_las_salidas().map(|s| (s.width, s.height));
    let antes = ULTIMO_TOTAL.with(Cell::get);
    let cambio = ULTIMO_TOTAL.with(|u| total_nuevo(u, total));
    let bloqueada = pantalla_bloqueada();
    if let Some(w) = vistas::ventana().filter(|w| w.is_closed() == 0) {
        let estaba = OCULTA_POR_BLOQUEO.with(|o| o.replace(bloqueada));
        if bloqueada && !estaba {
            TOCADAS_EN_BLOQUEO.with(|t| t.set(false));
            w.hide();
        }
        if bloqueada && salidas_tocadas(antes, total) {
            TOCADAS_EN_BLOQUEO.with(|t| t.set(true));
        }
        if !bloqueada && (estaba || cambio) {
            // Una disposición nueva vuelve a tener todos sus intentos, aunque los de otro despertar se hayan agotado.
            REINTENTOS.with(|r| r.set(0));
            if estaba {
                w.show();
            }
            ventana_cambio(&w);
        }
        // Si los monitores se durmieron o cambiaron durante el bloqueo, CEF sigue creyendo que la ventana los abarca a todos y `ventana_cambio` no la
        // reubica; labwc, en cambio, la dejó en uno solo. Se la reubica igual, como cuando cambia la distribución. Si al desbloquear todavía no hay
        // monitores (siguen despertando), queda pendiente hasta que aparezcan: reubicarla sin ninguno no serviría.
        if !bloqueada && total.is_some() && TOCADAS_EN_BLOQUEO.with(|t| t.replace(false)) {
            reubicar_despues(&w);
        }
    }
    let espera = if bloqueada {
        REVISAR_BLOQUEADA_MS
    } else {
        REVISAR_MONITORES_MS
    };
    vistas::en_ui_despues(espera, vigilar_monitores);
}

wrap_window_delegate! {
    struct Escritorio {
        vista: RefCell<Option<BrowserView>>,
    }

    impl ViewDelegate {
        // labwc limita el tamaño que pide una ventana a un solo monitor; el mínimo no se recorta (era `set_size_request` en GTK).
        fn preferred_size(&self, _view: Option<&mut View>) -> Size {
            tamano_de_todas_las_salidas().unwrap_or(Size { width: 1280, height: 720 })
        }

        fn minimum_size(&self, _view: Option<&mut View>) -> Size {
            tamano_de_todas_las_salidas().unwrap_or_default()
        }
    }

    impl PanelDelegate {}

    impl WindowDelegate {
        fn window_runtime_style(&self) -> RuntimeStyle {
            RuntimeStyle::ALLOY
        }

        fn on_window_created(&self, window: Option<&mut Window>) {
            let vista = self.vista.borrow();
            let (Some(ventana), Some(vista)) = (window, vista.as_ref()) else { return };
            ventana.add_child_view(Some(&mut View::from(vista)));
            View::from(&*ventana).set_background_color(AZUL);
            ventana.set_title(Some(&cs("SOLH")));
            INICIO.with(|_| ());
            // Sin información de pantallas (no debería pasar), pantalla completa en un monitor.
            match tamano_de_todas_las_salidas() {
                Some(t) => ventana.set_size(Some(&t)),
                None => ventana.set_fullscreen(1),
            }
            ventana.show();
            vistas::fijar_ventana(Some(ventana.clone()));
            vistas::enfocar_shell();
            vigilar_monitores();
            // Al arrancar, los monitores pueden reacomodarse después de que labwc colocó la ventana: queda corrida aunque su tamaño total sea el correcto, y el cliente
            // no puede saber su posición (Wayland). Con varios monitores se la vuelve a mostrar una vez, para que se aplique otra vez la regla de `rc.xml`.
            if display_get_count() > 1 {
                reubicar_despues(ventana);
            }
        }

        fn on_window_destroyed(&self, _window: Option<&mut Window>) {
            *self.vista.borrow_mut() = None;
            vistas::soltar_todo();
            vistas::fijar_ventana(None);
            quit_message_loop();
        }

        fn on_window_bounds_changed(&self, window: Option<&mut Window>, _new_bounds: Option<&Rect>) {
            if let Some(w) = window {
                ventana_cambio(w);
            }
        }

        // Al desbloquear (la pantalla de acceso) el foco vuelve a la ventana: el teclado sigue llegando al shell.
        fn on_window_activation_changed(&self, _window: Option<&mut Window>, active: ::std::os::raw::c_int) {
            if active != 0 {
                vistas::enfocar_shell();
            }
        }

        // La ventana se cierra cuando sus navegadores (el shell y las vistas superpuestas) terminaron de cerrarse.
        fn can_close(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            vistas::todo_cerrado() as _
        }

        fn is_frameless(&self, _window: Option<&mut Window>) -> ::std::os::raw::c_int {
            1
        }

        fn linux_window_properties(&self, _window: Option<&mut Window>, properties: Option<&mut LinuxWindowProperties>) -> ::std::os::raw::c_int {
            let Some(p) = properties else { return 0 };
            p.wayland_app_id = motor::texto_para_cef(APP_ID);
            p.wm_class_class = motor::texto_para_cef(APP_ID);
            p.wm_class_name = motor::texto_para_cef(APP_ID);
            1
        }
    }
}

// ───────────────────────────── Alt+Tab y señales ─────────────────────────────

// Alt+Tab: labwc ejecuta `solh-visor --alt-tab [atras]`, que manda SIGUSR1 (adelante) o SIGUSR2 (atrás) a este proceso. El manejador solo escribe un byte en un pipe
// (lo único seguro dentro de una señal); un hilo lo lee y pide al hilo de interfaz que traiga el escritorio al frente (la ventana activa podía ser el Navegador SOLH) y
// avise al shell, que muestra el selector de ventanas (`shell/alternador.js`). Sin sondeos: no hay temporizadores despertando el proceso.
static PIPE: AtomicI32 = AtomicI32::new(-1);
/// Byte del tubo para una señal de terminar: 100 + la señal. Los bytes 1 y 2 son de Alt+Tab (y SIGINT es la señal 2: sin el desplazamiento se confundirían).
const BASE_SENAL: u8 = 100;
/// Byte del tubo para Alt+F4 sobre el escritorio (SIGURG).
const CERRAR_VENTANA: u8 = 3;

extern "C" fn anotar_alt_tab(n: libc::c_int) {
    let fd = PIPE.load(Ordering::Relaxed);
    if fd >= 0 {
        let b: u8 = match n {
            libc::SIGUSR2 => 2,
            libc::SIGURG => CERRAR_VENTANA,
            _ => 1,
        };
        // SAFETY: `write` es seguro dentro de un manejador de señales (async-signal-safe); `b` vive durante la llamada y se escribe 1 byte.
        unsafe { libc::write(fd, (&b as *const u8).cast(), 1) };
    }
}

/// SIGTERM o SIGINT: igual que Alt+Tab, el manejador solo escribe un byte (`BASE_SENAL` + la señal) en el tubo.
extern "C" fn anotar_senal(n: libc::c_int) {
    let fd = PIPE.load(Ordering::Relaxed);
    if fd >= 0 {
        let b = BASE_SENAL + n as u8;
        // SAFETY: `write` es seguro dentro de un manejador de señales (async-signal-safe); `b` vive durante la llamada y se escribe 1 byte.
        unsafe { libc::write(fd, (&b as *const u8).cast(), 1) };
    }
}

/// En el hilo de interfaz: escritorio al frente y aviso al shell. `desdeFuera`: el foco lo tenía otra ventana (el shell elige distinto la primera opción).
fn alt_tab(atras: bool) {
    let Some(w) = vistas::ventana() else { return };
    let desde_fuera = w.is_active() == 0;
    w.activate();
    w.bring_to_top();
    vistas::enfocar_shell();
    vistas::evento(
        "alt-tab",
        &serde_json::json!({ "atras": atras, "desdeFuera": desde_fuera }),
        false,
    );
}

/// Cierra la ventana con limpieza y deja el código de salida (el de una señal es 128 + la señal).
fn terminar_con(codigo: i32) {
    if let Some(e) = estado() {
        e.salida.set(codigo);
    }
    match vistas::ventana() {
        Some(w) => w.close(),
        None => quit_message_loop(),
    }
}

/// Crea el pipe, el hilo que lo escucha y los manejadores de SIGUSR1, SIGUSR2, SIGTERM y SIGINT. Va después de iniciar CEF, que instala los suyos.
fn preparar_senales() {
    let mut fds = [0 as libc::c_int; 2];
    // SAFETY: `fds` tiene espacio para los dos descriptores que escribe `pipe2`.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        eprintln!("solh-visor: no se pudo preparar Alt+Tab (pipe).");
        return;
    }
    let lectura = fds[0];
    PIPE.store(fds[1], Ordering::Relaxed);
    std::thread::spawn(move || loop {
        let mut b = 0u8;
        // SAFETY: `lectura` es el extremo de lectura del pipe, que no se cierra nunca; `b` vive durante la llamada y se lee 1 byte.
        let n = unsafe { libc::read(lectura, (&mut b as *mut u8).cast(), 1) };
        if n == 1 {
            match b {
                1 | 2 => vistas::en_ui(move || alt_tab(b == 2)),
                CERRAR_VENTANA => vistas::en_ui(|| {
                    vistas::evento("cerrar-ventana", &serde_json::json!({}), false)
                }),
                b if b > BASE_SENAL => {
                    vistas::en_ui(move || terminar_con(128 + (b - BASE_SENAL) as i32))
                }
                _ => {}
            }
        } else if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
        {
            continue;
        } else {
            break;
        }
    });
    // SAFETY: los manejadores son `extern "C" fn(c_int)` y solo hacen operaciones seguras en una señal (leer un atómico y `write`).
    unsafe {
        libc::signal(
            libc::SIGUSR1,
            anotar_alt_tab as *const () as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGUSR2,
            anotar_alt_tab as *const () as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGURG,
            anotar_alt_tab as *const () as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGTERM,
            anotar_senal as *const () as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGINT,
            anotar_senal as *const () as libc::sighandler_t,
        );
    }
}

wrap_browser_process_handler! {
    struct Principal;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            let Some(e) = estado() else { return };
            preparar_senales();
            if let Some(g) = request_context_get_global_context() {
                motor::activar_ortografia(&g);
                olvidar_bloqueo_del_portapapeles(&g, &e.origen);
            }
            let mut marca = motor::marca_shell();
            let vista = vistas::nueva_vista(Rol::Escritorio, &e.inicio, None, AZUL, marca.as_mut());
            vistas::fijar_shell(vista.clone());
            let mut escritorio = Escritorio::new(RefCell::new(vista));
            window_create_top_level(Some(&mut escritorio));
            // Lo que llega de fuera del escritorio (`xdg-open`, `solh-sesion navegador`) entra por el socket del navegador.
            navegador::escuchar();
        }
    }
}

pub fn ejecutar() -> i32 {
    // Sin huérfanos: si solh-sesion (quien nos lanzó) muere, el visor recibe SIGTERM. Los procesos de CEF terminan solos al caer su visor.
    // SAFETY: `prctl(PR_SET_PDEATHSIG)` y `getppid` no reciben punteros ni tocan memoria del proceso.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
        if libc::getppid() == 1 {
            return 1;
        }
    }
    let url = std::env::var("SOLH_VISOR_URL")
        .ok()
        .filter(|u| !u.is_empty())
        .or_else(|| std::env::args().nth(1));
    std::env::remove_var("SOLH_VISOR_URL");
    let Some(url) = url else {
        eprintln!("solh-visor: falta la dirección de sesión (SOLH_VISOR_URL).");
        return SALIDA_SIN_DIRECCION;
    };
    let origen = match Origen::de_url(&url) {
        Ok(o) => o,
        Err(m) => {
            eprintln!("solh-visor: {m}");
            return SALIDA_SIN_DIRECCION;
        }
    };
    let estado = std::rc::Rc::new(Estado {
        origen,
        token: token_de(&url),
        inicio: url,
        fallos: Cell::new(0),
        caidas: RefCell::new(Vec::new()),
        salida: Cell::new(0),
    });
    ESTADO.with(|e| *e.borrow_mut() = Some(estado.clone()));
    let perfil = vistas::datos_dir();
    let raiz = perfil
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| perfil.clone());
    if !vistas::carpeta_privada(&raiz) || !vistas::carpeta_privada(&perfil) {
        eprintln!("solh-visor: no se pudieron crear las carpetas de datos ({}); el almacenamiento no persistirá.", perfil.display());
    }
    let r = motor::ejecutar(
        Principal::new(),
        Arranque {
            datos: raiz,
            cache_global: Some(perfil),
            sin_ventana: false,
            fondo: AZUL,
        },
    );
    if r != 0 {
        return SALIDA_SIN_GRAFICOS;
    }
    estado.salida.get()
}
