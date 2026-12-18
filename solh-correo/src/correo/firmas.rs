//! Firmas por cuenta. Se guardan dentro de `cuentas.json`, cifrado aparte de los secretos de la cuenta.
//! El HTML se sanea antes de guardarlo para que una firma pegada de un correo no arrastre scripts ni
//! imágenes remotas: se reutiliza el mismo filtro que la pantalla de lectura.

use crate::correo::{config, html};
use crate::error::{Error, Resultado};
use serde_json::{json, Value};

const MAX_FIRMAS: usize = 20;

fn buscar_cuenta(cuenta_id: &str) -> Result<config::Cuenta, Error> {
    config::buscar(cuenta_id).ok_or(Error::Http(404, "No existe esa cuenta de correo.".into()))
}

fn id_nuevo() -> String {
    let mut b = [0u8; 6];
    let _ = getrandom::fill(&mut b);
    format!(
        "s{}",
        b.iter().map(|x| format!("{:02x}", x)).collect::<String>()
    )
}

pub fn listar(cuenta_id: &str) -> Resultado {
    let c = buscar_cuenta(cuenta_id)?;
    Ok(json!({
        "firmas": c.firmas.iter().map(config::Firma::a_json).collect::<Vec<_>>(),
        "activa": c.firma_activa,
    }))
}

/// Crea o edita una firma. Se devuelve la lista actualizada para que la interfaz no tenga que volver a
/// consultar el estado completo de las cuentas.
pub fn guardar(cuenta_id: &str, v: &Value) -> Resultado {
    let mut c = buscar_cuenta(cuenta_id)?;
    let id = v["id"].as_str().unwrap_or("");
    let nombre: String = v["nombre"]
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .take(60)
        .collect();
    if nombre.is_empty() {
        return Err(Error::Http(400, "Ponle un nombre a la firma.".into()));
    }
    let texto: String = v["texto"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(4000)
        .collect();
    let html_crudo: String = v["html"]
        .as_str()
        .unwrap_or("")
        .chars()
        .take(8000)
        .collect();
    let limpio = html::sanear(&html_crudo);
    let web = fragmento(&sin_imagenes(&limpio.html));
    let firma = config::Firma {
        id: if id.is_empty() {
            id_nuevo()
        } else {
            id.chars().take(80).collect()
        },
        nombre,
        texto,
        html: web,
    };
    let pos = c.firmas.iter().position(|f| f.id == firma.id);
    match pos {
        Some(i) => c.firmas[i] = firma.clone(),
        None => {
            if c.firmas.len() >= MAX_FIRMAS {
                return Err(Error::Http(
                    400,
                    format!("Se alcanzó el límite de {} firmas por cuenta.", MAX_FIRMAS),
                ));
            }
            c.firmas.push(firma.clone());
        }
    }
    if c.firma_activa.is_empty() || v["activa"].as_bool().unwrap_or(false) || pos.is_none() {
        c.firma_activa = firma.id.clone();
    }
    c.firma = c
        .firmas
        .iter()
        .find(|f| f.id == c.firma_activa)
        .map(|f| f.texto.clone())
        .unwrap_or_default();
    config::guardar(&c).map_err(interno)?;
    listar(&c.id)
}

pub fn borrar(cuenta_id: &str, id: &str) -> Resultado {
    let mut c = buscar_cuenta(cuenta_id)?;
    c.firmas.retain(|f| f.id != id);
    if c.firma_activa == id {
        c.firma_activa = c.firmas.first().map(|f| f.id.clone()).unwrap_or_default();
    }
    c.firma = c
        .firmas
        .iter()
        .find(|f| f.id == c.firma_activa)
        .map(|f| f.texto.clone())
        .unwrap_or_default();
    config::guardar(&c).map_err(interno)?;
    listar(&c.id)
}

pub fn activar(cuenta_id: &str, id: &str) -> Resultado {
    let mut c = buscar_cuenta(cuenta_id)?;
    if !c.firmas.iter().any(|f| f.id == id) {
        return Err(Error::Http(404, "No existe esa firma.".into()));
    }
    c.firma_activa = id.to_string();
    c.firma = c
        .firmas
        .iter()
        .find(|f| f.id == id)
        .map(|f| f.texto.clone())
        .unwrap_or_default();
    config::guardar(&c).map_err(interno)?;
    listar(&c.id)
}

fn interno(e: String) -> Error {
    Error::Http(500, e)
}

/// `sanear` devuelve un documento completo (con su CSP para la pantalla de lectura). Una firma se
/// inserta dentro del cuerpo de otro mensaje, así que nos quedamos solo con el contenido de `<body>`.
fn fragmento(html: &str) -> String {
    let ini = html.find("<body>").map(|i| i + "<body>".len()).unwrap_or(0);
    let fin = html[ini..]
        .find("</body>")
        .map(|i| ini + i)
        .unwrap_or(html.len());
    html[ini..fin].trim().to_string()
}

/// Las firmas son texto con formato: no llevan imágenes. `sanear` ya deja las remotas como `data-src`
/// (no cargan solas), pero aquí las quitamos del todo para que la firma no arrastre ningún recurso.
/// El HTML saneado solo contiene etiquetas permitidas y bien formadas, así que basta con recorrerlo.
fn sin_imagenes(html: &str) -> String {
    let mut salida = String::with_capacity(html.len());
    let mut resto = html;
    while let Some(p) = resto.find("<img") {
        salida.push_str(&resto[..p]);
        resto = &resto[p..];
        if let Some(fin) = resto.find('>') {
            resto = &resto[fin + 1..];
        } else {
            salida.push_str(resto);
            return salida;
        }
    }
    salida.push_str(resto);
    salida
}

