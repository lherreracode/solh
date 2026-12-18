//! Parte lo juntado en pedazos que entren en el contexto del modelo (R1 de `docs/revisar.md`). Cada pedazo es un archivo: con su diff
//! y su contenido numerado si entra; si no, solo el diff; si el diff tampoco entra, el diff de a grupos de hunks (y un hunk enorme,
//! de a grupos de líneas). La cuenta de tokens la hace quien llama (el tokenizador del modelo), así esto se prueba sin modelo.
use super::recolectar::{Archivo, Omitido};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pedazo {
    pub ruta: String,
    /// Parte i de n cuando el diff del archivo se partió.
    pub parte: Option<(usize, usize)>,
    /// Líneas del contenido que vio el modelo (0 si solo vio el diff).
    pub lineas: usize,
    /// El contenido que vio el modelo (vacío si solo vio el diff), para comprobar las líneas que cita.
    pub contenido: String,
    /// El mensaje del usuario para este pedazo.
    pub texto: String,
}

/// Contenido con número de línea, para que el modelo cite líneas reales.
fn numerado(contenido: &str) -> String {
    let n = contenido.lines().count();
    let ancho = n.max(1).to_string().len();
    let mut s = String::with_capacity(contenido.len() + n * (ancho + 2));
    for (i, l) in contenido.lines().enumerate() {
        s.push_str(&format!("{:>ancho$}| {l}\n", i + 1));
    }
    s
}

fn mensaje(a: &Archivo, diff: &str, contenido: bool, parte: Option<(usize, usize)>) -> String {
    let mut s = format!("Archivo: {}\n", a.ruta);
    if let Some((i, n)) = parte {
        s.push_str(&format!(
            "(parte {i} de {n} del diff; el archivo es demasiado largo para verlo entero)\n"
        ));
    }
    if a.nuevo {
        s.push_str("Es un archivo nuevo: todo su contenido es parte del cambio.\n");
    } else {
        s.push_str("\nCambios (diff unificado):\n<<<DIFF\n");
        s.push_str(diff);
        if !diff.ends_with('\n') {
            s.push('\n');
        }
        s.push_str("DIFF>>>\n");
    }
    if contenido {
        s.push_str("\nContenido actual, con número de línea:\n<<<ARCHIVO\n");
        s.push_str(&numerado(&a.contenido));
        s.push_str("ARCHIVO>>>\n");
    }
    s
}

/// Encabezado del diff (`diff --git`, `---`, `+++`…) y sus hunks.
fn hunks(diff: &str) -> (String, Vec<String>) {
    let mut cabeza = String::new();
    let mut hunks: Vec<String> = Vec::new();
    for l in diff.split_inclusive('\n') {
        if l.starts_with("@@") {
            hunks.push(String::new());
        }
        match hunks.last_mut() {
            Some(h) => h.push_str(l),
            None => cabeza.push_str(l),
        }
    }
    (cabeza, hunks)
}

/// Junta trozos de diff en grupos que, con `fijo` tokens del resto del mensaje, entran en `disponible`. Un trozo que no entra solo se
/// parte por líneas. Los tokens de un grupo se cuentan como la suma de los de sus trozos: los trozos terminan en salto de línea, y el
/// pre-tokenizador de Qwen2 corta ahí, así que la suma da lo mismo que contar el texto junto (y no hay que volver a tokenizar).
fn agrupar(
    trozos: Vec<String>,
    fijo: usize,
    disponible: usize,
    contar: &dyn Fn(&str) -> usize,
) -> Result<Vec<String>, ()> {
    let cupo = disponible.checked_sub(fijo).ok_or(())?;
    let mut unidades: Vec<(String, usize)> = Vec::new();
    for t in trozos {
        let n = contar(&t);
        if n <= cupo {
            unidades.push((t, n));
        } else {
            for l in t.split_inclusive('\n') {
                let n = contar(l);
                if n > cupo {
                    return Err(());
                }
                unidades.push((l.to_owned(), n));
            }
        }
    }
    let mut grupos: Vec<String> = Vec::new();
    let mut actual = String::new();
    let mut usados = 0;
    for (t, n) in unidades {
        if usados + n > cupo && !actual.is_empty() {
            grupos.push(std::mem::take(&mut actual));
            usados = 0;
        }
        actual.push_str(&t);
        usados += n;
    }
    if !actual.is_empty() {
        grupos.push(actual);
    }
    Ok(grupos)
}

/// `disponible`: tokens que puede ocupar el mensaje de un pedazo (el contexto menos el sistema, la plantilla y la respuesta).
pub fn partir(
    archivos: &[Archivo],
    disponible: usize,
    contar: &dyn Fn(&str) -> usize,
) -> (Vec<Pedazo>, Vec<Omitido>) {
    let mut pedazos = Vec::new();
    let mut omitidos = Vec::new();
    for a in archivos {
        let completo = mensaje(a, &a.diff, true, None);
        if contar(&completo) <= disponible {
            pedazos.push(Pedazo {
                ruta: a.ruta.clone(),
                parte: None,
                lineas: a.contenido.lines().count(),
                contenido: a.contenido.clone(),
                texto: completo,
            });
            continue;
        }
        let trozos = if a.nuevo {
            // sin diff: el contenido mismo, como un diff de líneas agregadas
            let n = a.contenido.lines().count();
            vec![
                format!("@@ -0,0 +1,{n} @@\n"),
                a.contenido.lines().map(|l| format!("+{l}\n")).collect(),
            ]
        } else {
            let solo_diff = mensaje(a, &a.diff, false, None);
            if contar(&solo_diff) <= disponible {
                pedazos.push(Pedazo {
                    ruta: a.ruta.clone(),
                    parte: None,
                    lineas: 0,
                    contenido: String::new(),
                    texto: solo_diff,
                });
                continue;
            }
            // el encabezado del diff sobra: el mensaje ya nombra el archivo
            hunks(&a.diff).1
        };
        let base = Archivo {
            nuevo: false,
            ..a.clone()
        };
        // el mensaje sin diff, con "(parte i de n…)" de hasta 4 cifras, y un margen por los bordes entre trozos
        let fijo = contar(&mensaje(&base, "", false, Some((9999, 9999)))) + 8;
        match agrupar(trozos, fijo, disponible, contar) {
            Ok(grupos) => {
                let n = grupos.len();
                for (i, g) in grupos.iter().enumerate() {
                    let parte = (n > 1).then_some((i + 1, n));
                    pedazos.push(Pedazo {
                        ruta: a.ruta.clone(),
                        parte,
                        lineas: 0,
                        contenido: String::new(),
                        texto: mensaje(&base, g, false, parte),
                    });
                }
            }
            Err(()) => omitidos.push(Omitido {
                ruta: a.ruta.clone(),
                motivo: "una línea del diff no entra en el contexto".into(),
            }),
        }
    }
    (pedazos, omitidos)
}

