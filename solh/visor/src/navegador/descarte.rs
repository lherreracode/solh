//! Descarte de pestañas ocultas: una pestaña que lleva mucho rato sin verse suelta su página (y con ella su proceso de dibujo y su memoria) y se
//! vuelve a cargar, desde la misma dirección, cuando el usuario regresa a ella. La entrada de `PESTANAS` se conserva (título, ícono, dirección, zoom),
//! así que el shell la sigue viendo en la barra.
//!
//! Se descarta solo lo que se puede recargar sin perder nada importante: nunca una pestaña privada, cargando, con ventanas hijas (`window.opener`),
//! ni los sitios de video, música y llamadas (CEF no informa si una página está sonando, así que se protegen por sitio).
//! `SOLH_VISOR_DESCARTE_MIN` fija los minutos de inactividad (30 por omisión; 0 lo apaga) y `SOLH_VISOR_DESCARTE_EXCEPTO` agrega sitios protegidos
//! (separados por comas).
use super::*;

/// Estado de la página de una pestaña respecto del descarte.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub(super) enum Descarte {
    /// La página existe (o se está creando).
    #[default]
    No,
    /// Se pidió cerrar la vista y CEF todavía no avisó que terminó: hasta entonces no se puede crear otra con la misma clave.
    Cerrando,
    /// Sin página: se recrea al mostrarse.
    Descartada,
}

const MINUTOS_POR_OMISION: u64 = 30;
/// Cada cuánto se revisan las pestañas, y cuántas se descartan por vuelta (para no cerrar muchas vistas de golpe).
const REVISION_MS: i64 = 60_000;
const POR_VUELTA: usize = 2;

/// Sitios (y sus subdominios) que no se descartan: pueden estar sonando o en una llamada sin que el visor lo sepa.
const PROTEGIDOS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "spotify.com",
    "soundcloud.com",
    "deezer.com",
    "twitch.tv",
    "vimeo.com",
    "netflix.com",
    "primevideo.com",
    "disneyplus.com",
    "meet.google.com",
    "teams.microsoft.com",
    "teams.live.com",
    "zoom.us",
    "discord.com",
    "web.whatsapp.com",
];

thread_local! {
    static ARMADO: Cell<bool> = const { Cell::new(false) };
}

fn umbral() -> Option<Duration> {
    let minutos = std::env::var("SOLH_VISOR_DESCARTE_MIN")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(MINUTOS_POR_OMISION);
    (minutos > 0).then(|| Duration::from_secs(minutos * 60))
}

fn extras() -> Vec<String> {
    std::env::var("SOLH_VISOR_DESCARTE_EXCEPTO")
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn protegido(host: &str, extras: &[String]) -> bool {
    let host = host.to_ascii_lowercase();
    let coincide = |sitio: &str| {
        host == sitio
            || host
                .strip_suffix(sitio)
                .is_some_and(|resto| resto.ends_with('.'))
    };
    PROTEGIDOS.iter().any(|s| coincide(s)) || extras.iter().any(|s| coincide(s))
}

/// ¿Esta pestaña se puede descartar ahora? `hay_hijas`: otra pestaña la tiene de origen; `vista_viva`: su vista existe.
fn candidata(
    e: &Pestana,
    hay_hijas: bool,
    vista_viva: bool,
    ahora: Instant,
    umbral: Duration,
    extras: &[String],
) -> bool {
    let Some(oculta) = e.oculta_desde else {
        return false;
    };
    e.descarte == Descarte::No
        && vista_viva
        && e.url_inicial.is_none()
        && e.por_mostrar.is_none()
        && !e.privada
        && !e.cargando
        && e.origen.is_empty()
        && !hay_hijas
        && ahora.saturating_duration_since(oculta) >= umbral
        && web(&e.url).is_some()
        && !protegido(&host_de(&e.url), extras)
}

fn revisar() {
    let Some(umbral) = umbral() else { return };
    let extras = extras();
    let ahora = Instant::now();
    let ids: Vec<String> = PESTANAS.with(|p| {
        let p = p.borrow();
        p.iter()
            .filter(|(id, e)| {
                let hay_hijas = p.values().any(|o| o.origen == **id);
                let viva = vistas::buscar(&clave(id)).is_some();
                candidata(e, hay_hijas, viva, ahora, umbral, &extras)
            })
            .map(|(id, _)| id.clone())
            .take(POR_VUELTA)
            .collect()
    });
    for id in ids {
        descartar(&id);
    }
}

/// Cierra la vista de la pestaña y deja la entrada para recrearla después. Hasta que CEF avise (`cerrada`) la pestaña queda en `Cerrando`.
fn descartar(id: &str) {
    registrar(format!(
        "navegador: se descarta la pestaña {id} por inactividad; se recarga al volver a ella."
    ));
    con_pestana(id, |e| {
        e.descarte = Descarte::Cerrando;
        e.cargando = false;
        e.oculta_desde = None;
    });
    negar_medios_de(id, None, false);
    vistas::cerrar(&clave(id));
}

/// CEF terminó de cerrar la vista de una pestaña en `Cerrando`. Si el usuario ya la pidió mientras tanto, se recrea ahora.
pub(super) fn cerrada(id: &str) {
    let pedida = PESTANAS.with(|p| {
        p.borrow_mut().get_mut(id).map(|e| {
            e.descarte = Descarte::Descartada;
            e.por_mostrar.is_some()
        })
    });
    if pedida == Some(true) {
        reabrir(id);
    }
}

/// Recrea la página de una pestaña descartada, con la dirección que tenía. Sin efecto si la pestaña no está descartada.
pub(super) fn reabrir(id: &str) {
    let datos = PESTANAS.with(|p| {
        p.borrow_mut()
            .get_mut(id)
            .filter(|e| e.descarte == Descarte::Descartada)
            .map(|e| {
                e.descarte = Descarte::No;
                (e.url.clone(), e.privada)
            })
    });
    if let Some((url, privada)) = datos {
        registrar(format!("navegador: se recarga la pestaña {id} descartada."));
        super::crear(id, &url, privada);
    }
}

/// Pone en marcha la revisión periódica (una sola vez) si hay un límite. Se detiene sola cuando no quedan pestañas.
pub(super) fn armar() {
    if umbral().is_none() || ARMADO.with(|a| a.replace(true)) {
        return;
    }
    programar();
}

fn programar() {
    vistas::en_ui_despues(REVISION_MS, || {
        revisar();
        if PESTANAS.with(|p| p.borrow().is_empty()) {
            ARMADO.with(|a| a.set(false));
        } else {
            programar();
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const UMBRAL: Duration = Duration::from_secs(30 * 60);

    fn oculta(url: &str) -> (Pestana, Instant) {
        let base = Instant::now();
        let e = Pestana {
            url: url.into(),
            oculta_desde: Some(base),
            ..Default::default()
        };
        (e, base + UMBRAL)
    }

    #[test]
    fn descarta_una_pagina_web_oculta_tras_el_umbral() {
        let (e, ahora) = oculta("https://ejemplo.org/a");
        assert!(candidata(&e, false, true, ahora, UMBRAL, &[]));
    }

    #[test]
    fn no_descarta_antes_del_umbral() {
        let (e, ahora) = oculta("https://ejemplo.org/a");
        let antes = ahora - Duration::from_secs(1);
        assert!(!candidata(&e, false, true, antes, UMBRAL, &[]));
    }

    #[test]
    fn no_descarta_la_que_se_ve_o_nunca_se_mostro() {
        let (mut e, ahora) = oculta("https://ejemplo.org/a");
        e.oculta_desde = None;
        assert!(!candidata(&e, false, true, ahora, UMBRAL, &[]));
    }

    #[test]
    fn no_descarta_privadas_cargando_ni_con_ventanas_hijas() {
        let (mut e, ahora) = oculta("https://ejemplo.org/a");
        e.privada = true;
        assert!(!candidata(&e, false, true, ahora, UMBRAL, &[]));
        e.privada = false;
        e.cargando = true;
        assert!(!candidata(&e, false, true, ahora, UMBRAL, &[]));
        e.cargando = false;
        assert!(!candidata(&e, true, true, ahora, UMBRAL, &[]));
        e.origen = "v1".into();
        assert!(!candidata(&e, false, true, ahora, UMBRAL, &[]));
    }

    #[test]
    fn no_descarta_sin_vista_ni_ya_descartadas() {
        let (mut e, ahora) = oculta("https://ejemplo.org/a");
        assert!(!candidata(&e, false, false, ahora, UMBRAL, &[]));
        e.descarte = Descarte::Cerrando;
        assert!(!candidata(&e, false, true, ahora, UMBRAL, &[]));
    }

    #[test]
    fn no_descarta_lo_que_no_es_web() {
        for url in ["about:blank", "data:text/html,hola", "file:///tmp/a.html"] {
            let (e, ahora) = oculta(url);
            assert!(!candidata(&e, false, true, ahora, UMBRAL, &[]), "{url}");
        }
    }

    #[test]
    fn protege_video_musica_y_llamadas_con_sus_subdominios() {
        for url in [
            "https://www.youtube.com/watch?v=1",
            "https://music.youtube.com/",
            "https://open.spotify.com/",
            "https://teams.microsoft.com/",
            "https://web.whatsapp.com/",
        ] {
            let (e, ahora) = oculta(url);
            assert!(!candidata(&e, false, true, ahora, UMBRAL, &[]), "{url}");
        }
    }

    #[test]
    fn el_nombre_parecido_no_cuenta_como_subdominio() {
        assert!(!protegido("notyoutube.com", &[]));
        assert!(protegido("YouTube.com", &[]));
        assert!(protegido("a.b.youtube.com", &[]));
    }

    #[test]
    fn las_excepciones_del_usuario_se_suman() {
        let extras = vec!["radio.example".to_string()];
        let (e, ahora) = oculta("https://en.radio.example/vivo");
        assert!(!candidata(&e, false, true, ahora, UMBRAL, &extras));
        assert!(candidata(&e, false, true, ahora, UMBRAL, &[]));
    }
}
