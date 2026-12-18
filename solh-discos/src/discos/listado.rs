use super::*;

// ---------------------------------------------------------------- listado

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Particion {
    pub nombre: String,
    pub ruta: String,
    pub tamano: u64,
    pub fs: Option<String>,
    pub etiqueta: Option<String>,
    pub uuid: Option<String>,
    pub partuuid: Option<String>,
    pub solo_lectura: bool,
    pub tiene_hijos: bool,
    pub montajes: Vec<String>,
    pub libre: Option<u64>,
    pub usado: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disco {
    pub nombre: String,
    pub ruta: String,
    pub modelo: String,
    pub fabricante: String,
    pub serie: Option<String>,
    pub bus: Option<String>,
    pub tamano: u64,
    pub tabla: Option<String>,
    pub solo_lectura: bool,
    pub extraible: bool,
    /// Algún montaje (propio o de sus hijos: particiones, cifrados, LVM) es del sistema, o es swap.
    pub sistema: bool,
    pub fs: Option<String>,
    pub etiqueta: Option<String>,
    pub montajes: Vec<String>,
    pub particiones: Vec<Particion>,
}

impl Disco {
    /// `Ok` si se puede ofrecer y formatear; si no, el motivo.
    pub fn permitido(&self) -> Result<(), &'static str> {
        if self.sistema {
            Err("Es el disco del sistema en marcha.")
        } else if self.solo_lectura {
            Err("Está protegido contra escritura.")
        } else if self.tamano == 0 {
            Err("No tiene medio (tamaño 0).")
        } else {
            Ok(())
        }
    }
}

pub(super) fn booleano(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::String(s) => s == "1" || s == "true",
        Value::Number(n) => n.as_u64() == Some(1),
        _ => false,
    }
}

pub(super) fn numero(v: &Value) -> u64 {
    match v {
        Value::Number(n) => n.as_u64().unwrap_or(0),
        Value::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

pub(super) fn texto_opc(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub(super) fn montajes_de(v: &Value) -> Vec<String> {
    match v.get("mountpoints") {
        Some(Value::Array(l)) => l
            .iter()
            .filter_map(|m| m.as_str())
            .map(str::to_string)
            .collect(),
        _ => v
            .get("mountpoint")
            .and_then(Value::as_str)
            .map(|m| vec![m.to_string()])
            .unwrap_or_default(),
    }
}

/// ¿Algún nodo del árbol (él o sus hijos) tiene un montaje del sistema o es swap?
pub(super) fn toca_el_sistema(nodo: &Value) -> bool {
    let propio = montajes_de(nodo)
        .iter()
        .any(|m| MONTAJES_DEL_SISTEMA.contains(&m.as_str()) || m == "[SWAP]")
        || nodo.get("fstype").and_then(Value::as_str) == Some("swap");
    propio
        || nodo
            .get("children")
            .and_then(Value::as_array)
            .is_some_and(|h| h.iter().any(toca_el_sistema))
}

pub(super) fn aplanar_particiones(nodo: &Value, salida: &mut Vec<Particion>) {
    for h in nodo
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if matches!(h.get("type").and_then(Value::as_str), Some("part")) {
            salida.push(Particion {
                nombre: h["name"].as_str().unwrap_or("").to_string(),
                ruta: h["path"].as_str().unwrap_or("").to_string(),
                tamano: numero(&h["size"]),
                fs: texto_opc(&h["fstype"]),
                etiqueta: texto_opc(&h["label"]),
                uuid: texto_opc(&h["uuid"]),
                partuuid: texto_opc(&h["partuuid"]),
                solo_lectura: booleano(&h["ro"]),
                tiene_hijos: h["children"]
                    .as_array()
                    .is_some_and(|hijos| !hijos.is_empty()),
                montajes: montajes_de(h),
                libre: h.get("fsavail").filter(|x| !x.is_null()).map(numero),
                usado: h.get("fsused").filter(|x| !x.is_null()).map(numero),
            });
        }
    }
}

/// De la salida de `lsblk --json --bytes` (árbol) a la lista de discos (`type == "disk"`).
pub fn discos_de(lsblk: &Value) -> Vec<Disco> {
    let mut discos = Vec::new();
    for d in lsblk
        .get("blockdevices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if d.get("type").and_then(Value::as_str) != Some("disk") {
            continue;
        }
        let nombre = d["name"].as_str().unwrap_or("").to_string();
        if nombre.is_empty()
            || !nombre
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            continue;
        }
        let bus = texto_opc(&d["tran"]);
        let mut particiones = Vec::new();
        aplanar_particiones(d, &mut particiones);
        discos.push(Disco {
            ruta: d["path"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("/dev/{nombre}")),
            nombre,
            modelo: texto_opc(&d["model"]).unwrap_or_default(),
            fabricante: texto_opc(&d["vendor"]).unwrap_or_default(),
            serie: texto_opc(&d["serial"]),
            extraible: booleano(&d["rm"])
                || booleano(&d["hotplug"])
                || bus.as_deref() == Some("usb"),
            bus,
            tamano: numero(&d["size"]),
            tabla: texto_opc(&d["pttype"]),
            solo_lectura: booleano(&d["ro"]),
            sistema: toca_el_sistema(d),
            fs: texto_opc(&d["fstype"]),
            etiqueta: texto_opc(&d["label"]),
            montajes: montajes_de(d),
            particiones,
        });
    }
    discos
}

pub(super) fn lsblk(sis: &Sistema, est: &Estado) -> Result<Value, Error> {
    let orden = Orden::nueva("lsblk")
        .args(["--json", "--bytes", "--output", "NAME,PATH,SIZE,TYPE,FSTYPE,LABEL,UUID,PARTUUID,MOUNTPOINTS,RM,HOTPLUG,TRAN,MODEL,VENDOR,SERIAL,PTTYPE,RO,FSAVAIL,FSUSED"])
        .si_simula(lsblk_de_ejemplo(&est.ejemplo).to_string());
    let salida = sis.ejecutar(&orden).map_err(|f| match f {
        Fallo::NoArranco(e) => Error::Http(503, format!("No se pudo ejecutar lsblk: {e}")),
        _ => Error::Http(500, "No se pudieron consultar los discos.".into()),
    })?;
    serde_json::from_str(&salida)
        .map_err(|_| Error::Http(500, "Respuesta inválida de lsblk.".into()))
}
