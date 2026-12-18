use super::*;

// ---------------------------------------------------------------- modo desarrollo
pub fn args_desarrollo(args: &mut Vec<String>, shell: &Path, runtime: &Path) {
    for (etiqueta, ruta) in [("solh-shell", shell), ("solh-runtime", runtime)] {
        args.extend([
            "-virtfs".to_string(),
            format!(
                "local,path={},mount_tag={etiqueta},security_model=none,readonly=on",
                escapar_coma(ruta)
            ),
        ]);
    }
    if let Some(i) = args.iter().position(|a| a == "-append") {
        args[i + 1].push_str(" solh.dev=1");
    }
}

/// Comparte el home del anfitrión con la VM (etiqueta `solh-anfitrion`; la imagen lo monta en `~/Anfitrion`). Lectura y escritura, con los permisos del usuario que lanza QEMU.
pub fn args_home_anfitrion(args: &mut Vec<String>, home: &Path) {
    args.extend([
        "-virtfs".to_string(),
        format!(
            "local,path={},mount_tag=solh-anfitrion,security_model=none",
            escapar_coma(home)
        ),
    ]);
}

/// Permisos de Unix (el modo desarrollo es solo de Linux; en otros sistemas no hace nada).
pub(crate) fn poner_modo(ruta: &Path, modo: u32) -> R<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(ruta, std::fs::Permissions::from_mode(modo)).map_err(e)?;
    }
    let _ = (ruta, modo);
    Ok(())
}

pub(crate) fn copiar_ejecutable(origen: &Path, destino: &Path, modo: u32) -> R<()> {
    std::fs::copy(origen, destino)
        .map_err(|x| format!("No se pudo copiar {}: {x}", origen.display()))?;
    poner_modo(destino, modo)
}

/// Compila solhd, solh-sesion y solh-visor (la ventana del escritorio) y publica una «generación» nueva en la carpeta compartida con la VM, con la configuración y el tema
/// de labwc (`labwc/`). Las sesiones activas conservan la suya hasta que termina labwc.
pub fn publicar_runtime(s: &mut dyn Sistema, base: &Path, runtime: &Path) -> R<()> {
    let cargo = s
        .buscar("cargo")
        .ok_or("Para actualizar el entorno de desarrollo hace falta cargo.")?
        .display()
        .to_string();
    for (carpeta, binario) in [
        ("solhd", "solhd"),
        ("sesion", "solh-sesion"),
        ("visor", "solh-visor"),
    ] {
        let manifiesto = base.join(carpeta).join("Cargo.toml");
        let destino = base.join(carpeta).join("target");
        let c = s.ejecutar(
            &[
                cargo.clone(),
                "build".into(),
                "--release".into(),
                "--manifest-path".into(),
                manifiesto.display().to_string(),
                "--target-dir".into(),
                destino.display().to_string(),
            ],
            &[],
        )?;
        if c != 0 {
            return Err(format!("La compilación de {binario} falló (código {c})."));
        }
    }
    let perfil = base.join("profiles").join("kiosk");
    let nombre = format!(
        "runtime-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos())
    );
    let release = runtime.join(&nombre);
    std::fs::create_dir(&release).map_err(e)?;
    let r = (|| -> R<()> {
        copiar_ejecutable(
            &base.join("solhd/target/release/solhd"),
            &release.join("solhd"),
            0o755,
        )?;
        copiar_ejecutable(
            &base.join("sesion/target/release/solh-sesion"),
            &release.join("solh-sesion"),
            0o755,
        )?;
        copiar_ejecutable(
            &base.join("visor/target/release/solh-visor"),
            &release.join("solh-visor"),
            0o755,
        )?;
        // Configuración de labwc (`labwc -C <generación>/labwc`) y su tema, que la sesión enlaza en ~/.themes/SOLH/openbox-3 al arrancar (en la imagen va en
        // /usr/share/themes/SOLH/openbox-3: labwc usa el formato de temas de Openbox).
        let labwc = release.join("labwc");
        let tema = labwc.join("tema");
        std::fs::create_dir_all(&tema).map_err(e)?;
        for archivo in ["rc.xml", "themerc-override"] {
            copiar_ejecutable(
                &perfil.join("labwc").join(archivo),
                &labwc.join(archivo),
                0o644,
            )?;
        }
        for entrada in std::fs::read_dir(perfil.join("labwc/tema"))
            .map_err(e)?
            .flatten()
        {
            copiar_ejecutable(&entrada.path(), &tema.join(entrada.file_name()), 0o644)?;
        }
        poner_modo(&tema, 0o755)?;
        poner_modo(&labwc, 0o755)?;
        poner_modo(&release, 0o755)?;
        let marca = release.join(".publicando");
        std::fs::write(&marca, format!("{nombre}\n")).map_err(e)?;
        std::fs::rename(marca, runtime.join("actual")).map_err(e)
    })();
    if r.is_err() {
        let _ = std::fs::remove_dir_all(&release);
    }
    r
}
