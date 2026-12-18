use super::*;

// ---------------------------------------------------------------- herramientas del sistema

pub(super) fn ejecutar(
    programa: &str,
    args: &[&str],
    cwd: Option<&Path>,
    entorno: &[(&str, &str)],
) -> R<String> {
    let mut c = Command::new(programa);
    c.args(args).stdin(Stdio::null());
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    for (k, v) in entorno {
        c.env(k, v);
    }
    let o = c
        .output()
        .map_err(|x| format!("no se pudo ejecutar {programa}: {x}"))?;
    if !o.status.success() {
        return Err(format!(
            "{programa} falló: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

pub(super) fn gpg(gnupg: &Path, args: &[&str]) -> R<String> {
    let mut todo = vec![
        "--homedir",
        gnupg.to_str().ok_or("ruta de gnupg no válida")?,
        "--batch",
        "--yes",
        "--pinentry-mode",
        "loopback",
        "--passphrase",
        "",
    ];
    todo.extend_from_slice(args);
    ejecutar("gpg", &todo, None, &[])
}

pub(super) fn dir_gnupg() -> PathBuf {
    // Por omisión, la carpeta gnupg/ del propio proyecto (la ruta del código fuente quedó fijada al compilar).
    std::env::var_os("SOLH_REPO_GNUPG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("gnupg"))
}

pub(super) fn dir_repo() -> PathBuf {
    if let Some(d) = std::env::var_os("SOLH_REPO_DIR") {
        return PathBuf::from(d);
    }
    // solh-repo/target/release/solh-repo → ../dist (la carpeta común donde quedan todos los .deb y el repositorio, junto a los proyectos)
    std::env::current_exe()
        .ok()
        .and_then(|x| x.ancestors().nth(4).map(|a| a.join("dist")))
        .filter(|d| {
            d.parent()
                .is_some_and(|p| p.join("solh-repo/Cargo.toml").is_file())
        })
        .unwrap_or_else(|| PathBuf::from("dist"))
}

// ---------------------------------------------------------------- clave

/// Huella de la única clave secreta del llavero, si hay una.
pub fn huella(gnupg: &Path) -> R<Option<String>> {
    if !gnupg.is_dir() {
        return Ok(None);
    }
    let s = gpg(gnupg, &["--list-secret-keys", "--with-colons"])?;
    Ok(s.lines()
        .skip_while(|l| !l.starts_with("sec:"))
        .find(|l| l.starts_with("fpr:"))
        .and_then(|l| l.split(':').nth(9))
        .map(String::from))
}

pub fn clave_crear(gnupg: &Path, tipo: &str) -> R<String> {
    if huella(gnupg)?.is_some() {
        return Err(format!(
            "ya hay una clave en {}: no se crea otra",
            gnupg.display()
        ));
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(gnupg)
        .map_err(e)?;
    gpg(
        gnupg,
        &[
            "--quick-generate-key",
            "SOLH repositorio",
            tipo,
            "sign",
            "never",
        ],
    )?;
    huella(gnupg)?.ok_or_else(|| "la clave se creó pero no se encuentra".into())
}
