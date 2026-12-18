//! El equipo enlazado: su ficha guardada, cómo se lee y cómo se muestra.
use super::*;

#[derive(Debug, PartialEq, Clone)]
pub struct Equipo {
    pub ficha: Ficha,
    pub ip: Ipv4Addr,
    /// Dónde está el otro equipo visto desde este.
    pub lado: Lado,
    /// La clave de la carpeta de este equipo (la del otro va en `ficha.clave`). Vacía en un enlace anterior a la carpeta compartida.
    pub clave_propia: String,
    /// Si este equipo le ofrece su carpeta al otro.
    pub ofrece: bool,
    /// Si el mouse y el teclado compartidos están encendidos: `solh-sesion lan-mouse` solo corre con esto y el puerto UDP 4242 solo está abierto
    /// con esto. Un enlace anterior al interruptor no trae el campo y cuenta como encendido (así funcionaba).
    pub mouse: bool,
    /// Si este equipo monta la carpeta del otro en `~/Equipos/<nombre>` (lo hace `solh-sesion carpeta-otro`).
    pub usa: bool,
}

pub(super) fn archivo_equipos() -> Option<PathBuf> {
    entorno::casa().map(|c| c.join(".config/solh/equipos.json"))
}

pub fn equipo_enlazado() -> Option<Equipo> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(archivo_equipos()?).ok()?).ok()?;
    let (nombre, huella) = (v["nombre"].as_str()?, v["huella"].as_str()?);
    if !protocolo::nombre_valido(nombre) || !protocolo::huella_valida(huella) {
        return None;
    }
    // Un enlace de antes de la carpeta compartida no tiene claves: sigue enlazado (mouse y teclado), pero no puede ofrecer ni usar carpetas.
    let clave = |campo: &str| {
        v[campo]
            .as_str()
            .filter(|c| protocolo::clave_valida(c))
            .unwrap_or("")
            .to_string()
    };
    Some(Equipo {
        ficha: Ficha {
            nombre: nombre.into(),
            huella: huella.into(),
            clave: clave("clave_otro"),
            llave_host: v["llave_host"]
                .as_str()
                .filter(|l| protocolo::llave_host_valida(l))
                .unwrap_or("")
                .to_string(),
        },
        ip: v["ip"]
            .as_str()?
            .parse::<Ipv4Addr>()
            .ok()
            .filter(Ipv4Addr::is_private)?,
        lado: Lado::leer(v["lado"].as_str()?)?,
        clave_propia: clave("clave_propia"),
        ofrece: v["ofrece"].as_bool().unwrap_or(false),
        mouse: v["mouse"].as_bool().unwrap_or(true),
        usa: v["usa"].as_bool().unwrap_or(false),
    })
}

pub(super) fn guardar(e: &Equipo) -> Result<(), Error> {
    let ruta = archivo_equipos()
        .ok_or_else(|| Error::Http(500, "No se encontró la carpeta personal.".into()))?;
    let v = json!({"nombre": e.ficha.nombre, "huella": e.ficha.huella, "ip": e.ip.to_string(), "lado": e.lado.texto(),
        "clave_propia": e.clave_propia, "clave_otro": e.ficha.clave, "llave_host": e.ficha.llave_host, "ofrece": e.ofrece, "usa": e.usa, "mouse": e.mouse});
    solh_base::seguridad::escribir_privado(&ruta, format!("{v:#}\n").as_bytes())
        .map_err(|m| Error::Http(500, format!("No se pudo guardar el equipo enlazado: {m}")))
}

pub(super) fn json_equipo(e: &Equipo) -> Value {
    // Sin las claves: la API solo dice si este equipo ofrece su carpeta y si el enlace ya trae las claves.
    json!({"nombre": e.ficha.nombre, "ip": e.ip.to_string(), "lado": e.lado.texto(), "huella": e.ficha.huella, "ofrece": e.ofrece, "usa": e.usa, "mouse": e.mouse,
        "carpeta_disponible": protocolo::clave_valida(&e.clave_propia) && protocolo::clave_valida(&e.ficha.clave),
        // Para montar la carpeta del otro hace falta además su llave de host: sin ella no se puede saber si del otro lado está ese equipo.
        "carpeta_del_otro": protocolo::clave_valida(&e.ficha.clave) && protocolo::llave_host_valida(&e.ficha.llave_host)})
}
