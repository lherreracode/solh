//! `solh usb listar` y `solh usb grabar IMAGEN DISPOSITIVO`: prepara un pendrive o SSD externo con la imagen USB de SOLH (PLAN-USB.md, etapa 2).
//! Solo Linux. Escribe un disco entero, así que cada paso desconfía: muestra qué medio es, rechaza el disco del sistema, discos con algo
//! montado o en uso y discos que no estén en el bus USB, pide escribir el nombre del dispositivo, y vuelve a comprobar que es el mismo
//! medio justo antes de la primera escritura (con el dispositivo ya abierto en exclusiva).
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type R<T> = Result<T, String>;
const BLOQUE: usize = 4 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;
/// `O_EXCL` sobre un dispositivo de bloques falla si está montado o lo usa otro (en Linux).
const O_EXCL: i32 = 0o200;

/// Lo que identifica a un medio concreto. Dos medios del mismo tamaño se distinguen por número de serie, puerto y contenido inicial.
#[derive(Debug, Clone, PartialEq)]
pub struct Disco {
    pub nombre: String,
    pub rdev: String,
    pub bytes: u64,
    pub fabricante: String,
    pub modelo: String,
    pub serie: String,
    pub ruta_sysfs: PathBuf,
    pub usb: bool,
    /// SHA-256 del primer y el último MiB: cambia si se reemplazó el medio (aunque tenga la misma capacidad y el mismo puerto).
    pub huella: String,
}

impl Disco {
    pub fn descripcion(&self) -> String {
        let gb = self.bytes as f64 / 1e9;
        format!(
            "/dev/{}  {} {}  {:.1} GB  serie: {}  puerto: {}",
            self.nombre,
            self.fabricante,
            self.modelo,
            gb,
            if self.serie.is_empty() {
                "(sin número de serie)"
            } else {
                &self.serie
            },
            self.ruta_sysfs.display()
        )
    }
}

fn leer(p: &Path) -> String {
    fs::read_to_string(p)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub(crate) fn es_bus_usb(ruta: &Path) -> bool {
    ruta.components().any(|c| {
        c.as_os_str().to_str().is_some_and(|n| {
            n.len() > 3 && n.starts_with("usb") && n[3..].bytes().all(|b| b.is_ascii_digit())
        })
    })
}

/// Huella del contenido inicial y final de un dispositivo o archivo (solo lectura).
fn huella_de(ruta: &Path, bytes: u64) -> R<String> {
    let mut f = File::open(ruta).map_err(|e| format!("No se pudo leer {}: {e}", ruta.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; MIB as usize];
    for desde in [0, bytes.saturating_sub(MIB)] {
        f.seek(SeekFrom::Start(desde)).map_err(|e| e.to_string())?;
        let n = f
            .read(&mut buf)
            .map_err(|e| format!("No se pudo leer {}: {e}", ruta.display()))?;
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Lee la identidad del disco entero `nombre` (como `sdb`) desde `sysfs` (normalmente `/sys`) y `dev` (normalmente `/dev`).
pub fn leer_disco(sysfs: &Path, dev: &Path, nombre: &str) -> R<Disco> {
    if nombre.is_empty() || nombre.contains('/') || nombre.starts_with('.') {
        return Err("Nombre de dispositivo no válido.".into());
    }
    let en_bloque = sysfs.join("block").join(nombre);
    if !en_bloque.exists() {
        return Err(format!("/dev/{nombre} no es un disco entero (¿es una partición?). Indica el disco, por ejemplo /dev/sdb."));
    }
    let ruta =
        fs::canonicalize(&en_bloque).map_err(|e| format!("No se pudo comprobar {nombre}: {e}"))?;
    let sectores: u64 = leer(&en_bloque.join("size"))
        .parse()
        .map_err(|_| "No se pudo leer la capacidad del medio.".to_string())?;
    let bytes = sectores * 512;
    // El número de serie vive en el dispositivo USB, unos niveles por encima del disco SCSI.
    let serie = ruta
        .ancestors()
        .map(|a| leer(&a.join("serial")))
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let fabricante = leer(&ruta.join("device/vendor"));
    let modelo = leer(&ruta.join("device/model"));
    let huella = huella_de(&dev.join(nombre), bytes)?;
    Ok(Disco {
        nombre: nombre.into(),
        rdev: leer(&en_bloque.join("dev")),
        bytes,
        fabricante,
        modelo,
        serie,
        usb: es_bus_usb(&ruta),
        ruta_sysfs: ruta,
        huella,
    })
}

/// Discos enteros que respaldan `nombre` (una partición, o un dispositivo `dm`/LUKS/LVM apilado sobre otros).
fn discos_base(sysfs: &Path, nombre: &str, vistos: &mut BTreeSet<String>) -> R<()> {
    if !vistos.insert(format!("visto:{nombre}")) {
        return Ok(());
    }
    let clase = sysfs.join("class/block").join(nombre);
    let real = fs::canonicalize(&clase)
        .map_err(|_| format!("No se pudo comprobar el dispositivo {nombre}."))?;
    if real.join("partition").exists() {
        let padre = real
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .ok_or("Estructura de sysfs inesperada.")?;
        vistos.insert(padre.to_string());
    } else {
        vistos.insert(nombre.to_string());
    }
    if let Ok(esclavos) = fs::read_dir(real.join("slaves")) {
        for e in esclavos.flatten() {
            discos_base(sysfs, &e.file_name().to_string_lossy(), vistos)?;
        }
    }
    Ok(())
}

/// Discos enteros que están en uso: respaldan algo montado, el área de intercambio o el archivo de la imagen. Si algo no se puede
/// resolver, devuelve error (mejor no escribir que escribir a ciegas).
pub fn discos_en_uso(
    sysfs: &Path,
    dev: &Path,
    montajes: &str,
    swaps: &str,
    archivos: &[&Path],
) -> R<BTreeSet<String>> {
    let mut fuentes: Vec<String> = Vec::new();
    for l in montajes.lines() {
        if let Some(f) = l
            .split_whitespace()
            .next()
            .filter(|f| Path::new(f).starts_with(dev))
        {
            fuentes.push(f.to_string());
        }
    }
    for l in swaps.lines().skip(1) {
        if let Some(f) = l
            .split_whitespace()
            .next()
            .filter(|f| Path::new(f).starts_with(dev))
        {
            fuentes.push(f.to_string());
        }
    }
    let mut vistos = BTreeSet::new();
    for f in &fuentes {
        let real = fs::canonicalize(f).map_err(|_| {
            format!("No se pudo resolver {f}: no se puede asegurar qué disco usa el sistema.")
        })?;
        discos_base(
            sysfs,
            &real.file_name().unwrap_or_default().to_string_lossy(),
            &mut vistos,
        )?;
    }
    for a in archivos {
        // El disco que contiene el archivo de la imagen: se busca el montaje más específico que lo contiene.
        let a = fs::canonicalize(a).map_err(|e| format!("{}: {e}", a.display()))?;
        let mut mejor: Option<(usize, &str)> = None;
        for l in montajes.lines() {
            let mut c = l.split_whitespace();
            let (Some(fuente), Some(punto)) = (c.next(), c.next()) else {
                continue;
            };
            let punto = punto.replace("\\040", " ");
            if a.starts_with(&punto)
                && Path::new(fuente).starts_with(dev)
                && mejor.is_none_or(|(n, _)| punto.len() >= n)
            {
                mejor = Some((punto.len(), fuente));
            }
        }
        if let Some((_, fuente)) = mejor {
            let real =
                fs::canonicalize(fuente).map_err(|_| format!("No se pudo resolver {fuente}."))?;
            discos_base(
                sysfs,
                &real.file_name().unwrap_or_default().to_string_lossy(),
                &mut vistos,
            )?;
        }
    }
    Ok(vistos
        .into_iter()
        .filter(|v| !v.starts_with("visto:"))
        .collect())
}

/// Reglas de seguridad antes de ofrecer o escribir un medio. Devuelve el motivo del rechazo.
pub fn validar(d: &Disco, en_uso: &BTreeSet<String>, bytes_imagen: u64, sysfs: &Path) -> R<()> {
    if d.bytes == 0 {
        return Err("El medio no tiene capacidad (¿sin medio en el lector?).".into());
    }
    if en_uso.contains(&d.nombre) {
        return Err("Contiene el sistema desde el que corre este equipo, tiene algo montado o en uso, o contiene la imagen. No se toca.".into());
    }
    if !d.usb {
        return Err("No está en el bus USB: por seguridad solo se preparan medios USB (pendrive o SSD externo).".into());
    }
    if d.bytes < bytes_imagen {
        return Err(format!(
            "Es demasiado chico: la imagen ocupa {} MiB y el medio {} MiB.",
            bytes_imagen / MIB,
            d.bytes / MIB
        ));
    }
    // Ningún dispositivo apilado (cifrado, LVM, RAID) sobre el disco o sus particiones.
    let base = sysfs.join("block").join(&d.nombre);
    let mut rutas = vec![base.join("holders")];
    if let Ok(hijos) = fs::read_dir(&base) {
        rutas.extend(
            hijos
                .flatten()
                .filter(|e| e.path().join("partition").exists())
                .map(|e| e.path().join("holders")),
        );
    }
    if rutas
        .iter()
        .any(|r| fs::read_dir(r).is_ok_and(|mut x| x.next().is_some()))
    {
        return Err(
            "Tiene dispositivos apilados encima (cifrado, LVM o RAID activos). No se toca.".into(),
        );
    }
    Ok(())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Suma SHA-256 esperada del archivo de imagen: la del `.sha256` que dejó el constructor.
fn suma_esperada(imagen: &Path) -> R<String> {
    let mut n = imagen.as_os_str().to_owned();
    n.push(".sha256");
    let t = fs::read_to_string(&n).map_err(|_| {
        format!(
            "Falta {}: sin la suma no se puede verificar la imagen.",
            Path::new(&n).display()
        )
    })?;
    let s = t.split_whitespace().next().unwrap_or("").to_lowercase();
    if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(s)
    } else {
        Err("El archivo .sha256 no es válido.".into())
    }
}

fn suma_de(ruta: &Path) -> R<(String, u64)> {
    let mut f = File::open(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; BLOQUE];
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        total += n as u64;
    }
    Ok((hex(&h.finalize()), total))
}

/// Copia la imagen a `destino`, la sincroniza y la vuelve a leer para comparar. `revalidar` corre con el destino ya abierto y antes
/// de la primera escritura. Nada se escribe si la suma de la imagen no coincide o si `revalidar` falla.
pub fn escribir_y_verificar(
    imagen: &Path,
    destino: &Path,
    abrir: &dyn Fn() -> R<File>,
    revalidar: &dyn Fn() -> R<()>,
    progreso: &mut dyn FnMut(&'static str, u64, u64),
) -> R<()> {
    let esperada = suma_esperada(imagen)?;
    let (suma, total) = suma_de(imagen)?;
    if suma != esperada {
        return Err("La suma de la imagen no coincide con la del constructor: está dañada o fue modificada. No se escribió nada.".into());
    }
    let mut origen = File::open(imagen).map_err(|e| e.to_string())?;
    let mut salida = abrir()?;
    revalidar()?;
    let mut buf = vec![0u8; BLOQUE];
    let mut escrito = 0u64;
    loop {
        let n = origen.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        salida
            .write_all(&buf[..n])
            .map_err(|e| format!("Falló la escritura en {}: {e}", destino.display()))?;
        escrito += n as u64;
        progreso("Escribiendo", escrito, total);
    }
    // Aquí el núcleo vacía lo que tenía en memoria hacia el medio: en un pendrive lento tarda minutos y no hay avance que mostrar.
    progreso("Sincronizando", 0, 1);
    salida
        .sync_all()
        .map_err(|e| format!("No se pudo sincronizar: {e}"))?;
    drop(salida);
    // Releer lo escrito (después de vaciar la caché del núcleo, si es un dispositivo) y comparar con la imagen.
    let _ = Command::new("blockdev")
        .arg("--flushbufs")
        .arg(destino)
        .stderr(Stdio::null())
        .status();
    let mut leido = File::open(destino).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut resto = total;
    while resto > 0 {
        let n = leido
            .read(&mut buf[..resto.min(BLOQUE as u64) as usize])
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("El medio devolvió menos datos de los escritos.".into());
        }
        h.update(&buf[..n]);
        resto -= n as u64;
        progreso("Verificando", total - resto, total);
    }
    if hex(&h.finalize()) != esperada {
        return Err(
            "Lo leído del medio no coincide con la imagen: el medio falla. Prueba con otro.".into(),
        );
    }
    Ok(())
}

/// Copia `bytes` de `origen` (un medio ya abierto, solo lectura) al archivo nuevo `salida`, sin escribir los bloques de ceros (el archivo
/// queda disperso), y comprueba lo copiado volviendo a leerlo. Devuelve la suma SHA-256 del disco completo. No pisa un archivo existente
/// y borra el archivo parcial si algo falla.
pub fn respaldar_a_archivo(
    mut origen: File,
    bytes: u64,
    salida: &Path,
    progreso: &mut dyn FnMut(&'static str, u64, u64),
) -> R<String> {
    let mut destino = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(salida)
        .map_err(|e| format!("No se pudo crear {} (¿ya existe?): {e}", salida.display()))?;
    let r = (|| -> R<String> {
        let mut buf = vec![0u8; BLOQUE];
        let mut h = Sha256::new();
        let mut hecho = 0u64;
        while hecho < bytes {
            let n = (bytes - hecho).min(BLOQUE as u64) as usize;
            origen.read_exact(&mut buf[..n]).map_err(|e| {
                format!("Falló la lectura del medio a los {} MiB: {e}", hecho / MIB)
            })?;
            h.update(&buf[..n]);
            if buf[..n].iter().any(|b| *b != 0) {
                destino
                    .seek(SeekFrom::Start(hecho))
                    .map_err(|e| e.to_string())?;
                destino
                    .write_all(&buf[..n])
                    .map_err(|e| format!("Falló la escritura en {}: {e}", salida.display()))?;
            }
            hecho += n as u64;
            progreso("Copiando", hecho, bytes);
        }
        destino.set_len(bytes).map_err(|e| e.to_string())?;
        progreso("Sincronizando", 0, 1);
        destino
            .sync_all()
            .map_err(|e| format!("No se pudo sincronizar: {e}"))?;
        let suma = hex(&h.finalize());
        let mut leido = File::open(salida).map_err(|e| e.to_string())?;
        let mut v = Sha256::new();
        let mut resto = bytes;
        while resto > 0 {
            let n = leido
                .read(&mut buf[..resto.min(BLOQUE as u64) as usize])
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("El archivo de respaldo quedó incompleto.".into());
            }
            v.update(&buf[..n]);
            resto -= n as u64;
            progreso("Verificando", bytes - resto, bytes);
        }
        if hex(&v.finalize()) != suma {
            return Err(
                "Lo leído del respaldo no coincide con el medio: no se puede confiar en él.".into(),
            );
        }
        Ok(suma)
    })();
    if r.is_err() {
        drop(destino);
        let _ = fs::remove_file(salida);
    }
    r
}

fn ejecutar(prog: &str, args: &[&str], entrada: Option<&str>) -> R<String> {
    let mut c = Command::new(prog);
    c.args(args)
        .stdin(if entrada.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for d in ["/usr/sbin", "/sbin"] {
        // Las herramientas de disco suelen estar fuera del PATH de un usuario normal.
        if let Some(p) = std::env::var_os("PATH") {
            let mut v: Vec<_> = std::env::split_paths(&p).collect();
            v.push(d.into());
            c.env("PATH", std::env::join_paths(v).unwrap_or(p));
        }
    }
    let mut hijo = c
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar {prog}: {e}"))?;
    if let (Some(t), Some(mut s)) = (entrada, hijo.stdin.take()) {
        let _ = s.write_all(t.as_bytes());
    }
    let o = hijo.wait_with_output().map_err(|e| e.to_string())?;
    if !o.status.success() {
        return Err(format!(
            "{prog} falló: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).to_string())
}

/// Ruta de la partición `n` de un disco (`sdb` → `sdb2`, `nvme0n1` → `nvme0n1p2`).
pub fn particion(dev: &Path, n: u32) -> PathBuf {
    let s = dev.to_string_lossy();
    PathBuf::from(if s.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{s}p{n}")
    } else {
        format!("{s}{n}")
    })
}

/// Particiones de `dev` que figuran montadas: `(fuente, punto de montaje)`. `sda` coincide con `sda1` pero no con `sdab1`; `nvme0n1` con `nvme0n1p2`.
pub fn particiones_montadas(montajes: &str, dev: &Path) -> Vec<(String, String)> {
    let base = dev.to_string_lossy();
    montajes
        .lines()
        .filter_map(|l| {
            let mut c = l.split_whitespace();
            let (fuente, punto) = (c.next()?, c.next()?);
            let resto = fuente.strip_prefix(&*base)?;
            let num = resto.strip_prefix('p').unwrap_or(resto);
            (!num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()))
                .then(|| (fuente.to_string(), punto.replace("\\040", " ")))
        })
        .collect()
}

/// El escritorio monta solo las particiones nuevas apenas aparecen, y con una montada el núcleo no deja releer la tabla ni cambiar el
/// tamaño: se desmontan las del medio que se está preparando.
fn desmontar_particiones(dev: &Path) -> R<()> {
    let montajes = fs::read_to_string("/proc/mounts")
        .map_err(|e| format!("No se pudo leer /proc/mounts: {e}"))?;
    for (fuente, punto) in particiones_montadas(&montajes, dev) {
        eprintln!("Desmontando {fuente} (estaba en {punto})…");
        ejecutar("umount", &[&fuente], None).map_err(|e| {
            format!("No se pudo desmontar {fuente}: {e}. Cierra lo que lo use y reintenta.")
        })?;
    }
    Ok(())
}

fn releer_tabla(dev: &Path) -> R<()> {
    let d = dev.to_str().ok_or("Ruta no válida.")?;
    let mut ultimo = String::new();
    for _ in 0..6 {
        desmontar_particiones(dev)?;
        match ejecutar("blockdev", &["--rereadpt", d], None) {
            Ok(_) => {
                ejecutar("udevadm", &["settle", "--timeout=20"], None).ok();
                return Ok(());
            }
            Err(e) => ultimo = e,
        }
        // puede haberse vuelto a montar entre el desmontaje y la relectura
        std::thread::sleep(std::time::Duration::from_millis(1500));
    }
    Err(format!(
        "{ultimo}. Prueba desmontar el medio desde el escritorio y volver a intentar."
    ))
}

/// Con la imagen ya escrita: mueve la GPT de respaldo al final del medio, estira la raíz hasta ocuparlo y revisa que quedó todo.
fn ampliar_y_comprobar(dev: &Path, ids: &str) -> R<()> {
    let d = dev.to_str().ok_or("Ruta no válida.")?;
    releer_tabla(dev)?;
    // Sin avisar al núcleo en cada paso: se relee una sola vez al final.
    ejecutar(
        "sfdisk",
        &[
            "--no-reread",
            "--no-tell-kernel",
            "--relocate",
            "gpt-bak-std",
            d,
        ],
        None,
    )?;
    ejecutar(
        "sfdisk",
        &["--no-reread", "--no-tell-kernel", "-N", "2", d],
        Some(",+\n"),
    )?;
    releer_tabla(dev)?;
    desmontar_particiones(dev)?;
    let raiz = particion(dev, 2);
    let esp = particion(dev, 1);
    let r = raiz.to_str().ok_or("Ruta no válida.")?;
    // e2fsck sale con 1 cuando corrigió algo menor; 0 y 1 son aceptables.
    desmontar_particiones(dev)?;
    let ok = Command::new("e2fsck")
        .args(["-f", "-p", r])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| e.to_string())?;
    if !matches!(ok.code(), Some(0) | Some(1)) {
        return Err("La raíz del medio no pasó la revisión del sistema de archivos.".into());
    }
    desmontar_particiones(dev)?;
    ejecutar("resize2fs", &[r], None)?;
    let uuid = ejecutar("blkid", &["-p", "-s", "UUID", "-o", "value", r], None)?;
    let tipo = ejecutar(
        "blkid",
        &[
            "-p",
            "-s",
            "TYPE",
            "-o",
            "value",
            esp.to_str().ok_or("Ruta no válida.")?,
        ],
        None,
    )?;
    let esperado = ids
        .lines()
        .find_map(|l| l.strip_prefix("RAIZ_UUID="))
        .ok_or("Falta RAIZ_UUID en el archivo .ids de la imagen.")?;
    if uuid.trim() != esperado.trim() {
        return Err("La raíz del medio no tiene el UUID esperado.".into());
    }
    if tipo.trim() != "vfat" {
        return Err("La partición EFI del medio no es FAT.".into());
    }
    Ok(())
}

fn candidatos(
    sysfs: &Path,
    dev: &Path,
    montajes: &str,
    swaps: &str,
    imagen: Option<&Path>,
    bytes: u64,
) -> Vec<(Disco, R<()>)> {
    let Ok(en_uso) = discos_en_uso(
        sysfs,
        dev,
        montajes,
        swaps,
        &imagen.into_iter().collect::<Vec<_>>(),
    ) else {
        return Vec::new();
    };
    let mut v: Vec<String> = fs::read_dir(sysfs.join("block"))
        .map(|r| {
            r.flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v.into_iter()
        .filter(|n| {
            !n.starts_with("loop")
                && !n.starts_with("ram")
                && !n.starts_with("zram")
                && !n.starts_with("dm-")
        })
        .filter_map(|n| leer_disco(sysfs, dev, &n).ok())
        .map(|d| {
            let r = validar(&d, &en_uso, bytes, sysfs);
            (d, r)
        })
        .collect()
}

fn leer_linea(mensaje: &str) -> String {
    eprint!("{mensaje}");
    let _ = std::io::stderr().flush();
    let mut s = String::new();
    let _ = std::io::stdin().read_line(&mut s);
    s.trim().to_string()
}

pub fn principal(args: &[String]) -> R<i32> {
    let (sysfs, dev) = (Path::new("/sys"), Path::new("/dev"));
    let montajes = fs::read_to_string("/proc/mounts")
        .map_err(|e| format!("No se pudo leer /proc/mounts: {e}"))?;
    let swaps = fs::read_to_string("/proc/swaps").unwrap_or_default();
    match args.first().map(String::as_str) {
        Some("listar") => {
            let imagen = args.get(1).filter(|a| !a.starts_with("--")).map(PathBuf::from);
            let lista = candidatos(sysfs, dev, &montajes, &swaps, imagen.as_deref(), 0);
            if lista.is_empty() {
                eprintln!("No se pudo leer ningún disco. Los medios se identifican leyendo su contenido inicial: ejecuta con sudo.");
            }
            if args.iter().any(|a| a == "--tsv") {
                // nombre|estado|capacidad en GB|fabricante|modelo|serie|motivo del rechazo. Separados por «|» y no por tabulador: bash colapsa los
                // tabuladores seguidos al leer, y un campo vacío (p. ej. un NVMe sin fabricante) corría las columnas.
                for (d, r) in lista {
                    let limpio = |t: &str| t.replace(['|', '\t', '\n'], " ");
                    println!("{}|{}|{:.1}|{}|{}|{}|{}", d.nombre, if r.is_ok() { "disponible" } else { "rechazado" }, d.bytes as f64 / 1e9,
                        limpio(&d.fabricante), limpio(&d.modelo), limpio(&d.serie), limpio(&r.err().unwrap_or_default()));
                }
                return Ok(0);
            }
            for (d, r) in lista {
                println!("{}\n    {}", d.descripcion(), match r { Ok(()) => "disponible".to_string(), Err(m) => format!("rechazado: {m}") });
            }
            Ok(0)
        }
        Some("grabar") => {
            let (Some(imagen), Some(destino)) = (args.get(1), args.get(2)) else { return Err("Uso: solh usb grabar IMAGEN /dev/sdX [--confirmo sdX] [--cifrar]".into()) };
            let imagen = PathBuf::from(imagen);
            let confirmo = args.iter().position(|a| a == "--confirmo").and_then(|i| args.get(i + 1)).cloned();
            let meta = fs::metadata(&imagen).map_err(|e| format!("{}: {e}", imagen.display()))?;
            let ruta_dev = fs::canonicalize(destino).map_err(|e| format!("{destino}: {e}"))?;
            if !ruta_dev.starts_with("/dev") || !fs::metadata(&ruta_dev).is_ok_and(|m| m.file_type().is_block_device()) {
                return Err(format!("{destino} no es un dispositivo de bloques."));
            }
            let nombre = ruta_dev.file_name().and_then(|n| n.to_str()).ok_or("Ruta no válida.")?.to_string();
            let ids = fs::read_to_string({ let mut p = imagen.as_os_str().to_owned(); p.push(".ids"); p }).map_err(|_| "Falta el archivo .ids de la imagen (lo deja el constructor).".to_string())?;
            let en_uso = discos_en_uso(sysfs, dev, &montajes, &swaps, &[&imagen])?;
            let d = leer_disco(sysfs, dev, &nombre)?;
            validar(&d, &en_uso, meta.len(), sysfs)?;
            eprintln!("Se va a BORRAR por completo y grabar SOLH en:\n  {}\nImagen: {} ({} MiB)", d.descripcion(), imagen.display(), meta.len() / MIB);
            let escrito = match confirmo { Some(c) => c, None => leer_linea(&format!("Para confirmar, escribe el nombre del dispositivo ({nombre}): ")) };
            if escrito != nombre {
                eprintln!("Cancelado: no se escribió nada.");
                return Ok(1);
            }
            // Cifrado opcional de la raíz: solo con imágenes que arrancan cifradas (el .ids lo declara). La contraseña se pide antes de escribir.
            let cifrar = args.iter().any(|a| a == "--cifrar");
            let contrasena = if cifrar {
                if !ids.lines().any(|l| l.trim() == "ARRANQUE_CIFRADO=1") {
                    return Err("Esta imagen no sabe arrancar cifrada (falta ARRANQUE_CIFRADO=1 en su .ids). Reconstruirla con el constructor actual.".into());
                }
                let c = crate::luks::leer_secreto("Contraseña del medio cifrado (mínimo 8 caracteres): ");
                if c.chars().count() < 8 { return Err("La contraseña debe tener al menos 8 caracteres.".into()); }
                if c != crate::luks::leer_secreto("Repite la contraseña: ") { return Err("Las contraseñas no coinciden. No se escribió nada.".into()); }
                Some(c)
            } else { None };
            let (ruta_abrir, esperado) = (ruta_dev.clone(), d.clone());
            let abrir = move || OpenOptions::new().read(true).write(true).custom_flags(O_EXCL).open(&ruta_abrir).map_err(|e| format!("No se pudo abrir el medio en exclusiva ({e}). ¿Está montado, o falta sudo?"));
            let (m2, s2, im2, n2) = (montajes.clone(), swaps.clone(), imagen.clone(), meta.len());
            let revalidar = move || {
                // Mismo medio que el confirmado, y todas las reglas otra vez con el estado actual del sistema.
                let ahora = leer_disco(Path::new("/sys"), Path::new("/dev"), &esperado.nombre)?;
                if ahora != esperado {
                    return Err("El medio cambió después de la confirmación (otro dispositivo, otro puerto o contenido distinto). No se escribió nada.".into());
                }
                let montajes_ahora = fs::read_to_string("/proc/mounts").unwrap_or(m2.clone());
                let uso = discos_en_uso(Path::new("/sys"), Path::new("/dev"), &montajes_ahora, &s2, &[&im2])?;
                validar(&ahora, &uso, n2, Path::new("/sys"))
            };
            let mut ultimo = (String::new(), u64::MAX);
            escribir_y_verificar(&imagen, &ruta_dev, &abrir, &revalidar, &mut |fase, e, t| {
                let p = if fase == "Sincronizando" { 0 } else { e * 100 / t.max(1) };
                if (fase.to_string(), p) == ultimo { return; }
                ultimo = (fase.to_string(), p);
                match fase {
                    "Sincronizando" => eprint!("\nSincronizando con el medio (en un pendrive lento puede tardar varios minutos; no lo retires)…"),
                    "Verificando" if p == 0 => eprint!("\nVerificando lo escrito… 0%"),
                    "Verificando" => eprint!("\rVerificando lo escrito… {p}%"),
                    _ => eprint!("\r{fase}… {p}%"),
                }
            })?;
            eprintln!("\nEscrito y verificado.");
            eprintln!("Ampliando la raíz hasta el final del medio y comprobando el resultado…");
            ampliar_y_comprobar(&ruta_dev, &ids)?;
            if let Some(c) = contrasena {
                let raiz = particion(&ruta_dev, 2);
                eprintln!("Cifrando la raíz (tarda según el tamaño y la velocidad del medio; no lo retires)…");
                desmontar_particiones(&ruta_dev)?;
                let clave = crate::luks::cifrar_en_sitio(&raiz, &c, crate::luks::Kdf::Normal)?;
                if !crate::luks::mostrar_y_confirmar(&clave) {
                    return Err("El medio quedó cifrado pero la clave de recuperación no se confirmó. Genera otra con `solh usb luks nueva-recuperacion`.".into());
                }
                desmontar_particiones(&ruta_dev)?;
                crate::luks::ampliar_sistema_cifrado(&raiz, &c)?;
                eprintln!("Listo: raíz cifrada con LUKS2 en {} (contraseña de uso y clave de recuperación). Al arrancar pedirá la contraseña.", ruta_dev.display());
                return Ok(0);
            }
            eprintln!("Listo: el cargador y la raíz están en {} y la raíz ocupa todo el medio.", ruta_dev.display());
            Ok(0)
        }
        // Termina lo que `grabar` deja pendiente si se cortó después de escribir (relectura de la tabla, ampliación y revisión). No escribe la imagen.
        Some("ampliar") => {
            let (Some(imagen), Some(destino)) = (args.get(1), args.get(2)) else { return Err("Uso: solh usb ampliar IMAGEN /dev/sdX".into()) };
            let ruta_dev = fs::canonicalize(destino).map_err(|e| format!("{destino}: {e}"))?;
            if !ruta_dev.starts_with("/dev") || !fs::metadata(&ruta_dev).is_ok_and(|m| m.file_type().is_block_device()) {
                return Err(format!("{destino} no es un dispositivo de bloques."));
            }
            let nombre = ruta_dev.file_name().and_then(|n| n.to_str()).ok_or("Ruta no válida.")?.to_string();
            let ids = fs::read_to_string({ let mut p = PathBuf::from(imagen).into_os_string(); p.push(".ids"); p }).map_err(|_| "Falta el archivo .ids de la imagen.".to_string())?;
            let d = leer_disco(sysfs, dev, &nombre)?;
            if !d.usb { return Err("No está en el bus USB: no se toca.".into()); }
            // Solo se continúa si el medio ya tiene esta imagen (la raíz con el UUID del .ids): así no se desmonta ni se modifica otra cosa.
            let esperado = ids.lines().find_map(|l| l.strip_prefix("RAIZ_UUID=")).ok_or("Falta RAIZ_UUID en el archivo .ids de la imagen.")?.trim().to_string();
            let actual = ejecutar("blkid", &["-p", "-s", "UUID", "-o", "value", particion(&ruta_dev, 2).to_str().ok_or("Ruta no válida.")?], None).unwrap_or_default();
            if actual.trim() != esperado {
                return Err("Este medio no tiene la imagen de SOLH escrita (la raíz no tiene el UUID esperado). Usa `usb grabar`.".into());
            }
            // La raíz del sistema que corre no puede estar en este disco.
            let sin_las_del_medio: String = montajes.lines().filter(|l| particiones_montadas(l, &ruta_dev).is_empty()).collect::<Vec<_>>().join("\n");
            if discos_en_uso(sysfs, dev, &sin_las_del_medio, &swaps, &[])?.contains(&nombre) {
                return Err("El sistema en uso depende de este disco. No se toca.".into());
            }
            ampliar_y_comprobar(&ruta_dev, &ids)?;
            eprintln!("Listo: el cargador y la raíz están en {} y la raíz ocupa todo el medio.", ruta_dev.display());
            Ok(0)
        }
        Some("luks") => crate::luks::principal(&args[1..]),
        // Copia un medio SOLH a un archivo de imagen (con su .sha256 y .ids) que `usb grabar` puede restaurar en otro medio. Solo lee el medio.
        // Hay que hacerlo con el medio sin montar y sin que el sistema corra desde él: una copia de un sistema en marcha sale incoherente.
        Some("respaldar") => {
            let (Some(origen), Some(salida)) = (args.get(1), args.get(2)) else { return Err("Uso: solh usb respaldar /dev/sdX ARCHIVO.img".into()) };
            let salida = PathBuf::from(salida);
            let ruta_dev = fs::canonicalize(origen).map_err(|e| format!("{origen}: {e}"))?;
            if !ruta_dev.starts_with("/dev") || !fs::metadata(&ruta_dev).is_ok_and(|m| m.file_type().is_block_device()) {
                return Err(format!("{origen} no es un dispositivo de bloques."));
            }
            if salida.exists() { return Err(format!("{} ya existe: no se pisa.", salida.display())); }
            let padre = match salida.parent().filter(|p| !p.as_os_str().is_empty()) { Some(p) => p.to_path_buf(), None => PathBuf::from(".") };
            let nombre = ruta_dev.file_name().and_then(|n| n.to_str()).ok_or("Ruta no válida.")?.to_string();
            let d = leer_disco(sysfs, dev, &nombre)?;
            // El respaldo no puede guardarse en el propio medio que se copia, ni el medio puede estar en uso.
            let en_uso = discos_en_uso(sysfs, dev, &montajes, &swaps, &[&padre])?;
            validar(&d, &en_uso, 0, sysfs)?;
            let uuid = ejecutar("blkid", &["-p", "-s", "UUID", "-o", "value", particion(&ruta_dev, 2).to_str().ok_or("Ruta no válida.")?], None).unwrap_or_default();
            if uuid.trim().is_empty() { return Err("El medio no parece tener una imagen de SOLH (la partición 2 no tiene un sistema de archivos reconocible).".into()); }
            let partuuid = |n: u32| ejecutar("blkid", &["-p", "-s", "PART_ENTRY_UUID", "-o", "value", particion(&ruta_dev, n).to_str().unwrap_or("")], None).unwrap_or_default().trim().to_string();
            eprintln!("Se va a copiar (solo lectura):\n  {}\nHacia: {}", d.descripcion(), salida.display());
            let abierto = OpenOptions::new().read(true).custom_flags(O_EXCL).open(&ruta_dev).map_err(|e| format!("No se pudo abrir el medio en exclusiva ({e}). ¿Está montado, o falta sudo?"))?;
            // El medio debe ser el mismo que se mostró.
            if leer_disco(sysfs, dev, &nombre)? != d { return Err("El medio cambió mientras se preparaba la copia. No se hizo nada.".into()); }
            let mut ultimo = (String::new(), u64::MAX);
            let suma = respaldar_a_archivo(abierto, d.bytes, &salida, &mut |fase, e, t| {
                let p = if fase == "Sincronizando" { 0 } else { e * 100 / t.max(1) };
                if (fase.to_string(), p) == ultimo { return; }
                ultimo = (fase.to_string(), p);
                if fase == "Sincronizando" { eprint!("\nSincronizando…"); } else { eprint!("\r{fase}… {p}%"); }
            })?;
            let nombre_img = salida.file_name().and_then(|n| n.to_str()).ok_or("Ruta no válida.")?;
            let sufijo = |s: &str| { let mut p = salida.clone().into_os_string(); p.push(s); PathBuf::from(p) };
            fs::write(sufijo(".sha256"), format!("{suma}  {nombre_img}\n")).map_err(|e| e.to_string())?;
            fs::write(sufijo(".ids"), format!("RAIZ_UUID={}\nRAIZ_PARTUUID={}\nESP_PARTUUID={}\n", uuid.trim(), partuuid(2), partuuid(1))).map_err(|e| e.to_string())?;
            eprintln!("\nListo: {} ({} MiB, copia verificada). Para restaurarlo en otro medio: solh usb grabar {} /dev/sdY", salida.display(), d.bytes / MIB, salida.display());
            eprintln!("Aviso: el medio restaurado tiene los mismos identificadores que este. No dejes los dos conectados a la vez al arrancar.");
            Ok(0)
        }
        _ => Err("Uso: solh usb listar [IMAGEN] | solh usb grabar IMAGEN /dev/sdX | solh usb ampliar IMAGEN /dev/sdX | solh usb respaldar /dev/sdX ARCHIVO.img | solh usb luks …".into()),
    }
}

