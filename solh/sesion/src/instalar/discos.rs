//! Los discos del equipo: cuál es el del USB en vivo, cuáles se pueden elegir para instalar y dónde está su partición EFI.
use super::*;

#[derive(Debug, Clone, PartialEq)]
pub struct Disco {
    pub ruta: String,
    pub nombre: String,
    pub tamano: u64,
    pub modelo: String,
    pub serie: String,
    pub bus: String,
}

impl Disco {
    pub(super) fn json(&self) -> Value {
        json!({ "ruta": self.ruta, "nombre": self.nombre, "tamano": self.tamano, "modelo": self.modelo, "serie": self.serie, "bus": self.bus })
    }
}

pub(super) fn texto(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").trim().to_string()
}

pub(super) fn hay_montaje(d: &Value) -> bool {
    let propio = d["mountpoints"]
        .as_array()
        .is_some_and(|m| m.iter().any(|x| x.as_str().is_some_and(|s| !s.is_empty())));
    propio
        || d["children"]
            .as_array()
            .is_some_and(|h| h.iter().any(hay_montaje))
}

/// Nombre del disco que contiene la raíz actual (cualquier nivel por debajo montado en «/», también detrás de LUKS).
pub fn disco_de_la_raiz(lsblk: &Value) -> Option<String> {
    fn monta_raiz(d: &Value) -> bool {
        d["mountpoints"]
            .as_array()
            .is_some_and(|m| m.iter().any(|x| x.as_str() == Some("/")))
            || d["children"]
                .as_array()
                .is_some_and(|h| h.iter().any(monta_raiz))
    }
    lsblk["blockdevices"]
        .as_array()?
        .iter()
        .find(|d| monta_raiz(d))
        .map(|d| texto(d, "name"))
}

/// El bus del disco con la raíz (`usb`, `sata`, `nvme`…) según lsblk.
pub fn bus_del_disco(lsblk: &Value, nombre: &str) -> Option<String> {
    lsblk["blockdevices"]
        .as_array()?
        .iter()
        .find(|d| texto(d, "name") == nombre)
        .map(|d| texto(d, "tran"))
}

/// ¿Es este el USB en vivo? Hace falta la marca de SOLH en USB y que la raíz esté en un disco del bus USB.
pub fn es_vivo(marca_presente: bool, bus_raiz: Option<&str>) -> bool {
    marca_presente && bus_raiz == Some("usb")
}

/// Discos donde se puede instalar: enteros, de escritura, sin nada montado (ni swap), con sitio suficiente y que no sean el del sistema en vivo.
pub fn candidatos(lsblk: &Value, disco_vivo: &str, minimo: u64) -> Vec<Disco> {
    let vacio = Vec::new();
    lsblk["blockdevices"]
        .as_array()
        .unwrap_or(&vacio)
        .iter()
        .filter_map(|d| {
            let nombre = texto(d, "name");
            let sospechoso = ["loop", "ram", "zram", "sr", "fd", "md", "dm-", "nbd"]
                .iter()
                .any(|p| nombre.starts_with(p));
            let tamano = d["size"].as_u64().unwrap_or(0);
            if texto(d, "type") != "disk"
                || sospechoso
                || nombre == disco_vivo
                || d["ro"].as_bool().unwrap_or(false)
                || tamano < minimo
                || hay_montaje(d)
            {
                return None;
            }
            Some(Disco {
                ruta: texto(d, "path"),
                nombre,
                tamano,
                modelo: texto(d, "model"),
                serie: texto(d, "serial"),
                bus: texto(d, "tran"),
            })
        })
        .collect()
}

pub(super) fn lsblk(s: &mut dyn Sistema) -> R<Value> {
    let salida = s.orden(
        "lsblk",
        &[
            "-J",
            "-b",
            "-o",
            "NAME,PATH,TYPE,SIZE,RO,RM,TRAN,MODEL,SERIAL,MOUNTPOINTS,LABEL,PARTLABEL",
        ],
    )?;
    serde_json::from_str(&salida).map_err(|_| "lsblk devolvió algo que no se entiende.".to_string())
}

pub(super) const ETIQUETA_ESP: &str = "SOLH-EFI";

/// La partición EFI del USB en vivo: la del disco desde el que arrancó el sistema. No se busca por etiqueta en todo el equipo porque el instalador
/// formatea el disco destino con esa misma etiqueta: con dos particiones «SOLH-EFI», `blkid -L` podía devolver la nueva (vacía) y no la del USB.
pub fn esp_del_disco(lsblk: &Value, disco: &str) -> Option<String> {
    let d = lsblk["blockdevices"]
        .as_array()?
        .iter()
        .find(|d| texto(d, "name") == disco)?;
    d["children"]
        .as_array()?
        .iter()
        .find(|h| texto(h, "label") == ETIQUETA_ESP || texto(h, "partlabel") == ETIQUETA_ESP)
        .map(|h| texto(h, "path"))
        .filter(|p| !p.is_empty())
}

/// Lo que ocupa el sistema en vivo más un margen: el disco debe tener al menos esto (más la partición EFI).
pub(super) fn tamano_minimo() -> R<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(Path::new("/").as_os_str().as_bytes()).unwrap();
    // SAFETY: Estructura de enteros: todo en cero es un valor válido.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` es una cadena C válida y `s` un statvfs propio y escribible, ambos vivos durante la llamada.
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return Err("No se pudo medir el sistema en vivo.".into());
    }
    let usado = (s.f_blocks as u64).saturating_sub(s.f_bfree as u64) * s.f_frsize as u64;
    Ok(usado + MARGEN_BYTES + (ESP_MIB << 20))
}
