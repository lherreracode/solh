//! Archivos locales: qué se puede subir o bajar (solo dentro de la carpeta personal, sin enlaces) y el recorrido de una carpeta al subirla o al bajarla.
use super::*;
use std::collections::HashMap;
use std::path::Path;

/// Límites de `subir_carpeta` y `bajar_carpeta`: niveles de subcarpetas y elementos en total (archivos y carpetas).
pub(super) const MAX_PROFUNDIDAD: usize = 32;
pub(super) const MAX_ELEMENTOS: usize = 20_000;

pub(super) fn carpeta_local(datos: &Value) -> R<PathBuf> {
    let casa =
        fs::canonicalize(crate::entorno::casa().ok_or("No se encontró tu carpeta personal.")?)?;
    let dir = fs::canonicalize(campo(datos, "local", "")?)
        .map_err(|_| Fallo::Msg("Elige una carpeta dentro de tu carpeta personal.".into()))?;
    if !dir.starts_with(&casa) || !dir.is_dir() {
        return msg("Elige una carpeta dentro de tu carpeta personal.");
    }
    Ok(dir)
}

/// `reemplazar` de una subida: ausente es `false`; si viene, tiene que ser un booleano.
pub(super) fn reemplaza(datos: &Value) -> R<bool> {
    match datos.get("reemplazar") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(Fallo::Msg("Valor no válido para reemplazar.".into())),
    }
}

pub(super) fn archivo_para_subir(datos: &Value) -> R<File> {
    abrir_para_subir(datos, false)
}

pub(super) fn carpeta_para_subir(datos: &Value) -> R<File> {
    abrir_para_subir(datos, true)
}

/// Abre `local/nombre` (archivo normal o carpeta) por debajo de la carpeta personal y sin pasar por ningún enlace.
pub(super) fn abrir_para_subir(datos: &Value, carpeta: bool) -> R<File> {
    let no_valido = || {
        Fallo::Msg(
            if carpeta {
                "Solo se pueden subir carpetas de la carpeta personal, sin enlaces."
            } else {
                "Solo se pueden subir archivos normales de la carpeta personal, sin enlaces."
            }
            .into(),
        )
    };
    let casa = crate::entorno::casa().ok_or_else(no_valido)?;
    let dir = PathBuf::from(campo(datos, "local", "")?);
    let ruta = dir
        .strip_prefix(&casa)
        .map_err(|_| no_valido())?
        .join(nombre(datos, "nombre")?);
    let ruta = CString::new(ruta.as_os_str().as_bytes()).map_err(|_| no_valido())?;
    let casa = File::open(casa)?;
    // Resuelve y abre en una sola llamada, siempre por debajo del descriptor de la carpeta personal.
    // SAFETY: Estructura de enteros: todo en cero es un valor válido.
    let mut opciones: libc::open_how = unsafe { std::mem::zeroed() };
    opciones.flags = (libc::O_RDONLY
        | libc::O_CLOEXEC
        | libc::O_NONBLOCK
        | if carpeta { libc::O_DIRECTORY } else { 0 }) as u64;
    opciones.resolve = libc::RESOLVE_BENEATH | libc::RESOLVE_NO_SYMLINKS;
    // SAFETY: openat2 recibe el descriptor de `casa`, la ruta C de `ruta` y `opciones` con su tamaño real, todos vivos durante la llamada.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_openat2,
            casa.as_raw_fd(),
            ruta.as_ptr(),
            &opciones,
            std::mem::size_of_val(&opciones),
        )
    };
    if fd < 0 {
        return Err(no_valido());
    }
    // SAFETY: `fd` es un descriptor válido (>= 0) que openat2 acaba de devolver y que nadie más posee.
    let archivo = unsafe { File::from_raw_fd(fd as libc::c_int) };
    let tipo = archivo.metadata()?.file_type();
    if (carpeta && !tipo.is_dir()) || (!carpeta && !tipo.is_file()) {
        return Err(no_valido());
    }
    Ok(archivo)
}

/// Lo que pasó al subir una carpeta: cuántos archivos y carpetas llegaron, qué se salteó (enlaces, dispositivos, nombres
/// que no se pueden enviar) y qué falló en el servidor. Las rutas son relativas a la carpeta subida.
#[derive(Default, Debug)]
pub struct Informe {
    /// Qué hacer con lo que ya existe en el servidor (se elige antes de empezar).
    pub combinar: Combinar,
    pub archivos: usize,
    pub carpetas: usize,
    /// Archivos que ya existían y no se reemplazaron ([`Combinar::Omitir`]).
    pub repetidos: usize,
    pub omitidos: Vec<String>,
    pub errores: Vec<String>,
    elementos: usize,
}

impl Informe {
    /// Informe vacío que combina con lo que ya hay en el servidor según `combinar`.
    pub fn combinando(combinar: Combinar) -> Self {
        Self {
            combinar,
            ..Default::default()
        }
    }
}

/// Subir una carpeta que ya existe en el servidor: `No` (no se empieza), combinar reemplazando los archivos repetidos, o combinar
/// subiendo solo lo nuevo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Combinar {
    #[default]
    No,
    Reemplazar,
    Omitir,
}

impl Combinar {
    /// `combinar` del pedido: ausente es `No`.
    pub fn de(datos: &Value) -> R<Combinar> {
        match datos.get("combinar") {
            None | Some(Value::Null) => Ok(Combinar::No),
            Some(Value::String(s)) if s == "reemplazar" => Ok(Combinar::Reemplazar),
            Some(Value::String(s)) if s == "omitir" => Ok(Combinar::Omitir),
            Some(_) => Err(Fallo::Msg(
                "Valor no válido para combinar (reemplazar u omitir).".into(),
            )),
        }
    }
}

/// Entradas de una carpeta ya abierta, leídas a través de su descriptor (así no se vuelve a resolver la ruta), ordenadas.
pub(super) fn entradas(dir: &File) -> R<Vec<std::ffi::OsString>> {
    let mut v: Vec<_> = fs::read_dir(format!("/proc/self/fd/{}", dir.as_raw_fd()))?
        .filter_map(|e| e.ok().map(|e| e.file_name()))
        .collect();
    v.sort();
    Ok(v)
}

/// Abre `nombre` dentro de `dir` sin seguir enlaces (`O_NOFOLLOW`; un enlace da ELOOP). `O_NONBLOCK` evita quedar esperando en una FIFO.
pub(super) fn abrir_en(dir: &File, nombre: &std::ffi::OsStr) -> std::io::Result<File> {
    let c = CString::new(nombre.as_bytes())
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
    // SAFETY: `dir` es un descriptor abierto y `c` una cadena C válida durante la llamada.
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            c.as_ptr(),
            libc::O_RDONLY | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `fd` es un descriptor válido (>= 0) que openat acaba de devolver y que nadie más posee.
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub(super) fn texto_fallo(f: Fallo) -> String {
    match f {
        Fallo::Msg(m) => m,
        Fallo::Huella(_) => "la identidad del servidor cambió".into(),
    }
}

/// Bytes de los archivos normales de una carpeta (sin seguir enlaces), con los mismos límites que la subida.
pub(super) fn tamano_arbol(dir: &File, profundidad: usize, elementos: &mut usize) -> u64 {
    if profundidad > MAX_PROFUNDIDAD {
        return 0;
    }
    let Ok(nombres) = entradas(dir) else { return 0 };
    let mut total = 0;
    for nombre in nombres {
        *elementos += 1;
        if *elementos > MAX_ELEMENTOS {
            break;
        }
        let Ok(hijo) = abrir_en(dir, &nombre) else {
            continue;
        };
        let Ok(m) = hijo.metadata() else { continue };
        if m.is_dir() {
            total += tamano_arbol(&hijo, profundidad + 1, elementos);
        } else if m.is_file() {
            total += m.len();
        }
    }
    total
}

/// Crea `destino` en el servidor y sube el contenido de `dir` debajo. Un archivo o subcarpeta que falla se anota y se sigue con
/// el resto; pasarse de los límites corta toda la subida.
pub fn subir_arbol(
    remoto: &mut dyn Remoto,
    dir: &File,
    destino: &str,
    relativa: &str,
    profundidad: usize,
    existe: bool,
    informe: &mut Informe,
) -> R<()> {
    if profundidad > MAX_PROFUNDIDAD {
        return msg("La carpeta tiene demasiados niveles de subcarpetas.");
    }
    // Lo que ya hay en esa carpeta del servidor (nombre → es carpeta), para combinar; una carpeta nueva se crea vacía.
    let previos: HashMap<String, bool> = if existe {
        remoto
            .listar(destino)?
            .1
            .into_iter()
            .map(|f| (f.nombre, f.carpeta))
            .collect()
    } else {
        remoto.operar("crear", destino, "", true)?;
        informe.carpetas += 1;
        HashMap::new()
    };
    for nombre in entradas(dir)? {
        comprobar_cancelacion()?;
        informe.elementos += 1;
        if informe.elementos > MAX_ELEMENTOS {
            return Err(Fallo::Msg(format!(
                "La carpeta tiene más de {MAX_ELEMENTOS} elementos: comprimila y subí el archivo."
            )));
        }
        let mostrado = nombre.to_string_lossy().into_owned();
        let rel = if relativa.is_empty() {
            mostrado.clone()
        } else {
            format!("{relativa}/{mostrado}")
        };
        let Some(n) = nombre.to_str().filter(|n| !n.contains(['\r', '\n', '\0'])) else {
            informe.omitidos.push(format!("{rel} (nombre no admitido)"));
            continue;
        };
        let hijo = match abrir_en(dir, &nombre) {
            Ok(f) => f,
            Err(e) if e.raw_os_error() == Some(libc::ELOOP) => {
                informe.omitidos.push(format!("{rel} (enlace)"));
                continue;
            }
            Err(e) => {
                informe.errores.push(format!("{rel}: {e}"));
                continue;
            }
        };
        let tipo = match hijo.metadata() {
            Ok(m) => m.file_type(),
            Err(e) => {
                informe.errores.push(format!("{rel}: {e}"));
                continue;
            }
        };
        let objetivo = unir(destino, n);
        let previo = previos.get(n).copied();
        if tipo.is_dir() {
            if previo == Some(false) {
                informe.errores.push(format!(
                    "{rel}/: ya hay un archivo con ese nombre en el servidor"
                ));
                continue;
            }
            let existe = previo == Some(true);
            match subir_arbol(
                remoto,
                &hijo,
                &objetivo,
                &rel,
                profundidad + 1,
                existe,
                informe,
            ) {
                Ok(()) => {}
                // los límites cortan todo; un fallo de esa subcarpeta solo la saltea
                Err(Fallo::Msg(m)) if m.starts_with("La carpeta tiene") => {
                    return Err(Fallo::Msg(m))
                }
                Err(f) if comprobar_cancelacion().is_err() => return Err(f),
                Err(f) => informe.errores.push(format!("{rel}/: {}", texto_fallo(f))),
            }
        } else if tipo.is_file() {
            let mut hijo = hijo;
            let subida = match (previo, informe.combinar) {
                (Some(true), _) => {
                    informe.errores.push(format!(
                        "{rel}: ya hay una carpeta con ese nombre en el servidor"
                    ));
                    continue;
                }
                (Some(false), Combinar::Reemplazar) => {
                    remoto.reemplazar(&objetivo, &mut Contado(&mut hijo))
                }
                (Some(false), _) => {
                    informe.repetidos += 1;
                    continue;
                }
                (None, _) => remoto.subir(&objetivo, &mut Contado(&mut hijo)),
            };
            // A file that arrived counts even if the upload was cancelled right after it.
            match subida {
                Ok(()) => informe.archivos += 1,
                Err(f) => {
                    comprobar_cancelacion()?;
                    informe.errores.push(format!("{rel}: {}", texto_fallo(f)));
                }
            }
            comprobar_cancelacion()?;
            avisar(false);
        } else {
            informe
                .omitidos
                .push(format!("{rel} (no es un archivo normal)"));
        }
    }
    Ok(())
}

/// Baja `origen` al archivo `local` sin pisar nada: se escribe aparte en la misma carpeta y se enlaza al nombre final, que falla si ya existe.
pub fn bajar_archivo(remoto: &mut dyn Remoto, origen: &str, local: &Path) -> R<()> {
    if fs::symlink_metadata(local).is_ok() {
        return msg("Ya existe un archivo con ese nombre en la carpeta local.");
    }
    let temporal = local.with_file_name(format!(".solh-transferencia-{}", std::process::id()));
    let mut t = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporal)?;
    let recibido = remoto.bajar(origen, &mut Recibido(&mut t));
    let r = recibido.and_then(|()| {
        t.flush()?;
        fs::hard_link(&temporal, local)?;
        Ok(())
    });
    let _ = fs::remove_file(&temporal);
    r
}

/// Qué hacer cuando lo que se baja ya existe en la carpeta local. Las mismas respuestas que al copiar entre carpetas locales.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Colision {
    /// No se pisa nada: si ya existe, falla.
    Fallar,
    /// Se guarda con un nombre libre («nombre (2)»).
    Conservar,
    /// Los archivos se pisan y las carpetas se combinan.
    Reemplazar,
}

impl Colision {
    pub fn de(datos: &Value) -> R<Self> {
        match datos.get("colision").and_then(Value::as_str) {
            None => Ok(Self::Fallar),
            Some("conservar") => Ok(Self::Conservar),
            Some("reemplazar") => Ok(Self::Reemplazar),
            Some(_) => msg("Qué hacer con los nombres repetidos no es válido."),
        }
    }
}

/// Baja a `local` con `bajar` según `colision`. Si no es `Fallar`, se baja a una carpeta temporal al lado y se publica como el copiado local
/// (`publicar` y `combinar`), así un error a mitad de camino no deja a medias lo que ya estaba.
pub fn bajar_con_colision(
    local: &Path,
    colision: Colision,
    bajar: impl FnOnce(&Path) -> R<()>,
) -> R<()> {
    if colision == Colision::Fallar {
        return bajar(local);
    }
    let fallo = |e: crate::error::Error| Fallo::Msg(e.mensaje().to_string());
    let carpeta = local.parent().ok_or("La carpeta local no es válida.")?;
    let tmp = crate::archivos_ops::Temporal::nuevo(carpeta).map_err(fallo)?;
    let copia = tmp.0.join("copia");
    bajar(&copia)?;
    match colision {
        Colision::Reemplazar => crate::archivos_ops::combinar(
            &copia,
            local,
            &crate::archivos_ops::Trabajo::default(),
            0,
        ),
        _ => crate::archivos_ops::publicar(&copia, local, true),
    }
    .map_err(fallo)
}

/// Crea la carpeta `local` (que no puede existir) y baja dentro el contenido de `origen`. Los nombres los pone el servidor: solo se usan los que son un único
/// componente, y todo se escribe en carpetas recién creadas. Lo que falla se anota y se sigue; pasarse de los límites corta toda la descarga.
pub fn bajar_arbol(
    remoto: &mut dyn Remoto,
    origen: &str,
    local: &Path,
    relativa: &str,
    profundidad: usize,
    informe: &mut Informe,
) -> R<()> {
    if profundidad > MAX_PROFUNDIDAD {
        return msg("La carpeta tiene demasiados niveles de subcarpetas.");
    }
    let (dir, filas) = remoto.listar(origen)?;
    let (filas, truncada) = super::ayudante::preparar_filas(filas);
    fs::create_dir(local).map_err(|e| {
        Fallo::Msg(if e.kind() == std::io::ErrorKind::AlreadyExists {
            "Ya existe en la carpeta local.".into()
        } else {
            e.to_string()
        })
    })?;
    informe.carpetas += 1;
    if truncada {
        informe.errores.push(format!(
            "{}: la carpeta tiene demasiados elementos y no se bajó entera",
            if relativa.is_empty() { "." } else { relativa }
        ));
    }
    for fila in filas {
        informe.elementos += 1;
        if informe.elementos > MAX_ELEMENTOS {
            return Err(Fallo::Msg(format!(
                "La carpeta tiene más de {MAX_ELEMENTOS} elementos: descárgala por partes."
            )));
        }
        let rel = if relativa.is_empty() {
            fila.nombre.clone()
        } else {
            format!("{relativa}/{}", fila.nombre)
        };
        let hijo = unir(&dir, &fila.nombre);
        let destino = local.join(&fila.nombre);
        if fila.carpeta {
            match bajar_arbol(remoto, &hijo, &destino, &rel, profundidad + 1, informe) {
                Ok(()) => {}
                Err(Fallo::Msg(m)) if m.starts_with("La carpeta tiene") => {
                    return Err(Fallo::Msg(m))
                }
                Err(f) => informe.errores.push(format!("{rel}/: {}", texto_fallo(f))),
            }
        } else {
            match bajar_archivo(remoto, &hijo, &destino) {
                Ok(()) => informe.archivos += 1,
                Err(f) => informe.errores.push(format!("{rel}: {}", texto_fallo(f))),
            }
            avisar(false);
        }
    }
    Ok(())
}
