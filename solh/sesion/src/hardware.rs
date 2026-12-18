//! El instalador copia el sistema del USB, que lleva firmware de muchas marcas (AMD, Intel, Wi-Fi de varios fabricantes, sonido…). En el disco solo hace
//! falta el del hardware que este equipo tiene: aquí se detecta y se quita del sistema instalado lo demás.
//!
//! Cómo se decide, sin tablas de marcas: se leen los `modalias` de todos los dispositivos que el kernel ve (PCI, USB, ACPI…), se resuelve con `modprobe`
//! qué módulos (controladores) los atienden, y de cada módulo y de sus dependencias se toma el firmware que declara (`modinfo -F firmware`). Se quita
//! **solo** el firmware que reclama algún módulo del kernel y no reclama ninguno de los módulos de este hardware. Con dos placas de video de
//! marcas distintas aparecen los dos controladores y se conservan los dos firmwares. Lo que ningún módulo reclama (microcódigo, etc.) no se toca.
//! Los módulos del kernel y el kernel mismo no se tocan: pesan poco; lo grande es el firmware.
//! Si no se puede detectar el hardware, no se quita nada.
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type R<T> = Result<T, String>;

const COMPRESIONES: [&str; 3] = [".zst", ".xz", ".gz"];

/// Nombre de un módulo a partir de su ruta (`…/iwlwifi.ko.xz` → `iwlwifi`, con «_» en lugar de «-»).
pub fn modulo_de_ruta(ruta: &str) -> Option<String> {
    let base = ruta.rsplit('/').next()?;
    let n = base.split(".ko").next()?;
    (!n.is_empty() && base.contains(".ko")).then(|| n.replace('-', "_"))
}

/// Módulos que carga una resolución de dependencias (`modprobe --show-depends`: líneas «insmod /ruta/modulo.ko.xz»).
pub fn parsear_dependencias(salida: &str) -> Vec<String> {
    salida
        .lines()
        .filter_map(|l| l.trim().strip_prefix("insmod "))
        .filter_map(|r| modulo_de_ruta(r.split_whitespace().next()?))
        .collect()
}

fn sin_compresion(ruta: &str) -> &str {
    COMPRESIONES
        .iter()
        .find_map(|s| ruta.strip_suffix(s))
        .unwrap_or(ruta)
}

fn es_patron(p: &str) -> bool {
    p.contains(['*', '?', '['])
}

/// Comparación con comodines `*` (cualquier cosa, también «/») y `?` (un carácter).
pub fn coincide(patron: &[u8], texto: &[u8]) -> bool {
    match (patron.first(), texto.first()) {
        (None, None) => true,
        (Some(b'*'), _) => {
            coincide(&patron[1..], texto) || (!texto.is_empty() && coincide(patron, &texto[1..]))
        }
        (Some(b'?'), Some(_)) => coincide(&patron[1..], &texto[1..]),
        (Some(a), Some(b)) if a == b => coincide(&patron[1..], &texto[1..]),
        _ => false,
    }
}

/// Conjunto de lo que reclaman unos módulos: nombres exactos (búsqueda rápida) y patrones con comodines.
#[derive(Default)]
pub struct Reclamado {
    exactos: HashSet<String>,
    patrones: Vec<String>,
}

impl Reclamado {
    pub fn de(lista: &[String]) -> Self {
        let mut r = Reclamado::default();
        for p in lista
            .iter()
            .map(|p| p.trim().trim_start_matches('/'))
            .filter(|p| !p.is_empty())
        {
            if es_patron(p) {
                if !r.patrones.iter().any(|x| x == p) {
                    r.patrones.push(p.to_string());
                }
            } else {
                r.exactos.insert(p.to_string());
            }
        }
        r
    }
    /// ¿Reclama este archivo (ruta relativa a /lib/firmware, con o sin la extensión de compresión)?
    pub fn reclama(&self, ruta: &str) -> bool {
        let limpia = sin_compresion(ruta);
        self.exactos.contains(ruta)
            || self.exactos.contains(limpia)
            || self.patrones.iter().any(|p| {
                coincide(p.as_bytes(), ruta.as_bytes()) || coincide(p.as_bytes(), limpia.as_bytes())
            })
    }
}

/// Archivos de firmware (rutas relativas) que se pueden quitar: los que reclama algún módulo del kernel y ninguno de los del hardware presente.
pub fn firmware_a_quitar(
    todos: &Reclamado,
    presentes: &Reclamado,
    existentes: &[String],
) -> Vec<String> {
    existentes
        .iter()
        .filter(|f| todos.reclama(f) && !presentes.reclama(f))
        .cloned()
        .collect()
}

fn listar(base: &Path, dir: &Path, salida: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            listar(base, &e.path(), salida);
        } else if let Ok(rel) = e.path().strip_prefix(base) {
            salida.push(rel.to_string_lossy().into_owned());
        }
    }
}

/// Carpeta de firmware de un sistema (Debian con /usr unificado: `usr/lib/firmware`).
pub fn carpeta_firmware(raiz: &Path) -> Option<PathBuf> {
    ["usr/lib/firmware", "lib/firmware"]
        .iter()
        .map(|r| raiz.join(r))
        .find(|p| p.is_dir())
}

/// Quita de `raiz` el firmware que sobra según lo reclamado por todos los módulos y por los del hardware presente. Devuelve cuántos archivos y bytes.
pub fn podar_firmware(raiz: &Path, todos: &[String], presentes: &[String]) -> R<(usize, u64)> {
    let base = carpeta_firmware(raiz).ok_or("El sistema no tiene carpeta de firmware.")?;
    let mut existentes = Vec::new();
    listar(&base, &base, &mut existentes);
    let (todos, presentes) = (Reclamado::de(todos), Reclamado::de(presentes));
    let (mut n, mut bytes) = (0usize, 0u64);
    for f in firmware_a_quitar(&todos, &presentes, &existentes) {
        let ruta = base.join(&f);
        let tam = fs::symlink_metadata(&ruta).map(|m| m.len()).unwrap_or(0);
        if fs::remove_file(&ruta).is_ok() {
            n += 1;
            bytes += tam;
        }
    }
    // Carpetas que quedaron vacías (de abajo hacia arriba; remove_dir falla si no están vacías, y está bien).
    let mut dirs: Vec<PathBuf> = Vec::new();
    fn carpetas(d: &Path, v: &mut Vec<PathBuf>) {
        if let Ok(rd) = fs::read_dir(d) {
            for e in rd.flatten() {
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    carpetas(&e.path(), v);
                    v.push(e.path());
                }
            }
        }
    }
    carpetas(&base, &mut dirs);
    for d in dirs {
        let _ = fs::remove_dir(d);
    }
    Ok((n, bytes))
}

// ------------------------------------------------------------------ detección en el sistema en marcha

fn salida(prog: &str, args: &[&str]) -> Option<String> {
    // Aunque la orden termine con error (modinfo falla si uno de los módulos de la tanda no existe) lo que alcanzó a decir sirve.
    let o = Command::new(prog)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Los `modalias` de todos los dispositivos que ve el kernel (PCI, USB, ACPI, plataforma…).
fn modalias_del_hardware() -> BTreeSet<String> {
    let mut s = BTreeSet::new();
    let Ok(buses) = fs::read_dir("/sys/bus") else {
        return s;
    };
    for bus in buses.flatten() {
        let Ok(devs) = fs::read_dir(bus.path().join("devices")) else {
            continue;
        };
        for d in devs.flatten() {
            if let Ok(a) = fs::read_to_string(d.path().join("modalias")) {
                let a = a.trim();
                if !a.is_empty() && a.len() < 512 {
                    s.insert(a.to_string());
                }
            }
        }
    }
    s
}

fn release() -> Option<String> {
    fs::read_to_string("/proc/sys/kernel/osrelease")
        .ok()
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty())
}

/// ¿El procesador es AMD? (`vendor_id : AuthenticAMD` en /proc/cpuinfo.)
pub fn es_amd(cpuinfo: &str) -> bool {
    cpuinfo
        .lines()
        .any(|l| l.starts_with("vendor_id") && l.contains("AuthenticAMD"))
}

/// Controladores cuyo firmware se conserva siempre, aunque su hardware no se haya detectado. Con un procesador AMD (sobre todo los que traen gráficos integrados, como los
/// Athlon «G», Ryzen «G» o «U») la tarjeta integrada puede estar apagada en la BIOS al instalar y activarse después: sin su firmware no arrancaría.
pub fn siempre_presentes(cpuinfo: &str) -> Vec<&'static str> {
    if es_amd(cpuinfo) {
        vec!["amdgpu", "radeon"]
    } else {
        Vec::new()
    }
}

/// Módulos que atienden el hardware presente, con sus dependencias, más los que ya están cargados y los que se piden conservar siempre.
fn modulos_del_hardware(aliases: &BTreeSet<String>, siempre: &[&str]) -> BTreeSet<String> {
    let mut base: BTreeSet<String> = BTreeSet::new();
    base.extend(siempre.iter().map(|m| m.to_string()));
    for a in aliases {
        if let Some(o) = salida("modprobe", &["-R", a]) {
            base.extend(
                o.lines()
                    .map(|l| l.trim().replace('-', "_"))
                    .filter(|l| !l.is_empty()),
            );
        }
    }
    if let Ok(m) = fs::read_to_string("/proc/modules") {
        base.extend(
            m.lines()
                .filter_map(|l| l.split_whitespace().next())
                .map(String::from),
        );
    }
    let mut todos = base.clone();
    for m in &base {
        if let Some(o) = salida("modprobe", &["--show-depends", m]) {
            todos.extend(parsear_dependencias(&o));
        }
    }
    todos
}

/// Firmware que declaran unos módulos (por nombre o por ruta), de a tandas para no pasarse del largo de la línea de comandos.
fn firmware_de(modulos: &[String]) -> Vec<String> {
    let mut v = Vec::new();
    for tanda in modulos.chunks(150) {
        let args: Vec<&str> = ["-F", "firmware"]
            .into_iter()
            .chain(tanda.iter().map(String::as_str))
            .collect();
        if let Some(o) = salida("modinfo", &args) {
            v.extend(
                o.lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty()),
            );
        }
    }
    v
}

/// Todos los módulos del kernel (rutas de `modules.dep`).
fn todos_los_modulos(rel: &str) -> Vec<String> {
    let dir = format!("/lib/modules/{rel}");
    fs::read_to_string(format!("{dir}/modules.dep"))
        .map(|t| {
            t.lines()
                .filter_map(|l| l.split(':').next())
                .map(|r| format!("{dir}/{r}"))
                .collect()
        })
        .unwrap_or_default()
}

/// Detecta el hardware de este equipo y quita del sistema copiado en `raiz` el firmware que no necesita. Si algo falla en la detección, no quita nada.
pub fn podar_segun_hardware(raiz: &Path) -> R<(usize, u64)> {
    let rel = release().ok_or("No se pudo saber la versión del kernel.")?;
    let aliases = modalias_del_hardware();
    if aliases.len() < 3 {
        return Err("No se pudo detectar el hardware.".into());
    }
    let siempre = siempre_presentes(&fs::read_to_string("/proc/cpuinfo").unwrap_or_default());
    let presentes = modulos_del_hardware(&aliases, &siempre);
    if presentes.is_empty() {
        return Err("No se pudo saber qué controladores usa este hardware.".into());
    }
    let presentes_fw = firmware_de(&presentes.iter().cloned().collect::<Vec<_>>());
    let todos_fw = firmware_de(&todos_los_modulos(&rel));
    // Si el firmware de «todos» salió vacío, modinfo no funcionó: no se arriesga nada.
    if todos_fw.is_empty() {
        return Err("No se pudo leer el firmware que declaran los módulos.".into());
    }
    podar_firmware(raiz, &todos_fw, &presentes_fw)
}

/// Solo lectura: qué se quitaría de `raiz` con el hardware de este equipo, sin borrar nada (para ver y diagnosticar: `solh-admin instalar hardware`).
pub fn simular(raiz: &Path) -> R<String> {
    let rel = release().ok_or("No se pudo saber la versión del kernel.")?;
    let t0 = std::time::Instant::now();
    let aliases = modalias_del_hardware();
    let siempre = siempre_presentes(&fs::read_to_string("/proc/cpuinfo").unwrap_or_default());
    let presentes = modulos_del_hardware(&aliases, &siempre);
    let presentes_fw = firmware_de(&presentes.iter().cloned().collect::<Vec<_>>());
    let todos_fw = firmware_de(&todos_los_modulos(&rel));
    let base = carpeta_firmware(raiz).ok_or("El sistema no tiene carpeta de firmware.")?;
    let mut existentes = Vec::new();
    listar(&base, &base, &mut existentes);
    let (todos, pres) = (Reclamado::de(&todos_fw), Reclamado::de(&presentes_fw));
    let quitar = firmware_a_quitar(&todos, &pres, &existentes);
    let (mut bytes, mut por_marca) = (
        0u64,
        std::collections::BTreeMap::<String, (usize, u64)>::new(),
    );
    for f in &quitar {
        let tam = fs::symlink_metadata(base.join(f))
            .map(|m| m.len())
            .unwrap_or(0);
        bytes += tam;
        let e = por_marca
            .entry(f.split('/').next().unwrap_or("").to_string())
            .or_default();
        e.0 += 1;
        e.1 += tam;
    }
    let mut grandes: Vec<_> = por_marca.into_iter().collect();
    grandes.sort_by_key(|g| std::cmp::Reverse(g.1 .1));
    let mut s = format!("dispositivos (modalias): {}\nmódulos del hardware presente (con dependencias): {}\nfirmware que reclaman esos módulos: {} patrones; de todos los módulos: {}\nfirmware instalado: {} archivos\nSE QUITARÍA: {} archivos, {} MB (en {} ms)\nlas carpetas que más pesan:\n", aliases.len(), presentes.len(), presentes_fw.len(), todos_fw.len(), existentes.len(), quitar.len(), bytes >> 20, t0.elapsed().as_millis());
    for (marca, (n, b)) in grandes.iter().take(12) {
        s.push_str(&format!(
            "  {marca:<22} {n:>5} archivos {:>6} MB\n",
            b >> 20
        ));
    }
    Ok(s)
}

