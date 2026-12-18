use super::*;

pub struct Distribuciones {
    pub layouts: Vec<(String, String)>,
    pub variantes: Vec<(String, String, String)>, // id, layout, descripción
}

pub fn parsear_base_lst(t: &str) -> Distribuciones {
    let (mut layouts, mut variantes) = (Vec::new(), Vec::new());
    let mut seccion = "";
    for l in t.lines() {
        if let Some(n) = l.strip_prefix("! ") {
            seccion = n.trim();
            continue;
        }
        let l = l.trim_start();
        if l.is_empty() {
            continue;
        }
        let (id, resto) = match l.split_once(char::is_whitespace) {
            Some((a, b)) => (a, b.trim()),
            None => continue,
        };
        match seccion {
            "layout" => layouts.push((id.to_string(), resto.to_string())),
            "variant" => {
                if let Some((lay, desc)) = resto.split_once(": ") {
                    variantes.push((
                        id.to_string(),
                        lay.trim().to_string(),
                        desc.trim().to_string(),
                    ));
                }
            }
            _ => {}
        }
    }
    Distribuciones { layouts, variantes }
}

pub(crate) fn distribuciones() -> Option<Distribuciones> {
    leer("/usr/share/X11/xkb/rules/base.lst").map(|t| parsear_base_lst(&t))
}

/// La distribución de la imagen cuando no se eligió ninguna (la misma que usa `solh-sesion` para arrancar labwc).
pub const TECLADO_POR_OMISION: &str = "es";

/// «distribución [variante]» de `~/.config/solh/teclado`, solo con letras, números y «_» (lo mismo que acepta `solh-sesion`). `None` si no es válido.
pub fn parsear_teclado_guardado(t: &str) -> Option<(String, String)> {
    let mut partes = t.split_whitespace();
    let layout = partes.next()?;
    let variante = partes.next().unwrap_or("");
    (partes.next().is_none() && id_valido(layout) && (variante.is_empty() || id_valido(variante)))
        .then(|| (layout.to_string(), variante.to_string()))
}

fn archivo_teclado() -> Option<String> {
    crate::entorno::casa_texto().map(|casa| format!("{casa}/.config/solh/teclado"))
}

/// La distribución guardada (la que labwc aplicó al iniciar la sesión) o, si no hay, la de la imagen. Wayland no deja a un cliente consultar la del compositor.
fn teclado_guardado() -> (String, String) {
    archivo_teclado()
        .and_then(|a| leer(&a))
        .and_then(|t| parsear_teclado_guardado(&t))
        .unwrap_or_else(|| (TECLADO_POR_OMISION.to_string(), String::new()))
}

pub fn teclado(layout_pedido: Option<&str>) -> Value {
    let d = match distribuciones() {
        Some(d) => d,
        None => return no_disponible("Falta xkb-data."),
    };
    let (layout, variante) = teclado_guardado();
    let para = layout_pedido.unwrap_or(&layout).to_string();
    let layouts: Vec<_> = d
        .layouts
        .iter()
        .map(|(id, nombre)| json!({"id": id, "nombre": nombre}))
        .collect();
    let variantes: Vec<_> = d
        .variantes
        .iter()
        .filter(|(_, layout, _)| *layout == para)
        .map(|(id, _, nombre)| json!({"id": id, "nombre": nombre}))
        .collect();
    json!({
        "disponible": true, "layout": layout, "variante": variante, "layouts": layouts,
        "variantes_de": para, "variantes": variantes,
    })
}

pub(crate) fn id_valido(t: &str) -> bool {
    !t.is_empty() && t.len() <= 32 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(crate) fn validar_teclado(layout: &str, variante: &str) -> Result<(), Error> {
    if !id_valido(layout) || (!variante.is_empty() && !id_valido(variante)) {
        return Err(Error::Http(400, "Distribución no válida.".into()));
    }
    let d = distribuciones().ok_or(Error::Http(503, "Falta xkb-data.".to_string()))?;
    if !d.layouts.iter().any(|(i, _)| i == layout)
        || (!variante.is_empty()
            && !d
                .variantes
                .iter()
                .any(|(i, l, _)| i == variante && l == layout))
    {
        return Err(Error::Http(
            400,
            "Esa distribución o variante no existe.".into(),
        ));
    }
    Ok(())
}

/// Guarda la distribución en `~/.config/solh/teclado`. labwc la toma al iniciar la próxima sesión (`XKB_DEFAULT_LAYOUT`): Wayland no deja cambiarla en caliente desde un cliente.
pub(crate) fn guardar_teclado(layout: &str, variante: &str) -> Result<(), Error> {
    let archivo = archivo_teclado().ok_or(Error::Http(
        503,
        "No se conoce la carpeta personal.".to_string(),
    ))?;
    if let Some(dir) = std::path::Path::new(&archivo).parent() {
        fs::create_dir_all(dir)
            .map_err(|e| Error::Http(500, format!("No se pudo guardar el teclado: {e}")))?;
    }
    fs::write(&archivo, format!("{layout} {variante}\n"))
        .map_err(|e| Error::Http(500, format!("No se pudo guardar el teclado: {e}")))
}

// ---------------------------------------------------------------- Bloqueo de sesión
