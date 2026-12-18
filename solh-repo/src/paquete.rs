use super::*;

// ---------------------------------------------------------------- el paquete

#[derive(Debug, PartialEq)]
pub struct Cargo {
    pub binario: String,
    pub destino: String,
}

#[derive(Debug, PartialEq)]
pub struct Archivo {
    pub origen: String,
    pub destino: String,
    /// Permisos del archivo instalado (0644 por omisión; 0755 para ejecutables; 0440 para un sudoers.d).
    pub modo: u32,
    /// `"modo": "origen"`: se copia el árbol tal cual (permisos de cada archivo y enlaces simbólicos), para runtimes ya armados como Node. Solo para árboles de confianza.
    pub conservar: bool,
}

#[derive(Debug, PartialEq)]
pub struct Paquete {
    pub paquete: String,
    pub version: String,
    pub arquitectura: String,
    pub seccion: String,
    pub prioridad: String,
    pub mantenedor: String,
    pub descripcion: String,
    pub detalle: String,
    pub depende: Vec<String>,
    /// `Replaces` y `Breaks` de Debian: para que un paquete nuevo se quede con archivos de otro (p. ej. al separar `solh-juegos` en un paquete por juego).
    pub reemplaza: Vec<String>,
    pub rompe: Vec<String>,
    pub solo_en_solh: bool,
    pub cargo: Option<Cargo>,
    pub archivos: Vec<Archivo>,
    /// Scripts de mantenimiento (`postinst`, `prerm`, `postrm`) y el archivo del proyecto que los trae. `preinst` está reservado para `solo_en_solh`.
    pub scripts: Vec<(String, String)>,
}

/// Una dependencia: un nombre de paquete, con una restricción de versión opcional como en Debian: «nodejs (>= 20)».
pub(super) fn dependencia_valida(d: &str) -> bool {
    match d.split_once(" (") {
        None => nombre_valido(d),
        Some((nombre, resto)) => {
            let Some(r) = resto.strip_suffix(')') else {
                return false;
            };
            let Some((op, version)) = r.split_once(' ') else {
                return false;
            };
            nombre_valido(nombre)
                && [">=", "<=", "=", ">>", "<<"].contains(&op)
                && !version.is_empty()
                && version.len() <= 40
                && version
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".+~:-".contains(&b))
        }
    }
}

pub(super) fn nombre_valido(n: &str) -> bool {
    let b = n.as_bytes();
    b.len() >= 2
        && b.len() <= 100
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.')
        })
}

pub(super) fn version_valida(v: &str) -> bool {
    let b = v.as_bytes();
    !b.is_empty()
        && b.len() <= 60
        && b[0].is_ascii_digit()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'+' | b'~' | b'-'))
}

/// Una ruta relativa dentro del paquete: sin barra inicial, sin `..` y solo con caracteres de archivo comunes.
pub(super) fn destino_valido(d: &str) -> bool {
    !d.is_empty()
        && !d.starts_with('/')
        && !d.contains("..")
        && !d.contains("//")
        && d.len() <= 200
        && d.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b'/' | b'+'))
}

pub fn leer_paquete(json: &str) -> R<Paquete> {
    let v: Value = serde_json::from_str(json)
        .map_err(|x| format!("paquete.json no es un JSON válido: {x}"))?;
    let texto = |c: &str| v[c].as_str().unwrap_or("").trim().to_string();
    let paquete = texto("paquete");
    if !nombre_valido(&paquete) {
        return Err(format!("nombre de paquete no válido: «{paquete}»"));
    }
    let version = texto("version");
    if !version_valida(&version) {
        return Err(format!("versión no válida: «{version}»"));
    }
    let arquitectura = texto("arquitectura");
    if !ARQUITECTURAS.contains(&arquitectura.as_str()) && arquitectura != "all" {
        return Err(format!(
            "arquitectura no admitida: «{arquitectura}» (amd64, arm64 o all)"
        ));
    }
    let descripcion = texto("descripcion");
    if descripcion.is_empty() || descripcion.contains('\n') {
        return Err("falta la descripción corta (una línea)".into());
    }
    let mantenedor = texto("mantenedor");
    if !mantenedor.contains('<') || !mantenedor.ends_with('>') {
        return Err("el mantenedor se escribe «Nombre <correo>»".into());
    }
    let depende: Vec<String> = v["depende"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|d| d.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    if let Some(d) = depende.iter().find(|d| !dependencia_valida(d)) {
        return Err(format!("dependencia no válida: «{d}»"));
    }
    let lista = |campo: &str| -> R<Vec<String>> {
        let l: Vec<String> = v[campo]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|d| d.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        match l.iter().find(|d| !dependencia_valida(d)) {
            Some(d) => Err(format!("«{campo}» no válido: «{d}»")),
            None => Ok(l),
        }
    };
    let (reemplaza, rompe) = (lista("reemplaza")?, lista("rompe")?);
    let cargo = match v["cargo"].as_object() {
        None => None,
        Some(_) => {
            let c = Cargo {
                binario: v["cargo"]["binario"].as_str().unwrap_or("").to_string(),
                destino: v["cargo"]["destino"].as_str().unwrap_or("").to_string(),
            };
            if !nombre_valido(&c.binario) || !destino_valido(&c.destino) {
                return Err(
                    "«cargo» necesita el nombre del binario y su destino dentro del paquete".into(),
                );
            }
            Some(c)
        }
    };
    let mut archivos = Vec::new();
    for a in v["archivos"].as_array().into_iter().flatten() {
        let (origen, destino) = (
            a["origen"].as_str().unwrap_or("").to_string(),
            a["destino"].as_str().unwrap_or("").to_string(),
        );
        if !destino_valido(&destino) || !destino_valido(&origen) {
            return Err(format!("archivo no válido: «{origen}» → «{destino}»"));
        }
        let conservar = a["modo"].as_str() == Some("origen");
        let modo = match a["modo"].as_str().filter(|_| !conservar) {
            None => 0o644,
            Some(m) => u32::from_str_radix(m, 8).ok().filter(|m| [0o644, 0o755, 0o440, 0o600, 0o640, 0o750].contains(m)).ok_or_else(|| format!("modo no permitido en «{destino}»: {m} (0644, 0755, 0440, 0600, 0640 o 0750)"))?,
        };
        archivos.push(Archivo {
            origen,
            destino,
            modo,
            conservar,
        });
    }
    let mut scripts = Vec::new();
    if let Some(o) = v["scripts"].as_object() {
        for (nombre, origen) in o {
            let origen = origen.as_str().unwrap_or("");
            if !["postinst", "prerm", "postrm"].contains(&nombre.as_str())
                || !destino_valido(origen)
            {
                return Err(format!("script no válido: «{nombre}» (solo postinst, prerm y postrm, con una ruta del proyecto)"));
            }
            scripts.push((nombre.clone(), origen.to_string()));
        }
    }
    if cargo.is_none()
        && archivos.is_empty()
        && (texto("seccion") != "oldlibs" || depende.is_empty())
    {
        return Err("el paquete no lleva nada: falta «cargo» o «archivos»".into());
    }
    Ok(Paquete {
        paquete,
        version,
        arquitectura,
        mantenedor,
        descripcion,
        depende,
        reemplaza,
        rompe,
        solo_en_solh: v["solo_en_solh"].as_bool().unwrap_or(false),
        cargo,
        archivos,
        scripts,
        seccion: if texto("seccion").is_empty() {
            "utils".into()
        } else {
            texto("seccion")
        },
        prioridad: if texto("prioridad").is_empty() {
            "optional".into()
        } else {
            texto("prioridad")
        },
        detalle: texto("detalle"),
    })
}

/// El archivo `DEBIAN/control`. La descripción larga va con cada línea sangrada y las vacías como « .».
pub fn control(p: &Paquete, tamano_kib: u64) -> String {
    let mut s = format!("Package: {}\nVersion: {}\nArchitecture: {}\nMaintainer: {}\nSection: {}\nPriority: {}\nInstalled-Size: {}\n", p.paquete, p.version, p.arquitectura, p.mantenedor, p.seccion, p.prioridad, tamano_kib);
    if !p.depende.is_empty() {
        s += &format!("Depends: {}\n", p.depende.join(", "));
    }
    if !p.reemplaza.is_empty() {
        s += &format!("Replaces: {}\n", p.reemplaza.join(", "));
    }
    if !p.rompe.is_empty() {
        s += &format!("Breaks: {}\n", p.rompe.join(", "));
    }
    s += &format!("Description: {}\n", p.descripcion);
    for l in p.detalle.lines() {
        s += &format!(" {}\n", if l.trim().is_empty() { "." } else { l });
    }
    s
}

/// `preinst` de los paquetes que solo valen dentro de SOLH: se niega a instalarse en cualquier otro sistema.
pub fn preinst_solo_en_solh(p: &Paquete) -> String {
    format!("#!/bin/sh\nset -e\nif [ \"$1\" = install ] || [ \"$1\" = upgrade ]; then\n  if [ ! -f /usr/share/solh/shell/index.html ]; then\n    echo \"{} solo funciona dentro de SOLH: no se instala en este sistema.\" >&2\n    exit 1\n  fi\nfi\nexit 0\n", p.paquete)
}
