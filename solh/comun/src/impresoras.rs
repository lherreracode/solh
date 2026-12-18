//! Impresoras (CUPS): lo que comparten `solhd` (lista las colas con `lpstat`, sin privilegios) y `solh-admin impresora` (el ayudante con sudo que busca
//! dispositivos con `lpinfo` y agrega o quita colas con `lpadmin`). Aquí están las validaciones de todo lo que cruza ese límite y la lectura de la salida de
//! las herramientas de CUPS, siempre ejecutadas con `LC_ALL=C` para que el texto no dependa del idioma.

/// Esquemas de dirección que se aceptan para una cola. `dnssd`/`ipp`/`ipps` son impresoras sin driver (IPP Everywhere, también las USB vía `ipp-usb`).
const ESQUEMAS: &[&str] = &[
    "usb", "dnssd", "ipp", "ipps", "socket", "lpd", "http", "https",
];

fn sin_control(t: &str) -> bool {
    !t.chars().any(char::is_control)
}

/// Nombre de cola: letras, números, `_`, `.` y `-`; sin empezar con `-` ni `.` (no puede parecer una opción).
pub fn nombre_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 127
        && !n.starts_with(['-', '.'])
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// Dirección del dispositivo tal como la da `lpinfo -v`.
pub fn uri_valida(u: &str) -> bool {
    let Some((esquema, resto)) = u.split_once("://") else {
        return false;
    };
    u.len() <= 1024
        && ESQUEMAS.contains(&esquema)
        && !resto.is_empty()
        && sin_control(u)
        && !u.chars().any(char::is_whitespace)
}

/// Driver para `lpadmin -m`: `everywhere` o un nombre de la base de drivers de CUPS (`drv:///brlaser.drv/br1200.ppd`, `lsb/usr/…`). `lpadmin -m` solo busca
/// en esa base (no lee archivos), pero igual se exige un texto corto, sin espacios ni control, que no parezca una opción.
pub fn driver_valido(d: &str) -> bool {
    !d.is_empty()
        && d.len() <= 512
        && !d.starts_with('-')
        && sin_control(d)
        && !d.chars().any(char::is_whitespace)
}

/// Descripción visible de la cola.
pub fn descripcion_valida(d: &str) -> bool {
    let n = d.chars().count();
    (1..=127).contains(&n) && sin_control(d) && !d.starts_with('-') && !d.trim().is_empty()
}

/// La dirección es de una impresora sin driver (IPP Everywhere).
pub fn sin_driver(uri: &str) -> bool {
    matches!(
        uri.split_once("://").map(|(e, _)| e),
        Some("dnssd" | "ipp" | "ipps")
    )
}

/// Nombre de cola a partir de la descripción («Brother HL-1210W series» → `Brother_HL-1210W_series`), distinto de los que ya hay.
pub fn nombre_para(descripcion: &str, existentes: &[String]) -> String {
    let mut base = String::new();
    for c in descripcion.chars() {
        let c = if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
            c
        } else {
            '_'
        };
        if c == '_' && (base.is_empty() || base.ends_with('_')) {
            continue;
        }
        base.push(c);
        if base.len() >= 60 {
            break;
        }
    }
    let base = base
        .trim_matches(|c| c == '_' || c == '-' || c == '.')
        .to_string();
    let base = if base.is_empty() {
        "Impresora".to_string()
    } else {
        base
    };
    let ocupado = |n: &str| existentes.iter().any(|e| e.eq_ignore_ascii_case(n));
    if !ocupado(&base) {
        return base;
    }
    (2..)
        .map(|i| format!("{base}_{i}"))
        .find(|n| !ocupado(n))
        .unwrap_or(base)
}

/// Un dispositivo que CUPS puede usar (`lpinfo -l -v`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Dispositivo {
    pub uri: String,
    pub clase: String,
    pub info: String,
    pub modelo: String,
    pub id: String,
}

/// Lee `lpinfo -l -v`. Deja afuera los backends sin dispositivo (`socket`, `ipp`… sin dirección) y las direcciones que no se aceptarían.
pub fn leer_lpinfo_v(t: &str) -> Vec<Dispositivo> {
    let mut v: Vec<Dispositivo> = Vec::new();
    for l in t.lines() {
        let l = l.trim();
        if let Some(uri) = l.strip_prefix("Device: uri = ") {
            v.push(Dispositivo {
                uri: uri.trim().to_string(),
                ..Default::default()
            });
            continue;
        }
        let (Some(d), Some((k, val))) = (v.last_mut(), l.split_once(" = ")) else {
            continue;
        };
        let val = val.trim().to_string();
        match k {
            "class" => d.clase = val,
            "info" => d.info = val,
            "make-and-model" => d.modelo = val,
            "device-id" => d.id = val,
            _ => {}
        }
    }
    v.retain(|d| uri_valida(&d.uri));
    v
}

/// Primer driver de `lpinfo -m` (con `--device-id` o `--make-and-model` CUPS ya los ordena del más al menos parecido): `(nombre, descripción)`.
pub fn primer_driver(t: &str) -> Option<(String, String)> {
    t.lines().find_map(|l| {
        let (n, d) = l.trim().split_once(' ').unwrap_or((l.trim(), ""));
        driver_valido(n).then(|| (n.to_string(), d.trim().to_string()))
    })
}

/// Una cola de impresión ya creada.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Cola {
    pub nombre: String,
    pub descripcion: String,
    pub uri: String,
    /// `inactiva`, `imprimiendo` o `pausada`.
    pub estado: String,
    pub mensaje: String,
    pub predeterminada: bool,
    pub trabajos: usize,
}

/// Arma las colas a partir de `lpstat -l -p`, `lpstat -d`, `lpstat -v` y `lpstat -o` (todas en `LC_ALL=C`).
pub fn leer_lpstat(p: &str, d: &str, v: &str, o: &str) -> Vec<Cola> {
    let predeterminada = d
        .lines()
        .find_map(|l| l.strip_prefix("system default destination: "))
        .map(str::trim);
    let mut colas: Vec<Cola> = Vec::new();
    let mut tras_cabecera = false;
    for l in p.lines() {
        if let Some(resto) = l.strip_prefix("printer ") {
            let Some(nombre) = resto.split_whitespace().next() else {
                continue;
            };
            let estado = if resto.contains(" disabled") {
                "pausada"
            } else if resto.contains("now printing") {
                "imprimiendo"
            } else {
                "inactiva"
            };
            colas.push(Cola {
                nombre: nombre.to_string(),
                estado: estado.into(),
                predeterminada: predeterminada == Some(nombre),
                ..Default::default()
            });
            tras_cabecera = true;
            continue;
        }
        let Some(c) = colas.last_mut() else { continue };
        let t = l.trim();
        if let Some(desc) = t.strip_prefix("Description:") {
            c.descripcion = desc.trim().to_string();
        } else if tras_cabecera && !t.is_empty() && !t.contains(':') && c.mensaje.is_empty() {
            c.mensaje = t.to_string();
        }
        tras_cabecera = false;
    }
    for l in v.lines() {
        let Some(resto) = l.strip_prefix("device for ") else {
            continue;
        };
        let Some((n, uri)) = resto.split_once(": ") else {
            continue;
        };
        if let Some(c) = colas.iter_mut().find(|c| c.nombre == n) {
            c.uri = uri.trim().to_string();
        }
    }
    for l in o.lines() {
        let Some(id) = l.split_whitespace().next() else {
            continue;
        };
        let Some((n, num)) = id.rsplit_once('-') else {
            continue;
        };
        if num.bytes().all(|b| b.is_ascii_digit()) {
            if let Some(c) = colas.iter_mut().find(|c| c.nombre == n) {
                c.trabajos += 1;
            }
        }
    }
    for c in &mut colas {
        if c.descripcion.is_empty() {
            c.descripcion = c.nombre.clone();
        }
    }
    colas
}

