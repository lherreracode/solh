//! Lo de pantallas que no depende del protocolo: modos, salidas, EDID, disposición de monitores y geometría de capturas. Lo reexporta `solh-wayland`, y `solhd`
//! lo usa directo (también con el escritorio simulado), sin duplicar la lógica ni sus pruebas.

#[derive(Clone, Debug, PartialEq)]
pub struct Modo {
    pub id: u32,
    pub ancho: u32,
    pub alto: u32,
    pub frecuencia: f64,
}

impl Modo {
    /// La frecuencia con dos decimales («59.88»): es la clave con la que la interfaz elige un modo.
    pub fn frecuencia_texto(&self) -> String {
        format!("{:.2}", self.frecuencia)
    }
}

#[derive(Clone, Debug)]
pub struct Salida {
    pub id: u32,
    pub nombre: String,
    pub conectada: bool,
    /// Distinto de 0 si la salida está encendida (el nombre viene del CRTC de RandR, de cuando la sesión era X11).
    pub crtc: u32,
    pub actual: Option<Modo>,
    /// `normal`, `left`, `right` o `inverted`.
    pub rotacion: &'static str,
    pub modos: Vec<Modo>,
    /// Modo preferido por la pantalla (el primero de la lista que declara el servidor).
    pub preferido: Option<Modo>,
    /// Tamaño físico informado por el servidor, en milímetros (0 si no lo declara).
    pub mm: (u32, u32),
    /// Datos que el monitor declara en su EDID (fabricante, modelo, serie…); `None` si no lo trae (pantalla virtual).
    pub edid: Option<Edid>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Edid {
    pub fabricante: String,
    pub modelo: String,
    pub serie: String,
    pub producto: u16,
    pub semana: u8,
    pub anio: u32,
    pub diagonal_pulgadas: f64,
}

/// ¿La salida cuenta como conectada? Sí si el compositor la da por conectada, y también si está **encendida** (con un modo) aunque diga lo contrario: el driver propietario
/// de NVIDIA y las salidas de otra placa enlazadas por PRIME pueden informarse desconectadas (0 mm × 0 mm) estando en uso, y descartarlas dejaba al escritorio sin monitores.
pub fn en_uso(conectada: bool, con_modo: bool) -> bool {
    conectada || con_modo
}

/// Un monitor físico encendido: su posición y tamaño en el escritorio.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub nombre: String,
    pub x: i32,
    pub y: i32,
    pub ancho: u32,
    pub alto: u32,
    pub primario: bool,
}

/// Lo que hace falta saber de una salida conectada para acomodarla.
#[derive(Clone, Debug, PartialEq)]
pub struct Entrada {
    pub nombre: String,
    /// Posición horizontal actual (si estaba encendida): para conservar el orden que ya tenían.
    pub x_actual: Option<i32>,
    /// Tamaño del modo que va a usar (el actual, o el preferido si estaba apagada), ya con la rotación aplicada.
    pub ancho: u32,
    pub alto: u32,
}

/// Dónde queda cada monitor.
#[derive(Clone, Debug, PartialEq)]
pub struct Colocacion {
    pub nombre: String,
    pub x: i32,
    pub y: i32,
    pub ancho: u32,
    pub alto: u32,
}

/// Qué pantalla es la principal: la que se eligió en Ajustes (si está conectada); si no, la que ya era la principal; si no, la interna del portátil
/// (eDP, LVDS, DSI) y si no, la primera por posición.
pub fn principal_por_omision(
    entradas: &[Entrada],
    pedida: Option<&str>,
    actual: Option<&str>,
) -> Option<String> {
    for p in [pedida, actual].into_iter().flatten() {
        if entradas.iter().any(|e| e.nombre == p) {
            return Some(p.to_string());
        }
    }
    if let Some(i) = entradas.iter().find(|e| {
        ["eDP", "LVDS", "DSI"]
            .iter()
            .any(|p| e.nombre.starts_with(p))
    }) {
        return Some(i.nombre.clone());
    }
    let mut o: Vec<&Entrada> = entradas.iter().collect();
    o.sort_by(|a, b| {
        a.x_actual
            .unwrap_or(i32::MAX)
            .cmp(&b.x_actual.unwrap_or(i32::MAX))
            .then(a.nombre.cmp(&b.nombre))
    });
    o.first().map(|e| e.nombre.clone())
}

/// Fila de izquierda a derecha, alineada arriba: la principal primero (en x = 0, así los menús quedan en la esquina de siempre) y las demás en el orden en que ya
/// estaban (y por nombre, si no estaban encendidas). Devuelve las posiciones y el tamaño total del escritorio.
pub fn disposicion(entradas: &[Entrada], principal: Option<&str>) -> (Vec<Colocacion>, (u32, u32)) {
    let mut orden: Vec<&Entrada> = entradas.iter().collect();
    orden.sort_by(|a, b| {
        let (pa, pb) = (
            Some(a.nombre.as_str()) == principal,
            Some(b.nombre.as_str()) == principal,
        );
        pb.cmp(&pa)
            .then(
                a.x_actual
                    .unwrap_or(i32::MAX)
                    .cmp(&b.x_actual.unwrap_or(i32::MAX)),
            )
            .then(a.nombre.cmp(&b.nombre))
    });
    let (mut x, mut alto_max) = (0i32, 0u32);
    let mut v = Vec::new();
    for en in orden {
        v.push(Colocacion {
            nombre: en.nombre.clone(),
            x,
            y: 0,
            ancho: en.ancho,
            alto: en.alto,
        });
        x += en.ancho as i32;
        alto_max = alto_max.max(en.alto);
    }
    (v, (x.max(0) as u32, alto_max))
}

/// Aplica coordenadas escritas por el usuario («NOMBRE X Y» por línea, con X e Y enteros desde 0 hasta 32767) a una disposición ya calculada. Cada monitor debe aparecer
/// exactamente una vez. Devuelve el tamaño total del escritorio (el rectángulo que abarca todos).
pub fn aplicar_posiciones(
    colocaciones: &mut [Colocacion],
    posiciones: &str,
) -> Result<(u32, u32), String> {
    let mut usadas = std::collections::HashSet::new();
    for linea in posiciones.lines() {
        let mut campos = linea.split_whitespace();
        let nombre = campos.next().ok_or("Falta la salida.")?;
        let mut coordenada = || {
            campos
                .next()
                .and_then(|x| x.parse::<i16>().ok())
                .filter(|x| *x >= 0)
                .map(i32::from)
                .ok_or("Posición inválida.")
        };
        let (x, y) = (coordenada()?, coordenada()?);
        if campos.next().is_some() || !usadas.insert(nombre) {
            return Err("Distribución inválida.".into());
        }
        let k = colocaciones
            .iter_mut()
            .find(|k| k.nombre == nombre)
            .ok_or("Cambió la lista de pantallas conectadas.")?;
        (k.x, k.y) = (x, y);
    }
    if usadas.len() != colocaciones.len() {
        return Err("Cambió la lista de pantallas conectadas.".into());
    }
    let ancho = colocaciones
        .iter()
        .map(|k| k.x as u32 + k.ancho)
        .max()
        .unwrap_or(0);
    let alto = colocaciones
        .iter()
        .map(|k| k.y as u32 + k.alto)
        .max()
        .unwrap_or(0);
    Ok((ancho, alto))
}

/// Tamaño de un modo una vez aplicada la rotación (`left` y `right` intercambian ancho y alto).
pub fn rotada(rot: &str, ancho: u32, alto: u32) -> (u32, u32) {
    if rot == "left" || rot == "right" {
        (alto, ancho)
    } else {
        (ancho, alto)
    }
}

/// Cuadrado de `lado` píxeles centrado en (px, py), corrido hacia adentro para no salirse de una pantalla de `pw`×`ph`: cerca de un borde la
/// captura conserva su tamaño y el puntero queda descentrado. Solo se achica si la pantalla misma es más chica que el lado.
pub fn cuadro_centrado(px: i32, py: i32, lado: u32, pw: u32, ph: u32) -> (i32, i32, u32, u32) {
    let eje = |p: i32, total: u32| {
        let l = lado.min(total);
        let ini = (p - (l / 2) as i32).clamp(0, (total - l) as i32);
        (ini, l)
    };
    let ((x, ancho), (y, alto)) = (eje(px, pw), eje(py, ph));
    (x, y, ancho, alto)
}

/// Rectángulo (x, y, ancho, alto) entre dos esquinas, en cualquier orden.
pub fn normalizar(a: (i32, i32), b: (i32, i32)) -> (i32, i32, u32, u32) {
    (
        (a.0.min(b.0)),
        (a.1.min(b.1)),
        (a.0 - b.0).unsigned_abs(),
        (a.1 - b.1).unsigned_abs(),
    )
}

