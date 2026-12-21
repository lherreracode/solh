//! Operaciones del editor: leer y guardar texto con control de versión, crear, renombrar, enviar a la papelera, buscar
//! archivos y texto, y servir archivos para la vista previa (imagen, audio, video, PDF).
//! El editor comparte la política de escritura del gestor de archivos.
use crate::archivos::normalizar;
use crate::http::{tipo_de, Peticion, Respuesta};
use crate::respuesta_valor;
use crate::rutas::{destino_escritura, escribible};
use serde_json::json;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Error, Resultado};

const MAX_LEER: u64 = 10 * 1024 * 1024;
const MAX_GUARDAR: usize = 16 * 1024 * 1024;
const MAX_ARCHIVOS: usize = 30_000;
const MAX_COINCIDENCIAS: usize = 500;
const MAX_ARCHIVO_BUSQUEDA: u64 = 2 * 1024 * 1024;
const IGNORADOS: [&str; 7] = [
    ".git",
    "node_modules",
    "target",
    "__pycache__",
    ".cache",
    ".venv",
    ".svn",
];

pub(crate) fn casa() -> Option<PathBuf> {
    crate::entorno::casa_texto().and_then(|h| fs::canonicalize(h).ok())
}

pub(crate) fn dentro_de_casa(ruta: &Path) -> bool {
    casa().is_some_and(|c| ruta.starts_with(&c))
}

pub(crate) fn rutas(p: &Peticion) -> Option<Respuesta> {
    Some(match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/editor/version") => respuesta_valor(version(p.param("ruta").unwrap_or(""))),
        ("GET", "/api/editor/leer") => respuesta_valor(leer(p.param("ruta").unwrap_or(""))),
        ("POST", "/api/editor/guardar") => respuesta_valor(guardar(
            p.param("ruta").unwrap_or(""),
            p.param("version").unwrap_or(""),
            p.param("forzar") == Some("1"),
            &p.cuerpo,
            p.param("fin_linea") == Some("CRLF"),
            p.param("bom") == Some("1"),
        )),
        ("POST", "/api/editor/papelera") => {
            respuesta_valor(papelera(p.param("ruta").unwrap_or("")))
        }
        ("GET", "/api/editor/archivos") => respuesta_valor(archivos(p.param("raiz").unwrap_or(""))),
        ("GET", "/api/editor/buscar") => respuesta_valor(buscar_texto(
            p.param("raiz").unwrap_or(""),
            p.param("q").unwrap_or(""),
            p.param("mayusculas") == Some("1"),
        )),
        // /api/editor/mapa, vigilar y apagar son del complemento Editor: no se responden aquí para que lleguen a él (o den 404 si no está instalado).
        (_, r)
            if r.starts_with("/api/editor/")
                && !matches!(
                    r,
                    "/api/editor/mapa" | "/api/editor/vigilar" | "/api/editor/apagar"
                ) =>
        {
            Respuesta::error(405, "Método no permitido")
        }
        _ => return None,
    })
}

pub fn version_de(m: &fs::Metadata) -> String {
    format!(
        "{}-{}",
        m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128,
        m.len()
    )
}

pub(crate) fn nombre_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 255
        && n != "."
        && n != ".."
        && !n.contains('/')
        && !n.contains('\0')
}

pub(crate) fn error_io(e: &std::io::Error, accion: &str) -> Error {
    match e.kind() {
        std::io::ErrorKind::NotFound => Error::Http(404, "No existe.".into()),
        std::io::ErrorKind::PermissionDenied => {
            Error::Http(403, format!("Sin permiso para {}.", accion))
        }
        std::io::ErrorKind::AlreadyExists => Error::Http(409, "Ya existe.".into()),
        _ => Error::Http(500, format!("No se pudo {}: {}", accion, e)),
    }
}

// ---------------------------------------------------------------- Leer y guardar

pub fn leer(ruta: &str) -> Resultado {
    let p = normalizar(ruta)?;
    let meta = fs::metadata(&p).map_err(|e| error_io(&e, "leer"))?;
    if !meta.is_file() {
        return Err(Error::Http(400, "No es un archivo.".into()));
    }
    if meta.len() > MAX_LEER {
        return Err(Error::Http(
            413,
            "El archivo es demasiado grande para el editor (límite: 10 MB).".into(),
        ));
    }
    let bytes = fs::read(&p).map_err(|e| error_io(&e, "leer"))?;
    if bytes[..bytes.len().min(8192)].contains(&0) {
        return Err(Error::Http(
            415,
            "Es un archivo binario: no se puede editar como texto.".into(),
        ));
    }
    let (bom, cuerpo) = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        (true, &bytes[3..])
    } else {
        (false, &bytes[..])
    };
    let texto = std::str::from_utf8(cuerpo).map_err(|_| {
        Error::Http(
            415,
            "El archivo no está en UTF-8: abrirlo lo dañaría al guardar.".to_string(),
        )
    })?;
    let crlf = texto.contains("\r\n");
    let contenido = if crlf {
        texto.replace("\r\n", "\n")
    } else {
        texto.to_string()
    };
    let solo_lectura =
        !p.parent().is_some_and(escribible) || fs::OpenOptions::new().write(true).open(&p).is_err();
    Ok(json!({
        "ruta": p.display().to_string(),
        "contenido": contenido,
        "version": version_de(&meta),
        "tamano": meta.len() as i64,
        "fin_linea": if crlf { "CRLF" } else { "LF" },
        "bom": bom,
        "solo_lectura": solo_lectura,
    }))
}

static CONTADOR: AtomicU64 = AtomicU64::new(0);

/// Guarda con escritura atómica (archivo temporal + rename). Si el archivo cambió en el disco desde que se leyó
/// (`version` distinta), no escribe y avisa con `conflicto: true`, salvo que se pida `forzar`.
pub fn guardar(
    ruta: &str,
    version: &str,
    forzar: bool,
    cuerpo: &[u8],
    crlf: bool,
    bom: bool,
) -> Resultado {
    if cuerpo.len() > MAX_GUARDAR {
        return Err(Error::Http(
            413,
            "El contenido supera el límite de 16 MB.".into(),
        ));
    }
    let texto = std::str::from_utf8(cuerpo)
        .map_err(|_| Error::Http(400, "El contenido no es UTF-8 válido.".to_string()))?;
    let (padre, nombre) = destino_escritura(ruta)?;
    let destino = padre.join(&nombre);
    let existente = fs::symlink_metadata(&destino).ok();
    if let Some(m) = &existente {
        if m.is_dir() {
            return Err(Error::Http(400, "Es una carpeta.".into()));
        }
        // Si es un enlace, se guarda sobre su destino real (su carpeta también debe estar autorizada).
        if m.file_type().is_symlink() {
            let real = fs::canonicalize(&destino).map_err(|e| error_io(&e, "guardar"))?;
            if !real.parent().is_some_and(escribible) {
                return Err(Error::Http(
                    403,
                    "El enlace apunta fuera de las ubicaciones autorizadas.".into(),
                ));
            }
            return guardar(
                &real.display().to_string(),
                version,
                forzar,
                cuerpo,
                crlf,
                bom,
            );
        }
        let actual = version_de(m);
        if !forzar && actual != version {
            return Ok(json!({"ok": false, "conflicto": true, "version_actual": actual}));
        }
    } else if !version.is_empty() && !forzar {
        // El archivo existía al abrirlo y ya no está: otro programa lo borró o movió.
        return Ok(json!({"ok": false, "conflicto": true, "version_actual": ""}));
    }
    let mut datos: Vec<u8> = Vec::with_capacity(cuerpo.len() + 8);
    if bom {
        datos.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    }
    if crlf {
        datos.extend_from_slice(texto.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
    } else {
        datos.extend_from_slice(texto.as_bytes());
    }
    // La escritura es atómica: el archivo anterior sigue ocupando espacio mientras se escribe el temporal.
    let ocupado = existente.as_ref().map(|m| m.len()).unwrap_or(0);
    crate::sistema::comprobar_espacio(&padre, datos.len() as u64 + ocupado)?;
    let tmp = padre.join(format!(
        ".{}.solh-{}-{}",
        nombre,
        std::process::id(),
        CONTADOR.fetch_add(1, Ordering::Relaxed)
    ));
    let escribir = || -> std::io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(&datos)?;
        f.sync_all()?;
        if let Some(m) = &existente {
            fs::set_permissions(&tmp, fs::Permissions::from_mode(m.mode() & 0o7777))?;
        }
        fs::rename(&tmp, &destino)
    };
    if let Err(e) = escribir() {
        let _ = fs::remove_file(&tmp);
        return Err(error_io(&e, "guardar"));
    }
    let meta = fs::metadata(&destino).map_err(|e| error_io(&e, "guardar"))?;
    Ok(json!({"ok": true, "version": version_de(&meta), "tamano": meta.len() as i64}))
}

/// Versión actual de un archivo, sin leerlo (para detectar cambios hechos por otros programas).
pub fn version(ruta: &str) -> Resultado {
    let p = normalizar(ruta)?;
    let meta = fs::metadata(&p).map_err(|e| error_io(&e, "leer"))?;
    Ok(json!({"version": version_de(&meta)}))
}

// ---------------------------------------------------------------- Crear, renombrar, papelera

pub(crate) fn crear_en(destino: PathBuf, tipo: &str) -> Resultado {
    if fs::symlink_metadata(&destino).is_ok() {
        return Err(Error::Http(
            409,
            "Ya existe un elemento con ese nombre.".into(),
        ));
    }
    crate::sistema::comprobar_espacio(&destino, 0)?;
    match tipo {
        "archivo" => fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&destino)
            .map(|_| ()),
        "carpeta" => fs::create_dir(&destino),
        _ => return Err(Error::Http(400, "Tipo no válido.".into())),
    }
    .map_err(|e| error_io(&e, "crear"))?;
    Ok(json!({"ok": true, "ruta": destino.display().to_string()}))
}

pub(crate) fn renombrar_en(origen: PathBuf, nuevo: &str) -> Resultado {
    if !nombre_valido(nuevo) {
        return Err(Error::Http(400, "Nombre no válido.".into()));
    }
    if fs::symlink_metadata(&origen).is_err() {
        return Err(Error::Http(404, "No existe.".into()));
    }
    let destino = origen.with_file_name(nuevo);
    if fs::symlink_metadata(&destino).is_ok() {
        return Err(Error::Http(
            409,
            "Ya existe un elemento con ese nombre.".into(),
        ));
    }
    crate::archivos_ops::renombrar_sin_pisar(&origen, &destino)
        .map_err(|e| error_io(&e, "renombrar"))?;
    Ok(json!({"ok": true, "ruta": destino.display().to_string()}))
}

fn codificar_ruta(r: &str) -> String {
    r.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"/_.~-".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{:02X}", b)
            }
        })
        .collect()
}

/// Papelera de FreeDesktop (~/.local/share/Trash): se puede restaurar desde el gestor de archivos.
pub fn papelera(ruta: &str) -> Resultado {
    let (padre, nombre) = destino_escritura(ruta)?;
    let origen = padre.join(&nombre);
    papelera_en(origen, |origen, destino| {
        crate::archivos_ops::renombrar_sin_pisar(origen, destino).map_err(|e| {
            if e.raw_os_error() == Some(18) {
                Error::Http(
                    409,
                    "No se puede enviar a la papelera desde otro disco.".into(),
                )
            } else {
                error_io(&e, "enviar a la papelera")
            }
        })
    })
}

pub(crate) fn papelera_en(
    origen: PathBuf,
    mover: impl FnOnce(&Path, &Path) -> Result<(), Error>,
) -> Resultado {
    let nombre = origen
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| nombre_valido(n))
        .ok_or(Error::Http(400, "Nombre no válido.".to_string()))?;
    if fs::symlink_metadata(&origen).is_err() {
        return Err(Error::Http(404, "No existe.".into()));
    }
    let casa = casa().ok_or(Error::Http(500, "No hay carpeta personal.".to_string()))?;
    if origen == casa || origen.starts_with(crate::archivos::base_papelera(&casa)) {
        return Err(Error::Http(
            400,
            "Esa carpeta no se puede enviar a la papelera.".into(),
        ));
    }
    let _bloqueo = crate::archivos_ops::bloqueo_papelera();
    let base = crate::archivos_ops::preparar_papelera(&casa)?;
    let (archivos, info) = (base.join("files"), base.join("info"));
    let mut final_nombre = nombre.to_owned();
    let mut n = 1;
    while fs::symlink_metadata(archivos.join(&final_nombre)).is_ok()
        || fs::symlink_metadata(info.join(format!("{}.trashinfo", final_nombre))).is_ok()
    {
        n += 1;
        final_nombre = format!("{} ({})", nombre, n);
    }
    let fecha = crate::ajustes::fecha_iso_local();
    let contenido = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        codificar_ruta(&origen.display().to_string()),
        fecha.trim()
    );
    let ruta_info = info.join(format!("{}.trashinfo", final_nombre));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&ruta_info)
        .and_then(|mut f| std::io::Write::write_all(&mut f, contenido.as_bytes()))
        .map_err(|e| error_io(&e, "escribir la papelera"))?;
    if let Err(e) = mover(&origen, &archivos.join(&final_nombre)) {
        let _ = fs::remove_file(&ruta_info);
        return Err(e);
    }
    Ok(json!({"ok": true}))
}

// ---------------------------------------------------------------- Búsqueda

/// Comparación con comodines `*` y `?` (sin cruzar `/`).
pub fn coincide(patron: &[u8], texto: &[u8]) -> bool {
    match (patron.first(), texto.first()) {
        (None, None) => true,
        (Some(b'*'), _) => {
            coincide(&patron[1..], texto)
                || (!texto.is_empty() && texto[0] != b'/' && coincide(patron, &texto[1..]))
        }
        (Some(b'?'), Some(c)) if *c != b'/' => coincide(&patron[1..], &texto[1..]),
        (Some(a), Some(b)) if a == b => coincide(&patron[1..], &texto[1..]),
        _ => false,
    }
}

pub struct Ignorar {
    reglas: Vec<(String, bool, bool)>, // patrón, solo carpetas, anclado
}

impl Ignorar {
    /// Lee un .gitignore sencillo: nombres, `*.ext`, `carpeta/` y rutas con `/`. No admite negaciones (`!`).
    pub fn desde(raiz: &Path) -> Self {
        let t = fs::read_to_string(raiz.join(".gitignore")).unwrap_or_default();
        let mut reglas = Vec::new();
        for l in t.lines() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') || l.starts_with('!') {
                continue;
            }
            let carpeta = l.ends_with('/');
            let sin = l.trim_end_matches('/');
            let anclado = sin.starts_with('/') || sin.contains('/');
            reglas.push((sin.trim_start_matches('/').to_string(), carpeta, anclado));
        }
        Ignorar { reglas }
    }
    pub fn ignora(&self, rel: &str, es_carpeta: bool) -> bool {
        let nombre = rel.rsplit('/').next().unwrap_or(rel);
        if IGNORADOS.contains(&nombre) {
            return true;
        }
        self.reglas.iter().any(|(p, solo_carpeta, anclado)| {
            (!solo_carpeta || es_carpeta)
                && if *anclado {
                    coincide(p.as_bytes(), rel.as_bytes())
                } else {
                    coincide(p.as_bytes(), nombre.as_bytes())
                }
        })
    }
}

/// Recorre un proyecto y devuelve las rutas relativas de sus archivos (sin lo ignorado), con un tope.
pub fn recorrer(raiz: &Path) -> (Vec<String>, bool) {
    let ign = Ignorar::desde(raiz);
    let mut salida = Vec::new();
    let mut pila: Vec<(PathBuf, String)> = vec![(raiz.to_path_buf(), String::new())];
    while let Some((dir, prefijo)) = pila.pop() {
        let mut entradas: Vec<_> = match fs::read_dir(&dir) {
            Ok(d) => d.flatten().collect(),
            Err(_) => continue,
        };
        entradas.sort_by_key(|e| e.file_name());
        for e in entradas {
            let nombre = e.file_name().to_string_lossy().to_string();
            let rel = if prefijo.is_empty() {
                nombre.clone()
            } else {
                format!("{}/{}", prefijo, nombre)
            };
            let tipo = match e.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if tipo.is_dir() {
                if !ign.ignora(&rel, true) {
                    pila.push((e.path(), rel));
                }
            } else if tipo.is_file() && !ign.ignora(&rel, false) {
                if salida.len() >= MAX_ARCHIVOS {
                    return (salida, true);
                }
                salida.push(rel);
            }
        }
    }
    (salida, false)
}

pub fn archivos(raiz: &str) -> Resultado {
    let r = normalizar(raiz)?;
    if !r.is_dir() {
        return Err(Error::Http(400, "No es una carpeta.".into()));
    }
    let (lista, truncado) = recorrer(&r);
    Ok(json!({"raiz": r.display().to_string(), "archivos": lista, "truncado": truncado}))
}

pub fn buscar_texto(raiz: &str, q: &str, mayusculas: bool) -> Resultado {
    if q.chars().count() < 2 || q.len() > 200 {
        return Err(Error::Http(
            400,
            "Escribe al menos 2 caracteres (máximo 200).".into(),
        ));
    }
    let r = normalizar(raiz)?;
    if !r.is_dir() {
        return Err(Error::Http(400, "No es una carpeta.".into()));
    }
    let aguja = if mayusculas {
        q.to_string()
    } else {
        q.to_lowercase()
    };
    let (lista, _) = recorrer(&r);
    let mut hallazgos = Vec::new();
    let mut truncado = false;
    'archivos: for rel in lista {
        let p = r.join(&rel);
        match fs::metadata(&p) {
            Ok(m) if m.len() <= MAX_ARCHIVO_BUSQUEDA => {}
            _ => continue,
        }
        let mut bytes = Vec::new();
        let Ok(mut archivo) = fs::File::open(&p) else {
            continue;
        };
        const PREFIJO: usize = 8192;
        if (&mut archivo)
            .take(PREFIJO as u64)
            .read_to_end(&mut bytes)
            .is_err()
            || bytes.contains(&0)
        {
            continue;
        }
        if bytes.len() == PREFIJO && archivo.read_to_end(&mut bytes).is_err() {
            continue;
        }
        let texto = match std::str::from_utf8(&bytes) {
            Ok(t) => t,
            Err(_) => continue,
        };
        for (i, linea) in texto.lines().enumerate() {
            let minusculas;
            let hay = if mayusculas {
                linea
            } else {
                minusculas = linea.to_lowercase();
                &minusculas
            };
            if let Some(pos) = hay.find(&aguja) {
                if hallazgos.len() >= MAX_COINCIDENCIAS {
                    truncado = true;
                    break 'archivos;
                }
                let col = hay[..pos].chars().count() + 1;
                let recorte: String = linea.trim().chars().take(200).collect();
                hallazgos.push(json!({"ruta": rel, "linea": i as i64 + 1, "columna": col as i64, "texto": recorte}));
            }
        }
    }
    Ok(json!({"resultados": hallazgos, "truncado": truncado}))
}

// ---------------------------------------------------------------- Vista previa

/// Interpreta `bytes=a-b`, `bytes=a-` o `bytes=-n` para un archivo de `tam` bytes.
pub fn parsear_rango(h: &str, tam: u64) -> Option<(u64, u64)> {
    let r = h.strip_prefix("bytes=")?;
    let (a, b) = r.split_once('-')?;
    if tam == 0 {
        return None;
    }
    let (ini, fin) = if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        (tam.saturating_sub(n), tam - 1)
    } else {
        let ini: u64 = a.parse().ok()?;
        (
            ini,
            if b.is_empty() {
                tam - 1
            } else {
                b.parse::<u64>().ok()?.min(tam - 1)
            },
        )
    };
    (ini <= fin && ini < tam).then_some((ini, fin))
}

pub fn ver(ruta: &str, rango: Option<&str>) -> Result<Respuesta, Error> {
    let p = normalizar(ruta)?;
    let meta = fs::metadata(&p).map_err(|e| error_io(&e, "leer"))?;
    if !meta.is_file() {
        return Err(Error::Http(400, "No es un archivo.".into()));
    }
    let tipo = tipo_de(&p.display().to_string());
    if tipo == "application/octet-stream"
        || tipo.starts_with("text/html")
        || tipo.starts_with("text/javascript")
        || tipo == "image/svg+xml"
    {
        // El navegador no debe ejecutar ni interpretar lo que se previsualiza (el SVG puede traer scripts).
        return Err(Error::Http(
            415,
            "Ese tipo de archivo no se puede previsualizar.".into(),
        ));
    }
    let tam = meta.len();
    let mut f = fs::File::open(&p).map_err(|e| error_io(&e, "leer"))?;
    match rango.and_then(|h| parsear_rango(h, tam).map(Some).unwrap_or(None)) {
        Some((ini, fin)) => {
            let largo = (fin - ini + 1).min(16 * 1024 * 1024);
            let fin = ini + largo - 1;
            let mut buf = vec![0u8; largo as usize];
            f.seek(SeekFrom::Start(ini))
                .and_then(|_| f.read_exact(&mut buf))
                .map_err(|e| error_io(&e, "leer"))?;
            let mut r = Respuesta::bytes(206, tipo, buf);
            r.extra
                .push(("Content-Range", format!("bytes {}-{}/{}", ini, fin, tam)));
            r.extra.push(("Accept-Ranges", "bytes".into()));
            Ok(r)
        }
        None if rango.is_some() => Err(Error::Http(416, "Rango no válido.".into())),
        None => {
            if tam > 64 * 1024 * 1024 {
                return Err(Error::Http(
                    413,
                    "El archivo es demasiado grande para abrirlo entero.".into(),
                ));
            }
            let mut buf = Vec::with_capacity(tam as usize);
            f.read_to_end(&mut buf).map_err(|e| error_io(&e, "leer"))?;
            let mut r = Respuesta::bytes(200, tipo, buf);
            r.extra.push(("Accept-Ranges", "bytes".into()));
            Ok(r)
        }
    }
}

#[cfg(test)]
mod pruebas_de_rutas {
    use super::*;

    #[test]
    fn apagar_pasa_a_complementos() {
        let pedir = |ruta: &str| {
            rutas(&Peticion {
                metodo: "POST".into(),
                ruta: ruta.into(),
                consulta: Vec::new(),
                cabeceras: Vec::new(),
                cuerpo: Vec::new(),
            })
        };
        assert!(
            pedir("/api/editor/apagar").is_none(),
            "no le llega al complemento Editor"
        );
        assert!(pedir("/api/editor/otra-cosa").is_some());
    }
}
