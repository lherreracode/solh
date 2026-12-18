use super::*;

pub fn programa(s: &dyn Sistema, nombre: &str, directorio: Option<&str>) -> R<String> {
    let ext = con_extension(nombre, s.so());
    if let Some(d) = directorio.filter(|d| !d.is_empty()) {
        let p = Path::new(d).join(&ext);
        if p.is_file() {
            return Ok(p.canonicalize().unwrap_or(p).display().to_string());
        }
    }
    s.buscar(&ext)
        .map(|p| p.display().to_string())
        .ok_or_else(|| format!("No se encontró {nombre}. Instalar QEMU o usar --qemu-dir."))
}

// ---------------------------------------------------------------- Windows
pub fn qemu_en_windows(
    s: &dyn Sistema,
    binario: &str,
    configurado: Option<&str>,
) -> Option<PathBuf> {
    let mut candidatos: Vec<PathBuf> = configurado.map(PathBuf::from).into_iter().collect();
    for v in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(d) = s.variable(v) {
            candidatos.push(Path::new(&d).join("qemu"));
        }
    }
    if let Some(d) = s.variable("LOCALAPPDATA") {
        candidatos.push(Path::new(&d).join("Programs").join("qemu"));
    }
    if let Some(p) = s.buscar(&format!("{binario}.exe")) {
        if let Some(d) = p.canonicalize().unwrap_or(p).parent() {
            candidatos.push(d.to_path_buf());
        }
    }
    candidatos
        .into_iter()
        .find(|d| d.join(format!("{binario}.exe")).is_file() && d.join("qemu-img.exe").is_file())
        .map(|d| d.canonicalize().unwrap_or(d))
}

pub fn preparar_qemu_windows(
    s: &mut dyn Sistema,
    binario: &str,
    configurado: Option<&str>,
) -> R<PathBuf> {
    if let Some(d) = qemu_en_windows(s, binario, configurado) {
        return Ok(d);
    }
    if let Some(c) = configurado.filter(|c| !c.is_empty()) {
        return Err(format!(
            "La ruta de QEMU no contiene {binario}.exe y qemu-img.exe: {c}"
        ));
    }
    let winget = s.buscar("winget.exe").ok_or(
        "No se encontró QEMU ni winget. Instalar QEMU o indicar su carpeta con --qemu-dir.",
    )?;
    s.imprimir("Instalando QEMU con winget…");
    let args: Vec<String> = [
        &winget.display().to_string()[..],
        "install",
        "--id",
        "SoftwareFreedomConservancy.QEMU",
        "--exact",
        "--source",
        "winget",
        "--accept-source-agreements",
        "--accept-package-agreements",
    ]
    .iter()
    .map(|x| x.to_string())
    .collect();
    let codigo = s.ejecutar(&args, &[])?;
    if let Some(d) = qemu_en_windows(s, binario, None) {
        return Ok(d);
    }
    if codigo != 0 {
        return Err(format!("winget no pudo instalar QEMU (código {codigo})."));
    }
    Err("QEMU se instaló, pero no se encontró su carpeta. Volver a abrir la terminal o usar --qemu-dir.".into())
}

// ---------------------------------------------------------------- modo desarrollo
