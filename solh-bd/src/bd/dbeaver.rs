//! Intercambio de conexiones mediante un archivo de proyecto de DBeaver.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use openssl::symm::{decrypt, encrypt, Cipher};
use serde_json::Map;
use std::collections::{BTreeSet, HashSet};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const MAX_ARCHIVO: usize = 12 * 1024 * 1024;
const MAX_DATOS: u64 = 8 * 1024 * 1024;
// Clave del formato portable de DBeaver Community. Es pública, igual que en DBeaver.
const CLAVE_DBEAVER: [u8; 16] = [
    0xba, 0xbb, 0x4a, 0x9f, 0x77, 0x4a, 0xb8, 0x53, 0xc9, 0x6c, 0x2d, 0x65, 0x3d, 0xfe, 0x54, 0x4a,
];
const IV: [u8; 16] = [0; 16];
const CONFIG: &str = "data-sources.json";
const CREDENCIALES: &str = "credentials-config.json";
const META: &str = r#"<?xml version="1.0" encoding="UTF-8"?><archive version="1"><source time="0" address="127.0.0.1" host="SOLH"/><projects><project name="SOLH" description="Conexiones de SOLH"><resource name=".dbeaver"><resource name="data-sources.json"/><resource name="credentials-config.json"/></resource></project></projects></archive>"#;

fn error(mensaje: impl Into<String>) -> Error {
    Error::Http(400, mensaje.into())
}

fn fallo_archivo(_: impl std::fmt::Display) -> Error {
    error("El archivo .dbp no es válido o está dañado.")
}

fn extraer(
    zip: &mut ZipArchive<Cursor<&[u8]>>,
    nombre: &str,
    restante: &mut u64,
) -> Result<Vec<u8>, Error> {
    let mut entrada = zip.by_name(nombre).map_err(fallo_archivo)?;
    if entrada.size() > *restante {
        return Err(error(
            "La configuración de DBeaver supera el tamaño admitido.",
        ));
    }
    let mut datos = Vec::new();
    entrada
        .by_ref()
        .take(*restante + 1)
        .read_to_end(&mut datos)
        .map_err(fallo_archivo)?;
    *restante = restante
        .checked_sub(datos.len() as u64)
        .ok_or_else(|| error("La configuración de DBeaver supera el tamaño admitido."))?;
    Ok(datos)
}

fn leer_credenciales(datos: &[u8]) -> Result<Value, Error> {
    let invalido = || {
        error("No se pudieron leer las credenciales de DBeaver. El respaldo puede estar dañado o usar una contraseña maestra.")
    };
    let plano =
        decrypt(Cipher::aes_128_cbc(), &CLAVE_DBEAVER, Some(&IV), datos).map_err(|_| invalido())?;
    let credenciales: Value =
        serde_json::from_slice(plano.get(16..).ok_or_else(invalido)?).map_err(|_| invalido())?;
    if !credenciales.is_object() {
        return Err(invalido());
    }
    Ok(credenciales)
}

fn valor<'a>(primero: &'a Value, segundo: &'a Value, campo: &str) -> &'a str {
    primero[campo]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| segundo[campo].as_str())
        .unwrap_or("")
}

fn modo_ssl(motor: &str, cfg: &Value) -> &'static str {
    let props = &cfg["properties"];
    let modo = if motor == "postgres" {
        texto(props, "sslmode")
    } else {
        texto(props, "sslMode")
    };
    match modo.to_ascii_lowercase().as_str() {
        "require" | "required" | "verify-ca" | "verify-full" | "verify_ca" | "verify_identity" => {
            "exigir"
        }
        "prefer" | "allow" | "preferred" => "preferir",
        _ if props["ssl"] == true || props["ssl"] == "true" || props["requireSSL"] == "true" => {
            "exigir"
        }
        _ if props["useSSL"] == true || props["useSSL"] == "true" => "preferir",
        _ => "no",
    }
}

fn convertir(d: &Value, credenciales: &Value) -> Result<Conexion, String> {
    let motor = match texto(d, "provider") {
        "postgresql" => "postgres",
        "mysql" | "mariadb" => "mysql",
        "sqlite" => "sqlite",
        "oracle" => "oracle",
        otro => return Err(format!("Motor no disponible en SOLH ({otro}).")),
    };
    let cfg = &d["configuration"];
    if cfg["handlers"]
        .as_object()
        .is_some_and(|handlers| handlers.values().any(|h| h["enabled"] == true))
        || !texto(cfg, "network-profile").is_empty()
        || !matches!(texto(cfg, "auth-model"), "" | "native")
            && !(motor == "oracle" && texto(cfg, "auth-model") == "oracle_native")
    {
        return Err("Usa un túnel, perfil de red o método de autenticación incompatible.".into());
    }
    let jdbc = texto(cfg, "url");
    let oracle = jdbc.strip_prefix("jdbc:oracle:thin:@");
    let url = if motor == "oracle" {
        let modo = texto(&cfg["provider-properties"], "@dbeaver-sid-service@");
        if modo.eq_ignore_ascii_case("SID") {
            return Err("La conexión Oracle usa SID. SOLH requiere un nombre de servicio.".into());
        }
        oracle.and_then(|s| {
            let direccion = if s.starts_with("//") {
                format!("tcp:{s}")
            } else {
                s.to_owned()
            };
            url::Url::parse(&direccion)
                .ok()
                .filter(|u| matches!(u.scheme(), "tcp" | "tcps"))
        })
    } else {
        jdbc.strip_prefix("jdbc:")
            .and_then(|s| url::Url::parse(s).ok())
    };
    if motor == "oracle" && oracle.is_some() && url.is_none() {
        return Err("La conexión Oracle usa un descriptor de red que SOLH no admite.".into());
    }
    let ssl = if motor == "oracle" && url.as_ref().is_some_and(|u| u.scheme() == "tcps") {
        "exigir"
    } else {
        modo_ssl(motor, cfg)
    };
    let host = cfg["host"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| url.as_ref().and_then(|u| u.host_str()))
        .unwrap_or("")
        .trim_matches(['[', ']']);
    let puerto = cfg["port"]
        .as_u64()
        .or_else(|| texto(cfg, "port").parse().ok())
        .or_else(|| url.as_ref().and_then(|u| u.port().map(u64::from)));
    let base = cfg["database"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| url.as_ref().map(|u| u.path().trim_start_matches('/')))
        .unwrap_or("");
    let archivo = cfg["database"]
        .as_str()
        .filter(|s| !s.is_empty())
        .or_else(|| jdbc.strip_prefix("jdbc:sqlite:"))
        .unwrap_or("");
    let acceso = &credenciales["#connection"];
    let clave = valor(acceso, cfg, "password");
    let datos = json!({
        "motor": motor, "nombre": texto(d, "name"), "host": host, "puerto": puerto,
        "usuario": valor(acceso, cfg, "user"), "base": if motor == "sqlite" { "" } else { base },
        "archivo": if motor == "sqlite" { archivo } else { "" }, "ssl": ssl,
        "carpeta": texto(d, "folder"), "guardar_clave": !clave.is_empty(), "clave": clave,
    });
    Conexion::desde_json(&datos).map_err(|Error::Http(_, mensaje)| mensaje)
}

struct Importacion {
    conexiones: Vec<Conexion>,
    omitidas: Vec<Value>,
}

fn leer_dbp(datos: &[u8]) -> Result<Importacion, Error> {
    if datos.len() > MAX_ARCHIVO {
        return Err(error("El archivo .dbp supera los 12 MiB."));
    }
    let mut zip = ZipArchive::new(Cursor::new(datos)).map_err(fallo_archivo)?;
    let nombres: HashSet<String> = zip
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .collect();
    let configs = nombres.iter().filter(|n| {
        let partes: Vec<_> = n.split('/').collect();
        matches!(partes.as_slice(), ["projects", proyecto, ".dbeaver", CONFIG] if !matches!(*proyecto, "" | "." | ".."))
    }).collect::<BTreeSet<_>>();
    if configs.is_empty() {
        return Err(error(
            "El .dbp no contiene proyectos con configuración de DBeaver.",
        ));
    }
    let mut restante = MAX_DATOS;
    let mut importacion = Importacion {
        conexiones: Vec::new(),
        omitidas: Vec::new(),
    };
    for nombre in configs {
        let datos = extraer(&mut zip, nombre, &mut restante)?;
        let config: Value = serde_json::from_slice(&datos)
            .map_err(|_| error("No se pudo leer la configuración del proyecto DBeaver."))?;
        let conexiones = config["connections"]
            .as_object()
            .ok_or_else(|| error("El proyecto DBeaver no contiene una lista de conexiones."))?;
        let ruta = nombre.strip_suffix(CONFIG).unwrap_or_default().to_owned() + CREDENCIALES;
        let credenciales = if nombres.contains(&ruta) {
            leer_credenciales(&extraer(&mut zip, &ruta, &mut restante)?)?
        } else {
            Value::Null
        };
        for (id, datos) in conexiones {
            match convertir(datos, &credenciales[id]) {
                Ok(c) => importacion.conexiones.push(c),
                Err(motivo) => importacion
                    .omitidas
                    .push(json!({"nombre": texto(datos, "name"), "motivo": motivo})),
            }
        }
    }
    Ok(importacion)
}

pub(super) fn importar(cuerpo: &[u8], est: &Estado) -> Resultado {
    if cuerpo.len() > MAX_ARCHIVO.div_ceil(3) * 4 {
        return Err(error("El archivo .dbp supera los 12 MiB."));
    }
    let bytes = STANDARD.decode(cuerpo).map_err(fallo_archivo)?;
    let Importacion {
        conexiones,
        omitidas,
    } = leer_dbp(&bytes)?;
    let importadas = conexiones.len();
    let claves = conexiones.iter().filter(|c| c.clave.is_some()).count();
    if !conexiones.is_empty() {
        let _guardia = bloquear(&super::conexiones::ARCHIVO);
        let mut lista = cargar(est)?;
        let mut nombres: HashSet<_> = lista.iter().map(|c| c.nombre.clone()).collect();
        for mut c in conexiones {
            let base = c.nombre.clone();
            let mut numero = 2;
            while !nombres.insert(c.nombre.clone()) {
                let sufijo = format!(" ({numero})");
                c.nombre = base.chars().take(80 - sufijo.len()).collect::<String>() + &sufijo;
                numero += 1;
            }
            c.id = super::conexiones::id_nuevo();
            lista.push(c);
        }
        super::conexiones::guardar_todo(&lista, est)?;
    }
    Ok(json!({ "importadas": importadas, "claves": claves, "omitidas": omitidas }))
}

fn crear_dbp(lista: &[Conexion]) -> Result<Vec<u8>, Error> {
    let mut conexiones = Map::new();
    let mut credenciales = Map::new();
    let mut carpetas = Map::new();
    for (i, c) in lista.iter().enumerate() {
        let (provider, driver, prefijo) = match c.motor.as_str() {
            "postgres" => ("postgresql", "postgres-jdbc", "postgresql"),
            "mysql" => ("mysql", "mysql8", "mysql"),
            "sqlite" => ("sqlite", "sqlite_jdbc", "sqlite"),
            "oracle" => ("oracle", "oracle_thin", "oracle"),
            _ => return Err(error("Hay un motor de base de datos incompatible.")),
        };
        let id = format!("{driver}-solh-{}", i + 1);
        let host = if c.host.contains(':') {
            format!("[{}]", c.host)
        } else {
            c.host.clone()
        };
        let base = if c.motor == "sqlite" {
            &c.archivo
        } else {
            &c.base
        };
        let jdbc = if c.motor == "sqlite" {
            format!("jdbc:sqlite:{base}")
        } else if c.motor == "oracle" {
            let protocolo = if c.ssl == "exigir" { "tcps:" } else { "" };
            format!("jdbc:oracle:thin:@{protocolo}//{host}:{}/{base}", c.puerto)
        } else {
            format!("jdbc:{prefijo}://{host}:{}/{base}", c.puerto)
        };
        let mut cfg =
            json!({"database": base, "url": jdbc, "configurationType": "MANUAL", "type": "dev"});
        if c.motor != "sqlite" {
            cfg["host"] = json!(c.host);
            cfg["port"] = json!(c.puerto.to_string());
            cfg["auth-model"] = json!("native");
            if c.motor == "oracle" {
                cfg["auth-model"] = json!("oracle_native");
                cfg["provider-properties"] = json!({"@dbeaver-sid-service@": "SERVICE"});
            } else if c.motor == "postgres" {
                cfg["properties"] = json!({"sslmode": match c.ssl.as_str() { "exigir" => "verify-full", "preferir" => "prefer", _ => "disable" }});
            } else {
                cfg["properties"] = json!({"sslMode": match c.ssl.as_str() { "exigir" => "VERIFY_IDENTITY", "preferir" => "PREFERRED", _ => "DISABLED" }});
            }
        }
        let mut entrada = json!({"provider": provider, "driver": driver, "name": c.nombre,
            "save-password": c.clave.is_some(), "configuration": cfg});
        if !c.carpeta.is_empty() {
            carpetas.insert(c.carpeta.clone(), json!({}));
            entrada["folder"] = json!(c.carpeta);
        }
        let mut acceso = json!({"user": c.usuario});
        if let Some(clave) = &c.clave {
            acceso["password"] = json!(clave);
        }
        credenciales.insert(id.clone(), json!({"#connection": acceso}));
        conexiones.insert(id, entrada);
    }
    let conf = serde_json::to_vec_pretty(&json!({"folders": carpetas, "connections": conexiones}))
        .map_err(fallo_archivo)?;
    let mut prefijo = [0u8; 16];
    getrandom::fill(&mut prefijo)
        .map_err(|_| Error::Http(500, "No se pudieron cifrar las credenciales.".into()))?;
    let mut plano = prefijo.to_vec();
    serde_json::to_writer(&mut plano, &credenciales).map_err(fallo_archivo)?;
    let cifrado =
        encrypt(Cipher::aes_128_cbc(), &CLAVE_DBEAVER, Some(&IV), &plano).map_err(fallo_archivo)?;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opciones =
        SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for directorio in ["projects/SOLH/", "projects/SOLH/.dbeaver/"] {
        zip.add_directory(directorio, SimpleFileOptions::default())
            .map_err(fallo_archivo)?;
    }
    for (nombre, datos) in [
        ("meta.xml", META.as_bytes()),
        ("projects/SOLH/.dbeaver/data-sources.json", &conf),
        ("projects/SOLH/.dbeaver/credentials-config.json", &cifrado),
    ] {
        zip.start_file(nombre, opciones).map_err(fallo_archivo)?;
        zip.write_all(datos).map_err(fallo_archivo)?;
    }
    Ok(zip.finish().map_err(fallo_archivo)?.into_inner())
}

pub(super) fn exportar(cuerpo: &[u8], est: &Estado) -> Resultado {
    let pedido: Value = serde_json::from_slice(cuerpo).map_err(fallo_archivo)?;
    let ruta = Path::new(texto(&pedido, "ruta"));
    if !ruta.is_absolute()
        || !ruta
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("dbp"))
    {
        return Err(error("Indica una ruta completa para el archivo .dbp."));
    }
    let padre = ruta
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .filter(|p| dentro_de_casa(p))
        .ok_or_else(|| error("Elige una carpeta existente dentro de tu carpeta personal."))?;
    let destino = padre.join(
        ruta.file_name()
            .ok_or_else(|| error("Falta el nombre del archivo .dbp."))?,
    );
    let con_claves = pedido["incluir_claves"] == true;
    let mut lista = cargar(est)?;
    if lista.is_empty() {
        return Err(error("No hay conexiones para exportar."));
    }
    for c in &mut lista {
        c.clave = if con_claves {
            c.clave.take().or_else(|| clave_en_memoria(&c.id, est))
        } else {
            None
        };
    }
    let datos = crear_dbp(&lista)?;
    let guardar_error = |_| Error::Http(500, "No se pudo guardar el archivo .dbp.".into());
    let mut temporal = tempfile::NamedTempFile::new_in(&padre).map_err(guardar_error)?;
    temporal
        .write_all(&datos)
        .and_then(|_| temporal.as_file().sync_all())
        .map_err(guardar_error)?;
    temporal.persist_noclobber(&destino).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            Error::Http(409, "Ese archivo ya existe. Elige otro nombre.".into())
        } else {
            guardar_error(e.error)
        }
    })?;
    Ok(json!({ "cantidad": lista.len(), "ruta": destino }))
}
