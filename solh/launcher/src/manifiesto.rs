//! `solh --manifiesto SALIDA ARQ PERFIL`: escribe manifest.json (sumas SHA-256 y un identificador estable) en la carpeta de la
//! imagen recién construida. Lo llama scripts/build-debian.sh.
use crate::sistema::R;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

fn suma_de(ruta: &Path) -> R<String> {
    let mut f = std::fs::File::open(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let mut h = Sha256::new();
    std::io::copy(&mut f, &mut h).map_err(|e| e.to_string())?;
    Ok(hex(&h.finalize()))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn cadena(s: &str) -> String {
    Value::String(s.to_string()).to_string()
}

/// El identificador es el SHA-256 (16 primeros caracteres) del manifiesto sin «id», con las claves ordenadas y los separadores
/// `", "` y `": "` (la forma que siempre se usó), para que las imágenes ya construidas conserven su identidad.
pub fn identificador(arq: &str, perfil: &str, sumas: &[(String, String)]) -> String {
    let mut ordenadas: Vec<&(String, String)> = sumas.iter().collect();
    ordenadas.sort();
    let files = ordenadas
        .iter()
        .map(|(n, s)| format!("{}: {}", cadena(n), cadena(s)))
        .collect::<Vec<_>>()
        .join(", ");
    let texto = format!("{{\"arch\": {}, \"dev_runtime\": 1, \"files\": {{{}}}, \"name\": \"SOLH\", \"profile\": {}, \"release\": \"trixie\", \"schema\": 1}}", cadena(arq), files, cadena(perfil));
    hex(&Sha256::digest(texto.as_bytes()))[..16].to_string()
}

pub fn escribir(salida: &Path, arq: &str, perfil: &str) -> R<()> {
    let sumas: Vec<(String, String)> = ["vmlinuz", "initrd.img", "base.qcow2"]
        .iter()
        .map(|n| Ok((n.to_string(), suma_de(&salida.join(n))?)))
        .collect::<R<_>>()?;
    let id = identificador(arq, perfil, &sumas);
    let files = sumas
        .iter()
        .map(|(n, s)| format!("    {}: {}", cadena(n), cadena(s)))
        .collect::<Vec<_>>()
        .join(",\n");
    let texto = format!("{{\n  \"schema\": 1,\n  \"name\": \"SOLH\",\n  \"release\": \"trixie\",\n  \"arch\": {},\n  \"profile\": {},\n  \"dev_runtime\": 1,\n  \"files\": {{\n{}\n  }},\n  \"id\": {}\n}}\n", cadena(arq), cadena(perfil), files, cadena(&id));
    std::fs::write(salida.join("manifest.json"), texto).map_err(|e| e.to_string())
}

