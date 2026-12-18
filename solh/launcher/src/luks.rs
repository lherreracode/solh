//! Recuperación de un medio cifrado con LUKS (PLAN-USB.md, etapa 4). Aún NO cifra la imagen: primero está el flujo para no quedarse sin
//! acceso, y solo con él probado se debe permitir cifrar un medio.
//!
//! Un contenedor tiene dos formas de abrirlo, en ranuras fijas: la ranura 0 es la contraseña de uso diario y la 1 es la clave de
//! recuperación (larga, generada al azar, que se muestra una sola vez). Ambas protegen la misma clave maestra. Ninguna clave pasa por la
//! línea de comandos ni por el entorno: van por la entrada estándar de `cryptsetup` o por un archivo temporal privado que se borra.
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type R<T> = Result<T, String>;
pub const RANURA_USO: u32 = 0;
pub const RANURA_RECUPERACION: u32 = 1;
/// Sin I, O, 0 ni 1: no se confunden al copiarla a mano.
const ALFABETO: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// Parámetros de derivación de la clave. En uso real, los de `cryptsetup` por defecto (argon2id); las pruebas usan unos rápidos.
#[derive(Clone, Copy)]
#[cfg_attr(not(test), allow(dead_code))] // `Rapido` solo lo usan las pruebas
pub enum Kdf {
    Normal,
    Rapido,
}

/// Clave de recuperación nueva: 160 bits al azar en 8 grupos de 4 (`ABCD-EFGH-…`).
pub fn generar_clave_recuperacion() -> R<String> {
    let mut b = [0u8; 20];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(|e| format!("No se pudo obtener azar del sistema: {e}"))?;
    let mut bits = 0u32;
    let mut n = 0;
    let mut letras = String::new();
    for byte in b {
        bits = (bits << 8) | byte as u32;
        n += 8;
        while n >= 5 {
            letras.push(ALFABETO[((bits >> (n - 5)) & 31) as usize] as char);
            n -= 5;
        }
    }
    Ok(letras
        .as_bytes()
        .chunks(4)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("-"))
}

/// Forma canónica de la clave: la misma que se muestra (mayúsculas, grupos de 4 separados por guiones). Es lo que se guarda en LUKS: así, en el
/// aviso de contraseña del arranque (que no normaliza nada), basta escribirla tal como está anotada. Aquí se tolera cómo se la copió.
pub fn normalizar_clave(c: &str) -> String {
    let limpia: Vec<char> = c
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '-')
        .flat_map(char::to_uppercase)
        .collect();
    limpia
        .chunks(4)
        .map(|g| g.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// Comprueba que la persona anotó la clave: debe poder repetir dos grupos pedidos.
pub fn grupos_coinciden(clave: &str, pedidos: [usize; 2], dados: [&str; 2]) -> bool {
    let g: Vec<&str> = clave.split('-').collect();
    pedidos.iter().zip(dados).all(|(i, d)| {
        g.get(*i)
            .is_some_and(|esperado| normalizar_clave(d) == *esperado)
    })
}

fn con_sbin() -> std::ffi::OsString {
    let mut v: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    #[cfg(test)]
    if let Some(d) = std::env::var_os("SOLH_PRUEBA_CRYPTSETUP") {
        v.insert(0, PathBuf::from(d));
    }
    v.extend(["/usr/sbin", "/sbin"].map(PathBuf::from));
    std::env::join_paths(v).unwrap_or_default()
}

#[cfg(not(test))]
fn comando_cryptsetup() -> Command {
    Command::new("cryptsetup")
}
/// Solo en las pruebas: el recifrado necesita /run/cryptsetup escribible. Sin ser root se simula un /run propio en un espacio de usuarios.
#[cfg(test)]
fn comando_cryptsetup() -> Command {
    let mut c = Command::new("unshare");
    c.args([
        "-Urm",
        "sh",
        "-c",
        "mount -t tmpfs tmpfs /run && mkdir -p /run/cryptsetup && exec \"$0\" \"$@\"",
        "cryptsetup",
    ]);
    c
}

/// Ejecuta `cryptsetup` con `entrada` por la entrada estándar. Devuelve (código de salida, mensaje de error).
fn cs(args: &[&str], entrada: Option<&[u8]>) -> R<(i32, String, Vec<u8>)> {
    let mut orden = comando_cryptsetup();
    let mut hijo = orden
        .args(args)
        .env("PATH", con_sbin())
        .stdin(if entrada.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar cryptsetup (paquete cryptsetup-bin): {e}"))?;
    if let (Some(e), Some(mut s)) = (entrada, hijo.stdin.take()) {
        let _ = s.write_all(e);
    }
    let o = hijo.wait_with_output().map_err(|e| e.to_string())?;
    Ok((
        o.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&o.stderr).trim().to_string(),
        o.stdout,
    ))
}

fn ok(r: (i32, String, Vec<u8>), que: &str) -> R<Vec<u8>> {
    if r.0 == 0 {
        Ok(r.2)
    } else {
        Err(format!(
            "{que}: {}",
            if r.1.is_empty() {
                format!("cryptsetup salió con código {}", r.0)
            } else {
                r.1
            }
        ))
    }
}

/// Archivo temporal privado (0600, exclusivo) con la clave nueva; se borra al soltarse. Va en memoria (`/dev/shm`) si se puede.
struct Temporal(PathBuf);
impl Temporal {
    fn nuevo(clave: &str) -> R<Temporal> {
        let base = ["/dev/shm", "/run/user", "/tmp"]
            .iter()
            .map(Path::new)
            .find(|p| p.is_dir())
            .unwrap_or(Path::new("/tmp"));
        let mut azar = [0u8; 8];
        File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut azar))
            .map_err(|e| e.to_string())?;
        let ruta = base.join(format!(
            ".solh-clave-{}-{}",
            std::process::id(),
            azar.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ));
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&ruta)
            .map_err(|e| format!("No se pudo crear el archivo temporal: {e}"))?;
        f.write_all(clave.as_bytes()).map_err(|e| e.to_string())?;
        Ok(Temporal(ruta))
    }
    fn ruta(&self) -> &str {
        self.0.to_str().unwrap_or("")
    }
}
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn dispositivo(d: &Path) -> R<&str> {
    d.to_str().ok_or_else(|| "Ruta no válida.".to_string())
}

/// Ranuras con una clave activa (0 a 7).
pub fn ranuras_activas(disp: &Path) -> R<BTreeSet<u32>> {
    let salida = ok(
        cs(
            &["luksDump", "--dump-json-metadata", dispositivo(disp)?],
            None,
        )?,
        "No se pudo leer la cabecera LUKS",
    )?;
    let j: Value =
        serde_json::from_slice(&salida).map_err(|e| format!("Cabecera LUKS ilegible: {e}"))?;
    Ok(j["keyslots"]
        .as_object()
        .map(|m| m.keys().filter_map(|k| k.parse().ok()).collect())
        .unwrap_or_default())
}

/// ¿Abre esta clave el contenedor? No lo abre de verdad (no necesita ser administrador sobre un archivo).
pub fn clave_abre(disp: &Path, clave: &str) -> R<bool> {
    let (codigo, err, _) = cs(
        &[
            "open",
            "--test-passphrase",
            "--key-file=-",
            dispositivo(disp)?,
        ],
        Some(clave.as_bytes()),
    )?;
    match codigo {
        0 => Ok(true),
        2 => Ok(false), // «no hay ninguna ranura con esa clave»
        _ => Err(format!("No se pudo comprobar la clave: {err}")),
    }
}

/// Crea el contenedor con las dos claves: contraseña de uso en la ranura 0 y la de recuperación en la 1. Devuelve la clave de
/// recuperación (con guiones) para mostrarla UNA vez. Destruye el contenido de `disp`.
#[cfg_attr(not(test), allow(dead_code))] // por ahora solo las pruebas crean contenedores nuevos; el medio real se cifra con `cifrar_en_sitio`
pub fn crear(disp: &Path, contrasena: &str, kdf: Kdf) -> R<String> {
    if contrasena.chars().count() < 8 {
        return Err("La contraseña debe tener al menos 8 caracteres.".into());
    }
    let d = dispositivo(disp)?;
    let rapido = ["--pbkdf", "pbkdf2", "--pbkdf-force-iterations", "1000"];
    let mut a = vec![
        "luksFormat",
        "--type",
        "luks2",
        "--batch-mode",
        "--key-slot",
        "0",
        "--key-file=-",
    ];
    if matches!(kdf, Kdf::Rapido) {
        a.extend(rapido);
    }
    a.push(d);
    ok(
        cs(&a, Some(contrasena.as_bytes()))?,
        "No se pudo crear el contenedor LUKS",
    )?;
    anadir_recuperacion(disp, contrasena, kdf)
}

/// Con el contenedor ya creado y su contraseña en la ranura 0: genera la clave de recuperación en la ranura 1 y comprueba las dos.
fn anadir_recuperacion(disp: &Path, contrasena: &str, kdf: Kdf) -> R<String> {
    let clave = generar_clave_recuperacion()?;
    agregar_clave(
        disp,
        contrasena,
        &normalizar_clave(&clave),
        RANURA_RECUPERACION,
        kdf,
    )?;
    if !clave_abre(disp, contrasena)? || !clave_abre(disp, &normalizar_clave(&clave))? {
        return Err(
            "El contenedor quedó creado pero una de las dos claves no lo abre: no se debe usar."
                .into(),
        );
    }
    Ok(clave)
}

fn ejecutar_sbin(prog: &str, args: &[&str]) -> R<std::process::Output> {
    Command::new(prog)
        .args(args)
        .env("PATH", con_sbin())
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("No se pudo ejecutar {prog}: {e}"))
}

/// Espacio que LUKS2 reserva al inicio de la partición para su cabecera (16 MiB) más un margen. El sistema de archivos se achica antes.
pub const RESERVA_CABECERA: u64 = 32 * 1024 * 1024;

fn tamano(p: &Path) -> R<u64> {
    use std::io::{Seek, SeekFrom};
    File::open(p)
        .and_then(|mut f| f.seek(SeekFrom::End(0)))
        .map_err(|e| format!("No se pudo medir {}: {e}", p.display()))
}

/// Cifra EN SITIO una partición que ya tiene un ext4 (sin montar): revisa el sistema de archivos, lo achica `RESERVA_CABECERA`, lo recifra con
/// LUKS2 y agrega la clave de recuperación. Devuelve esa clave para mostrarla UNA vez. Es la forma de cifrar una imagen ya grabada: cada medio
/// recibe su propia contraseña y la imagen no lleva ninguna clave dentro. Después hay que ampliar el ext4 con el contenedor abierto
/// (`ampliar_sistema_cifrado`, necesita ser administrador).
pub fn cifrar_en_sitio(part: &Path, contrasena: &str, kdf: Kdf) -> R<String> {
    if contrasena.chars().count() < 8 {
        return Err("La contraseña debe tener al menos 8 caracteres.".into());
    }
    let p = dispositivo(part)?;
    if cs(&["isLuks", p], None)?.0 == 0 {
        return Err("La partición ya está cifrada con LUKS. No se toca.".into());
    }
    let bytes = tamano(part)?;
    if bytes <= RESERVA_CABECERA + 64 * 1024 * 1024 {
        return Err("La partición es demasiado chica para cifrarla.".into());
    }
    let revision = ejecutar_sbin("e2fsck", &["-f", "-p", p])?;
    if !matches!(revision.status.code(), Some(0) | Some(1)) {
        return Err("El sistema de archivos no pasó la revisión: no se cifra.".into());
    }
    let achicar = ejecutar_sbin(
        "resize2fs",
        &[p, &format!("{}K", (bytes - RESERVA_CABECERA) / 1024)],
    )?;
    if !achicar.status.success() {
        return Err(format!(
            "No se pudo achicar el sistema de archivos: {}",
            String::from_utf8_lossy(&achicar.stderr).trim()
        ));
    }
    let mut a = vec![
        "reencrypt",
        "--encrypt",
        "--type",
        "luks2",
        "--reduce-device-size",
        "32M",
        "--force-offline-reencrypt",
        "--batch-mode",
        "--key-slot",
        "0",
        "--key-file=-",
    ];
    if matches!(kdf, Kdf::Rapido) {
        a.extend(["--pbkdf", "pbkdf2", "--pbkdf-force-iterations", "1000"]);
    }
    a.push(p);
    ok(
        cs(&a, Some(contrasena.as_bytes()))?,
        "No se pudo cifrar la partición",
    )?;
    anadir_recuperacion(part, contrasena, kdf)
}

/// Con el medio ya cifrado: abre el contenedor, lo revisa y estira el ext4 hasta ocupar todo el espacio. Necesita ser administrador
/// (`dm-crypt`). Cierra el contenedor siempre.
pub fn ampliar_sistema_cifrado(part: &Path, contrasena: &str) -> R<()> {
    let p = dispositivo(part)?;
    let nombre = format!("solh-ampliar-{}", std::process::id());
    ok(
        cs(
            &["open", "--type", "luks2", "--key-file=-", p, &nombre],
            Some(contrasena.as_bytes()),
        )?,
        "No se pudo abrir el contenedor",
    )?;
    let mapeado = format!("/dev/mapper/{nombre}");
    let r = (|| -> R<()> {
        let rev = ejecutar_sbin("e2fsck", &["-f", "-p", &mapeado])?;
        if !matches!(rev.status.code(), Some(0) | Some(1)) {
            return Err("El sistema de archivos cifrado no pasó la revisión.".into());
        }
        let g = ejecutar_sbin("resize2fs", &[&mapeado])?;
        if g.status.success() {
            Ok(())
        } else {
            Err(format!(
                "No se pudo ampliar: {}",
                String::from_utf8_lossy(&g.stderr).trim()
            ))
        }
    })();
    let c = cs(&["close", &nombre], None);
    r?;
    ok(c?, "No se pudo cerrar el contenedor")?;
    Ok(())
}

/// Añade `nueva` en la ranura indicada, autenticando con `existente`.
fn agregar_clave(disp: &Path, existente: &str, nueva: &str, ranura: u32, kdf: Kdf) -> R<()> {
    let t = Temporal::nuevo(nueva)?;
    let n = ranura.to_string();
    let mut a = vec![
        "luksAddKey",
        "--batch-mode",
        "--key-slot",
        &n,
        "--key-file=-",
    ];
    if matches!(kdf, Kdf::Rapido) {
        a.extend(["--pbkdf", "pbkdf2", "--pbkdf-force-iterations", "1000"]);
    }
    a.push(dispositivo(disp)?);
    a.push(t.ruta());
    ok(
        cs(&a, Some(existente.as_bytes()))?,
        "No se pudo agregar la clave",
    )?;
    Ok(())
}

fn quitar_ranura(disp: &Path, autentica: &str, ranura: u32) -> R<()> {
    let n = ranura.to_string();
    ok(
        cs(
            &[
                "luksKillSlot",
                "--batch-mode",
                "--key-file=-",
                dispositivo(disp)?,
                &n,
            ],
            Some(autentica.as_bytes()),
        )?,
        "No se pudo quitar la clave anterior",
    )?;
    Ok(())
}

/// «Olvidé mi contraseña»: con la clave de recuperación se fija una contraseña nueva en la ranura 0 y la anterior deja de abrir.
/// Si algo falla a mitad, la clave de recuperación sigue abriendo.
pub fn restablecer_contrasena(disp: &Path, recuperacion: &str, nueva: &str, kdf: Kdf) -> R<()> {
    if nueva.chars().count() < 8 {
        return Err("La contraseña nueva debe tener al menos 8 caracteres.".into());
    }
    let rec = normalizar_clave(recuperacion);
    if !clave_abre(disp, &rec)? {
        return Err("Esa clave de recuperación no abre este medio.".into());
    }
    if !ranuras_activas(disp)?.contains(&RANURA_RECUPERACION)
        || cs(
            &[
                "open",
                "--test-passphrase",
                "--key-slot",
                "1",
                "--key-file=-",
                dispositivo(disp)?,
            ],
            Some(rec.as_bytes()),
        )?
        .0 != 0
    {
        return Err("La clave dada no es la de recuperación (ranura 1). No se cambia nada.".into());
    }
    quitar_ranura(disp, &rec, RANURA_USO)?;
    agregar_clave(disp, &rec, nueva, RANURA_USO, kdf)?;
    if !clave_abre(disp, nueva)? {
        return Err("La contraseña nueva no abre el medio: usa la clave de recuperación.".into());
    }
    Ok(())
}

/// Con la contraseña de uso: reemplaza la clave de recuperación (por si se perdió o se filtró) y devuelve la nueva.
pub fn nueva_recuperacion(disp: &Path, contrasena: &str, kdf: Kdf) -> R<String> {
    if cs(
        &[
            "open",
            "--test-passphrase",
            "--key-slot",
            "0",
            "--key-file=-",
            dispositivo(disp)?,
        ],
        Some(contrasena.as_bytes()),
    )?
    .0 != 0
    {
        return Err("Esa contraseña no abre este medio (ranura 0). No se cambia nada.".into());
    }
    let clave = generar_clave_recuperacion()?;
    if ranuras_activas(disp)?.contains(&RANURA_RECUPERACION) {
        quitar_ranura(disp, contrasena, RANURA_RECUPERACION)?;
    }
    agregar_clave(
        disp,
        contrasena,
        &normalizar_clave(&clave),
        RANURA_RECUPERACION,
        kdf,
    )?;
    if !clave_abre(disp, &normalizar_clave(&clave))? {
        return Err("La clave nueva no abre el medio. Repite la operación.".into());
    }
    Ok(clave)
}

/// Copia la cabecera (donde viven las claves) a un archivo nuevo de permisos 0600. Con ella y una clave se recupera un medio cuya
/// cabecera se dañó. Guárdala FUERA del medio, y trátala como un secreto: permite probar claves sin el pendrive.
pub fn copiar_cabecera(disp: &Path, archivo: &Path) -> R<()> {
    if archivo.exists() {
        return Err(format!("{} ya existe: no se pisa.", archivo.display()));
    }
    // luksHeaderBackup crea el archivo con los permisos por defecto: se hace dentro de una carpeta privada (0700) y se mueve después.
    let padre = archivo
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut azar = [0u8; 8];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut azar))
        .map_err(|e| e.to_string())?;
    let privada = padre.join(format!(
        ".solh-cabecera-{}",
        azar.iter().map(|b| format!("{b:02x}")).collect::<String>()
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&privada)
        .map_err(|e| format!("No se pudo crear una carpeta en {}: {e}", padre.display()))?;
    let temporal = privada.join("cabecera");
    let r = cs(
        &[
            "luksHeaderBackup",
            "--batch-mode",
            dispositivo(disp)?,
            "--header-backup-file",
            temporal.to_str().ok_or("Ruta no válida.")?,
        ],
        None,
    )
    .and_then(|r| ok(r, "No se pudo copiar la cabecera").map(|_| ()))
    .and_then(|_| {
        fs::set_permissions(
            &temporal,
            std::os::unix::fs::PermissionsExt::from_mode(0o600),
        )
        .map_err(|e| e.to_string())
    })
    // `hard_link` no pisa un destino que haya aparecido mientras tanto
    .and_then(|_| {
        fs::hard_link(&temporal, archivo)
            .map_err(|e| format!("No se pudo guardar {}: {e}", archivo.display()))
    });
    let _ = fs::remove_dir_all(&privada);
    r
}

/// Restaura la cabecera desde su copia. Reemplaza la actual: las claves pasan a ser las de la copia.
pub fn restaurar_cabecera(disp: &Path, archivo: &Path) -> R<()> {
    if !archivo.is_file() {
        return Err(format!("{} no existe.", archivo.display()));
    }
    ok(
        cs(
            &[
                "luksHeaderRestore",
                "--batch-mode",
                dispositivo(disp)?,
                "--header-backup-file",
                archivo.to_str().ok_or("Ruta no válida.")?,
            ],
            None,
        )?,
        "No se pudo restaurar la cabecera",
    )?;
    Ok(())
}

pub(crate) fn leer_secreto(mensaje: &str) -> String {
    use std::io::IsTerminal;
    eprint!("{mensaje}");
    let _ = std::io::stderr().flush();
    let tty = std::io::stdin().is_terminal();
    if tty {
        let _ = Command::new("stty").arg("-echo").status();
    }
    let mut t = String::new();
    let _ = std::io::stdin().read_line(&mut t);
    if tty {
        let _ = Command::new("stty").arg("echo").status();
        eprintln!();
    }
    t.trim_end_matches(['\n', '\r']).to_string()
}

/// Muestra la clave de recuperación UNA vez y pide repetir los grupos 2 y 5 para comprobar que se anotó (hasta 5 intentos).
pub(crate) fn mostrar_y_confirmar(clave: &str) -> bool {
    eprintln!("\nCLAVE DE RECUPERACIÓN (se muestra una sola vez; anótala en papel o en un gestor de contraseñas, nunca en este medio):\n\n    {clave}\n");
    for _ in 0..5 {
        let (g1, g2) = (
            leer_secreto("Para confirmar que la anotaste, escribe el grupo 2: "),
            leer_secreto("Y el grupo 5: "),
        );
        if grupos_coinciden(clave, [1, 4], [&g1, &g2]) {
            eprintln!("Confirmado.");
            return true;
        }
        eprintln!("No coinciden. Revisa lo que anotaste.");
    }
    eprintln!("Sin confirmar: la clave YA está activa. Si no la anotaste, genera otra con `solh usb luks nueva-recuperacion`.");
    false
}

/// Un archivo normal (para probar) o una partición/disco USB que no esté montado ni en uso.
fn validar_destino(d: &Path) -> R<()> {
    use std::os::unix::fs::FileTypeExt;
    let meta = fs::metadata(d).map_err(|e| format!("{}: {e}", d.display()))?;
    if meta.is_file() {
        return Ok(());
    }
    if !meta.file_type().is_block_device() {
        return Err(format!(
            "{} no es un dispositivo de bloques ni un archivo.",
            d.display()
        ));
    }
    let real = fs::canonicalize(d).map_err(|e| e.to_string())?;
    let nombre = real
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Ruta no válida.")?;
    let sys = fs::canonicalize(Path::new("/sys/class/block").join(nombre))
        .map_err(|_| format!("No se pudo comprobar {nombre}."))?;
    if !crate::usb::es_bus_usb(&sys) {
        return Err("No está en el bus USB: por seguridad solo se opera sobre medios USB.".into());
    }
    let montajes = fs::read_to_string("/proc/mounts").map_err(|e| e.to_string())?;
    if montajes
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .any(|f| fs::canonicalize(f).is_ok_and(|r| r == real))
    {
        return Err("Está montado: desmóntalo antes.".into());
    }
    Ok(())
}

pub fn principal(args: &[String]) -> R<i32> {
    let uso = "Uso: solh usb luks cifrar PARTICION | estado DISP | restablecer DISP | nueva-recuperacion DISP | copiar-cabecera DISP ARCHIVO | restaurar-cabecera ARCHIVO DISP";
    let accion = args.first().map(String::as_str).ok_or(uso)?;
    let disp = |i: usize| -> R<PathBuf> {
        let p = PathBuf::from(args.get(i).ok_or(uso)?);
        validar_destino(&p)?;
        Ok(p)
    };
    match accion {
        "estado" => {
            let d = disp(1)?;
            let r = ranuras_activas(&d)?;
            println!("Claves activas: {}\nContraseña de uso (ranura 0): {}\nClave de recuperación (ranura 1): {}", r.len(),
                if r.contains(&0) { "sí" } else { "NO" }, if r.contains(&1) { "sí" } else { "NO: genera una con `nueva-recuperacion`" });
            Ok(0)
        }
        // Cifra en sitio una partición (o un archivo con un ext4) que ya tiene la imagen. `usb grabar --cifrar` hace esto mismo al preparar un medio.
        "cifrar" => {
            use std::os::unix::fs::FileTypeExt;
            let d = disp(1)?;
            let c = leer_secreto("Contraseña del medio (mínimo 8 caracteres): ");
            if c != leer_secreto("Repite la contraseña: ") {
                return Err("Las contraseñas no coinciden. No se cambió nada.".into());
            }
            eprintln!(
                "Cifrando {} (tarda según el tamaño; no lo interrumpas)…",
                d.display()
            );
            let clave = cifrar_en_sitio(&d, &c, Kdf::Normal)?;
            if !mostrar_y_confirmar(&clave) {
                return Ok(1);
            }
            if fs::metadata(&d).is_ok_and(|m| m.file_type().is_block_device()) {
                ampliar_sistema_cifrado(&d, &c)?;
                eprintln!("Raíz cifrada y ampliada.");
            } else {
                eprintln!("Cifrado. (Es un archivo: no se amplió el sistema de archivos; eso exige abrir el contenedor con dm-crypt.)");
            }
            Ok(0)
        }
        "restablecer" => {
            let d = disp(1)?;
            let rec = leer_secreto("Clave de recuperación: ");
            let n1 = leer_secreto("Contraseña nueva (mínimo 8 caracteres): ");
            if n1 != leer_secreto("Repite la contraseña nueva: ") {
                return Err("Las contraseñas no coinciden. No se cambió nada.".into());
            }
            restablecer_contrasena(&d, &rec, &n1, Kdf::Normal)?;
            eprintln!("Listo: la contraseña nueva abre el medio y la anterior dejó de abrirlo. La clave de recuperación sigue vigente.");
            Ok(0)
        }
        "nueva-recuperacion" => {
            let d = disp(1)?;
            let c = leer_secreto("Contraseña de uso: ");
            let clave = nueva_recuperacion(&d, &c, Kdf::Normal)?;
            if !mostrar_y_confirmar(&clave) {
                return Ok(1);
            }
            Ok(0)
        }
        "copiar-cabecera" => {
            let d = disp(1)?;
            let a = PathBuf::from(args.get(2).ok_or(uso)?);
            copiar_cabecera(&d, &a)?;
            eprintln!("Cabecera copiada en {} (solo tú puedes leerla). Guárdala FUERA del medio y trátala como secreta.", a.display());
            Ok(0)
        }
        "restaurar-cabecera" => {
            let a = PathBuf::from(args.get(1).ok_or(uso)?);
            let d = disp(2)?;
            let nombre = d
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            eprintln!("Se va a REEMPLAZAR la cabecera LUKS de {} con la copia {}. Las claves pasan a ser las de la copia.", d.display(), a.display());
            if leer_secreto(&format!(
                "Para confirmar, escribe el nombre del dispositivo ({nombre}): "
            )) != nombre
            {
                eprintln!("Cancelado: no se cambió nada.");
                return Ok(1);
            }
            restaurar_cabecera(&d, &a)?;
            eprintln!("Cabecera restaurada. Prueba el acceso con tu contraseña o tu clave de recuperación.");
            Ok(0)
        }
        _ => Err(uso.into()),
    }
}

