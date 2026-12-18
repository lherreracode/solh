//! Edición de texto remoto con control de versión por contenido.
use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

const MAX_TEXTO: usize = 2 * 1024 * 1024;
pub(super) const MAX_PETICION_TEXTO: usize = 13 * 1024 * 1024;

fn version(bytes: &[u8]) -> String {
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    format!("{:016x}", hash.finish())
}

#[derive(Default)]
struct TextoAcotado(Vec<u8>);

impl Write for TextoAcotado {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > MAX_TEXTO - self.0.len() {
            return Err(std::io::Error::other(
                "El archivo remoto supera el límite de 2 MiB.",
            ));
        }
        self.0.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

pub(super) fn bytes_para_guardar(datos: &Value) -> R<Vec<u8>> {
    let texto = datos
        .get("texto")
        .and_then(Value::as_str)
        .ok_or("Falta el texto que se va a guardar.")?;
    if texto.len() > MAX_TEXTO || texto.contains('\0') {
        return msg("El editor remoto admite texto UTF-8 de hasta 2 MiB.");
    }
    let contenido = if datos["fin_linea"] == "CRLF" {
        texto.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        texto.to_string()
    };
    let mut bytes = Vec::new();
    if datos["bom"] == true {
        bytes.extend_from_slice(b"\xef\xbb\xbf");
    }
    bytes.extend_from_slice(contenido.as_bytes());
    if bytes.len() > MAX_TEXTO {
        return msg("El archivo remoto supera el límite de 2 MiB.");
    }
    Ok(bytes)
}

pub(super) fn editar(accion: &str, remoto: &mut dyn Remoto, ruta: &str, datos: &Value) -> R<Value> {
    if accion == "guardar_texto" && datos["nuevo"] == true {
        let bytes = bytes_para_guardar(datos)?;
        remoto.subir(ruta, &mut bytes.as_slice())?;
        return Ok(json!({ "ok": true, "version": version(&bytes) }));
    }
    let mut actual = TextoAcotado::default();
    remoto.bajar(ruta, &mut actual)?;
    let actual = actual.0;
    let revision = version(&actual);
    if accion == "guardar_texto" {
        if datos["version"].as_str() != Some(&revision) && datos["forzar"] != true {
            return Ok(json!({ "conflicto": true, "version_actual": revision }));
        }
        let bytes = bytes_para_guardar(datos)?;
        if actual != bytes {
            remoto.reemplazar(ruta, &mut bytes.as_slice())?;
        }
        return Ok(json!({ "ok": true, "version": version(&bytes) }));
    }
    let cuerpo = actual.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&actual);
    if cuerpo.contains(&0) {
        return msg("El archivo remoto es binario.");
    }
    let texto = std::str::from_utf8(cuerpo).map_err(|_| "El archivo remoto no está en UTF-8.")?;
    let crlf = texto.contains("\r\n");
    Ok(json!({
        "ok": true, "contenido": texto.replace("\r\n", "\n"), "version": revision,
        "fin_linea": if crlf { "CRLF" } else { "LF" }, "bom": cuerpo.len() != actual.len()
    }))
}
