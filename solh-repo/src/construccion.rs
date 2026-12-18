use super::*;

// ---------------------------------------------------------------- construir

/// Copia un árbol conservando los permisos de cada archivo (sin setuid/setgid ni escritura para grupo y otros) y los enlaces simbólicos tal cual.
pub(super) fn copiar_arbol(origen: &Path, destino: &Path) -> R<()> {
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o755)
        .create(destino)
        .map_err(e)?;
    for x in fs::read_dir(origen).map_err(e)?.flatten() {
        let t = x.file_type().map_err(e)?;
        let hacia = destino.join(x.file_name());
        if t.is_symlink() {
            let objetivo = fs::read_link(x.path()).map_err(e)?;
            std::os::unix::fs::symlink(&objetivo, &hacia).map_err(e)?;
        } else if t.is_dir() {
            copiar_arbol(&x.path(), &hacia)?;
        } else {
            let modo = x.metadata().map_err(e)?.permissions().mode() & 0o755;
            copiar(
                &x.path(),
                &hacia,
                if modo & 0o100 != 0 { 0o755 } else { 0o644 },
            )?;
        }
    }
    Ok(())
}

/// Copia una carpeta entera (solo archivos normales; los enlaces simbólicos se rechazan para que el paquete no arrastre nada de fuera del proyecto).
pub(super) fn copiar_carpeta(origen: &Path, destino: &Path, modo: u32) -> R<()> {
    let mut hay = false;
    for x in fs::read_dir(origen).map_err(e)?.flatten() {
        let t = x.file_type().map_err(e)?;
        let hacia = destino.join(x.file_name());
        if t.is_symlink() {
            return Err(format!(
                "{} es un enlace simbólico: no se copia",
                x.path().display()
            ));
        } else if t.is_dir() {
            copiar_carpeta(&x.path(), &hacia, modo)?;
        } else {
            copiar(&x.path(), &hacia, modo)?;
        }
        hay = true;
    }
    if hay {
        Ok(())
    } else {
        Err(format!("la carpeta {} está vacía", origen.display()))
    }
}

pub(super) fn copiar(origen: &Path, destino: &Path, modo: u32) -> R<()> {
    if let Some(d) = destino.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o755)
            .create(d)
            .map_err(e)?;
    }
    fs::copy(origen, destino)
        .map_err(|x| format!("no se pudo copiar {}: {x}", origen.display()))?;
    fs::set_permissions(destino, fs::Permissions::from_mode(modo)).map_err(e)
}

pub(super) fn tamano_kib(dir: &Path) -> u64 {
    fn suma(d: &Path) -> u64 {
        fs::read_dir(d).map_or(0, |r| {
            r.flatten()
                .map(|x| match x.metadata() {
                    Ok(m) if m.is_dir() => suma(&x.path()),
                    Ok(m) => m.len(),
                    _ => 0,
                })
                .sum()
        })
    }
    suma(dir).div_ceil(1024)
}

/// Dónde queda el `.deb` dentro del repositorio: `pool/main/<inicial>/<paquete>/<paquete>_<versión>_<arq>.deb` (`lib…` usa `libX`).
pub fn ruta_en_pool(repo: &Path, p: &Paquete) -> PathBuf {
    let inicial = if p.paquete.starts_with("lib") && p.paquete.len() > 3 {
        p.paquete[..4].to_string()
    } else {
        p.paquete[..1].to_string()
    };
    repo.join("pool")
        .join(COMPONENTE)
        .join(inicial)
        .join(&p.paquete)
        .join(format!(
            "{}_{}_{}.deb",
            p.paquete, p.version, p.arquitectura
        ))
}

pub fn construir(proyecto: &Path, repo: &Path, config: &str) -> R<PathBuf> {
    if !destino_valido(config) || !config.ends_with(".json") {
        return Err(format!("ruta de configuración no válida: «{config}»"));
    }
    let ruta = proyecto.join(config);
    let p = leer_paquete(
        &fs::read_to_string(&ruta)
            .map_err(|x| format!("no se pudo leer {}: {x}", ruta.display()))?,
    )?;
    let temporal = carpeta_temporal(&p.paquete);
    let _ = fs::remove_dir_all(&temporal);
    let raiz = temporal.join(&p.paquete);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o755)
        .create(raiz.join("DEBIAN"))
        .map_err(e)?;
    if let Some(c) = &p.cargo {
        println!("Compilando {}…", c.binario);
        let mut args = vec!["build", "--release", "--locked"];
        if std::env::var_os("SOLH_REPO_SIN_RED").is_some() {
            args.push("--offline");
        }
        let estado = Command::new("cargo")
            .args(&args)
            .current_dir(proyecto)
            .status()
            .map_err(|x| format!("no se pudo ejecutar cargo: {x}"))?;
        if !estado.success() {
            return Err("la compilación falló".into());
        }
        copiar(
            &proyecto.join("target/release").join(&c.binario),
            &raiz.join(&c.destino),
            0o755,
        )?;
    }
    for a in &p.archivos {
        let origen = proyecto.join(&a.origen);
        if origen.is_dir() {
            if a.conservar {
                copiar_arbol(&origen, &raiz.join(&a.destino))?;
            } else {
                copiar_carpeta(&origen, &raiz.join(&a.destino), a.modo)?;
            }
            continue;
        }
        if !origen.is_file() {
            return Err(format!("falta el archivo {}", origen.display()));
        }
        copiar(&origen, &raiz.join(&a.destino), a.modo)?;
    }
    for (nombre, origen) in &p.scripts {
        let origen = proyecto.join(origen);
        if !origen.is_file() {
            return Err(format!("falta el script {}", origen.display()));
        }
        copiar(&origen, &raiz.join("DEBIAN").join(nombre), 0o755)?;
    }
    fs::write(raiz.join("DEBIAN/control"), control(&p, tamano_kib(&raiz))).map_err(e)?;
    if p.solo_en_solh {
        let pre = raiz.join("DEBIAN/preinst");
        fs::write(&pre, preinst_solo_en_solh(&p)).map_err(e)?;
        fs::set_permissions(&pre, fs::Permissions::from_mode(0o755)).map_err(e)?;
    }
    let destino = ruta_en_pool(repo, &p);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o755)
        .create(destino.parent().ok_or("ruta sin carpeta")?)
        .map_err(e)?;
    ejecutar(
        "dpkg-deb",
        &[
            "--root-owner-group",
            "-Zxz",
            "--build",
            raiz.to_str().ok_or("ruta no válida")?,
            destino.to_str().ok_or("ruta no válida")?,
        ],
        None,
        &[],
    )?;
    let _ = fs::remove_dir_all(&temporal);
    Ok(destino)
}

// ---------------------------------------------------------------- limpiar versiones viejas

/// Compara dos versiones de Debian con `dpkg --compare-versions` (la regla de verdad: 1.0.10 > 1.0.9 y 1.0~rc1 < 1.0).
pub fn comparar_versiones(a: &str, b: &str) -> std::cmp::Ordering {
    let es = |op: &str| {
        Command::new("dpkg")
            .args(["--compare-versions", a, op, b])
            .stdin(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    };
    if es("gt") {
        std::cmp::Ordering::Greater
    } else if es("eq") {
        std::cmp::Ordering::Equal
    } else {
        std::cmp::Ordering::Less
    }
}

/// `nombre_versión_arq.deb` → (nombre, versión, arquitectura).
pub fn partes_de_deb(archivo: &str) -> Option<(String, String, String)> {
    let base = archivo.strip_suffix(".deb")?;
    let mut p = base.rsplitn(3, '_');
    let (arq, version, nombre) = (p.next()?, p.next()?, p.next()?);
    (nombre_valido(nombre) && version_valida(version) && !arq.is_empty())
        .then(|| (nombre.into(), version.into(), arq.into()))
}

/// Deja en el pool solo las `conservar` versiones más nuevas de cada paquete (por arquitectura). Devuelve los archivos borrados.
pub fn podar(repo: &Path, conservar: usize) -> R<Vec<PathBuf>> {
    if conservar == 0 {
        return Err("hay que conservar al menos una versión".into());
    }
    let mut grupos: std::collections::BTreeMap<(String, String), Vec<(String, PathBuf)>> =
        Default::default();
    fn recorrer(
        d: &Path,
        g: &mut std::collections::BTreeMap<(String, String), Vec<(String, PathBuf)>>,
    ) {
        for x in fs::read_dir(d).into_iter().flatten().flatten() {
            let r = x.path();
            if r.is_dir() {
                recorrer(&r, g);
            } else if let Some((n, v, a)) = r
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(partes_de_deb)
            {
                g.entry((n, a)).or_default().push((v, r));
            }
        }
    }
    recorrer(&repo.join("pool"), &mut grupos);
    let mut borrados = Vec::new();
    for versiones in grupos.values_mut() {
        versiones.sort_by(|a, b| comparar_versiones(&b.0, &a.0)); // de la más nueva a la más vieja
        for (_, ruta) in versiones.iter().skip(conservar) {
            fs::remove_file(ruta)
                .map_err(|x| format!("no se pudo borrar {}: {x}", ruta.display()))?;
            borrados.push(ruta.clone());
        }
    }
    borrados.sort();
    Ok(borrados)
}
