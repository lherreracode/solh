//! Herramienta de desarrollo (no se instala en la imagen) para preparar archivos de conexiones que se cargan con «Importar» de
//! Bases de datos. Usa el mismo módulo de cifrado que el servicio (Argon2id + ChaCha20-Poly1305), así que el archivo es idéntico
//! al que genera «Exportar». La contraseña del archivo se pasa en `SOLH_CLAVE_EXPORT` (mínimo 8 caracteres).
//!
//!   cifrar_conexiones SALIDA.json                    cifra el JSON {"conexiones":[…]} que llega por la entrada estándar
//!   cifrar_conexiones --dbeaver ORIGEN.json SALIDA   convierte las conexiones exportadas de DBeaver (codelh/config-local) y las cifra
//!   cifrar_conexiones --verificar ARCHIVO.json       abre el archivo y cuenta lo que trae
//!   cifrar_conexiones --comparar A.json B.json       dice si dos archivos traen las mismas conexiones (descifra solo en memoria)
//!
//! El contenido en claro (con contraseñas) nunca se escribe a disco: solo el archivo cifrado, con modo 0600 y sin pisar uno existente.
//! Oracle no lo soporta el cliente de SOLH (solo PostgreSQL, MySQL/MariaDB y SQLite): se omite y se avisa.
#[path = "../src/bd_export.rs"]
#[allow(dead_code)]
mod bd_export;

use serde_json::{json, Value};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;

fn fallo(m: impl std::fmt::Display) -> ! {
    eprintln!("{m}");
    std::process::exit(1)
}

fn puerto_por_omision(motor: &str) -> u64 {
    if motor == "postgres" {
        5432
    } else {
        3306
    }
}

/// `jdbc:postgresql://host:5432/base?…` → (host, puerto, base)
fn de_url(url: &str) -> Option<(String, Option<u64>, String)> {
    let r = ["jdbc:postgresql://", "jdbc:mysql://", "jdbc:mariadb://"]
        .iter()
        .find_map(|p| url.strip_prefix(p))?;
    let (autoridad, resto) = r.split_once('/').unwrap_or((r, ""));
    let (host, puerto) = match autoridad.split_once(':') {
        Some((h, p)) => (h, p.parse().ok()),
        None => (autoridad, None),
    };
    if host.is_empty() || host.contains('?') {
        return None;
    }
    Some((
        host.to_string(),
        puerto,
        resto.split('?').next().unwrap_or("").to_string(),
    ))
}

fn usa_tls(props: &Value) -> bool {
    const NO: [&str; 6] = ["", "disable", "allow", "prefer", "false", "0"];
    props.as_object().is_some_and(|m| {
        m.iter().any(|(k, v)| {
            let (k, v) = (
                k.to_lowercase(),
                v.as_str()
                    .map(str::to_lowercase)
                    .unwrap_or_else(|| v.to_string().to_lowercase()),
            );
            (k == "ssl" || k == "usessl" || k == "sslmode")
                && !NO.contains(&v.as_str())
                && v != "no"
        })
    })
}

/// Una conexión de DBeaver → una de SOLH (o None si el motor no está soportado).
fn convertir(c: &Value) -> Option<Value> {
    let motor = c["engine"].as_str()?;
    if motor != "postgres" && motor != "mysql" {
        return None;
    }
    let txt = |k: &str| c[k].as_str().unwrap_or("").to_string();
    let (mut host, mut puerto, mut base) = (txt("host"), c["port"].as_u64(), txt("database"));
    if host.is_empty() || base.is_empty() {
        if let Some((h, p, b)) = c["url"].as_str().and_then(de_url) {
            if host.is_empty() {
                host = h;
            }
            puerto = puerto.or(p);
            if base.is_empty() {
                base = b;
            }
        }
    }
    if host.is_empty() {
        return None;
    }
    if motor == "postgres" && base.is_empty() {
        base = "postgres".into();
    }
    let nombre = {
        let n = txt("name");
        let n = if n.trim().is_empty() {
            if base.is_empty() {
                host.clone()
            } else {
                base.clone()
            }
        } else {
            n
        };
        n.trim().chars().take(80).collect::<String>()
    };
    let mut o = json!({
        "nombre": nombre, "motor": motor, "host": host, "puerto": puerto.unwrap_or_else(|| puerto_por_omision(motor)),
        "usuario": txt("user"), "base": base, "archivo": "", "ssl": if usa_tls(&c["providerProperties"]) { "exigir" } else { "no" },
        "ca": "", "carpeta": txt("folder"), "guardar_clave": true, "historial": false,
    });
    if let Some(p) = c["password"].as_str().filter(|p| !p.is_empty()) {
        o["clave"] = json!(p);
    }
    Some(o)
}

fn escribir_cifrado(plano: &[u8], ruta: &str, clave: &str) {
    let cifrado = bd_export::construir(plano, clave).unwrap_or_else(|e| fallo(e));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(ruta)
        .unwrap_or_else(|e| fallo(format!("No se pudo crear {ruta} (¿ya existe?): {e}")));
    std::io::Write::write_all(&mut f, cifrado.as_bytes()).unwrap_or_else(|e| fallo(e));
    println!("Escrito {ruta} (modo 0600).");
}

fn main() {
    let clave = std::env::var("SOLH_CLAVE_EXPORT").unwrap_or_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [v, ruta] if v == "--verificar" => {
            let texto = std::fs::read(ruta).unwrap_or_else(|e| fallo(format!("No se pudo leer {ruta}: {e}")));
            let plano = bd_export::abrir(&texto, &clave).unwrap_or_else(|e| fallo(e));
            let v: Value = serde_json::from_slice(&plano).unwrap_or_else(|e| fallo(e));
            let lista = v["conexiones"].as_array().map_or(&[][..], |a| &a[..]);
            let con_clave = lista.iter().filter(|x| x["clave"].as_str().is_some_and(|s| !s.is_empty())).count();
            println!("Archivo válido: {} conexiones ({con_clave} con contraseña).", lista.len());
        }
        [c, a, b] if c == "--comparar" => {
            let abrir = |r: &String| -> Value {
                let t = std::fs::read(r).unwrap_or_else(|e| fallo(format!("No se pudo leer {r}: {e}")));
                let mut v: Value = serde_json::from_slice(&bd_export::abrir(&t, &clave).unwrap_or_else(|e| fallo(e))).unwrap_or_else(|e| fallo(e));
                if let Some(l) = v["conexiones"].as_array_mut() { l.sort_by_key(|x| (x["nombre"].to_string(), x["host"].to_string(), x["base"].to_string())); }
                v
            };
            let iguales = abrir(a) == abrir(b);
            println!("{}", if iguales { "Mismas conexiones." } else { "DIFERENTES." });
            std::process::exit(if iguales { 0 } else { 1 });
        }
        [d, origen, salida] if d == "--dbeaver" => {
            let datos: Value = serde_json::from_slice(&std::fs::read(origen).unwrap_or_else(|e| fallo(format!("No se pudo leer {origen}: {e}")))).unwrap_or_else(|e| fallo(format!("{origen} no es JSON: {e}")));
            let (mut buenas, mut omitidas) = (Vec::new(), Vec::new());
            for c in datos["conexiones"].as_array().map_or(&[][..], |a| &a[..]) {
                match convertir(c) { Some(x) => buenas.push(x), None => omitidas.push(format!("{} ({})", c["name"].as_str().unwrap_or("?"), c["engine"].as_str().unwrap_or("?"))) }
            }
            let con_clave = buenas.iter().filter(|c| c.get("clave").is_some()).count();
            eprintln!("Convertidas: {} (con contraseña: {con_clave}). Omitidas: {}: {}", buenas.len(), omitidas.len(), if omitidas.is_empty() { "—".to_string() } else { omitidas.join(", ") });
            escribir_cifrado(json!({"conexiones": buenas}).to_string().as_bytes(), salida, &clave);
        }
        [ruta] => {
            let mut plano = Vec::new();
            std::io::stdin().read_to_end(&mut plano).unwrap_or_else(|e| fallo(e));
            let v: Value = serde_json::from_slice(&plano).unwrap_or_else(|_| fallo("La entrada no es JSON."));
            if !v["conexiones"].is_array() { fallo("La entrada no trae «conexiones»."); }
            escribir_cifrado(&plano, ruta, &clave);
        }
        _ => fallo("Uso: cifrar_conexiones SALIDA.json | --dbeaver ORIGEN.json SALIDA | --verificar ARCHIVO.json (clave en SOLH_CLAVE_EXPORT)"),
    }
}
