//! El protocolo entre el shell y el navegador del visor: las órdenes que manda `shell/navegador.js` (validadas, sin confiar en el contenido) y cómo se
//! interpreta lo que se escribe en la barra de direcciones. Lógica pura: se prueba sin GTK.
use crate::politica::web;
use serde_json::Value;
use url::Url;

/// La página de inicio y el buscador de la barra.
pub(crate) const INICIO: &str = "https://duckduckgo.com/?kl=ar-es";

/// Lo que se escribió en la barra: una dirección (con o sin esquema), un puerto local (`:5173` o `5173`) o, si no, una búsqueda en DuckDuckGo.
pub(crate) fn destino(texto: &str) -> Option<Url> {
    let texto = texto.trim();
    if texto.is_empty() || texto.chars().any(char::is_control) {
        return None;
    }
    if let Some(url) = web(texto) {
        return Some(url);
    }
    if texto.contains("://") {
        return None;
    }
    let puerto = texto.strip_prefix(':').unwrap_or(texto);
    if let Ok(puerto) = puerto.parse::<u16>() {
        return web(&format!("http://localhost:{puerto}/"));
    }
    let host = texto.split(['/', '?', '#']).next().unwrap_or_default();
    if !host.chars().any(char::is_whitespace)
        && (host.contains('.')
            || host == "localhost"
            || host.starts_with("localhost:")
            || host.starts_with('['))
        && !host.contains('@')
    {
        // El equipo propio va por HTTP: los servidores locales de desarrollo no suelen tener TLS.
        let local = host == "localhost"
            || host.starts_with("localhost:")
            || host.starts_with("127.0.0.1")
            || host.starts_with("[::1]");
        return web(&format!(
            "{}://{texto}",
            if local { "http" } else { "https" }
        ));
    }
    if Url::parse(texto).is_ok() {
        return None;
    }
    let mut busqueda = web(INICIO)?;
    busqueda.query_pairs_mut().append_pair("q", texto);
    Some(busqueda)
}

/// Identificador de pestaña: lo pone el shell (`s1`, `s2`…) o el visor para las que abre una página (`v1`…). Corto y sin nada raro: viaja en JSON y se usa como clave.
fn id_valido(id: &str) -> bool {
    (1..=16).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Accion {
    Atras,
    Adelante,
    Recargar,
    Detener,
    Inspector,
    /// Captura la página completa y la guarda en Descargas.
    Captura,
    ZoomMas,
    ZoomMenos,
    ZoomNormal,
}

/// Lista nativa independiente del rectángulo de la página.
#[derive(Debug, PartialEq)]
pub(crate) struct Sugerencias {
    pub version: u32,
    pub rect: [i32; 4],
    pub entradas: Vec<String>,
    pub seleccion: i32,
    pub colores: [u32; 3],
}

/// Lo que el shell pide, ya validado.
#[derive(Debug, PartialEq)]
pub(crate) enum Orden {
    /// Crea la pestaña (si no existe) y carga lo escrito, o la página de inicio.
    Abrir {
        pestana: String,
        url: Option<Url>,
        /// De incógnito.
        privada: bool,
    },
    /// Carga en la pestaña lo que se escribió en la barra (dirección o búsqueda).
    Ir {
        pestana: String,
        texto: String,
    },
    /// Pone la pestaña sobre el hueco de su ventana (y esconde la que estaba en ella). `escala`: el marco de dispositivo del shell está achicado a ese factor (1 sin marco); la página se
    /// dibuja con el mismo zoom, sumado al que eligió el usuario.
    Mostrar {
        pestana: String,
        x: f64,
        y: f64,
        ancho: f64,
        alto: f64,
        redondo: bool,
        enfocar: bool,
        escala: f64,
        /// La ventana del Navegador que la muestra: cada una tiene su propia pestaña a la vista.
        ventana: String,
    },
    Ocultar {
        ventana: String,
    },
    Enfocar {
        pestana: String,
    },
    Hacer {
        pestana: String,
        accion: Accion,
    },
    Cerrar {
        pestana: String,
    },
    /// Se cerró la última ventana: se sueltan todas las pestañas y el perfil.
    CerrarTodo,
    /// Pide el historial (para sugerir direcciones en la barra).
    Historial,
    Sugerencias {
        pestana: String,
        lista: Sugerencias,
    },
    CancelarDescarga {
        id: u32,
    },
    /// La respuesta del usuario al aviso de cámara o micrófono de una página.
    PermisoMedios {
        pedido: u32,
        permitir: bool,
    },
    /// Botón de la barra: permite o quita cámara y micrófono para el sitio de la pestaña.
    PermisoSitio {
        pestana: String,
        permitir: bool,
    },
}

/// Interpreta el mensaje del shell. No se confía en el contenido: pestañas con identificador válido, órdenes conocidas y medidas razonables.
pub(crate) fn interpretar(texto: &str) -> Option<Orden> {
    let v: Value = serde_json::from_str(texto).ok()?;
    let pestana = || {
        v.get("pestana")
            .and_then(Value::as_str)
            .filter(|p| id_valido(p))
            .map(str::to_string)
    };
    let ventana = || {
        v.get("ventana")
            .and_then(Value::as_str)
            .filter(|p| id_valido(p))
            .unwrap_or_default()
            .to_string()
    };
    Some(match v.get("orden")?.as_str()? {
        "abrir" => Orden::Abrir {
            privada: v.get("privada").and_then(Value::as_bool).unwrap_or(false),
            pestana: pestana()?,
            url: match v.get("url") {
                None | Some(Value::Null) => None,
                Some(u) => Some(web(u.as_str()?)?),
            },
        },
        "ir" => {
            let texto = v.get("texto")?.as_str()?;
            (texto.len() <= solh_comun::url_externa::MAX_URL).then_some(())?;
            Orden::Ir {
                pestana: pestana()?,
                texto: texto.to_string(),
            }
        }
        "mostrar" => {
            let n = |k: &str, min: f64, max: f64| {
                v.get(k)
                    .and_then(Value::as_f64)
                    .filter(|x| x.is_finite() && (min..=max).contains(x))
            };
            let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
            Orden::Mostrar {
                pestana: pestana()?,
                ventana: ventana(),
                x: n("x", -20000.0, 20000.0)?,
                y: n("y", -20000.0, 20000.0)?,
                ancho: n("ancho", 50.0, 20000.0)?,
                alto: n("alto", 50.0, 20000.0)?,
                redondo: b("redondo"),
                enfocar: b("enfocar"),
                // Sin `escala`, no hay marco; si viene, tiene que ser válida.
                escala: if v.get("escala").is_some() {
                    n("escala", 0.03, 1.0)?
                } else {
                    1.0
                },
            }
        }
        "ocultar" => Orden::Ocultar { ventana: ventana() },
        "enfocar" => Orden::Enfocar {
            pestana: pestana()?,
        },
        "cerrar" => Orden::Cerrar {
            pestana: pestana()?,
        },
        "cerrar-todo" => Orden::CerrarTodo,
        "historial" => Orden::Historial,
        "sugerencias" => {
            let numero = |k: &str, min: i64, max: i64| {
                v.get(k)?
                    .as_i64()
                    .filter(|n| (min..=max).contains(n))
                    .map(|n| n as i32)
            };
            let color = |k: &str| u32::try_from(v.get(k)?.as_u64()?).ok();
            let urls = v.get("entradas")?.as_array()?;
            if urls.len() > 5 {
                return None;
            }
            let entradas = urls
                .iter()
                .map(|u| {
                    let u = u.as_str()?;
                    (u.len() <= solh_comun::url_externa::MAX_URL
                        && !u.chars().any(char::is_control)
                        && web(u).is_some())
                    .then(|| u.to_string())
                })
                .collect::<Option<Vec<_>>>()?;
            let seleccion = numero("seleccion", -1, entradas.len() as i64 - 1)?;
            Orden::Sugerencias {
                pestana: pestana()?,
                lista: Sugerencias {
                    version: u32::try_from(v.get("version")?.as_u64()?).ok()?,
                    rect: [
                        numero("x", -20000, 20000)?,
                        numero("y", -20000, 20000)?,
                        numero("ancho", 50, 20000)?,
                        numero("alto", 24, 2000)?,
                    ],
                    entradas,
                    seleccion,
                    colores: [color("fondo")?, color("texto")?, color("resalte")?],
                },
            }
        }
        "cancelar-descarga" => Orden::CancelarDescarga {
            id: u32::try_from(v.get("id")?.as_u64()?).ok()?,
        },
        "permiso-medios" => Orden::PermisoMedios {
            pedido: u32::try_from(v.get("pedido")?.as_u64()?).ok()?,
            permitir: v.get("permitir")?.as_bool()?,
        },
        "permiso-sitio" => Orden::PermisoSitio {
            pestana: pestana()?,
            permitir: v.get("permitir")?.as_bool()?,
        },
        otra => Orden::Hacer {
            pestana: pestana()?,
            accion: match otra {
                "atras" => Accion::Atras,
                "adelante" => Accion::Adelante,
                "recargar" => Accion::Recargar,
                "detener" => Accion::Detener,
                "inspector" => Accion::Inspector,
                "captura" => Accion::Captura,
                "zoom-mas" => Accion::ZoomMas,
                "zoom-menos" => Accion::ZoomMenos,
                "zoom-normal" => Accion::ZoomNormal,
                _ => return None,
            },
        },
    })
}
