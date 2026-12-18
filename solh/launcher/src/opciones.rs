//! Opciones de la línea de comandos (las mismas del lanzador original). Sin dependencias: unas 15 opciones no justifican un analizador.
use crate::config::{ACCEL, AUDIO, DISPLAY, GPU};
use crate::sistema::R;
use std::path::PathBuf;

#[derive(Debug, Default, PartialEq)]
pub struct Opciones {
    pub ayuda: bool,
    pub config: Option<PathBuf>,
    pub image_dir: Option<PathBuf>,
    pub graphics: Option<bool>,
    pub fullscreen: Option<bool>,
    pub display: Option<String>,
    pub gpu: Option<String>,
    pub audio: Option<String>,
    pub state_dir: Option<PathBuf>,
    pub qemu_dir: Option<String>,
    pub preparar_windows: bool,
    pub preparar_macos: bool,
    pub memory: Option<i64>,
    pub cpus: Option<i64>,
    pub monitores: Option<i64>,
    pub accel: Option<String>,
    pub ephemeral: Option<bool>,
    pub dev: bool,
    pub dev_update: bool,
    pub dry_run: bool,
    pub verificar: bool,
    pub listar_instancias: bool,
    pub borrar_instancia: Option<String>,
}

pub const AYUDA: &str = "Uso: solh [opciones]\n\
Arranca una imagen SOLH ya construida con QEMU. Los valores salen de solh.json; las opciones de línea de comandos los sustituyen.\n\n\
  --config RUTA            Archivo de configuración (predeterminado: solh.json junto al proyecto)\n\
  --image-dir RUTA         Directorio de imagen (automático según arquitectura)\n\
  --graphics | --no-graphics       Ventana gráfica con GPU VirtIO (--no-graphics: solo consola serie)\n\
  --fullscreen | --no-fullscreen   Arrancar en pantalla completa o en una ventana\n\
  --display gtk|sdl|cocoa|auto     Backend de ventana QEMU\n\
  --gpu 3d|2d|auto         GPU virtual: 3d (virgl/OpenGL), 2d, o auto (3d en Linux)\n\
  --audio NOMBRE|auto|none Audio del anfitrión (auto o none para desactivarlo)\n\
  --state-dir RUTA         Dónde se guarda el disco personal\n\
  --qemu-dir RUTA          Directorio de QEMU y qemu-img\n\
  --memory MIB             RAM en MiB\n\
  --cpus N                 CPUs virtuales\n\
  --monitores N            Salidas de video de la VM (1 a 4) para probar varios monitores\n\
  --accel auto|kvm|hvf|whpx|tcg\n\
  --ephemeral | --no-ephemeral     Descarta los cambios de esta ejecución\n\
  --dev                    Arranca la VM de desarrollo con el escritorio del proyecto\n\
  --dev-update             Actualiza solhd, solh-sesion, solh-visor y labwc (config.) de la VM de desarrollo\n\
  --listar-instancias      Lista los discos persistentes y su estado\n\
  --borrar-instancia ID    Borra los datos de una instancia anterior apagada\n\
  --dry-run                Valida la imagen y muestra argumentos sin crear discos ni arrancar\n\
  --verificar              Recalcula las sumas de la imagen aunque la verificación esté en caché\n\
  -h, --help               Esta ayuda";

pub fn analizar(args: &[String]) -> R<Opciones> {
    let mut o = Opciones::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let (nombre, en_linea) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (a.clone(), None),
        };
        let mut valor = |n: &str| -> R<String> {
            en_linea
                .clone()
                .or_else(|| it.next().cloned())
                .ok_or_else(|| format!("La opción {n} necesita un valor."))
        };
        let elegir = |n: &str, v: String, permitidos: &[&str]| -> R<String> {
            if permitidos.contains(&v.as_str()) {
                Ok(v)
            } else {
                Err(format!(
                    "Valor no válido para {n}: '{v}' (usar {}).",
                    permitidos.join(", ")
                ))
            }
        };
        let entero = |n: &str, v: String| -> R<i64> {
            v.parse().map_err(|_| format!("{n} debe ser un entero."))
        };
        match nombre.as_str() {
            "-h" | "--help" => o.ayuda = true,
            "--config" => o.config = Some(valor("--config")?.into()),
            "--image-dir" => o.image_dir = Some(valor("--image-dir")?.into()),
            "--graphics" => o.graphics = Some(true),
            "--no-graphics" => o.graphics = Some(false),
            "--fullscreen" => o.fullscreen = Some(true),
            "--no-fullscreen" => o.fullscreen = Some(false),
            "--display" => {
                let v = valor("--display")?;
                o.display = Some(elegir("--display", v, &DISPLAY)?)
            }
            "--gpu" => {
                let v = valor("--gpu")?;
                o.gpu = Some(elegir("--gpu", v, &GPU)?)
            }
            "--audio" => {
                let v = valor("--audio")?;
                o.audio = Some(elegir("--audio", v, &AUDIO)?)
            }
            "--state-dir" => o.state_dir = Some(valor("--state-dir")?.into()),
            "--qemu-dir" => o.qemu_dir = Some(valor("--qemu-dir")?),
            "--preparar-windows" => o.preparar_windows = true,
            "--preparar-macos" => o.preparar_macos = true,
            "--memory" => {
                let v = valor("--memory")?;
                o.memory = Some(entero("--memory", v)?)
            }
            "--cpus" => {
                let v = valor("--cpus")?;
                o.cpus = Some(entero("--cpus", v)?)
            }
            "--monitores" => {
                let v = valor("--monitores")?;
                o.monitores = Some(entero("--monitores", v)?)
            }
            "--accel" => {
                let v = valor("--accel")?;
                o.accel = Some(elegir("--accel", v, &ACCEL)?)
            }
            "--ephemeral" => o.ephemeral = Some(true),
            "--no-ephemeral" => o.ephemeral = Some(false),
            "--dev" => o.dev = true,
            "--dev-update" => o.dev_update = true,
            "--listar-instancias" => o.listar_instancias = true,
            "--borrar-instancia" => o.borrar_instancia = Some(valor("--borrar-instancia")?),
            "--dry-run" => o.dry_run = true,
            "--verificar" => o.verificar = true,
            otro => return Err(format!("Opción no reconocida: {otro}. Usar --help.")),
        }
    }
    if o.dev && o.dev_update {
        return Err("--dev y --dev-update no se pueden usar juntas.".into());
    }
    if (o.listar_instancias || o.borrar_instancia.is_some())
        && (o.dev
            || o.dev_update
            || o.dry_run
            || (o.listar_instancias && o.borrar_instancia.is_some()))
    {
        return Err("Usar una sola acción de gestión de instancias.".into());
    }
    Ok(o)
}

