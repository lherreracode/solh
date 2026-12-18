//! Recuperar archivos (Etapa 1 del plan: `docs/solh-discos/PLAN-RECUPERACION-DATOS.md`): PhotoRec sobre una **imagen local**, por firmas.
//!
//! Esta etapa no abre dispositivos: solo archivos comunes sin comprimir. Garantías (se comprueban en las pruebas):
//! - la imagen se abre una vez con `O_NOFOLLOW`, se exige que sea un archivo común y se anota su identidad (dispositivo, inodo, tamaño y fecha);
//!   si cambia entre el plan, el inicio o el final, el trabajo no se acepta o se marca «fallido»;
//! - PhotoRec corre sin shell, con argumentos tipados, entorno mínimo (`env -i`), límites (`prlimit`), plazo y presupuesto de salida; cancelar mata
//!   su grupo de procesos (`Ordenes::vigilar`). Nunca recibe un dispositivo;
//! - los resultados quedan en una carpeta privada (0700) y se exportan con descriptores relativos, sin seguir enlaces, sin sobrescribir y sin
//!   permisos de ejecución;
//! - el avance se mide por lo que hay en disco (archivos y bytes), nunca leyendo el texto de PhotoRec;
//! - todo resultado es un **candidato**: PhotoRec identifica por firma y esta etapa no valida el formato.
use super::*;
use metadatos::Metodo;
use solh_complemento::ordenes::Fin;
use std::cell::Cell;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::SystemTime;

/// Tipos de archivo que se ofrecen, por la extensión con la que quedan los resultados. PNG, JPEG, PDF y ZIP los demuestra con hash
/// `pruebas/recuperacion_formateo.py`; DOCX y XLSX salen del detector de ZIP de PhotoRec y RAR es un detector propio (comprobado a mano sobre
/// una imagen sintética). DOC y XLS salen del detector OLE (`doc`): su extensión final la decide PhotoRec por el contenido, sin comprobar aún.
pub const TIPOS: [&str; 9] = [
    "png", "jpg", "pdf", "zip", "docx", "xlsx", "doc", "xls", "rar",
];

/// La opción de PhotoRec (`fileopt`) que busca un tipo: PhotoRec no tiene opciones `docx`, `xlsx` ni `xls`; con `zip` y `doc` pone él la extensión.
fn opcion_photorec(tipo: &str) -> &str {
    match tipo {
        "docx" | "xlsx" => "zip",
        "xls" => "doc",
        otro => otro,
    }
}
const VIDA_PLAN: Duration = Duration::from_secs(600);
const MAX_PLANES: usize = 8;
const MARGEN_ESPACIO: u64 = 64 * 1024 * 1024;
const MAX_INDICE: usize = 50_000;
const MAX_ARCHIVO_INDICE: u64 = 16 * 1024 * 1024;
const PAGINA: usize = 50;
const PAGINA_MAX: usize = 200;
const MAX_EXPORTAR: usize = 1000;
const URL: &str = "/api/discos/recuperacion/";

// ---------------------------------------------------------------- identidad de la imagen

/// Qué archivo es la imagen: si cambia alguno de estos datos, ya no es la misma.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identidad {
    dispositivo: u64,
    inodo: u64,
    tamano: u64,
    segundos: i64,
    nanosegundos: i64,
}

impl Identidad {
    fn de(m: &std::fs::Metadata) -> Identidad {
        Identidad {
            dispositivo: m.dev(),
            inodo: m.ino(),
            tamano: m.size(),
            segundos: m.mtime(),
            nanosegundos: m.mtime_nsec(),
        }
    }
}

/// Abre la imagen elegida: ruta absoluta, sin enlaces simbólicos, archivo común, con datos y sin comprimir. Devuelve su ruta, el archivo abierto y su identidad.
pub fn abrir_imagen(ruta: &str) -> Result<(PathBuf, File, Identidad), Error> {
    let malo = |m: &str| Error::Http(400, m.into());
    if !ruta.starts_with('/') || ruta.len() > 4096 || ruta.chars().any(char::is_control) {
        return Err(malo("Elige un archivo de imagen con su ruta completa."));
    }
    let ruta = PathBuf::from(ruta);
    let enlace = std::fs::symlink_metadata(&ruta)
        .map_err(|_| Error::Http(404, "No se encontró ese archivo.".into()))?;
    if enlace.file_type().is_symlink() {
        return Err(malo(
            "La imagen no puede ser un enlace simbólico: elige el archivo.",
        ));
    }
    // `O_NONBLOCK`: una tubería con nombre no cuelga la apertura; igual se rechaza abajo porque no es un archivo común.
    let mut f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(&ruta)
        .map_err(|_| Error::Http(403, "No se pudo leer ese archivo.".into()))?;
    let m = f
        .metadata()
        .map_err(|_| Error::Http(403, "No se pudo leer ese archivo.".into()))?;
    if !m.is_file() {
        return Err(malo(
            "Elige un archivo de imagen, no una carpeta ni un dispositivo.",
        ));
    }
    if m.len() == 0 {
        return Err(malo("La imagen está vacía."));
    }
    let mut cabecera = Vec::with_capacity(CABECERA);
    (&mut f)
        .take(CABECERA as u64)
        .read_to_end(&mut cabecera)
        .map_err(|_| Error::Http(403, "No se pudo leer ese archivo.".into()))?;
    let mut cola = Vec::new();
    if m.len() >= COLA as u64 && f.seek(SeekFrom::End(-(COLA as i64))).is_ok() {
        let _ = (&mut f).take(COLA as u64).read_to_end(&mut cola);
    }
    if detectar(&cabecera, &cola).formato.descompresor().is_some() {
        return Err(malo(
            "La imagen está comprimida: descomprímela antes de analizarla.",
        ));
    }
    Ok((ruta, f, Identidad::de(&m)))
}

fn identidad_actual(ruta: &Path) -> Option<Identidad> {
    std::fs::metadata(ruta).ok().map(|m| Identidad::de(&m))
}

// ---------------------------------------------------------------- carpetas y espacio

/// Dónde se guardan los trabajos: `$XDG_DATA_HOME/solh/recuperacion` o `~/.local/share/solh/recuperacion`, privada (0700).
pub fn base_recuperacion() -> Result<PathBuf, Error> {
    let absoluta = |v: Option<std::ffi::OsString>| v.map(PathBuf::from).filter(|p| p.is_absolute());
    let datos = match absoluta(std::env::var_os("XDG_DATA_HOME")) {
        Some(d) => d,
        None => absoluta(std::env::var_os("HOME"))
            .ok_or(Error::Http(
                500,
                "No se encontró la carpeta personal.".into(),
            ))?
            .join(".local/share"),
    };
    let base = datos.join("solh").join("recuperacion");
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&base)
        .map_err(|e| Error::io(&e, "crear la carpeta de resultados"))?;
    std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o700))
        .map_err(|e| Error::io(&e, "proteger la carpeta de resultados"))?;
    Ok(base)
}

/// Espacio que puede usar este usuario en el volumen de `ruta`.
#[allow(clippy::unnecessary_cast)]
pub fn espacio_libre(ruta: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(ruta.as_os_str().as_bytes()).ok()?;
    let mut s = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `c` es una cadena C válida y `s` tiene el tamaño de `statvfs`; solo se lee si la llamada devuelve 0.
    let r = unsafe { libc::statvfs(c.as_ptr(), s.as_mut_ptr()) };
    if r != 0 {
        return None;
    }
    // SAFETY: la llamada anterior (que devolvió 0) inicializó `s`.
    let s = unsafe { s.assume_init() };
    // Los campos son `u32` en 32 bits: el cast es necesario allí aunque sobre en 64 bits.
    Some((s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
}

fn guardar_atomico(ruta: &Path, datos: &[u8]) -> std::io::Result<()> {
    let tmp = ruta.with_extension("tmp");
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&tmp)?;
        f.write_all(datos)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, ruta)
}

// ---------------------------------------------------------------- plan

/// Lo que el usuario vio y confirmó: una imagen concreta (con su identidad) y los tipos elegidos. Vale 10 minutos y se usa una sola vez.
pub struct PlanRecuperacion {
    id: String,
    fuente: Fuente,
    tipos: Vec<&'static str>,
    metodo: Metodo,
    creado: SystemTime,
}

/// De dónde salen los datos: un archivo de imagen (con su identidad) o un dispositivo extraíble (con el tamaño y la serie que se le mostraron).
pub enum Fuente {
    Imagen {
        ruta: PathBuf,
        identidad: Identidad,
    },
    Dispositivo {
        ruta: String,
        tamano: u64,
        serie: Option<String>,
        destino: Option<(PathBuf, u64, u64)>,
    },
}

impl PlanRecuperacion {
    fn vigente(&self) -> bool {
        SystemTime::now()
            .duration_since(self.creado)
            .unwrap_or_default()
            <= VIDA_PLAN
    }
}

fn cuerpo_json(p: &Peticion) -> Result<Value, Error> {
    serde_json::from_slice(&p.cuerpo).map_err(|_| Error::Http(400, "Petición no válida.".into()))
}

fn id_valido(id: Option<&str>) -> Result<String, Error> {
    match id {
        Some(i)
            if i.len() == 16
                && i.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) =>
        {
            Ok(i.to_string())
        }
        _ => Err(Error::Http(400, "Identificador no válido.".into())),
    }
}

/// Los tipos pedidos (por omisión, todos): solo los conocidos, sin repetir.
pub fn tipos_de(v: &Value) -> Result<Vec<&'static str>, Error> {
    let Some(lista) = v.get("tipos") else {
        return Ok(TIPOS.to_vec());
    };
    let lista = lista.as_array().ok_or(Error::Http(
        400,
        "Los tipos de archivo no son válidos.".into(),
    ))?;
    let mut tipos: Vec<&'static str> = Vec::new();
    for t in lista {
        let t: &'static str = t
            .as_str()
            .and_then(|t| TIPOS.iter().copied().find(|x| *x == t))
            .ok_or(Error::Http(400, "Tipo de archivo no admitido.".into()))?;
        if !tipos.contains(&t) {
            tipos.push(t);
        }
    }
    if tipos.is_empty() {
        return Err(Error::Http(
            400,
            "Elige al menos un tipo de archivo.".into(),
        ));
    }
    Ok(tipos)
}

/// El método pedido y los tipos que se buscan. Por nombres se recuperan todos los tipos: el filtro de tipos es de la búsqueda por firmas.
pub(super) fn metodo_y_tipos(v: &Value) -> Result<(Metodo, Vec<&'static str>), Error> {
    let metodo = Metodo::de(v)?;
    let tipos = match metodo {
        Metodo::Firmas => tipos_de(v)?,
        Metodo::Nombres => TIPOS.to_vec(),
    };
    Ok((metodo, tipos))
}

/// Lo que hay que saber del método por nombres: los nombres salen de los metadatos y pueden estar dañados.
pub(super) fn avisos_del_metodo(metodo: Metodo) -> Vec<&'static str> {
    match metodo {
        Metodo::Firmas => vec![],
        Metodo::Nombres => vec![
            "Se leen los nombres y carpetas que quedaron en el disco: pueden estar incompletos. En FAT32 un archivo borrado pierde la primera letra de su nombre.",
            "Si el disco se reformateó o ya se escribió encima, es probable que no queden nombres: prueba entonces la búsqueda por contenido.",
        ],
    }
}

fn nombre_de(ruta: &Path) -> String {
    ruta.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

fn crear_plan(p: &Peticion, sis: &Sistema, est: &Estado, base: &Path) -> Resultado {
    let v = cuerpo_json(p)?;
    if v.get("dispositivo").is_some() {
        return origen::crear_plan_fisico(&v, sis, est, base);
    }
    let imagen = v["imagen"]
        .as_str()
        .ok_or(Error::Http(400, "Elige una imagen.".into()))?;
    let (metodo, tipos) = metodo_y_tipos(&v)?;
    let (ruta, _archivo, identidad) = abrir_imagen(imagen)?;
    if ruta.starts_with(base) {
        return Err(Error::Http(
            400,
            "Esa imagen es un resultado de una recuperación anterior.".into(),
        ));
    }
    let libre = espacio_libre(base).unwrap_or(0);
    // lo peor que puede salir es tanto como la imagen: se pide ese espacio (más un margen) antes de empezar
    let necesita = identidad.tamano.saturating_add(MARGEN_ESPACIO);
    if libre < necesita {
        return Err(Error::Http(
            409,
            "No hay espacio suficiente para los resultados: libera espacio en tu carpeta personal."
                .into(),
        ));
    }
    let id = id_nuevo()?;
    {
        let mut g = bloquear(&est.planes);
        g.retain(PlanRecuperacion::vigente);
        while g.len() >= MAX_PLANES {
            g.remove(0);
        }
        g.push(PlanRecuperacion {
            id: id.clone(),
            fuente: Fuente::Imagen {
                ruta: ruta.clone(),
                identidad,
            },
            tipos: tipos.clone(),
            metodo,
            creado: SystemTime::now(),
        });
    }
    let mut avisos = vec![
        "Deja de usar el disco original: no lo formatees, repares ni guardes archivos en él.",
        "No se puede recuperar lo que ya se sobrescribió, y no se promete ningún porcentaje de éxito.",
        "Los resultados son candidatos: pueden incluir archivos que no estaban borrados, privados, dañados o duplicados.",
    ];
    avisos.extend(avisos_del_metodo(metodo));
    Ok(json!({
        "plan": id, "metodo": metodo.clave(), "imagen": { "nombre": nombre_de(&ruta), "tamano": identidad.tamano }, "tipos": tipos, "necesita": necesita, "libre": libre,
        "vence_en": VIDA_PLAN.as_secs(),
        "avisos": avisos,
    }))
}

// ---------------------------------------------------------------- trabajos

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situacion {
    Adquiriendo,
    Analizando,
    Cancelando,
    Terminado,
    Cancelado,
    Parcial,
    Fallido,
}

impl Situacion {
    fn clave(self) -> &'static str {
        match self {
            Situacion::Adquiriendo => "adquiriendo",
            Situacion::Analizando => "analizando",
            Situacion::Cancelando => "cancelando",
            Situacion::Terminado => "terminado",
            Situacion::Cancelado => "cancelado",
            Situacion::Parcial => "parcial",
            Situacion::Fallido => "fallido",
        }
    }
}

#[derive(Clone)]
pub struct EstadoRec {
    estado: Situacion,
    mensaje: String,
    codigo: Option<&'static str>,
    imagen: String,
    tamano: u64,
    tipos: Vec<&'static str>,
    encontrados: u64,
    bytes: u64,
    adquirido: u64,
    inicio: Instant,
    fin: Option<Instant>,
}

impl EstadoRec {
    fn activo(&self) -> bool {
        matches!(
            self.estado,
            Situacion::Adquiriendo | Situacion::Analizando | Situacion::Cancelando
        )
    }
    fn json(&self, id: &str) -> Value {
        json!({
            "id": id, "estado": self.estado.clave(), "activo": self.activo(), "mensaje": self.mensaje, "codigo": self.codigo,
            "imagen": self.imagen, "tamano_imagen": self.tamano, "tipos": self.tipos, "encontrados": self.encontrados, "bytes": self.bytes, "adquirido": self.adquirido,
            "segundos": self.fin.unwrap_or_else(Instant::now).duration_since(self.inicio).as_secs(),
        })
    }
}

pub struct Recup {
    estado: Mutex<EstadoRec>,
    cancelar: AtomicBool,
}

impl Recup {
    pub(super) fn activo(&self) -> bool {
        bloquear(&self.estado).activo()
    }
}

/// Cómo terminó el análisis, a partir de lo que pasó con PhotoRec. `hay`: si quedaron candidatos.
pub fn resolver(
    fin: Result<Fin, Fallo>,
    cancelado: bool,
    excedido: bool,
    cambio: bool,
    hay: bool,
) -> (Situacion, Option<&'static str>, String) {
    let parcial = |codigo: &'static str, texto: &str| {
        if hay {
            (
                Situacion::Parcial,
                Some(codigo),
                format!("{texto} Estos son los candidatos hasta ahora."),
            )
        } else {
            (Situacion::Fallido, Some(codigo), texto.to_string())
        }
    };
    if cambio {
        return (
            Situacion::Fallido,
            Some("imagen_cambio"),
            "La imagen cambió mientras se analizaba: no confíes en estos resultados.".into(),
        );
    }
    match fin {
        Err(Fallo::NoArranco(e)) => (
            Situacion::Fallido,
            Some("motor_no_arranco"),
            format!("No se pudo iniciar PhotoRec: {e}"),
        ),
        Err(Fallo::Vencio) | Ok(Fin::Vencio) => {
            parcial("plazo", "Se agotó el tiempo máximo del análisis.")
        }
        Ok(Fin::Cortado) if excedido => parcial(
            "limite_salida",
            "Los resultados superaron el espacio permitido y el análisis se detuvo.",
        ),
        Ok(Fin::Cortado) if cancelado => {
            if hay {
                (
                    Situacion::Cancelado,
                    Some("cancelado"),
                    "Cancelado con resultados parciales.".into(),
                )
            } else {
                (
                    Situacion::Cancelado,
                    Some("cancelado"),
                    "Cancelado antes de encontrar archivos.".into(),
                )
            }
        }
        Ok(Fin::Cortado) => parcial("cortado", "El análisis se interrumpió."),
        Ok(Fin::Termino(true)) => {
            if hay {
                (
                    Situacion::Terminado,
                    None,
                    "Terminado con resultados: revisa los candidatos.".into(),
                )
            } else {
                (Situacion::Terminado, None, "Sin coincidencias de los tipos elegidos. Eso no demuestra que no existan: pueden estar sobrescritos o en otro formato.".into())
            }
        }
        Ok(Fin::Termino(false)) | Err(Fallo::Salio { .. }) => {
            parcial("motor_fallo", "PhotoRec terminó con un error.")
        }
    }
}

/// Archivos y bytes de los resultados que ya hay en disco (sin seguir enlaces).
fn contar(dir: &Path) -> (u64, u64) {
    let (mut n, mut bytes) = (0u64, 0u64);
    let Ok(l) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    for c in l.flatten() {
        if !c
            .file_name()
            .to_string_lossy()
            .strip_prefix("resultado.")
            .is_some_and(|n| n.parse::<u64>().is_ok())
        {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(c.path()) else {
            continue;
        };
        if !m.is_dir() {
            continue;
        }
        let Ok(archivos) = std::fs::read_dir(c.path()) else {
            continue;
        };
        for a in archivos.flatten() {
            if let Ok(m) = std::fs::symlink_metadata(a.path()) {
                if m.is_file() {
                    n += 1;
                    bytes += m.len();
                }
            }
        }
    }
    (n, bytes)
}

/// Un candidato: su número, el nombre que se le da (los de PhotoRec no son los originales), su tipo y dónde está dentro de la carpeta del trabajo.
#[derive(Clone, Debug, PartialEq)]
pub struct Entrada {
    pub id: u32,
    pub nombre: String,
    pub tipo: &'static str,
    pub tamano: u64,
    pub ruta: String,
    /// Solo en el método por nombres: la carpeta y el nombre que tenía el archivo en el disco (saneados, para mostrar).
    pub original: Option<String>,
}

/// Los archivos que dejó PhotoRec: solo archivos comunes de los tipos admitidos (nada de enlaces, carpetas ni otros).
pub fn indexar(dir: &Path) -> Vec<Entrada> {
    let mut carpetas: Vec<(u64, PathBuf, String)> = Vec::new();
    if let Ok(l) = std::fs::read_dir(dir) {
        for c in l.flatten() {
            let nombre = c.file_name().to_string_lossy().to_string();
            let Some(n) = nombre
                .strip_prefix("resultado.")
                .and_then(|n| n.parse::<u64>().ok())
            else {
                continue;
            };
            if std::fs::symlink_metadata(c.path()).is_ok_and(|m| m.is_dir()) {
                carpetas.push((n, c.path(), nombre));
            }
        }
    }
    carpetas.sort();
    let mut entradas = Vec::new();
    for (_, ruta, carpeta) in carpetas {
        let Ok(l) = std::fs::read_dir(&ruta) else {
            continue;
        };
        let mut nombres: Vec<String> = l
            .flatten()
            .map(|a| a.file_name().to_string_lossy().to_string())
            .collect();
        nombres.sort();
        for nombre in nombres {
            if entradas.len() >= MAX_INDICE {
                return entradas;
            }
            let Some(ext) = Path::new(&nombre)
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
            else {
                continue;
            };
            let Some(tipo) = TIPOS.iter().copied().find(|t| *t == ext) else {
                continue;
            };
            let completa = format!("{carpeta}/{nombre}");
            if !ruta_valida(&completa) {
                continue;
            }
            let Ok(m) = std::fs::symlink_metadata(ruta.join(&nombre)) else {
                continue;
            };
            if !m.is_file() {
                continue;
            }
            let id = entradas.len() as u32 + 1;
            entradas.push(Entrada {
                id,
                nombre: format!("recuperado-{id:05}.{tipo}"),
                tipo,
                tamano: m.len(),
                ruta: completa,
                original: None,
            });
        }
    }
    entradas
}

/// `resultado.N/nombre`: lo único que se acepta del índice guardado. PhotoRec pone a un ZIP el nombre de lo que lleva dentro, así que el nombre puede
/// tener espacios o acentos; lo que nunca puede tener es un separador, un carácter de control ni un punto al principio (nada de `..` ni ocultos).
/// El nombre original no llega a la interfaz: allí solo se muestra el generado.
pub fn ruta_valida(r: &str) -> bool {
    let Some((carpeta, nombre)) = r.split_once('/') else {
        return false;
    };
    carpeta
        .strip_prefix("resultado.")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        && !nombre.is_empty()
        && nombre.len() <= 255
        && !nombre.starts_with('.')
        && !nombre
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control())
}

fn guardar_indice(dir: &Path, entradas: &[Entrada]) -> std::io::Result<()> {
    let v = json!({ "version": 2, "entradas": entradas.iter().map(|e| {
        let mut v = json!({ "id": e.id, "nombre": e.nombre, "tipo": e.tipo, "tamano": e.tamano, "ruta": e.ruta });
        if let Some(o) = &e.original {
            v["original"] = json!(o);
        }
        v
    }).collect::<Vec<_>>() });
    guardar_atomico(&dir.join("indice.json"), v.to_string().as_bytes())
}

/// Lee el índice guardado; descarta lo que no tenga la forma esperada (el archivo está en una carpeta del usuario).
pub fn leer_indice(dir: &Path) -> Result<Vec<Entrada>, Error> {
    let ruta = dir.join("indice.json");
    let m = std::fs::symlink_metadata(&ruta)
        .map_err(|_| Error::Http(404, "Todavía no hay resultados de este trabajo.".into()))?;
    if !m.is_file() || m.len() > MAX_ARCHIVO_INDICE {
        return Err(Error::Http(
            500,
            "El índice de resultados no es válido.".into(),
        ));
    }
    let datos = std::fs::read(&ruta).map_err(|e| Error::io(&e, "leer los resultados"))?;
    let v: Value = serde_json::from_slice(&datos)
        .map_err(|_| Error::Http(500, "El índice de resultados no es válido.".into()))?;
    let mut entradas = Vec::new();
    for e in v["entradas"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .take(MAX_INDICE)
    {
        let (Some(id), Some(nombre), Some(tipo), Some(tamano), Some(ruta)) = (
            e["id"].as_u64().and_then(|i| u32::try_from(i).ok()),
            e["nombre"].as_str(),
            e["tipo"].as_str().and_then(|t| {
                TIPOS
                    .iter()
                    .copied()
                    .chain([metadatos::TIPO_OTRO])
                    .find(|x| *x == t)
            }),
            e["tamano"].as_u64(),
            e["ruta"].as_str(),
        ) else {
            continue;
        };
        // con nombre original (método por nombres) la ruta es un árbol y el nombre puede ser largo; sin él, la forma de siempre
        let original = e["original"].as_str().filter(|o| o.len() <= 1100);
        let forma_ok = match original {
            Some(_) => metadatos::ruta_arbol_valida(ruta) && nombre.len() <= 255,
            None => ruta_valida(ruta) && nombre.len() <= 64 && tipo != metadatos::TIPO_OTRO,
        };
        if forma_ok {
            entradas.push(Entrada {
                id,
                nombre: nombre.to_string(),
                tipo,
                tamano,
                ruta: ruta.to_string(),
                original: original.map(str::to_string),
            });
        }
    }
    Ok(entradas)
}

/// La orden de PhotoRec: sin shell, entorno mínimo (`env -i`), límites de `prlimit` y solo la imagen como entrada. `simulada` crea resultados de ejemplo.
pub fn orden_photorec(imagen: &Path, tamano: u64, tipos: &[&str], dir: &Path) -> Orden {
    let mut opciones: Vec<String> = [
        "partition_none",
        "blocksize",
        "512",
        "fileopt",
        "everything",
        "disable",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut activadas: Vec<&str> = Vec::new();
    for t in tipos {
        let opcion = opcion_photorec(t);
        if !activadas.contains(&opcion) {
            activadas.push(opcion);
            opciones.push(opcion.to_string());
            opciones.push("enable".into());
        }
    }
    opciones.extend(["wholespace".to_string(), "search".to_string()]);
    let plazo = Duration::from_secs((1800 + tamano / (10 * 1024 * 1024)).min(6 * 3600));
    let ejemplo = dir.to_path_buf();
    Orden::nueva("prlimit")
        .args(["--nofile=256", "--core=0"])
        .arg(format!("--fsize={}", tamano.max(64 * 1024 * 1024)))
        .args(["--", "env", "-i", "PATH=/usr/bin:/bin", "TERM=xterm"])
        .arg(format!("HOME={}", dir.display()))
        .args(["photorec", "/log", "/d"])
        .arg(dir.join("resultado").to_string_lossy())
        .arg("/cmd")
        .arg(imagen.to_string_lossy())
        .arg(opciones.join(","))
        .carpeta(dir.to_string_lossy().to_string())
        .plazo(plazo)
        .registro(dir.join("salida.txt"))
        .al_simular(move || {
            let c = ejemplo.join("resultado.1");
            let _ = std::fs::create_dir_all(&c);
            let _ = std::fs::write(c.join("f0000001.png"), b"\x89PNG\r\n\x1a\n");
            let _ = std::fs::write(c.join("f0004096.jpg"), b"\xff\xd8\xff\xd9");
        })
}

/// Todo lo que necesita el hilo del análisis, ya validado.
struct Lanzado {
    id: String,
    dir: PathBuf,
    motor: Motor,
    imagen: PathBuf,
    identidad: Identidad,
    presupuesto: u64,
}

/// Qué corre en el análisis: PhotoRec (una orden) o Sleuth Kit (una orden por partición, que se detectan al empezar).
pub enum Motor {
    Firmas(Box<Orden>),
    Nombres,
}

/// Cómo termina una serie de órdenes: si una se cortó o venció, ahí termina; si alguna salió bien, el resultado es bueno aunque otra partición
/// (un swap, un sistema que Sleuth Kit no entiende) haya fallado; si ninguna salió bien, vale el último error.
pub fn fin_de_la_serie(fines: Vec<Result<Fin, Fallo>>) -> Result<Fin, Fallo> {
    let mut ultimo = Ok(Fin::Termino(false));
    let mut alguna_bien = false;
    for f in fines {
        match f {
            Ok(Fin::Termino(true)) => alguna_bien = true,
            Ok(Fin::Cortado) | Ok(Fin::Vencio) | Err(Fallo::Vencio) => return f,
            otro => ultimo = otro,
        }
    }
    if alguna_bien {
        Ok(Fin::Termino(true))
    } else {
        ultimo
    }
}

fn correr(sis: Sistema, rec: Arc<Recup>, l: Lanzado) {
    let Lanzado {
        id,
        dir,
        motor,
        imagen,
        identidad,
        presupuesto,
    } = l;
    let excedido = Cell::new(false);
    let nombres = matches!(motor, Motor::Nombres);
    let ordenes = match motor {
        Motor::Firmas(o) => vec![*o],
        Motor::Nombres => metadatos::ordenes(&sis, &imagen, identidad.tamano, &dir),
    };
    let fin = {
        let mut paso = || {
            let (n, b) = if nombres {
                metadatos::contar_archivos(&dir)
            } else {
                contar(&dir)
            };
            {
                let mut e = bloquear(&rec.estado);
                e.encontrados = n;
                e.bytes = b;
            }
            if b > presupuesto {
                excedido.set(true);
                return false;
            }
            !rec.cancelar.load(Relaxed)
        };
        let mut fines = Vec::new();
        for orden in &ordenes {
            let f = sis.vigilar(orden, Duration::from_secs(1), &mut paso);
            let corta = matches!(f, Ok(Fin::Cortado) | Ok(Fin::Vencio) | Err(Fallo::Vencio));
            fines.push(f);
            if corta {
                break;
            }
        }
        fin_de_la_serie(fines)
    };
    let entradas = if nombres {
        metadatos::indexar_archivos(&dir)
    } else {
        indexar(&dir)
    };
    let _ = guardar_indice(&dir, &entradas);
    let (_, bytes) = if nombres {
        metadatos::contar_archivos(&dir)
    } else {
        contar(&dir)
    };
    let cambio = identidad_actual(&imagen).is_none_or(|a| a != identidad);
    let (estado, codigo, mensaje) = resolver(
        fin,
        rec.cancelar.load(Relaxed),
        excedido.get(),
        cambio,
        !entradas.is_empty(),
    );
    let mut final_ = bloquear(&rec.estado).clone();
    final_.estado = estado;
    final_.codigo = codigo;
    final_.mensaje = mensaje;
    final_.encontrados = entradas.len() as u64;
    final_.bytes = bytes;
    final_.fin = Some(Instant::now());
    // primero a disco y después a memoria: quien vea el análisis terminado ya encuentra el estado y el índice guardados
    let _ = guardar_atomico(
        &dir.join("estado.json"),
        final_.json(&id).to_string().as_bytes(),
    );
    *bloquear(&rec.estado) = final_;
}

fn iniciar(
    p: &Peticion,
    sis: &Sistema,
    u: &dyn Udisks,
    hay_motor: bool,
    est: &Estado,
    base: &Path,
) -> Resultado {
    let v = cuerpo_json(p)?;
    let plan_id = v["plan"].as_str().unwrap_or("");
    // el plan se gasta aquí: un segundo pedido con el mismo plan no encuentra nada. Si falta el motor, el plan no se gasta: se puede reintentar al instalarlo
    let plan = {
        let mut g = bloquear(&est.planes);
        let i = g.iter().position(|x| x.id == plan_id).ok_or(Error::Http(
            404,
            "El plan no existe o ya se usó; vuelve a prepararlo.".into(),
        ))?;
        match g[i].metodo {
            Metodo::Firmas if !hay_motor => {
                return Err(Error::Http(
                    409,
                    "Falta PhotoRec en el sistema (paquete testdisk).".into(),
                ))
            }
            Metodo::Nombres if u.herramientas()["sleuthkit"] != true => {
                return Err(Error::Http(
                    409,
                    "Falta Sleuth Kit en el sistema (paquete sleuthkit).".into(),
                ))
            }
            _ => {}
        }
        g.remove(i)
    };
    if !plan.vigente() {
        return Err(Error::Http(
            410,
            "El plan venció; vuelve a prepararlo.".into(),
        ));
    }
    let (ruta_plan, identidad_plan) = match &plan.fuente {
        Fuente::Imagen { ruta, identidad } => (ruta, *identidad),
        Fuente::Dispositivo { .. } => return origen::iniciar_fisico(sis, u, est, base, &plan),
    };
    let (ruta, _archivo, identidad) = abrir_imagen(&ruta_plan.to_string_lossy())?;
    if identidad != identidad_plan {
        return Err(Error::Http(
            409,
            "La imagen cambió desde que preparaste el plan; vuelve a prepararlo.".into(),
        ));
    }
    let id = id_nuevo()?;
    let dir = base.join(&id);
    let rec = Arc::new(Recup {
        estado: Mutex::new(EstadoRec {
            estado: Situacion::Analizando,
            mensaje: "Buscando archivos…".into(),
            codigo: None,
            imagen: nombre_de(&ruta),
            tamano: identidad.tamano,
            tipos: plan.tipos.clone(),
            encontrados: 0,
            bytes: 0,
            adquirido: 0,
            inicio: Instant::now(),
            fin: None,
        }),
        cancelar: AtomicBool::new(false),
    });
    {
        let mut g = bloquear(&est.recuperaciones);
        // se revisa y se registra bajo el mismo candado: dos pedidos a la vez no lanzan dos análisis
        if g.iter().any(|(_, r)| r.activo()) {
            return Err(Error::Http(
                409,
                "Ya hay una recuperación en curso; espera a que termine o cancélala.".into(),
            ));
        }
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|e| Error::io(&e, "crear la carpeta del trabajo"))?;
        g.push((id.clone(), rec.clone()));
        while g.len() > MAX_TRABAJOS_GUARDADOS {
            g.remove(0);
        }
    }
    let _ = guardar_atomico(
        &dir.join("estado.json"),
        bloquear(&rec.estado).json(&id).to_string().as_bytes(),
    );
    let presupuesto = identidad.tamano.saturating_add(16 * 1024 * 1024);
    let motor = match plan.metodo {
        Metodo::Firmas => Motor::Firmas(Box::new(orden_photorec(
            &ruta,
            identidad.tamano,
            &plan.tipos,
            &dir,
        ))),
        Metodo::Nombres => Motor::Nombres,
    };
    let (sis, rec2, lanzado) = (
        sis.clone(),
        rec.clone(),
        Lanzado {
            id: id.clone(),
            dir,
            motor,
            imagen: ruta,
            identidad,
            presupuesto,
        },
    );
    std::thread::spawn(move || correr(sis, rec2, lanzado));
    Ok(json!({ "trabajo": id }))
}

fn estado_de(p: &Peticion, est: &Estado, base: &Path) -> Resultado {
    let id = id_valido(p.param("id"))?;
    if let Some((_, r)) = bloquear(&est.recuperaciones).iter().find(|(i, _)| *i == id) {
        return Ok(bloquear(&r.estado).json(&id));
    }
    // no está en memoria (el servicio se reinició): lo que quedó guardado; un análisis que figuraba en curso ya no lo está
    let (dir, _abierto) = carpeta_del_trabajo(base, &id, &destinos_permitidos())?;
    let ruta = dir.join("estado.json");
    let m = std::fs::symlink_metadata(&ruta)
        .map_err(|_| Error::Http(404, "No existe ese trabajo.".into()))?;
    if !m.is_file() || m.len() > 64 * 1024 {
        return Err(Error::Http(
            500,
            "El estado del trabajo no es válido.".into(),
        ));
    }
    let mut v: Value = serde_json::from_slice(
        &std::fs::read(&ruta).map_err(|e| Error::io(&e, "leer el trabajo"))?,
    )
    .map_err(|_| Error::Http(500, "El estado del trabajo no es válido.".into()))?;
    if matches!(
        v["estado"].as_str(),
        Some("adquiriendo" | "analizando" | "cancelando")
    ) {
        v["estado"] = json!("fallido");
        v["activo"] = json!(false);
        v["codigo"] = json!("interrumpido");
        v["mensaje"] = json!("El servicio se detuvo durante la recuperación. Puedes eliminar este trabajo y repetirlo.");
    }
    Ok(v)
}

fn cancelar(p: &Peticion, est: &Estado) -> Resultado {
    let v = cuerpo_json(p)?;
    let id = id_valido(v["id"].as_str())?;
    let g = bloquear(&est.recuperaciones);
    let (_, r) = g.iter().find(|(i, _)| *i == id).ok_or(Error::Http(
        404,
        "No hay un análisis en curso con ese identificador.".into(),
    ))?;
    let mut e = bloquear(&r.estado);
    match e.estado {
        // idempotente: cancelar dos veces, o uno ya cancelado, no es un error
        Situacion::Cancelando | Situacion::Cancelado => {}
        Situacion::Adquiriendo | Situacion::Analizando => {
            r.cancelar.store(true, Relaxed);
            e.estado = Situacion::Cancelando;
            e.mensaje = "Cancelando…".into();
        }
        _ => return Err(Error::Http(409, "Ese análisis ya terminó.".into())),
    }
    Ok(json!({ "ok": true }))
}

fn resultados(p: &Peticion, est: &Estado, base: &Path) -> Resultado {
    let id = id_valido(p.param("id"))?;
    if bloquear(&est.recuperaciones)
        .iter()
        .any(|(i, r)| *i == id && r.activo())
    {
        return Err(Error::Http(
            409,
            "El análisis sigue en curso: espera a que termine.".into(),
        ));
    }
    let (dir, _abierto) = carpeta_del_trabajo(base, &id, &destinos_permitidos())?;
    let entradas = leer_indice(&dir)?;
    let cursor: u32 = p
        .param("cursor")
        .map(|c| {
            c.parse()
                .map_err(|_| Error::Http(400, "Cursor no válido.".into()))
        })
        .transpose()?
        .unwrap_or(0);
    let limite = p
        .param("limite")
        .map(|l| {
            l.parse::<usize>()
                .map_err(|_| Error::Http(400, "Límite no válido.".into()))
        })
        .transpose()?
        .unwrap_or(PAGINA)
        .clamp(1, PAGINA_MAX);
    let mut pagina = entradas.iter().filter(|e| e.id > cursor);
    let visibles: Vec<&Entrada> = pagina.by_ref().take(limite).collect();
    let siguiente = if pagina.next().is_some() {
        visibles.last().map(|e| e.id)
    } else {
        None
    };
    Ok(json!({
        "resultados": visibles.iter().map(|e| {
            let mut v = json!({ "id": e.id, "nombre": e.nombre, "tipo": e.tipo, "tamano": e.tamano, "estado": "candidato" });
            // solo el método por nombres trae el original; por firmas la respuesta queda como siempre
            if let Some(o) = &e.original {
                v["original"] = json!(o);
            }
            v
        }).collect::<Vec<_>>(),
        "siguiente": siguiente, "total": entradas.len(),
    }))
}

fn eliminar(p: &Peticion, est: &Estado, base: &Path) -> Resultado {
    let v = cuerpo_json(p)?;
    let id = id_valido(v["id"].as_str())?;
    {
        let mut g = bloquear(&est.recuperaciones);
        if g.iter().any(|(i, r)| *i == id && r.activo()) {
            return Err(Error::Http(
                409,
                "Cancela el análisis antes de eliminarlo.".into(),
            ));
        }
        g.retain(|(i, _)| *i != id);
    }
    let dir = base.join(&id);
    // `remove_dir_all` no sigue enlaces simbólicos; el nombre es un identificador de 16 dígitos hexadecimales, sin separadores
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() => {
            std::fs::remove_dir_all(&dir).map_err(|e| Error::io(&e, "eliminar el trabajo"))?
        }
        _ => return Err(Error::Http(404, "No existe ese trabajo.".into())),
    }
    Ok(json!({ "ok": true }))
}

/// Da a los motores externos una ruta ligada al descriptor, incluso si se mueve el punto de montaje.
fn ruta_abierta(dir: &File) -> PathBuf {
    use std::os::fd::AsRawFd;
    PathBuf::from(format!(
        "/proc/{}/fd/{}",
        std::process::id(),
        dir.as_raw_fd()
    ))
}

fn abrir_carpeta(ruta: &Path) -> std::io::Result<File> {
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(ruta)
}

fn carpeta_del_trabajo(
    base: &Path,
    id: &str,
    permitidos: &[PathBuf],
) -> Result<(PathBuf, Option<File>), Error> {
    let local = base.join(id);
    let referencia = local.join("destino.json");
    let datos = match std::fs::read(&referencia) {
        Ok(datos) => datos,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((local, None)),
        Err(e) => return Err(Error::io(&e, "leer la ubicación del trabajo")),
    };
    let no_disponible = || {
        Error::Http(409, "No está disponible la carpeta original del trabajo. Vuelve a conectar la unidad de destino.".into())
    };
    let v: Value = serde_json::from_slice(&datos).map_err(|_| no_disponible())?;
    let padre = v["padre"].as_str().ok_or_else(no_disponible)?;
    let (_, padre) = abrir_destino(padre, permitidos, base).map_err(|_| no_disponible())?;
    let dir = abrir_carpeta(&ruta_abierta(&padre).join(format!("solh-recuperacion-{id}")))
        .map_err(|_| no_disponible())?;
    let m = dir.metadata().map_err(|_| no_disponible())?;
    if v["dev"].as_u64() != Some(m.dev())
        || v["ino"].as_u64() != Some(m.ino())
        || m.mode() & 0o077 != 0
    {
        return Err(no_disponible());
    }
    Ok((ruta_abierta(&dir), Some(dir)))
}

// ---------------------------------------------------------------- exportar

/// La carpeta de destino, abierta sin seguir enlaces. Debe estar dentro de `permitidos` (la carpeta personal o una unidad externa) y fuera de `base`.
pub fn abrir_destino(
    destino: &str,
    permitidos: &[PathBuf],
    base: &Path,
) -> Result<(PathBuf, File), Error> {
    if !destino.starts_with('/') || destino.len() > 4096 || destino.chars().any(char::is_control) {
        return Err(Error::Http(
            400,
            "Elige una carpeta de destino con su ruta completa.".into(),
        ));
    }
    let canonica = std::fs::canonicalize(destino)
        .map_err(|_| Error::Http(404, "No se encontró la carpeta de destino.".into()))?;
    let base = std::fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    if canonica.starts_with(&base) {
        return Err(Error::Http(
            400,
            "El destino no puede estar dentro de la carpeta de resultados.".into(),
        ));
    }
    if !permitidos
        .iter()
        .filter_map(|p| std::fs::canonicalize(p).ok())
        .any(|p| canonica.starts_with(p))
    {
        return Err(Error::Http(
            403,
            "Elige una carpeta dentro de tu carpeta personal o de una unidad externa.".into(),
        ));
    }
    let f = abrir_carpeta(&canonica)
        .map_err(|_| Error::Http(403, "No se pudo abrir la carpeta de destino.".into()))?;
    if ruta_abierta(&f).canonicalize().ok().as_ref() != Some(&canonica) {
        return Err(Error::Http(
            409,
            "La carpeta de destino cambió: vuelve a elegirla.".into(),
        ));
    }
    Ok((canonica, f))
}

/// Crea un archivo nuevo dentro de `dir` (relativo al descriptor): falla si existe, no sigue enlaces y no deja permisos de ejecución.
fn crear_nuevo(dir: &File, nombre: &str) -> std::io::Result<File> {
    use std::os::fd::{AsRawFd, FromRawFd};
    let c = std::ffi::CString::new(nombre)
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
    // SAFETY: `dir` es un descriptor abierto y `c` una cadena C válida; el descriptor devuelto es nuevo y solo lo toma el `File` de abajo.
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            c.as_ptr(),
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            0o600_u32,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `fd` es un descriptor recién abierto que nadie más posee.
    Ok(unsafe { File::from_raw_fd(fd) })
}

fn quitar(dir: &File, nombre: &str) {
    use std::os::fd::AsRawFd;
    if let Ok(c) = std::ffi::CString::new(nombre) {
        // SAFETY: `dir` es un descriptor abierto y `c` una cadena C válida.
        let _ = unsafe { libc::unlinkat(dir.as_raw_fd(), c.as_ptr(), 0) };
    }
}

/// Crea el archivo de destino de un candidato. Por firmas, `recuperado-<trabajo>-<n>.<tipo>` y, si ya existe, se omite. Con nombre original,
/// ese nombre y, si ya hay uno igual, «nombre (2).ext»… (hasta 99: dos carpetas del disco pueden tener un `informe.docx` cada una).
fn crear_para(
    destino: &File,
    e: &Entrada,
    id_trabajo: &str,
) -> Result<(String, File), &'static str> {
    if e.original.is_none() {
        let nombre = format!(
            "recuperado-{}-{:05}.{}",
            id_trabajo.get(..6).unwrap_or(id_trabajo),
            e.id,
            e.tipo
        );
        return match crear_nuevo(destino, &nombre) {
            Ok(f) => Ok((nombre, f)),
            Err(x) if x.kind() == std::io::ErrorKind::AlreadyExists => Err("ya existe"),
            Err(_) => Err("no se pudo crear"),
        };
    }
    for intento in 1..=99 {
        let nombre = metadatos::nombre_de_exportacion(&e.nombre, intento);
        match crear_nuevo(destino, &nombre) {
            Ok(f) => return Ok((nombre, f)),
            Err(x) if x.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("no se pudo crear"),
        }
    }
    Err("ya existe")
}

/// Copia los candidatos elegidos al destino. Nunca sobrescribe: uno que ya existe se omite. Devuelve cuántos copió y cuáles omitió, con el motivo.
pub fn exportar_a(
    trabajo: &Path,
    id_trabajo: &str,
    entradas: &[Entrada],
    ids: &[u32],
    destino: &File,
    destino_ruta: &Path,
) -> Result<Value, Error> {
    let elegidos: Vec<&Entrada> = ids
        .iter()
        .filter_map(|i| entradas.iter().find(|e| e.id == *i))
        .collect();
    let total: u64 = elegidos.iter().map(|e| e.tamano).sum();
    if espacio_libre(destino_ruta).is_some_and(|l| l < total.saturating_add(MARGEN_ESPACIO)) {
        return Err(Error::Http(
            409,
            "No hay espacio suficiente en el destino.".into(),
        ));
    }
    let mut copiados = 0u32;
    let mut omitidos: Vec<Value> = ids
        .iter()
        .filter(|i| !entradas.iter().any(|e| e.id == **i))
        .map(|i| json!({ "id": i, "motivo": "no existe" }))
        .collect();
    for e in elegidos {
        let origen = trabajo.join(&e.ruta);
        let abierto = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&origen);
        let Ok(mut origen) = abierto else {
            omitidos.push(json!({ "id": e.id, "motivo": "no se pudo leer" }));
            continue;
        };
        if !origen.metadata().is_ok_and(|m| m.is_file()) {
            omitidos.push(json!({ "id": e.id, "motivo": "no es un archivo común" }));
            continue;
        }
        let (nombre, salida) = match crear_para(destino, e, id_trabajo) {
            Ok(x) => x,
            Err(motivo) => {
                omitidos.push(json!({ "id": e.id, "motivo": motivo }));
                continue;
            }
        };
        let mut salida = salida;
        // se copia como mucho lo que se anotó: un archivo que creció después no llena el destino
        let r = std::io::copy(&mut (&mut origen).take(e.tamano), &mut salida)
            .and_then(|_| salida.sync_all());
        if r.is_err() {
            drop(salida);
            quitar(destino, &nombre);
            omitidos.push(json!({ "id": e.id, "motivo": "no se pudo copiar" }));
            continue;
        }
        copiados += 1;
    }
    Ok(
        json!({ "exportados": copiados, "omitidos": omitidos, "destino": destino_ruta.to_string_lossy() }),
    )
}

fn exportar(p: &Peticion, est: &Estado, base: &Path, permitidos: &[PathBuf]) -> Resultado {
    let v = cuerpo_json(p)?;
    let id = id_valido(v["id"].as_str())?;
    if bloquear(&est.recuperaciones)
        .iter()
        .any(|(i, r)| *i == id && r.activo())
    {
        return Err(Error::Http(
            409,
            "El análisis sigue en curso: espera a que termine.".into(),
        ));
    }
    let ids: Vec<u32> = v["ids"]
        .as_array()
        .ok_or(Error::Http(400, "Elige qué archivos exportar.".into()))?
        .iter()
        .map(|i| {
            i.as_u64()
                .and_then(|i| u32::try_from(i).ok())
                .ok_or(Error::Http(
                    400,
                    "Hay un archivo elegido que no es válido.".into(),
                ))
        })
        .collect::<Result<_, _>>()?;
    if ids.is_empty() || ids.len() > MAX_EXPORTAR {
        return Err(Error::Http(
            400,
            format!("Elige entre 1 y {MAX_EXPORTAR} archivos."),
        ));
    }
    let (trabajo, _abierto) = carpeta_del_trabajo(base, &id, permitidos)?;
    let entradas = leer_indice(&trabajo)?;
    let (ruta, destino) = abrir_destino(v["destino"].as_str().unwrap_or(""), permitidos, base)?;
    if trabajo
        .canonicalize()
        .is_ok_and(|dir| ruta.starts_with(dir))
    {
        return Err(Error::Http(
            400,
            "No exportes dentro de la carpeta del trabajo.".into(),
        ));
    }
    exportar_a(&trabajo, &id, &entradas, &ids, &destino, &ruta)
}

/// Dónde se puede exportar: la carpeta personal y las unidades montadas por el usuario (udisks2 las monta en `/run/media/<usuario>` o, según
/// la configuración, en `/media/<usuario>`, como en Debian).
fn destinos_permitidos() -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from("/run/media"), PathBuf::from("/media")];
    if let Some(casa) = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        v.push(casa);
    }
    v
}

fn capacidad(hay_motor: bool, hay_nombres: bool, simulado: bool) -> Value {
    let mut metodos = Vec::new();
    if hay_motor {
        metodos.push("firmas");
    }
    if hay_nombres {
        metodos.push("nombres");
    }
    let (hay_motor, motivo) = match (hay_motor, hay_nombres) {
        (true, _) | (_, true) => (true, Value::Null),
        _ => (
            false,
            json!("Falta PhotoRec (paquete testdisk) en el sistema."),
        ),
    };
    let origenes = if hay_motor {
        json!(["imagen", "dispositivo"])
    } else {
        json!(["imagen"])
    };
    json!({
        "disponible": hay_motor, "motivo": motivo, "carpeta_personal": std::env::var("HOME").ok(), "metodos": metodos,
        "tipos": TIPOS, "origenes": origenes, "simulado": simulado,
        "limites": { "pagina": PAGINA, "pagina_maxima": PAGINA_MAX, "exportar_maximo": MAX_EXPORTAR, "candidatos_maximo": MAX_INDICE },
    })
}

// ---------------------------------------------------------------- entrada

/// Las rutas de `/api/discos/recuperacion/*`; `None` si la ruta no es de este módulo.
pub(super) fn rutas(
    p: &Peticion,
    sis: &Sistema,
    u: &dyn Udisks,
    est: &Estado,
) -> Option<Respuesta> {
    let r = p.ruta.strip_prefix(URL)?;
    let esperado = match r {
        "capacidad" | "dispositivos" | "trabajo" | "resultados" => "GET",
        "plan" | "trabajos" | "cancelar" | "exportar" | "eliminar" => "POST",
        _ => return Some(Respuesta::error(404, "No existe.")),
    };
    if p.metodo != esperado {
        return Some(Respuesta::error(405, "Método no permitido"));
    }
    let herramientas = u.herramientas();
    let hay_motor = herramientas["photorec"] == true;
    Some(respuesta_valor(match r {
        "capacidad" => Ok(capacidad(
            hay_motor,
            herramientas["sleuthkit"] == true,
            sis.simulado(),
        )),
        "dispositivos" => base_recuperacion().and_then(|b| origen::dispositivos(sis, est, &b)),
        "plan" => base_recuperacion().and_then(|b| crear_plan(p, sis, est, &b)),
        "trabajos" => base_recuperacion().and_then(|b| iniciar(p, sis, u, hay_motor, est, &b)),
        "trabajo" => base_recuperacion().and_then(|b| estado_de(p, est, &b)),
        "cancelar" => cancelar(p, est),
        "resultados" => base_recuperacion().and_then(|b| resultados(p, est, &b)),
        "eliminar" => base_recuperacion().and_then(|b| eliminar(p, est, &b)),
        _ => base_recuperacion().and_then(|b| exportar(p, est, &b, &destinos_permitidos())),
    }))
}

mod metadatos;
mod origen;

