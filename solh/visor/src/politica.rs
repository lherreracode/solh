//! Política de navegación del visor: qué se queda dentro del escritorio, qué se abre en el Navegador SOLH y qué se descarta.
//!
//! Es lógica pura (sin GTK) para poder probarla sin entorno gráfico. El visor la consulta desde las señales de WebKitGTK que ven navegaciones de
//! marcos y ventanas nuevas; las solicitudes de recursos (imágenes, estilos, fuentes, multimedia, `fetch`) **no pasan por aquí**: WebKitGTK no las
//! trata como navegación, así que cargar un recurso remoto nunca abre el Navegador SOLH. Lo que limita a esos recursos es la política de contenido (CSP)
//! que ya manda `solhd`.
use url::{Host, Url};

/// Tope de longitud de una dirección que se entrega al Navegador SOLH.
pub const MAX_URL: usize = 8192;

/// Una dirección web navegable: `http` o `https`, con host y sin usuario ni contraseña. Es la regla del Navegador SOLH y de la vista web del Editor.
pub fn web(texto: &str) -> Option<Url> {
    let url = Url::parse(texto).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

/// Origen del escritorio (esquema, host y puerto de `solhd`): lo único que cuenta como navegación interna.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origen {
    esquema: String,
    host: Host<String>,
    puerto: u16,
}

impl Origen {
    /// Toma el origen de la dirección de sesión. Solo `http`/`https` con host.
    pub fn de_url(texto: &str) -> Result<Origen, String> {
        let u = Url::parse(texto)
            .map_err(|e| format!("La dirección del escritorio no es válida: {e}"))?;
        Origen::de_parseada(&u).ok_or_else(|| {
            "La dirección del escritorio debe ser http o https con host.".to_string()
        })
    }

    /// La dirección base del origen, sin ruta ni fragmento (nunca lleva el token).
    pub fn base(&self) -> String {
        format!("{}://{}:{}/", self.esquema, self.host, self.puerto)
    }

    /// ¿`texto` es una dirección de este mismo origen?
    pub fn es_de(&self, texto: &str) -> bool {
        Url::parse(texto)
            .ok()
            .and_then(|u| Origen::de_parseada(&u))
            .as_ref()
            == Some(self)
    }

    fn de_parseada(u: &Url) -> Option<Origen> {
        if !matches!(u.scheme(), "http" | "https") {
            return None;
        }
        Some(Origen {
            esquema: u.scheme().to_string(),
            host: u.host()?.to_owned(),
            puerto: u.port_or_known_default()?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motivo {
    Invalida,
    Larga,
    EsquemaNoPermitido,
    ConCredenciales,
    ContieneSesion,
}

impl Motivo {
    pub fn texto(self) -> &'static str {
        match self {
            Motivo::Invalida => "dirección no válida",
            Motivo::Larga => "dirección demasiado larga",
            Motivo::EsquemaNoPermitido => "esquema no permitido",
            Motivo::ConCredenciales => "la dirección lleva usuario o contraseña",
            Motivo::ContieneSesion => "la dirección contiene datos de la sesión",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Clase {
    /// Mismo origen que `solhd` (o `about:blank`/`blob:` de ese origen), o el pdf.js de WebKitGTK.
    Interno,
    /// `http`/`https` de otro origen, ya normalizada: lo único que se entrega al Navegador SOLH.
    Externo(String),
    Prohibido(Motivo),
}

/// Clasifica `destino` (absoluto o relativo a `actual`). `token` es el de la sesión: ninguna dirección externa que lo contenga sale del escritorio.
pub fn clasificar(origen: &Origen, actual: &str, destino: &str, token: &str) -> Clase {
    if destino.len() > MAX_URL {
        return Clase::Prohibido(Motivo::Larga);
    }
    // Espacios, saltos de línea y caracteres de control: el analizador de URL los descartaría en silencio y quedaría una dirección distinta de la pedida.
    if destino.is_empty() || destino.chars().any(|c| c <= ' ' || c == '\u{7f}') {
        return Clase::Prohibido(Motivo::Invalida);
    }
    let u = match Url::parse(destino) {
        Ok(u) => u,
        Err(url::ParseError::RelativeUrlWithoutBase) => {
            match Url::parse(actual).and_then(|b| b.join(destino)) {
                Ok(u) => u,
                Err(_) => return Clase::Prohibido(Motivo::Invalida),
            }
        }
        Err(_) => return Clase::Prohibido(Motivo::Invalida),
    };
    match u.scheme() {
        "http" | "https" => {
            if u.host().is_none() {
                return Clase::Prohibido(Motivo::Invalida);
            }
            if !u.username().is_empty() || u.password().is_some() {
                return Clase::Prohibido(Motivo::ConCredenciales);
            }
            if Origen::de_parseada(&u).as_ref() == Some(origen) {
                return Clase::Interno;
            }
            if !token.is_empty() && (destino.contains(token) || u.as_str().contains(token)) {
                return Clase::Prohibido(Motivo::ContieneSesion);
            }
            Clase::Externo(u.to_string())
        }
        "about" if u.as_str() == "about:blank" => Clase::Interno,
        // WebKit carga la vista previa HTML en un iframe srcdoc con sandbox vacío.
        "about" if destino == "about:srcdoc" => Clase::Interno,
        // pdf.js empaquetado en WebKitGTK: con él se ve un PDF de solhd dentro del shell (Visor de PDF). Solo sirve sus propios recursos.
        "webkit-pdfjs-viewer" if u.host_str() == Some("pdfjs") => Clase::Interno,
        "blob" => match Url::parse(u.path())
            .ok()
            .and_then(|i| Origen::de_parseada(&i))
        {
            Some(o) if &o == origen => Clase::Interno,
            _ => Clase::Prohibido(Motivo::EsquemaNoPermitido),
        },
        _ => Clase::Prohibido(Motivo::EsquemaNoPermitido),
    }
}

/// Qué ocurre con la navegación o la ventana nueva que se pidió.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Contexto {
    /// Navegación del marco principal (no de un `iframe`).
    pub principal: bool,
    /// `target="_blank"`, `window.open` o clic con botón central o Ctrl.
    pub nueva_ventana: bool,
    /// La inició el usuario (clic o tecla), no un script ni una redirección.
    pub gesto: bool,
    /// Respuesta de redirección del servidor.
    pub redireccion: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accion {
    /// WebKitGTK sigue con la navegación.
    Permitir,
    /// Se descarta; el escritorio se queda donde está.
    Cancelar,
    /// Se descarta en el visor y la dirección va al Navegador SOLH.
    Navegador(String),
}

pub fn decidir(clase: Clase, c: Contexto) -> Accion {
    // Contenido embebido: no se toca (lo gobiernan la CSP y el `sandbox` del shell) y nunca inicial Navegador SOLH.
    if !c.principal && !c.nueva_ventana {
        return Accion::Permitir;
    }
    match clase {
        Clase::Interno if c.nueva_ventana => Accion::Cancelar,
        Clase::Interno => Accion::Permitir,
        // Una redirección o una ventana emergente que nadie pidió no abre el Navegador SOLH.
        Clase::Externo(url) if c.gesto && !c.redireccion => Accion::Navegador(url),
        Clase::Externo(_) | Clase::Prohibido(_) => Accion::Cancelar,
    }
}

/// `esquema://host` de una dirección, para los registros: nunca la ruta, la consulta ni el fragmento (ahí viaja el token).
pub fn resumen(texto: &str) -> String {
    match Url::parse(texto) {
        Ok(u) => match u.host_str() {
            Some(h) => format!("{}://{h}", u.scheme()),
            None => format!("{}:", u.scheme()),
        },
        Err(_) => "(dirección no válida)".to_string(),
    }
}

