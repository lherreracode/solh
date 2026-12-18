use super::*;
use crate::portable::Paquete;

/// Política única de GPU: QEMU ofrece 3D (virtio-*-gl + `gl=on`) solo cuando se pidió con `gpu: 3d` o con
/// `auto` en Linux, que es donde hay virgl. El invitado detecta `/dev/dri/renderD*` y el visor (WebKitGTK) usa
/// virgl si el nodo existe y dibuja en software si no. Así `gl=on` siempre implica aceleración y `gl=off` software;
/// nunca se paga 3D en el anfitrión para luego dibujar en software en el invitado (ni al revés).
pub fn usar_gl(graphics: bool, gpu: &str, so: &str) -> bool {
    graphics && (gpu == "3d" || (gpu == "auto" && so == "Linux"))
}

#[cfg(test)]
pub fn principal(args: &[String], s: &mut dyn Sistema) -> R<i32> {
    principal_con_paquete(args, s, None)
}

pub fn principal_con_paquete(
    args: &[String],
    s: &mut dyn Sistema,
    paquete: Option<&Paquete>,
) -> R<i32> {
    let o: Opciones = opciones::analizar(args)?;
    if o.ayuda {
        s.imprimir(opciones::AYUDA);
        return Ok(0);
    }
    let base = raiz_proyecto(s);
    let ruta_config = o
        .config
        .clone()
        .or_else(|| paquete.is_none().then(|| base.join("solh.json")));
    let mut cfg = config::cargar(ruta_config.as_deref())?;
    let so = s.so();
    aplicar_opciones(&o, &mut cfg, paquete, so)?;
    let display = if cfg.display == "auto" {
        if so == "Darwin" {
            "cocoa".to_string()
        } else {
            "gtk".to_string()
        }
    } else {
        cfg.display.clone()
    };
    let estado_base = directorio_estado_base(s, paquete, &cfg);
    let bundle_ruta = || {
        cfg.image_dir.clone().map(PathBuf::from).unwrap_or_else(|| {
            ruta_imagen(
                &base,
                s.variable("SOLH_IMAGENES"),
                &format!("{}-kiosk", s.arquitectura().unwrap_or("amd64")),
            )
        })
    };
    let bundle = paquete.map(Paquete::imagen).unwrap_or_else(|| {
        let ruta = bundle_ruta();
        ruta.canonicalize().unwrap_or(ruta)
    });
    if !bundle.join("manifest.json").is_file() {
        if so == "Darwin" {
            return Err(format!("Falta la imagen SOLH en {}. Copiar la imagen construida en Linux o usar --image-dir.", bundle.display()));
        }
        return Err(format!(
            "Falta la imagen SOLH en {}. Ejecutar ./construir.sh primero.",
            bundle.display()
        ));
    }
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(bundle.join("manifest.json")).map_err(e)?)
            .map_err(|x| format!("manifest.json no es JSON válido: {x}"))?;
    // La verificación completa lee la imagen entera (varios GB). Se guarda un sello por id de manifiesto y se repite
    // solo si cambia el tamaño, la fecha o el inodo de algún archivo, o si se pide --verificar.
    let cache_verificacion = ruta_cache_verificacion(s, so);
    let sumas = !(o.dev_update || o.listar_instancias || o.borrar_instancia.is_some());
    verificar(
        &bundle,
        &manifest,
        sumas,
        cache_verificacion.as_deref(),
        o.verificar,
    )?;
    if cfg.graphics && manifest["profile"] != "kiosk" {
        return Err(
            "La imagen seleccionada no contiene el perfil kiosk. Construirla con ./construir.sh."
                .into(),
        );
    }
    let arch = manifest["arch"].as_str().unwrap_or("amd64").to_string();
    let nativa = Some(arch.as_str()) == s.arquitectura();
    let desarrollo = o.dev || o.dev_update;
    let id = manifest["id"].as_str().unwrap_or("").to_string();
    if o.listar_instancias || o.borrar_instancia.is_some() {
        return gestionar_instancias(s, &estado_base, &id, o.borrar_instancia.as_deref());
    }
    let (mut estado, mut runtime, mut shell) =
        (estado_base.join(&id), PathBuf::new(), PathBuf::new());
    if desarrollo {
        if so != "Linux" || !nativa || cfg.ephemeral || !cfg.graphics {
            return Err("El modo desarrollo requiere Linux, una imagen nativa y una sesión gráfica persistente.".into());
        }
        if manifest["dev_runtime"] != 1 {
            return Err(
                "La imagen todavía no admite desarrollo. Ejecutar ./construir.sh una vez.".into(),
            );
        }
        shell = base.join("profiles/kiosk/shell");
        if !shell.join("index.html").is_file() {
            return Err("El modo desarrollo requiere el proyecto SOLH completo.".into());
        }
        estado = estado_base.join("dev").join(&id);
        runtime = estado.join("runtime");
        if o.dev_update {
            if o.dry_run {
                return Err("--dry-run solo se puede usar para un arranque.".into());
            }
            if !runtime.join("actual").is_file() {
                return Err("Primero arrancar la VM con ./solh.sh --dev.".into());
            }
            publicar_runtime(s, &base, &runtime)?;
            s.imprimir("Actualización lista. La sesión gráfica de desarrollo se reinicia automáticamente si está abierta.");
            return Ok(0);
        }
    }
    let mut accel = if cfg.accel == "auto" {
        aceleracion(so, nativa, s.kvm_disponible()).to_string()
    } else {
        cfg.accel.clone()
    };
    if !nativa && accel != "tcg" {
        return Err(
            "La aceleración por hardware requiere una imagen de la misma arquitectura.".into(),
        );
    }
    if paquete.is_none() && cfg.graphics && accel == "tcg" && cfg.accel == "auto" {
        return Err("No hay aceleración por hardware disponible. El escritorio en emulación TCG sería muy lento. En Linux ejecutar sudo ./scripts/habilitar-kvm.sh y volver a iniciar sesión. Para una prueba lenta explícita: --accel tcg.".into());
    }
    let binario = format!(
        "qemu-system-{}",
        if arch == "arm64" { "aarch64" } else { "x86_64" }
    );
    let mut qemu_dir = cfg.qemu_dir.clone();
    if paquete.is_none() && so == "Windows" {
        qemu_dir = if o.preparar_windows && !o.dry_run {
            Some(
                preparar_qemu_windows(s, &binario, qemu_dir.as_deref())?
                    .display()
                    .to_string(),
            )
        } else {
            qemu_en_windows(s, &binario, qemu_dir.as_deref())
                .map(|d| d.display().to_string())
                .or(qemu_dir)
        };
    }
    if paquete.is_none()
        && so == "Darwin"
        && o.preparar_macos
        && !(o.dry_run || qemu_dir.is_some())
        && !(s.buscar(&binario).is_some() && s.buscar("qemu-img").is_some())
    {
        let c = s.ejecutar(
            &[
                "sh".into(),
                base.join("scripts/macos-dependencias.sh")
                    .display()
                    .to_string(),
                "qemu".into(),
            ],
            &[],
        )?;
        if c != 0 {
            return Err(format!("La instalación de QEMU falló (código {c})."));
        }
    }
    let buscar = |s: &dyn Sistema, nombre| match paquete {
        Some(paquete) => paquete.programa(nombre, so),
        None => programa(s, nombre, qemu_dir.as_deref()),
    };
    let qemu = buscar(s, &binario)?;
    let firmware = paquete.map(|p| p.firmware().display().to_string());
    if cfg.accel == "auto" && accel != "tcg" {
        if let Some(firmware) = &firmware {
            let maquina = cfg
                .machine
                .get(&arch)
                .map(String::as_str)
                .unwrap_or_default();
            if !o.dry_run && !s.probar_acelerador(&qemu, &accel, maquina, firmware) {
                accel = "tcg".into();
            }
        }
    }
    if cfg.graphics && cfg.audio == "auto" {
        cfg.audio = resolver_audio(s, &qemu);
    }
    let mut disco = if cfg.ephemeral {
        bundle.join("base.qcow2")
    } else {
        estado.join("system.qcow2")
    };
    let gl = usar_gl(cfg.graphics, &cfg.gpu, so);
    let armar = |disco: &Path, efimera: bool| -> Vec<String> {
        let mut a = vec![qemu.clone()];
        if let Some(firmware) = &firmware {
            a.extend(["-L".into(), firmware.clone()]);
        }
        a.extend(comando(
            &arch,
            &accel,
            &bundle.join("vmlinuz"),
            &bundle.join("initrd.img"),
            disco,
            cfg.memory_mib,
            cfg.cpus,
            efimera,
            cfg.graphics,
            &display,
            gl,
            &cfg,
        ));
        a
    };
    let mut args_qemu = armar(&disco, cfg.ephemeral);
    if o.dev {
        args_desarrollo(&mut args_qemu, &shell, &runtime);
    }
    // Lo que se comparte con el anfitrión (solo Linux: virtfs, el globo de memoria y usb-host no existen o no sirven en el QEMU de Windows ni de macOS).
    //  - la memoria que la VM libera vuelve al anfitrión; sin el globo QEMU solo crece hasta el tope de -m;
    //  - el home del anfitrión, siempre, en ~/Anfitrion;
    let compartir_home = if paquete.is_none() && so == "Linux" && cfg.graphics {
        s.variable("HOME")
            .map(PathBuf::from)
            .filter(|h| h.is_absolute() && h.is_dir())
    } else {
        None
    };
    let compartir = |a: &mut Vec<String>| {
        if so == "Linux" {
            a.extend([
                "-device".to_string(),
                "virtio-balloon-pci,free-page-reporting=on,deflate-on-oom=on".to_string(),
            ]);
        }
        if let Some(h) = compartir_home.as_ref() {
            args_home_anfitrion(a, h);
        }
    };
    compartir(&mut args_qemu);
    if o.dry_run {
        s.imprimir(
            &serde_json::to_string_pretty(&json!({"accelerator": accel, "command": args_qemu}))
                .map_err(e)?,
        );
        return Ok(0);
    }
    let mut _temporal = Temporal(None);
    if cfg.ephemeral {
        // Superposición explícita: evita que -snapshot escriba en el directorio temporal del anfitrión.
        let dir = std::env::temp_dir().join(format!(
            "solh-session-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        std::fs::create_dir_all(&dir).map_err(e)?;
        _temporal = Temporal(Some(dir.clone()));
        estado = dir.clone();
        disco = dir.join("system.qcow2");
        let img = buscar(s, "qemu-img")?;
        crear_superposicion(
            s,
            &img,
            &bundle.join("base.qcow2").display().to_string(),
            &disco,
            "el disco temporal",
        )?;
        args_qemu = armar(&disco, false);
        compartir(&mut args_qemu);
    }
    let reemplazo = if paquete.is_none() && !cfg.ephemeral && !desarrollo {
        // No borrar discos si faltan las herramientas necesarias para crear la VM nueva.
        buscar(s, "qemu-img")?;
        Some(reservar_reemplazo(s, &estado_base, &estado, &disco)?)
    } else {
        None
    };
    std::fs::create_dir_all(&estado).map_err(e)?;
    if paquete.is_some()
        && !cfg.ephemeral
        && (estado.symlink_metadata().is_ok_and(|m| !m.is_dir())
            || (disco.symlink_metadata().is_ok() && !es_instancia(&estado)))
    {
        return Err(format!(
            "Ruta de datos portable inválida: {}",
            estado.display()
        ));
    }
    let candado_ruta = estado.join("running.lock");
    std::fs::create_dir(&candado_ruta).map_err(|_| format!("Esta instancia está en uso. Si hubo un cierre abrupto, comprobar que QEMU terminó antes de borrar: {}", candado_ruta.display()))?;
    let _candado = Candado(candado_ruta);
    if o.dev {
        std::fs::create_dir_all(&runtime).map_err(e)?;
        if !runtime.join("actual").is_file() {
            publicar_runtime(s, &base, &runtime)?;
        }
    }
    if !cfg.ephemeral && !disco.exists() {
        let img = buscar(s, "qemu-img")?;
        // El arranque normal borra la instancia anterior y crea la superposición contra la base del paquete: copiarla
        // sería escribir varios GB en cada inicio. El modo de desarrollo conserva su copia local para que sus datos
        // sigan siendo coherentes aunque se reconstruya el paquete.
        let respaldo = if desarrollo {
            let respaldo = estado.join("base.qcow2");
            if !respaldo.exists() {
                let parcial = estado.join("base.partial");
                std::fs::copy(bundle.join("base.qcow2"), &parcial).map_err(e)?;
                std::fs::rename(&parcial, &respaldo).map_err(e)?;
            }
            respaldo
        } else {
            bundle.join("base.qcow2")
        };
        let respaldo = paquete
            .map(|p| p.respaldo().to_string())
            .unwrap_or_else(|| respaldo.display().to_string());
        let destino = if paquete.is_some() {
            estado.join("system.partial")
        } else {
            disco.clone()
        };
        if paquete.is_some() && destino.symlink_metadata().is_ok() {
            std::fs::remove_file(&destino).map_err(e)?;
        }
        crear_superposicion(s, &img, &respaldo, &destino, "el disco")?;
        if paquete.is_some() {
            std::fs::rename(&destino, &disco).map_err(e)?;
        }
    }
    s.imprimir(&format!(
        "SOLH | {accel} | usuario: solh | apagar: sudo poweroff"
    ));
    if !cfg.graphics {
        s.imprimir("Monitor QEMU: Ctrl+A, C. Salida forzada: Ctrl+A, X (puede perder datos).");
    }
    if accel == "tcg" {
        s.imprimir("Sin aceleración por hardware: emulación TCG, de menor rendimiento.");
    }
    drop(reemplazo);
    let entorno: Vec<(String, String)> = cfg
        .gdk_backend
        .iter()
        .map(|g| ("GDK_BACKEND".to_string(), g.clone()))
        .collect(); // backend gráfico de la ventana de QEMU en el anfitrión
    let codigo = s.ejecutar(&args_qemu, &entorno)?;
    if codigo != 0 {
        eprintln!("QEMU no pudo completar el arranque. Revisar su error, disponibilidad del acelerador y que la VM no esté abierta. Para emular: --accel tcg.");
    }
    Ok(codigo)
}

/// Aplica las opciones de la línea de órdenes sobre la configuración y valida el resultado. En el paquete portable fija
/// los valores propios del paquete (QEMU incluido, sin GPU 3D) y rechaza las opciones que lo contradicen.
fn aplicar_opciones(o: &Opciones, cfg: &mut Cfg, paquete: Option<&Paquete>, so: &str) -> R<()> {
    if paquete.is_some() {
        if o.dev
            || o.dev_update
            || o.preparar_windows
            || o.preparar_macos
            || o.image_dir.is_some()
            || o.state_dir.is_some()
            || o.qemu_dir.is_some()
            || cfg.image_dir.is_some()
            || cfg.state_dir.is_some()
            || cfg.qemu_dir.is_some()
        {
            return Err(
                "El paquete portable trae su propio QEMU y arranca la imagen incluida.".into(),
            );
        }
        cfg.fullscreen = false;
        cfg.gpu = "2d".into();
        cfg.display = if so == "Darwin" { "cocoa" } else { "sdl" }.into();
    }
    if let Some(v) = o.graphics {
        cfg.graphics = v
    }
    if let Some(v) = o.fullscreen {
        cfg.fullscreen = v
    }
    if let Some(v) = &o.display {
        cfg.display = v.clone()
    }
    if let Some(v) = &o.gpu {
        cfg.gpu = v.clone()
    }
    if let Some(v) = &o.audio {
        cfg.audio = v.clone()
    }
    if let Some(v) = o.memory {
        cfg.memory_mib = v
    }
    if let Some(v) = o.cpus {
        cfg.cpus = v
    }
    if let Some(v) = o.monitores {
        if !(1..=4).contains(&v) {
            return Err("--monitores debe estar entre 1 y 4.".into());
        }
        cfg.monitores = v
    }
    if let Some(v) = &o.accel {
        cfg.accel = v.clone()
    }
    if let Some(v) = o.ephemeral {
        cfg.ephemeral = v
    }
    if let Some(v) = &o.image_dir {
        cfg.image_dir = Some(v.display().to_string())
    }
    if let Some(v) = &o.state_dir {
        cfg.state_dir = Some(v.display().to_string())
    }
    if let Some(v) = &o.qemu_dir {
        cfg.qemu_dir = Some(v.clone())
    }
    if cfg.memory_mib < 256 || cfg.cpus < 1 {
        return Err("Usar al menos 256 MiB y una CPU.".into());
    }
    Ok(())
}

/// Carpeta donde viven las instancias: la del paquete, `state_dir` o `~/.local/share/SOLH` (`%LOCALAPPDATA%\SOLH` en Windows).
fn directorio_estado_base(s: &dyn Sistema, paquete: Option<&Paquete>, cfg: &Cfg) -> PathBuf {
    paquete
        .map(Paquete::datos)
        .or_else(|| cfg.state_dir.clone().map(PathBuf::from))
        .unwrap_or_else(|| {
            s.variable("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    s.variable("HOME")
                        .map(|h| Path::new(&h).join(".local/share"))
                        .unwrap_or_default()
                })
                .join("SOLH")
        })
}

/// Dónde se guardan los sellos de verificación de la imagen (`None` si no hay dónde).
fn ruta_cache_verificacion(s: &dyn Sistema, so: &str) -> Option<PathBuf> {
    if so == "Windows" {
        s.variable("LOCALAPPDATA").map(|p| {
            Path::new(&p)
                .join("SOLH")
                .join("Cache")
                .join("verificacion")
        })
    } else {
        s.variable("XDG_CACHE_HOME")
            .map(|p| Path::new(&p).join("solh").join("verificacion"))
            .or_else(|| {
                s.variable("HOME").map(|h| {
                    Path::new(&h)
                        .join(".cache")
                        .join("solh")
                        .join("verificacion")
                })
            })
    }
}

/// Crea con `qemu-img` un disco qcow2 que escribe encima de `respaldo` (que no se modifica).
fn crear_superposicion(
    s: &mut dyn Sistema,
    img: &str,
    respaldo: &str,
    destino: &Path,
    que: &str,
) -> R<()> {
    let c = s.ejecutar(
        &[
            img.to_string(),
            "create".into(),
            "-f".into(),
            "qcow2".into(),
            "-F".into(),
            "qcow2".into(),
            "-b".into(),
            respaldo.to_string(),
            destino.display().to_string(),
        ],
        &[],
    )?;
    if c != 0 {
        return Err(format!("qemu-img no pudo crear {que} (código {c})."));
    }
    Ok(())
}

/// Reserva el reemplazo de la instancia: toma el candado, comprueba que la ruta y el disco anteriores sean los de una
/// instancia (nunca se borra otra cosa) y que no esté en uso, y limpia lo anterior. El candado vive mientras se arma la nueva.
fn reservar_reemplazo(
    s: &mut dyn Sistema,
    estado_base: &Path,
    estado: &Path,
    disco: &Path,
) -> R<Candado> {
    std::fs::create_dir_all(estado_base).map_err(e)?;
    let ruta = estado_base.join("reemplazo.lock");
    std::fs::create_dir(&ruta).map_err(|error| {
        format!(
            "No se pudo reservar el reemplazo en {}: {error}",
            ruta.display()
        )
    })?;
    let candado = Candado(ruta);
    if estado.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
        return Err(format!(
            "La ruta de la instancia no es un directorio real: {}",
            estado.display()
        ));
    }
    if disco.symlink_metadata().is_ok() && !es_instancia(estado) {
        return Err(format!(
            "El disco anterior está incompleto: {}",
            estado.display()
        ));
    }
    let lock_actual = estado.join("running.lock");
    match lock_actual.symlink_metadata() {
        Ok(_) => return Err(format!("Esta instancia está en uso. Si hubo un cierre abrupto, comprobar que QEMU terminó antes de borrar: {}", lock_actual.display())),
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(e(error)),
        Err(_) => {}
    }
    limpiar_para_arranque(s, estado_base)?;
    Ok(candado)
}

/// Dónde está la imagen: la imagen vive fuera de solh/. Orden: `SOLH_IMAGENES`, `../imagenes` junto a la carpeta del proyecto y, por compatibilidad,
/// la carpeta `images/` de antes. Se usa la primera que ya tenga la imagen; si ninguna la tiene, la nueva (para que el error nombre la ruta correcta).
pub(crate) fn ruta_imagen(base: &Path, env: Option<String>, nombre: &str) -> PathBuf {
    let candidatas: Vec<PathBuf> = [
        env.filter(|v| !v.is_empty()).map(PathBuf::from),
        Some(base.join("..").join("imagenes")),
        Some(base.join("images")),
    ]
    .into_iter()
    .flatten()
    .map(|d| d.join(nombre))
    .collect();
    candidatas
        .iter()
        .find(|c| c.join("manifest.json").is_file())
        .cloned()
        .unwrap_or_else(|| candidatas[0].clone())
}

