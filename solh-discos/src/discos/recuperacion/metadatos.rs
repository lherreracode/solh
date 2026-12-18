//! Etapa 3: recuperar archivos borrados con su nombre y su carpeta, leyendo los metadatos del sistema de archivos (Sleuth Kit).
//!
//! Corre sobre la misma imagen (o la copia de un dispositivo) que el método por firmas, y con las mismas garantías: sin shell, entorno mínimo
//! (`env -i`), límites de `prlimit`, plazo y presupuesto de salida, y cancelar mata el grupo de procesos. Las particiones se detectan con `mmls`
//! (solo lectura; no se escribe ninguna tabla) y se recupera cada una con `tsk_recover` hacia `archivos/p<N>/`.
//!
//! Lo que sale del disco son nombres ajenos: se sanean al indexar (sin separadores, sin caracteres de control, sin `.` ni `..`) y se muestran como
//! texto, nunca como marcado. `$OrphanFiles` (entradas sin carpeta madre, casi todo ruido) no se indexa.

use super::*;

/// Tipo de los candidatos cuyo nombre original no tiene una extensión de `TIPOS`.
pub const TIPO_OTRO: &str = "otro";
/// Carpeta, dentro del trabajo, donde `tsk_recover` deja el árbol recuperado.
pub const CARPETA: &str = "archivos";
const MAX_PARTICIONES: usize = 16;
const MAX_PROFUNDIDAD: usize = 24;
const MAX_NOMBRE: usize = 255;
const MAX_RUTA: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metodo {
    /// PhotoRec: por el contenido; sin nombres ni carpetas.
    Firmas,
    /// Sleuth Kit: por los metadatos; con nombres y carpetas mientras no se hayan sobrescrito.
    Nombres,
}

impl Metodo {
    pub fn clave(self) -> &'static str {
        match self {
            Metodo::Firmas => "firmas",
            Metodo::Nombres => "nombres",
        }
    }

    /// El método pedido (por omisión, por firmas).
    pub fn de(v: &Value) -> Result<Metodo, Error> {
        match v.get("metodo") {
            None | Some(Value::Null) => Ok(Metodo::Firmas),
            Some(m) => match m.as_str() {
                Some("firmas") => Ok(Metodo::Firmas),
                Some("nombres") => Ok(Metodo::Nombres),
                _ => Err(Error::Http(400, "Método de recuperación no válido.".into())),
            },
        }
    }
}

/// Los comienzos (en sectores) de las particiones que lista `mmls`. Se salta lo que no es un sistema de archivos: la tabla misma, el espacio
/// sin asignar, las particiones extendidas (contenedores) y el swap.
pub fn partes_de_mmls(salida: &str) -> Vec<u64> {
    let mut v = Vec::new();
    for linea in salida.lines() {
        let t: Vec<&str> = linea.split_whitespace().collect();
        // «002:  000:000   0000002048   0000206847   0000204800   NTFS / exFAT (0x07)»
        let (Some(indice), Some(ranura), Some(inicio), Some(largo)) =
            (t.first(), t.get(1), t.get(2), t.get(4))
        else {
            continue;
        };
        if !indice.ends_with(':')
            || !indice
                .trim_end_matches(':')
                .bytes()
                .all(|b| b.is_ascii_digit())
        {
            continue;
        }
        if ranura.eq_ignore_ascii_case("meta") || ranura.starts_with("---") {
            continue;
        }
        let descripcion = t[5.min(t.len())..].join(" ").to_ascii_lowercase();
        if descripcion.contains("extended") || descripcion.contains("swap") {
            continue;
        }
        let (Ok(inicio), Ok(largo)) = (inicio.parse::<u64>(), largo.parse::<u64>()) else {
            continue;
        };
        if largo > 0 && !v.contains(&inicio) && v.len() < MAX_PARTICIONES {
            v.push(inicio);
        }
    }
    v
}

/// Las órdenes de Sleuth Kit comparten el envoltorio: sin shell, entorno mínimo y límites.
fn envuelta(programa: &str, dir: &Path, limite_archivo: u64) -> Orden {
    Orden::nueva("prlimit")
        .args(["--nofile=256", "--core=0"])
        .arg(format!("--fsize={limite_archivo}"))
        .args(["--", "env", "-i", "PATH=/usr/bin:/bin", "LC_ALL=C.UTF-8"])
        .arg(format!("HOME={}", dir.display()))
        .arg(programa)
}

pub fn orden_mmls(imagen: &Path, dir: &Path) -> Orden {
    envuelta("mmls", dir, 1024 * 1024)
        .arg(imagen.to_string_lossy())
        .carpeta(dir.to_string_lossy().to_string())
        .plazo(Duration::from_secs(60))
}

/// `tsk_recover` sobre una partición (`inicio`, en sectores): deja en `destino` los archivos borrados con su nombre y su carpeta.
pub fn orden_tsk_recover(
    imagen: &Path,
    tamano: u64,
    inicio: u64,
    destino: &Path,
    dir: &Path,
    indice: usize,
) -> Orden {
    let plazo = Duration::from_secs((1800 + tamano / (10 * 1024 * 1024)).min(6 * 3600));
    let ejemplo = destino.to_path_buf();
    envuelta("tsk_recover", dir, tamano.max(64 * 1024 * 1024))
        .arg("-o")
        .arg(inicio.to_string())
        .arg(imagen.to_string_lossy())
        .arg(destino.to_string_lossy())
        .carpeta(dir.to_string_lossy().to_string())
        .plazo(plazo)
        .registro(dir.join(format!("salida-{indice}.txt")))
        .al_simular(move || {
            let _ = std::fs::create_dir_all(ejemplo.join("Fotos"));
            let _ = std::fs::write(
                ejemplo.join("Fotos").join("vacaciones.jpg"),
                b"\xff\xd8\xff\xd9",
            );
            let _ = std::fs::write(ejemplo.join("informe.pdf"), b"%PDF-1.4\n%%EOF\n");
        })
}

fn crear_privada(ruta: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(ruta)
}

/// Detecta las particiones de la imagen y arma una orden por cada una (o una sola, con la imagen entera, si no tiene tabla de particiones:
/// un pendrive formateado sin ella, o la imagen de una sola partición). Crea las carpetas de salida.
pub fn ordenes(sis: &Sistema, imagen: &Path, tamano: u64, dir: &Path) -> Vec<Orden> {
    let mut inicios = sis
        .ejecutar(&orden_mmls(imagen, dir))
        .map(|s| partes_de_mmls(&s))
        .unwrap_or_default();
    if inicios.is_empty() {
        inicios.push(0);
    }
    let raiz = dir.join(CARPETA);
    let _ = crear_privada(&raiz);
    inicios
        .iter()
        .enumerate()
        .map(|(i, inicio)| {
            let destino = raiz.join(format!("p{}", i + 1));
            let _ = crear_privada(&destino);
            orden_tsk_recover(imagen, tamano, *inicio, &destino, dir, i + 1)
        })
        .collect()
}

/// Archivos y bytes del árbol recuperado (sin seguir enlaces; con profundidad acotada).
pub fn contar_archivos(dir: &Path) -> (u64, u64) {
    fn recorrer(d: &Path, prof: usize, n: &mut u64, b: &mut u64) {
        if prof > MAX_PROFUNDIDAD {
            return;
        }
        let Ok(l) = std::fs::read_dir(d) else { return };
        for e in l.flatten() {
            let Ok(m) = std::fs::symlink_metadata(e.path()) else {
                continue;
            };
            if m.is_dir() {
                recorrer(&e.path(), prof + 1, n, b);
            } else if m.is_file() {
                *n += 1;
                *b += m.len();
            }
        }
    }
    let (mut n, mut b) = (0, 0);
    recorrer(&dir.join(CARPETA), 0, &mut n, &mut b);
    (n, b)
}

/// Un componente de nombre que viene del disco, listo para mostrarse: sin caracteres de control y no más largo de lo que admite un archivo.
pub fn nombre_seguro(n: &str) -> String {
    let mut s: String = n
        .chars()
        .map(|c| {
            if c.is_control() || c == '/' || c == '\\' {
                '_'
            } else {
                c
            }
        })
        .collect();
    while s.len() > MAX_NOMBRE {
        s.pop();
    }
    s
}

/// ¿Es un componente que se puede usar tal cual como parte de una ruta? (no vacío, ni `.` ni `..`, sin separadores ni controles)
fn componente_valido(c: &str) -> bool {
    !c.is_empty()
        && c != "."
        && c != ".."
        && c.len() <= MAX_NOMBRE
        && !c.chars().any(|x| x == '/' || x == '\\' || x.is_control())
}

/// `archivos/p<N>/carpeta/…/nombre`: lo único que se acepta del índice guardado para este método.
pub fn ruta_arbol_valida(r: &str) -> bool {
    let Some(resto) = r.strip_prefix("archivos/") else {
        return false;
    };
    let mut partes = resto.split('/');
    let particion_ok = partes.next().is_some_and(|p| {
        p.strip_prefix('p')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    });
    let mut cuenta = 0;
    let resto_ok = partes.all(|c| {
        cuenta += 1;
        componente_valido(c)
    });
    particion_ok && resto_ok && cuenta >= 1 && r.len() <= MAX_RUTA && cuenta <= MAX_PROFUNDIDAD
}

/// El tipo de un archivo por su extensión; los que no son de `TIPOS` figuran como «otro».
fn tipo_de(nombre: &str) -> &'static str {
    Path::new(nombre)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .and_then(|e| TIPOS.iter().copied().find(|t| *t == e))
        .unwrap_or(TIPO_OTRO)
}

/// Los archivos que dejó `tsk_recover`: solo archivos comunes (nada de enlaces ni otros), con su ruta original y sin `$OrphanFiles`.
pub fn indexar_archivos(dir: &Path) -> Vec<Entrada> {
    let raiz = dir.join(CARPETA);
    let mut particiones: Vec<(u64, String)> = std::fs::read_dir(&raiz)
        .map(|l| {
            l.flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    let num = n.strip_prefix('p')?.parse::<u64>().ok()?;
                    // una partición sin nada recuperado no cuenta: así el prefijo «Partición N/» solo aparece si hay archivos de varias
                    let con_datos = std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir())
                        && std::fs::read_dir(e.path()).is_ok_and(|mut l| l.next().is_some());
                    con_datos.then_some((num, n))
                })
                .collect()
        })
        .unwrap_or_default();
    particiones.sort();
    let varias = particiones.len() > 1;
    let mut entradas: Vec<Entrada> = Vec::new();
    for (num, p) in particiones {
        // (ruta relativa a la partición, componentes) por recorrer; en orden alfabético para que el índice sea estable
        let mut pendientes: Vec<Vec<String>> = vec![Vec::new()];
        while let Some(rel) = pendientes.pop() {
            if rel.len() > MAX_PROFUNDIDAD {
                continue;
            }
            let mut carpeta = raiz.join(&p);
            for c in &rel {
                carpeta.push(c);
            }
            let Ok(l) = std::fs::read_dir(&carpeta) else {
                continue;
            };
            let mut nombres: Vec<String> = l
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect();
            nombres.sort();
            let mut subcarpetas = Vec::new();
            for nombre in nombres {
                if entradas.len() >= MAX_INDICE {
                    return entradas;
                }
                if !componente_valido(&nombre) || (rel.is_empty() && nombre == "$OrphanFiles") {
                    continue;
                }
                let Ok(m) = std::fs::symlink_metadata(carpeta.join(&nombre)) else {
                    continue;
                };
                let mut sub = rel.clone();
                sub.push(nombre.clone());
                if m.is_dir() {
                    subcarpetas.push(sub);
                } else if m.is_file() {
                    let ruta = format!("{CARPETA}/{p}/{}", sub.join("/"));
                    if !ruta_arbol_valida(&ruta) {
                        continue;
                    }
                    let mostrar = sub
                        .iter()
                        .map(|c| nombre_seguro(c))
                        .collect::<Vec<_>>()
                        .join("/");
                    let original = if varias {
                        format!("Partición {num}/{mostrar}")
                    } else {
                        mostrar
                    };
                    entradas.push(Entrada {
                        id: entradas.len() as u32 + 1,
                        nombre: nombre_seguro(&nombre),
                        tipo: tipo_de(&nombre),
                        tamano: m.len(),
                        ruta,
                        original: Some(original),
                    });
                }
            }
            // la pila saca de atrás: se apilan al revés para recorrer en orden
            pendientes.extend(subcarpetas.into_iter().rev());
        }
    }
    entradas
}

/// El nombre con el que se exporta un candidato con nombre original: el nombre mismo y, si ya hay uno igual, «nombre (2).ext», «nombre (3).ext»…
pub fn nombre_de_exportacion(nombre: &str, intento: u32) -> String {
    let base = nombre_seguro(nombre);
    let base = if base.starts_with('.') {
        format!("_{base}")
    } else {
        base
    };
    if intento <= 1 {
        return base;
    }
    let (raiz, ext) = match base.rfind('.') {
        Some(i) if i > 0 => (&base[..i], &base[i..]),
        _ => (base.as_str(), ""),
    };
    let sufijo = format!(" ({intento}){ext}");
    let mut raiz = raiz.to_string();
    while raiz.len() + sufijo.len() > MAX_NOMBRE {
        raiz.pop();
    }
    format!("{raiz}{sufijo}")
}
