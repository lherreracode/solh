use super::*;

// ---------------------------------------------------------------- plan

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fs {
    Fat32,
    Exfat,
    Ntfs,
    Ext4,
}

impl Fs {
    pub fn de(t: &str) -> Option<Fs> {
        Some(match t {
            "fat32" => Fs::Fat32,
            "exfat" => Fs::Exfat,
            "ntfs" => Fs::Ntfs,
            "ext4" => Fs::Ext4,
            _ => return None,
        })
    }
    /// El tipo que entiende `udisks2`.
    pub(super) fn tipo_udisks(self) -> &'static str {
        match self {
            Fs::Fat32 => "vfat",
            Fs::Exfat => "exfat",
            Fs::Ntfs => "ntfs",
            Fs::Ext4 => "ext4",
        }
    }
    /// Su nombre en el pedido y en la lista de disponibles (`fat32`, `exfat`…).
    pub(super) fn clave(self) -> &'static str {
        match self {
            Fs::Fat32 => "fat32",
            Fs::Exfat => "exfat",
            Fs::Ntfs => "ntfs",
            Fs::Ext4 => "ext4",
        }
    }
    pub(super) fn etiqueta_max(self) -> usize {
        match self {
            Fs::Fat32 => 11,
            Fs::Exfat => 15,
            Fs::Ntfs => 32,
            Fs::Ext4 => 16,
        }
    }
    /// La herramienta que `udisks2` ejecuta para crearlo.
    pub(super) fn herramientas(self) -> &'static [&'static str] {
        match self {
            Fs::Fat32 => &["mkfs.vfat", "mkfs.fat"],
            Fs::Exfat => &["mkfs.exfat"],
            Fs::Ntfs => &["mkfs.ntfs", "mkntfs"],
            Fs::Ext4 => &["mkfs.ext4"],
        }
    }
    /// FAT y exFAT no distinguen mayúsculas en la etiqueta y FAT las guarda en mayúsculas.
    pub(super) fn etiqueta(self, e: &str) -> String {
        if self == Fs::Fat32 {
            e.to_uppercase()
        } else {
            e.to_string()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tabla {
    Gpt,
    Mbr,
}

impl Tabla {
    pub(super) fn tipo_udisks(self) -> &'static str {
        match self {
            Tabla::Gpt => "gpt",
            Tabla::Mbr => "dos",
        }
    }
}

/// La etiqueta del volumen: letras, números, espacios, guion y guion bajo (con acentos), sin pasarse del largo que admite el sistema de archivos.
pub fn etiqueta_valida(fs: Fs, e: &str) -> Result<String, Error> {
    let e = e.trim();
    if e.chars().count() > fs.etiqueta_max() {
        return Err(Error::Http(
            400,
            format!(
                "La etiqueta admite hasta {} caracteres con este sistema de archivos.",
                fs.etiqueta_max()
            ),
        ));
    }
    if !e
        .chars()
        .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
    {
        return Err(Error::Http(
            400,
            "La etiqueta solo admite letras, números, espacios, guion y guion bajo.".into(),
        ));
    }
    Ok(fs.etiqueta(e))
}

pub fn clave_valida(c: &str) -> Result<(), Error> {
    let n = c.chars().count();
    if n < MIN_CLAVE {
        return Err(Error::Http(
            400,
            format!("La clave de cifrado debe tener al menos {MIN_CLAVE} caracteres."),
        ));
    }
    if n > MAX_CLAVE || c.contains('\0') {
        return Err(Error::Http(400, "La clave de cifrado no es válida.".into()));
    }
    Ok(())
}

/// Lo que hay que hacer, ya validado.
#[derive(Clone)]
pub struct Plan {
    pub nombre: String,
    pub ruta: String,
    pub es_disco: bool,
    pub fs: Fs,
    pub etiqueta: String,
    /// Solo para un disco entero: con tabla de particiones (y una partición) o sin ella (el sistema de archivos ocupa todo el disco).
    pub tabla: Option<Tabla>,
    pub borrado: bool,
    pub clave: Option<String>,
    /// Dispositivos con algo montado que hay que desmontar antes de empezar (el disco y sus particiones), por su ruta (`/dev/sda1`).
    pub montados: Vec<String>,
}

impl std::fmt::Debug for Plan {
    // sin la clave: un `{:?}` de un plan nunca la deja en un registro
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Plan {{ ruta: {:?}, fs: {:?}, etiqueta: {:?}, tabla: {:?}, borrado: {}, cifrado: {} }}", self.ruta, self.fs, self.etiqueta, self.tabla, self.borrado, self.clave.is_some())
    }
}

/// Lo que manda el cliente. Todo se vuelve a validar contra los discos que hay ahora.
#[derive(Debug, Default)]
pub struct Pedido {
    pub ruta: String,
    pub sistema: String,
    pub etiqueta: String,
    pub tabla: String,
    pub borrado: bool,
    pub clave: Option<String>,
    pub confirmar: String,
    pub tamano: u64,
    pub serie: Option<String>,
    pub partuuid: Option<String>,
}

pub fn pedido_de(cuerpo: &[u8]) -> Result<Pedido, Error> {
    let v: Value = serde_json::from_slice(cuerpo)
        .ok()
        .filter(Value::is_object)
        .ok_or(Error::Http(400, "Petición no válida.".into()))?;
    let cadena = |k: &str, max: usize| -> Result<String, Error> {
        match v.get(k) {
            None | Some(Value::Null) => Ok(String::new()),
            Some(Value::String(s)) if s.chars().count() <= max => Ok(s.clone()),
            _ => Err(Error::Http(400, format!("Valor no válido: {k}"))),
        }
    };
    Ok(Pedido {
        ruta: cadena("ruta", 64)?,
        sistema: cadena("sistema", 16)?,
        etiqueta: cadena("etiqueta", 64)?,
        tabla: cadena("tabla", 16)?,
        borrado: v.get("borrado").and_then(Value::as_bool).unwrap_or(false),
        clave: match v.get("clave") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            _ => return Err(Error::Http(400, "Valor no válido: clave".into())),
        },
        confirmar: cadena("confirmar", 64)?,
        tamano: v.get("tamano").and_then(Value::as_u64).unwrap_or(0),
        serie: match v.get("serie") {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            _ => None,
        },
        partuuid: Some(cadena("partuuid", 64)?).filter(|s| !s.is_empty()),
    })
}

pub(super) fn confirmar_destino(
    p: &Pedido,
    disco: &Disco,
    nombre: &str,
    tamano: u64,
) -> Result<(), Error> {
    if p.confirmar != nombre {
        return Err(Error::Http(
            403,
            "El nombre escrito para confirmar no coincide con el del dispositivo.".into(),
        ));
    }
    if p.tamano != tamano {
        return Err(Error::Http(
            409,
            "El tamaño del dispositivo cambió desde que lo elegiste; vuelve a elegirlo.".into(),
        ));
    }
    if disco.serie.is_some() && p.serie != disco.serie {
        return Err(Error::Http(
            409,
            "El dispositivo no es el que elegiste (otro número de serie); vuelve a elegirlo."
                .into(),
        ));
    }
    Ok(())
}

/// Comprueba el pedido contra los discos de ahora y lo convierte en un plan. Es la barrera final antes de tocar un disco.
pub fn planificar(p: &Pedido, discos: &[Disco]) -> Result<Plan, Error> {
    let prohibido = |m: &str| Error::Http(403, m.to_string());
    // el destino: un disco entero o una partición de uno de ellos
    let (disco, particion) = discos
        .iter()
        .find_map(|d| {
            if d.ruta == p.ruta {
                Some((d, None))
            } else {
                d.particiones
                    .iter()
                    .find(|x| x.ruta == p.ruta)
                    .map(|x| (d, Some(x)))
            }
        })
        .ok_or(Error::Http(
            404,
            "No se encontró ese dispositivo (¿se desconectó?).".into(),
        ))?;
    disco
        .permitido()
        .map_err(|m| prohibido(&format!("No se puede formatear este dispositivo: {m}")))?;
    let (nombre, tamano) = match particion {
        Some(x) => (x.nombre.clone(), x.tamano),
        None => (disco.nombre.clone(), disco.tamano),
    };
    // el usuario escribió el nombre; el tamaño y la serie son los que se le mostraron
    confirmar_destino(p, disco, &nombre, tamano)?;
    let fs = Fs::de(&p.sistema).ok_or(Error::Http(400, "Sistema de archivos no válido.".into()))?;
    let etiqueta = etiqueta_valida(fs, &p.etiqueta)?;
    let tabla = match (particion.is_some(), p.tabla.as_str()) {
        (true, "" | "ninguna") => None,
        (true, _) => {
            return Err(Error::Http(
                400,
                "La tabla de particiones solo se elige al formatear un disco entero.".into(),
            ))
        }
        (false, "gpt") => Some(Tabla::Gpt),
        (false, "mbr") => Some(Tabla::Mbr),
        (false, "" | "ninguna") => None,
        (false, _) => return Err(Error::Http(400, "Tabla de particiones no válida.".into())),
    };
    if let Some(c) = &p.clave {
        clave_valida(c)?;
    }
    // todo lo que esté montado dentro de ese disco se suelta antes
    let mut montados: Vec<String> = Vec::new();
    match particion {
        Some(x) => {
            if !x.montajes.is_empty() {
                montados.push(x.ruta.clone());
            }
        }
        None => {
            if !disco.montajes.is_empty() {
                montados.push(disco.ruta.clone());
            }
            montados.extend(
                disco
                    .particiones
                    .iter()
                    .filter(|x| !x.montajes.is_empty())
                    .map(|x| x.ruta.clone()),
            );
        }
    }
    Ok(Plan {
        nombre,
        ruta: p.ruta.clone(),
        es_disco: particion.is_none(),
        fs,
        etiqueta,
        tabla,
        borrado: p.borrado,
        clave: p.clave.clone(),
        montados,
    })
}
