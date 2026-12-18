//! Cliente de inferencia del Editor. El servidor remoto solo recibe el Bearer de IA LH.
use crate::http::{Peticion, Respuesta};
use crate::ordenes::{Orden, Sistema};
use serde_json::{json, Value};
use std::time::Duration;
use url::Url;

pub(crate) fn rutas(p: &Peticion, sistema: &Sistema) -> Option<Respuesta> {
    let chat = match p.ruta.as_str() {
        "/api/editor/ia-red/modelos" => false,
        "/api/editor/ia-red/chat" => true,
        _ => return None,
    };
    if p.metodo != "POST" {
        return Some(Respuesta::error(405, "Método no permitido"));
    }
    Some(match consultar(p, sistema, chat) {
        Ok(datos) => Respuesta::json(200, datos.to_string()),
        Err((estado, texto)) => Respuesta::error(estado, texto),
    })
}

type Fallo = (u16, &'static str);

fn consultar(p: &Peticion, sistema: &Sistema, chat: bool) -> Result<Value, Fallo> {
    if p.cuerpo.len() > 2 * 1024 * 1024 {
        return Err((413, "El mensaje y su historial superan los 2 MiB"));
    }
    let datos: Value =
        serde_json::from_slice(&p.cuerpo).map_err(|_| (400, "Solicitud inválida"))?;
    let url = destino(datos["servidor"].as_str().unwrap_or_default(), chat)?;
    let clave = datos["clave"].as_str().unwrap_or_default();
    if clave.is_empty()
        || clave.len() > 512
        || !clave
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b))
    {
        return Err((400, "Ingresá una clave de acceso válida"));
    }

    // La clave y el cuerpo viajan por stdin, fuera de los argumentos visibles del proceso.
    let cabecera = format!("Authorization: Bearer {clave}");
    let mut config = format!("header = {}\n", json!(cabecera));
    let simulada = if chat {
        let modelo = datos["modelo"]
            .as_str()
            .filter(|m| !m.is_empty())
            .ok_or((400, "Elegí un modelo"))?;
        let mensajes = datos["mensajes"]
            .as_array()
            .filter(|m| !m.is_empty())
            .ok_or((400, "Ingresá un mensaje"))?;
        let cuerpo = json!({"model": modelo, "messages": mensajes, "stream": false});
        config.push_str(&format!(
            "header = \"Content-Type: application/json\"\ndata-binary = {}\n",
            json!(cuerpo.to_string())
        ));
        r#"{"choices":[{"message":{"content":"Respuesta de IA LH en red"}}]}"#
    } else {
        r#"{"data":[{"id":"modelo-simulado"}]}"#
    };
    let orden = Orden::nueva("curl")
        .args([
            "--disable",
            "--silent",
            "--globoff",
            "--noproxy",
            "*",
            "--proto",
            "=https",
            "--connect-timeout",
            "5",
            "--max-time",
            "120",
            "--max-filesize",
            "2097152",
            "--write-out",
            "\n%{http_code}",
            "--config",
            "-",
            "--url",
            url.as_str(),
        ])
        .entrada(config)
        .plazo(Duration::from_secs(125))
        .si_simula(format!("{simulada}\n200"));
    let salida = sistema
        .ejecutar(&orden)
        .map_err(|_| (502, "No se pudo consultar el servidor de IA LH por HTTPS"))?;
    let (cuerpo, estado) = salida
        .rsplit_once('\n')
        .ok_or((502, "Respuesta inválida del servidor de IA LH"))?;
    match estado {
        "200" => {}
        "401" | "403" => return Err((401, "El servidor rechazó la clave de acceso")),
        "429" | "503" => {
            return Err((
                503,
                "El servidor está ocupado o no tiene un modelo disponible",
            ))
        }
        _ => return Err((502, "El servidor de IA LH devolvió un error")),
    }
    let valor: Value = serde_json::from_str(cuerpo)
        .map_err(|_| (502, "El servidor devolvió una respuesta inválida"))?;
    if chat {
        let texto = valor["choices"][0]["message"]["content"]
            .as_str()
            .ok_or((502, "El servidor no devolvió texto"))?;
        Ok(json!({"texto": texto}))
    } else {
        let modelos = valor["data"]
            .as_array()
            .ok_or((502, "El servidor no devolvió la lista de modelos"))?;
        Ok(json!({"modelos": modelos.iter().filter_map(|m| m["id"].as_str()).collect::<Vec<_>>()}))
    }
}

fn destino(servidor: &str, chat: bool) -> Result<Url, Fallo> {
    let error = (
        400,
        "Ingresá la dirección HTTPS del servidor (por ejemplo, https://ia.lan:7879)",
    );
    let mut url = Url::parse(servidor).map_err(|_| error)?;
    if url.scheme() != "https"
        || url.host().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || !matches!(url.path(), "/" | "/v1" | "/v1/")
    {
        return Err(error);
    }
    url.set_path(if chat {
        "/v1/chat/completions"
    } else {
        "/v1/models"
    });
    Ok(url)
}

