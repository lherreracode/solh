//! Perfiles guardados en `~/.config/solh/vpn.json`. Solo servidor, protocolo, usuario y grupo: la contraseña no se guarda nunca.
use crate::validar;
use serde_json::{json, Value};
use solh_complemento::error::{Error, Resultado};
use std::path::PathBuf;

#[derive(Clone)]
pub struct Perfil {
    pub id: String,
    pub nombre: String,
    pub servidor: String,
    pub protocolo: String,
    pub usuario: String,
    pub grupo: String,
    /// Inicio de sesión en el navegador (SAML / Microsoft, Google, Okta…) en vez de usuario y contraseña.
    pub navegador: bool,
    /// Certificado de cliente (PEM o PKCS#12) y, si va aparte, su llave privada. Deben estar en la carpeta personal.
    pub certificado: String,
    pub llave: String,
    /// Script de verificación del equipo (HostScan de Cisco) instalado por el administrador; ver `ayudante::csd_valido`.
    pub hostscan: String,
}

impl Perfil {
    pub fn a_json(&self) -> Value {
        json!({"id": self.id, "nombre": self.nombre, "servidor": self.servidor, "protocolo": self.protocolo,
            "usuario": self.usuario, "grupo": self.grupo, "navegador": self.navegador,
            "certificado": self.certificado, "llave": self.llave, "hostscan": self.hostscan})
    }

    fn de_json(v: &Value) -> Option<Perfil> {
        let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let p = Perfil {
            id: t("id"),
            nombre: t("nombre"),
            servidor: t("servidor"),
            protocolo: t("protocolo"),
            usuario: t("usuario"),
            grupo: t("grupo"),
            navegador: v["navegador"].as_bool().unwrap_or(false),
            certificado: t("certificado"),
            llave: t("llave"),
            hostscan: t("hostscan"),
        };
        p.validar().ok()?;
        Some(p)
    }

    pub fn validar(&self) -> Result<(), String> {
        if self.id.is_empty()
            || self.id.len() > 40
            || !self
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err("Identificador no válido.".into());
        }
        if self.nombre.trim().is_empty() {
            return Err("Ponle un nombre a la conexión.".into());
        }
        validar::texto_corto(&self.nombre, "El nombre")?;
        validar::servidor(&self.servidor)?;
        validar::protocolo(&self.protocolo)?;
        validar::texto_corto(&self.usuario, "El usuario")?;
        validar::texto_corto(&self.grupo, "El grupo")?;
        for (r, que) in [
            (&self.certificado, "El certificado"),
            (&self.llave, "La llave del certificado"),
            (&self.hostscan, "El script de verificación"),
        ] {
            if !r.is_empty() {
                validar::ruta(r, que)?;
            }
        }
        if !self.llave.is_empty() && self.certificado.is_empty() {
            return Err("La llave necesita su certificado.".into());
        }
        Ok(())
    }
}

fn archivo() -> Result<PathBuf, Error> {
    solh_complemento::entorno::casa()
        .map(|c| c.join(".config/solh/vpn.json"))
        .ok_or(Error::de(503, "No se conoce la carpeta personal."))
}

pub fn leer() -> Vec<Perfil> {
    let Ok(texto) = archivo()
        .and_then(|a| std::fs::read_to_string(a).map_err(|e| Error::io(&e, "leer los perfiles")))
    else {
        return Vec::new();
    };
    let v: Value = serde_json::from_str(&texto).unwrap_or_default();
    v["perfiles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Perfil::de_json)
        .collect()
}

fn escribir(perfiles: &[Perfil]) -> Result<(), Error> {
    let a = archivo()?;
    if let Some(d) = a.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(&e, "guardar los perfiles"))?;
    }
    let tmp = a.with_extension("json.tmp");
    let texto =
        json!({"perfiles": perfiles.iter().map(Perfil::a_json).collect::<Vec<_>>()}).to_string();
    std::fs::write(&tmp, texto)
        .and_then(|()| std::fs::rename(&tmp, &a))
        .map_err(|e| Error::io(&e, "guardar los perfiles"))
}

pub fn buscar(id: &str) -> Option<Perfil> {
    leer().into_iter().find(|p| p.id == id)
}

/// Crea o reemplaza (por `id`) un perfil. Sin `id`, se crea uno nuevo.
pub fn guardar(cuerpo: &[u8]) -> Resultado {
    let v: Value =
        serde_json::from_slice(cuerpo).map_err(|_| Error::de(400, "Petición no válida."))?;
    let t = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    let mut perfiles = leer();
    let id = if t("id").is_empty() {
        nuevo_id(&perfiles)
    } else {
        t("id")
    };
    let p = Perfil {
        id: id.clone(),
        nombre: t("nombre"),
        servidor: t("servidor"),
        protocolo: if t("protocolo").is_empty() {
            "anyconnect".into()
        } else {
            t("protocolo")
        },
        usuario: t("usuario"),
        grupo: t("grupo"),
        navegador: v["navegador"].as_bool().unwrap_or(false),
        certificado: t("certificado"),
        llave: t("llave"),
        hostscan: t("hostscan"),
    };
    p.validar().map_err(|m| Error::de(400, m))?;
    match perfiles.iter_mut().find(|x| x.id == id) {
        Some(x) => *x = p,
        None => {
            if perfiles.len() >= 50 {
                return Err(Error::de(400, "Hay demasiadas conexiones guardadas."));
            }
            perfiles.push(p);
        }
    }
    escribir(&perfiles)?;
    Ok(json!({"ok": true, "id": id}))
}

pub fn borrar(id: &str) -> Resultado {
    let mut perfiles = leer();
    perfiles.retain(|p| p.id != id);
    escribir(&perfiles)?;
    Ok(json!({"ok": true}))
}

fn nuevo_id(existentes: &[Perfil]) -> String {
    let base = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let mut n = base;
    while existentes.iter().any(|p| p.id == format!("c{n}")) {
        n += 1;
    }
    format!("c{n}")
}

