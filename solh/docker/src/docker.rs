//! Docker: habla con el motor por su API HTTP (socket Unix o `DOCKER_HOST=tcp://…`) y con la CLI para Compose y `build`.
//! El motor es el de Docker sin root del usuario (ver `entorno::docker_host`): corre con sus permisos, no con los del equipo. El
//! shell solo llega aquí con el token de sesión. Nada se ejecuta en el equipo salvo lo que el motor hace por orden del usuario.
use crate::bloquear;
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use serde_json::{json, Value};
use solh_complemento::rutas::carpeta_de_trabajo;
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod cliente;
pub(crate) use cliente::*;
mod trabajos;
pub(crate) use trabajos::*;

const MAX_CUERPO: usize = 64 * 1024 * 1024;
const MAX_LINEAS: usize = 5000;

// ---------------------------------------------------------------- Validación

fn id_valido(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}
fn imagen_valida(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/:@-".contains(&b))
        && !s.starts_with('-')
}
fn necesita<'a>(p: &'a Peticion, k: &str) -> Result<&'a str, Error> {
    let v = p.param(k).unwrap_or("");
    if id_valido(v) || (k == "nombre" && imagen_valida(v)) {
        Ok(v)
    } else {
        Err(Error::Http(
            400,
            format!("Falta o no es válido el parámetro «{}».", k),
        ))
    }
}

/// Parte una línea como lo haría un shell simple: espacios, comillas simples y dobles.
pub fn dividir_comando(s: &str) -> Result<Vec<String>, String> {
    let (mut out, mut act, mut en, mut q) = (Vec::new(), String::new(), false, None::<char>);
    for c in s.chars() {
        match q {
            Some(m) if c == m => q = None,
            Some(_) => act.push(c),
            None if c == '\'' || c == '"' => {
                q = Some(c);
                en = true;
            }
            None if c.is_whitespace() => {
                if en || !act.is_empty() {
                    out.push(std::mem::take(&mut act));
                    en = false;
                }
            }
            None => act.push(c),
        }
    }
    if q.is_some() {
        return Err("Hay una comilla sin cerrar en el comando.".into());
    }
    if en || !act.is_empty() {
        out.push(act);
    }
    Ok(out)
}

/// Separa el flujo multiplexado de Docker (8 bytes de cabecera por trozo) cuando el contenedor no usa TTY.
pub fn demux(b: &[u8]) -> String {
    let (mut i, mut out) = (0, Vec::new());
    while i + 8 <= b.len() && b[i] <= 2 && b[i + 1] == 0 && b[i + 2] == 0 && b[i + 3] == 0 {
        let n = u32::from_be_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        let fin = (i + 8 + n).min(b.len());
        out.extend_from_slice(&b[i + 8..fin]);
        i = fin;
    }
    if i < b.len() && out.is_empty() {
        out.extend_from_slice(b);
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------- Contenedores

fn estado() -> Resultado {
    match pedir_json("GET", "/version", None) {
        Ok(v) => {
            let compose = Command::new("docker")
                .args(["compose", "version", "--short"])
                .stdin(Stdio::null())
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
            let info = pedir_json("GET", "/info", None).unwrap_or(Value::Null);
            Ok(
                json!({ "disponible": true, "version": v["Version"], "api": v["ApiVersion"], "so": v["Os"], "arq": v["Arch"], "motor": motor(), "compose": compose,
                "contenedores": info["Containers"], "en_marcha": info["ContainersRunning"], "imagenes": info["Images"], "memoria": info["MemTotal"], "cpus": info["NCPU"] }),
            )
        }
        Err(e) => Ok(
            json!({ "disponible": false, "codigo": e.codigo(), "error": e.mensaje(), "motor": motor() }),
        ),
    }
}

fn contenedores(p: &Peticion) -> Resultado {
    pedir_json(
        "GET",
        &format!(
            "/containers/json?all={}",
            if p.param("todos") == Some("0") { 0 } else { 1 }
        ),
        None,
    )
}

fn accion(p: &Peticion) -> Resultado {
    let id = necesita(p, "id")?;
    let (metodo, ruta) = match p.param("op").unwrap_or("") {
        "start" => ("POST", format!("/containers/{}/start", id)),
        "stop" => ("POST", format!("/containers/{}/stop?t=10", id)),
        "restart" => ("POST", format!("/containers/{}/restart?t=10", id)),
        "pause" => ("POST", format!("/containers/{}/pause", id)),
        "unpause" => ("POST", format!("/containers/{}/unpause", id)),
        "kill" => ("POST", format!("/containers/{}/kill", id)),
        "remove" => (
            "DELETE",
            format!(
                "/containers/{}?force={}&v={}",
                id,
                p.param("forzar") == Some("1"),
                p.param("volumenes") == Some("1")
            ),
        ),
        _ => return Err(Error::Http(400, "Operación no válida.".into())),
    };
    let b = pedir(metodo, &ruta, None, Duration::from_secs(60))?;
    let _ = b;
    Ok(json!({ "ok": true }))
}

fn logs(p: &Peticion) -> Resultado {
    let id = necesita(p, "id")?;
    let tty = pedir_json("GET", &format!("/containers/{}/json", id), None)?["Config"]["Tty"]
        .as_bool()
        .unwrap_or(false);
    let tail = p
        .param("tail")
        .and_then(|t| t.parse::<u32>().ok())
        .unwrap_or(500)
        .min(20000);
    let marcas = p.param("marcas") == Some("1");
    let mut ruta = format!(
        "/containers/{id}/logs?stdout=1&stderr=1&timestamps={}&tail={tail}",
        u8::from(marcas)
    );
    if let Some(desde) = p.param("desde") {
        let valido = desde.split_once('.').is_some_and(|(seg, nano)| {
            !seg.is_empty()
                && seg.len() <= 12
                && nano.len() == 9
                && seg.bytes().chain(nano.bytes()).all(|b| b.is_ascii_digit())
        });
        if !valido {
            return Err(Error::Http(400, "Marca de tiempo no válida.".into()));
        }
        ruta.push_str("&since=");
        ruta.push_str(desde);
    }
    let b = pedir("GET", &ruta, None, Duration::from_secs(30))?;
    Ok(json!({ "texto": if tty { String::from_utf8_lossy(&b).into_owned() } else { demux(&b) } }))
}

fn ejecutar(p: &Peticion) -> Resultado {
    let id = necesita(p, "id")?;
    let orden = String::from_utf8_lossy(&p.cuerpo).trim().to_string();
    if orden.is_empty() || orden.len() > 4096 {
        return Err(Error::Http(400, "Escribe un comando.".into()));
    }
    let e = pedir_json(
        "POST",
        &format!("/containers/{}/exec", id),
        Some(
            &json!({ "AttachStdout": true, "AttachStderr": true, "Tty": false, "Cmd": ["sh", "-c", orden] }),
        ),
    )?;
    let eid = e["Id"]
        .as_str()
        .ok_or(Error::Http(502, "El motor no creó el comando.".to_string()))?
        .to_string();
    let mut salida = Vec::new();
    let estado = flujo(
        "POST",
        &format!("/exec/{}/start", eid),
        Some(&json!({ "Detach": false, "Tty": false })),
        Duration::from_secs(60),
        |t| {
            salida.extend_from_slice(t);
            salida.len() < 1024 * 1024
        },
    )?;
    if estado >= 400 {
        return Err(mensaje_error(estado, &salida));
    }
    let codigo = pedir_json("GET", &format!("/exec/{}/json", eid), None)
        .ok()
        .and_then(|v| v["ExitCode"].as_i64());
    Ok(json!({ "salida": demux(&salida), "codigo": codigo }))
}

fn estadisticas(p: &Peticion) -> Resultado {
    let id = necesita(p, "id")?;
    let s = pedir_json(
        "GET",
        &format!("/containers/{}/stats?stream=false&one-shot=true", id),
        None,
    )?;
    let f = |v: &Value| v.as_f64().unwrap_or(0.0);
    let (cpu_d, sis_d) = (
        f(&s["cpu_stats"]["cpu_usage"]["total_usage"])
            - f(&s["precpu_stats"]["cpu_usage"]["total_usage"]),
        f(&s["cpu_stats"]["system_cpu_usage"]) - f(&s["precpu_stats"]["system_cpu_usage"]),
    );
    let n = s["cpu_stats"]["online_cpus"]
        .as_f64()
        .unwrap_or(1.0)
        .max(1.0);
    let cpu = if sis_d > 0.0 && cpu_d >= 0.0 {
        cpu_d / sis_d * n * 100.0
    } else {
        0.0
    };
    let cache = f(&s["memory_stats"]["stats"]["inactive_file"])
        .max(f(&s["memory_stats"]["stats"]["cache"]));
    let (mut rx, mut tx) = (0.0, 0.0);
    if let Some(o) = s["networks"].as_object() {
        for r in o.values() {
            rx += f(&r["rx_bytes"]);
            tx += f(&r["tx_bytes"]);
        }
    }
    Ok(
        json!({ "cpu": cpu, "mem_uso": (f(&s["memory_stats"]["usage"]) - cache).max(0.0), "mem_limite": f(&s["memory_stats"]["limit"]), "red_rx": rx, "red_tx": tx, "procesos": s["pids_stats"]["current"] }),
    )
}

fn crear(p: &Peticion) -> Resultado {
    let v: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "Los datos del contenedor no son válidos.".to_string()))?;
    let imagen = v["imagen"].as_str().unwrap_or("").trim();
    if !imagen_valida(imagen) {
        return Err(Error::Http(
            400,
            "Indica una imagen válida (por ejemplo nginx:latest).".into(),
        ));
    }
    let nombre = v["nombre"].as_str().unwrap_or("").trim();
    if !nombre.is_empty() && !id_valido(nombre) {
        return Err(Error::Http(
            400,
            "El nombre solo admite letras, números, «_», «.» y «-».".into(),
        ));
    }
    let mut cuerpo = json!({ "Image": imagen, "HostConfig": {}, "Tty": v["tty"].as_bool().unwrap_or(false), "OpenStdin": v["tty"].as_bool().unwrap_or(false) });
    if let Some(c) = v["comando"].as_str().filter(|c| !c.trim().is_empty()) {
        cuerpo["Cmd"] = json!(dividir_comando(c).map_err(|e| Error::Http(400, e))?);
    }
    if let Some(a) = v["env"].as_array() {
        let env: Vec<&str> = a
            .iter()
            .filter_map(|x| x.as_str())
            .filter(|x| !x.trim().is_empty())
            .collect();
        if env.iter().any(|e| !e.contains('=') || e.starts_with('=')) {
            return Err(Error::Http(
                400,
                "Las variables de entorno deben tener la forma CLAVE=valor.".into(),
            ));
        }
        cuerpo["Env"] = json!(env);
    }
    let (mut expuestos, mut enlaces) = (serde_json::Map::new(), serde_json::Map::new());
    for pt in v["puertos"].as_array().into_iter().flatten() {
        let (h, c) = (
            pt["host"].as_u64().unwrap_or(0),
            pt["contenedor"].as_u64().unwrap_or(0),
        );
        let proto = if pt["proto"] == "udp" { "udp" } else { "tcp" };
        if c == 0 || c > 65535 || h > 65535 {
            return Err(Error::Http(
                400,
                "Los puertos deben estar entre 1 y 65535.".into(),
            ));
        }
        let clave = format!("{}/{}", c, proto);
        expuestos.insert(clave.clone(), json!({}));
        // Sin puerto del equipo, Docker elige uno libre. Se publica solo en 127.0.0.1 salvo que se pida abrirlo a la red.
        enlaces.insert(clave, json!([{ "HostIp": if pt["publico"].as_bool().unwrap_or(false) { "" } else { "127.0.0.1" }, "HostPort": if h == 0 { String::new() } else { h.to_string() } }]));
    }
    if !expuestos.is_empty() {
        cuerpo["ExposedPorts"] = Value::Object(expuestos);
        cuerpo["HostConfig"]["PortBindings"] = Value::Object(enlaces);
    }
    let binds: Vec<&str> = v["volumenes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str())
        .filter(|x| !x.trim().is_empty())
        .collect();
    if binds
        .iter()
        .any(|b| b.split(':').count() < 2 || b.contains('\0'))
    {
        return Err(Error::Http(
            400,
            "Los volúmenes deben tener la forma origen:destino[:ro].".into(),
        ));
    }
    if !binds.is_empty() {
        cuerpo["HostConfig"]["Binds"] = json!(binds);
    }
    let reinicio = match v["reinicio"].as_str().unwrap_or("no") {
        r @ ("always" | "unless-stopped" | "on-failure") => r,
        _ => "no",
    };
    cuerpo["HostConfig"]["RestartPolicy"] = json!({ "Name": reinicio });
    if let Some(r) = v["red"].as_str().filter(|r| !r.is_empty()) {
        if !id_valido(r) {
            return Err(Error::Http(400, "Nombre de red no válido.".into()));
        }
        cuerpo["HostConfig"]["NetworkMode"] = json!(r);
    }
    let ruta = if nombre.is_empty() {
        "/containers/create".to_string()
    } else {
        format!("/containers/create?name={}", codificar(nombre))
    };
    let c = pedir_json("POST", &ruta, Some(&cuerpo))?;
    let id = c["Id"]
        .as_str()
        .ok_or(Error::Http(
            502,
            "El motor no devolvió el identificador.".to_string(),
        ))?
        .to_string();
    if v["iniciar"].as_bool().unwrap_or(true) {
        if let Err(e) = pedir(
            "POST",
            &format!("/containers/{}/start", id),
            None,
            Duration::from_secs(60),
        ) {
            return Ok(json!({ "id": id, "iniciado": false, "error": e.mensaje() }));
            // queda creado: el usuario decide qué hacer
        }
    }
    Ok(json!({ "id": id, "iniciado": v["iniciar"].as_bool().unwrap_or(true) }))
}

// ---------------------------------------------------------------- Imágenes, volúmenes, redes

fn podar(p: &Peticion) -> Resultado {
    let ruta = match p.param("tipo").unwrap_or("") {
        "contenedores" => "/containers/prune",
        "imagenes" => "/images/prune?filters=%7B%22dangling%22%3A%5B%22false%22%5D%7D",
        "imagenes-colgadas" => "/images/prune",
        "volumenes" => "/volumes/prune",
        "redes" => "/networks/prune",
        _ => return Err(Error::Http(400, "Tipo de limpieza no válido.".into())),
    };
    pedir_json("POST", ruta, None)
}

pub fn manejar(p: &Peticion, sub: &str) -> Resultado {
    let get = p.metodo == "GET";
    match (get, sub) {
        (true, "estado") => estado(),
        (true, "contenedores") => contenedores(p),
        (true, "contenedor") => pedir_json(
            "GET",
            &format!("/containers/{}/json", necesita(p, "id")?),
            None,
        ),
        (false, "contenedor/accion") => accion(p),
        (false, "contenedor/crear") => crear(p),
        (true, "logs") => logs(p),
        (false, "ejecutar") => ejecutar(p),
        (true, "stats") => estadisticas(p),
        (true, "imagenes") => pedir_json("GET", "/images/json", None),
        (false, "imagen/descargar") => descargar(p),
        (false, "imagen/borrar") => pedir_json(
            "DELETE",
            &format!(
                "/images/{}?force={}",
                codificar(necesita(p, "nombre")?),
                p.param("forzar") == Some("1")
            ),
            None,
        ),
        (true, "volumenes") => pedir_json("GET", "/volumes", None),
        (false, "volumen/crear") => pedir_json(
            "POST",
            "/volumes/create",
            Some(&json!({ "Name": necesita(p, "nombre")? })),
        ),
        (false, "volumen/borrar") => pedir(
            "DELETE",
            &format!("/volumes/{}", necesita(p, "nombre")?),
            None,
            Duration::from_secs(30),
        )
        .map(|_| json!({ "ok": true })),
        (true, "redes") => pedir_json("GET", "/networks", None),
        (false, "red/crear") => pedir_json(
            "POST",
            "/networks/create",
            Some(&json!({ "Name": necesita(p, "nombre")?, "CheckDuplicate": true })),
        ),
        (false, "red/borrar") => pedir(
            "DELETE",
            &format!("/networks/{}", necesita(p, "id")?),
            None,
            Duration::from_secs(30),
        )
        .map(|_| json!({ "ok": true })),
        (false, "podar") => podar(p),
        (true, "df") => pedir_json("GET", "/system/df", None),
        (true, "trabajo") => trabajo(p),
        (true, "proyecto") => proyecto(p),
        (false, "compose") => compose(p),
        (false, "construir") => construir(p),
        _ => Err(Error::Http(404, "Ruta de Docker desconocida.".into())),
    }
}

pub(crate) fn rutas(p: &Peticion) -> Option<crate::http::Respuesta> {
    let ruta = p.ruta.strip_prefix("/api/docker/")?;
    Some(crate::respuesta_valor(manejar(p, ruta)))
}

/// ¿Hay una descarga, una compilación o un `compose` en curso? Mientras sea así el servicio no se apaga.
pub(crate) fn ocupado() -> bool {
    bloquear(&TRABAJOS)
        .as_ref()
        .is_some_and(|m| m.values().any(|t| !bloquear(t).fin))
}
