//! Gestor de archivos: rutas HTTP, lugares y listado de carpetas.
use crate::error::Error;
use crate::http::{Peticion, Respuesta};
use crate::{archivos_ops, editor, respuesta_valor};
use serde_json::{json, Value};
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const MAX_ENTRADAS: usize = 5000;

pub(crate) fn rutas(
    p: &Peticion,
    sis: &crate::ordenes::Sistema,
    equipo: &crate::lecturas::Equipo,
) -> Option<Respuesta> {
    Some(match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/archivos/lugares") => Respuesta::json(200, lugares().to_string()),
        ("GET", "/api/archivos/lista") => respuesta_valor(listar(p.param("ruta").unwrap_or(""))),
        ("POST", "/api/archivos/guardar-imagen") => respuesta_valor(guardar_imagen(
            p.param("ruta").unwrap_or(""),
            &p.cuerpo,
            p.param("reemplazar") == Some("1"),
        )),
        ("GET", "/api/archivos/propiedades") => {
            respuesta_valor(archivos_ops::propiedades(p.param("ruta").unwrap_or("")))
        }
        ("POST", "/api/archivos/abrir-externo") => respuesta_valor(archivos_ops::abrir_externo(
            p.param("ruta").unwrap_or(""),
            sis,
        )),
        ("GET", "/api/archivos/datos") => respuesta_valor(archivos_ops::datos(
            p.param("ruta").unwrap_or(""),
            p.param("modo").unwrap_or(""),
        )),
        ("POST", "/api/archivos/crear" | "/api/editor/crear") => respuesta_valor(
            archivos_ops::crear(p.param("ruta").unwrap_or(""), p.param("tipo").unwrap_or("")),
        ),
        ("POST", "/api/archivos/renombrar" | "/api/editor/renombrar") => {
            respuesta_valor(archivos_ops::renombrar(
                p.param("ruta").unwrap_or(""),
                p.param("nuevo").unwrap_or(""),
            ))
        }
        ("POST", "/api/archivos/conflictos") => respuesta_valor(archivos_ops::conflictos(p)),
        ("POST", "/api/archivos/operacion") => respuesta_valor(archivos_ops::iniciar(p, sis)),
        ("GET" | "POST", "/api/archivos/estado") => respuesta_valor(archivos_ops::estado(
            p.param("id").unwrap_or(""),
            p.metodo == "POST",
        )),
        ("GET" | "POST", "/api/archivos/unidades") => {
            respuesta_valor(archivos_ops::unidades(p, sis, equipo))
        }
        ("GET", "/api/archivos/ver") => {
            match editor::ver(p.param("ruta").unwrap_or(""), p.cabecera("range")) {
                Ok(r) => r,
                Err(e) => Respuesta::error(e.codigo(), e.mensaje()),
            }
        }
        _ => return None,
    })
}

/// Permisos con los que se crea la imagen. Una nueva en la carpeta compartida toma los de la carpeta (ACL por omisión): el otro equipo tiene que
/// poder abrirla. Un reemplazo recibe después los del archivo anterior.
fn modo_de_imagen(padre: &Path, reemplaza_archivo: bool) -> u32 {
    if !reemplaza_archivo && padre.starts_with(crate::rutas::CARPETA_COMPARTIDA) {
        0o666
    } else {
        0o600
    }
}

/// Copia PNG del visor: creación exclusiva y sin seguir enlaces de destino. Con `reemplazar` (el usuario ya lo confirmó) se escribe aparte y se
/// renombra encima, así un fallo a mitad de camino no daña el archivo que había.
fn guardar_imagen(ruta: &str, datos: &[u8], reemplazar: bool) -> crate::error::Resultado {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if datos.len() > 16 * 1024 * 1024 {
        return Err(Error::Http(
            413,
            "La copia PNG supera el límite de 16 MB.".into(),
        ));
    }
    if !datos.starts_with(b"\x89PNG\r\n\x1a\n")
        || !Path::new(ruta)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
    {
        return Err(Error::Http(
            400,
            "La imagen debe guardarse como PNG.".into(),
        ));
    }
    let (padre, nombre) = crate::rutas::destino_escritura(ruta)?;
    crate::sistema::comprobar_espacio(&padre, datos.len() as u64)?;
    let destino = padre.join(nombre);
    let escrito = if reemplazar {
        padre.join(format!(".solh-imagen-{}.tmp", std::process::id()))
    } else {
        destino.clone()
    };
    let reemplaza_archivo = reemplazar && fs::symlink_metadata(&destino).is_ok_and(|m| m.is_file());
    let mut archivo = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(modo_de_imagen(&padre, reemplaza_archivo))
        .open(&escrito)
    {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            return Err(Error::Http(
                409,
                "Ese archivo ya existe. Elige otro nombre para conservar el original.".into(),
            ));
        }
        Err(e) => return Err(editor::error_io(&e, "guardar la imagen")),
    };
    // The replacement keeps the permissions of the file it takes the place of.
    if reemplazar {
        if let Ok(anterior) = fs::symlink_metadata(&destino) {
            if anterior.is_file() {
                let _ = archivo.set_permissions(anterior.permissions());
            }
        }
    }
    let guardado = archivo
        .write_all(datos)
        .and_then(|_| archivo.sync_all())
        .and_then(|_| match reemplazar {
            true => fs::rename(&escrito, &destino),
            false => Ok(()),
        });
    if let Err(e) = guardado {
        // Solo se elimina el archivo recién creado, nunca uno que ya existía.
        let _ = fs::remove_file(&escrito);
        return Err(editor::error_io(&e, "guardar la imagen"));
    }
    Ok(json!({"ok": true, "ruta": destino, "tamano": datos.len()}))
}

pub fn base_papelera(casa: &Path) -> PathBuf {
    crate::entorno::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|ruta| {
            ruta.is_absolute()
                && ruta.starts_with(casa)
                && !ruta
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
        })
        .unwrap_or_else(|| casa.join(".local/share"))
        .join("Trash")
}

pub fn lugares() -> Value {
    let casa = crate::entorno::casa_texto()
        .filter(|h| Path::new(h).is_dir())
        .unwrap_or_else(|| "/".into());
    let mut v =
        vec![json!({"id": "casa", "nombre": "Carpeta personal", "ruta": casa, "icono": "casa"})];
    let candidatas: [(&str, &str, &[&str]); 7] = [
        ("proyectos", "Proyectos", &["Proyectos", "Projects"]),
        ("escritorio", "Escritorio", &["Escritorio", "Desktop"]),
        ("documentos", "Documentos", &["Documentos", "Documents"]),
        ("descargas", "Descargas", &["Descargas", "Downloads"]),
        ("musica", "Música", &["Música", "Musica", "Music"]),
        (
            "imagenes",
            "Imágenes",
            &["Imágenes", "Imagenes", "Pictures"],
        ),
        ("videos", "Vídeos", &["Vídeos", "Videos"]),
    ];
    for (id, nombre, carpetas) in candidatas {
        if let Some(ruta) = carpetas
            .iter()
            .map(|c| Path::new(&casa).join(c))
            .find(|p| p.is_dir())
        {
            v.push(json!({"id": id, "nombre": nombre, "ruta": ruta.display().to_string(), "icono": id}));
        }
    }
    // Home del anfitrión compartido por QEMU (9P): solo aparece si de verdad está montado.
    let anfitrion = Path::new(&casa).join("Anfitrion");
    let montado = std::fs::read_to_string("/proc/self/mountinfo").is_ok_and(|t| {
        t.lines()
            .any(|l| l.split(' ').nth(4) == Some(&anfitrion.display().to_string()))
    });
    if montado {
        v.push(json!({"id": "anfitrion", "nombre": "Carpeta del anfitrión", "ruta": anfitrion.display().to_string(), "icono": "anfitrion"}));
    }
    // La carpeta que este equipo ofrece a su equipo enlazado (`~/Compartido`, enlace a /srv/solh-compartido/Compartido): aparece apenas existe.
    let compartida = Path::new(&casa).join("Compartido");
    if compartida.is_dir() {
        // `real`: «Compartido» es un enlace, y al listarla la ruta llega ya resuelta.
        let real = fs::canonicalize(&compartida).unwrap_or_else(|_| compartida.clone());
        v.push(json!({"id": "compartida", "nombre": "Compartida", "ruta": compartida.display().to_string(), "real": real.display().to_string(), "icono": "compartida"}));
    }
    // Carpetas de otros equipos (`solh-sesion carpeta-otro` las monta en ~/Equipos/<nombre>): aparecen aunque no estén montadas, como desconectadas.
    let montajes = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    v.extend(lugares_de_equipos(
        &Path::new(&casa).join("Equipos"),
        &montajes,
    ));
    let papelera = base_papelera(Path::new(&casa)).join("files");
    if papelera.is_dir() {
        v.push(json!({"id": "papelera", "nombre": "Papelera", "ruta": papelera.display().to_string(), "icono": "papelera", "llena": std::fs::read_dir(&papelera).is_ok_and(|mut d| d.next().is_some())}));
    }
    v.push(json!({"id": "raiz", "nombre": "Sistema de archivos", "ruta": "/", "icono": "raiz"}));
    Value::Array(v)
}

/// Un lugar por cada subcarpeta de `equipos` (`~/Equipos`). `conectado`: hay un montaje `fuse.sshfs` justo en esa ruta (según `mountinfo`).
fn lugares_de_equipos(equipos: &Path, mountinfo: &str) -> Vec<Value> {
    let mut nombres: Vec<String> = fs::read_dir(equipos)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    nombres.sort();
    nombres.into_iter().map(|nombre| {
        let ruta = equipos.join(&nombre).display().to_string();
        let montaje = mountinfo.lines().find(|l| crate::rutas::punto_de_montaje(l).as_deref() == Some(ruta.as_str()) && tipo_de_montaje(l) == Some("fuse.sshfs"));
        // El origen del montaje es `usuario@dirección:/carpeta`.
        let ip = montaje.and_then(|l| l.split(" - ").nth(1)?.split_whitespace().nth(1)?.split('@').next_back()?.split(':').next());
        json!({"id": format!("equipo-{nombre}"), "nombre": nombre, "ruta": ruta, "icono": "anfitrion", "conectado": montaje.is_some(), "ip": ip})
    }).collect()
}

/// El tipo de sistema de archivos de una línea de mountinfo: la palabra que sigue al separador « - ».
fn tipo_de_montaje(linea: &str) -> Option<&str> {
    linea.split(" - ").nth(1)?.split_whitespace().next()
}

/// Resuelve `..` y enlaces; exige ruta absoluta.
pub fn normalizar(ruta: &str) -> Result<PathBuf, Error> {
    if ruta.is_empty() || !ruta.starts_with('/') || ruta.contains('\0') {
        return Err(Error::Http(400, "La ruta debe ser absoluta.".into()));
    }
    fs::canonicalize(ruta).map_err(|e| match e.kind() {
        ErrorKind::NotFound => Error::Http(404, "No existe esa carpeta.".into()),
        ErrorKind::PermissionDenied => Error::Http(403, "Sin permiso para entrar.".into()),
        _ => Error::Http(400, format!("No se pudo abrir: {}", e)),
    })
}

pub fn listar(ruta: &str) -> Result<Value, Error> {
    let dir = normalizar(ruta)?;
    let meta = fs::metadata(&dir).map_err(|e| {
        Error::Http(
            if e.kind() == ErrorKind::PermissionDenied {
                403
            } else {
                400
            },
            format!("No se pudo leer: {}", e),
        )
    })?;
    if !meta.is_dir() {
        return Err(Error::Http(400, "No es una carpeta.".into()));
    }
    let lectura = fs::read_dir(&dir).map_err(|e| match e.kind() {
        ErrorKind::PermissionDenied => {
            Error::Http(403, "Sin permiso para ver esta carpeta.".to_string())
        }
        _ => Error::Http(400, format!("No se pudo leer la carpeta: {}", e)),
    })?;
    let mut entradas = Vec::new();
    let mut truncado = false;
    for e in lectura.flatten() {
        if entradas.len() >= MAX_ENTRADAS {
            truncado = true;
            break;
        }
        let nombre = e.file_name().to_string_lossy().to_string();
        let enlace = e.path().symlink_metadata().ok();
        let es_enlace = enlace.as_ref().is_some_and(|m| m.file_type().is_symlink());
        // Con enlaces se muestra el tipo del destino; si está roto, se indica.
        let (tipo, tam, fecha, roto) = match fs::metadata(e.path()) {
            Ok(m) => (
                if m.is_dir() {
                    "carpeta"
                } else if m.is_file() {
                    "archivo"
                } else {
                    "otro"
                },
                m.len() as i64,
                m.mtime(),
                false,
            ),
            Err(_) => match &enlace {
                Some(m) => ("archivo", 0, m.mtime(), true),
                None => continue,
            },
        };
        entradas.push(json!({
            "nombre": nombre,
            "tipo": tipo,
            "tamano": if tipo == "carpeta" { 0 } else { tam },
            "modificado": fecha,
            "oculto": nombre.starts_with('.'),
            "enlace": es_enlace,
            "roto": roto,
        }));
    }
    let padre = dir.parent().map(|p| p.display().to_string());
    // Espacio del sistema de archivos de la carpeta, para la barra de estado («X libres de Y»).
    let (libre, total) = crate::diagnostico::libre_y_total(&dir)
        .map_or((Value::Null, Value::Null), |(l, t)| (json!(l), json!(t)));
    Ok(
        json!({"ruta": dir.display().to_string(), "padre": padre, "entradas": entradas, "truncado": truncado, "libre": libre, "total": total}),
    )
}

