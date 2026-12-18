//! Convivencia con otras suites: ¿otro programa tiene abierto este archivo? LibreOffice deja `.~lock.NOMBRE#` junto al archivo mientras lo tiene abierto y Word,
//! Excel y compatibles dejan `~$NOMBRE`. Es solo un aviso: esos archivos pueden quedar viejos si el programa se cerró mal, y SOLH tampoco crea los suyos. El control de
//! versión (que el archivo no haya cambiado desde que se abrió) sigue siendo la garantía real; esto avisa **antes**, cuando todavía no hay nada que pisar.
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bloqueo {
    /// Quién parece tenerlo abierto.
    pub programa: &'static str,
    /// Lo que se pudo leer del archivo de bloqueo (usuario, equipo y fecha), o vacío.
    pub detalle: String,
}

/// Tope de lo que se lee de un archivo de bloqueo: son unas pocas decenas de bytes.
const MAX_LECTURA: u64 = 4096;

fn leer_poco(ruta: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(ruta).ok()?;
    let mut b = Vec::new();
    f.by_ref().take(MAX_LECTURA).read_to_end(&mut b).ok()?;
    Some(b)
}

/// Texto imprimible y corto de lo que dice un archivo de bloqueo; sin caracteres de control.
fn limpio(t: &str) -> String {
    t.chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect::<String>()
        .trim()
        .to_string()
}

/// LibreOffice: una línea `,usuario,equipo,fecha,ruta;` (el primer campo suele estar vacío).
fn detalle_libreoffice(contenido: &[u8]) -> String {
    let t = String::from_utf8_lossy(contenido);
    let campos: Vec<&str> = t
        .trim()
        .trim_end_matches(';')
        .split(',')
        .map(str::trim)
        .collect();
    match campos.as_slice() {
        [_, usuario, equipo, fecha, ..] if !usuario.is_empty() => {
            limpio(&format!("{usuario} en {equipo}, desde {fecha}"))
        }
        _ => String::new(),
    }
}

/// Word y compatibles: el primer byte es el largo del nombre de usuario y le sigue el nombre (ASCII).
fn detalle_office(contenido: &[u8]) -> String {
    match contenido.split_first() {
        Some((&n, resto))
            if n > 0
                && (n as usize) <= resto.len()
                && resto[..n as usize]
                    .iter()
                    .all(|b| b.is_ascii_graphic() || *b == b' ') =>
        {
            limpio(&String::from_utf8_lossy(&resto[..n as usize]))
        }
        _ => String::new(),
    }
}

/// ¿Hay un archivo de bloqueo de otra suite junto a `ruta`? No distingue uno vigente de uno viejo.
pub fn detectar(ruta: &Path) -> Option<Bloqueo> {
    let carpeta = ruta.parent()?;
    let nombre = ruta.file_name()?.to_str()?;
    let lo = carpeta.join(format!(".~lock.{nombre}#"));
    if lo.is_file() {
        return Some(Bloqueo {
            programa: "LibreOffice",
            detalle: leer_poco(&lo)
                .map(|c| detalle_libreoffice(&c))
                .unwrap_or_default(),
        });
    }
    // Office reemplaza los dos primeros caracteres del nombre por «~$» (o antepone «~$» si el nombre es corto): se miran las dos formas.
    let corto: String = nombre.chars().skip(2).collect();
    for candidato in [format!("~${nombre}"), format!("~${corto}")] {
        if candidato.len() > 2 {
            let o = carpeta.join(&candidato);
            if o.is_file() {
                return Some(Bloqueo {
                    programa: "Microsoft Office u otra suite compatible",
                    detalle: leer_poco(&o)
                        .map(|c| detalle_office(&c))
                        .unwrap_or_default(),
                });
            }
        }
    }
    None
}

impl Bloqueo {
    /// El aviso para el usuario.
    pub fn mensaje(&self, nombre: &str) -> String {
        let quien = if self.detalle.is_empty() {
            String::new()
        } else {
            format!(" ({})", self.detalle)
        };
        format!("«{nombre}» parece estar abierto en {}{quien}. Si guardas encima podrías pisar sus cambios; guarda una copia o cierra el otro programa.", self.programa)
    }
}

