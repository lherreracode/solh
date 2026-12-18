use super::*;

// ---------------------------------------------------------------- índice y firma

pub(super) fn arquitecturas_con_paquetes(repo: &Path) -> Vec<String> {
    let mut v = vec![];
    fn recorrer(d: &Path, v: &mut Vec<String>) {
        for x in fs::read_dir(d).into_iter().flatten().flatten() {
            let r = x.path();
            if r.is_dir() {
                recorrer(&r, v);
            } else if let Some(n) = r
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".deb"))
            {
                if let Some(a) = n.rsplit('_').next() {
                    if !v.contains(&a.to_string()) {
                        v.push(a.to_string());
                    }
                }
            }
        }
    }
    recorrer(&repo.join("pool"), &mut v);
    let mut v: Vec<String> = ARQUITECTURAS
        .iter()
        .filter(|a| v.iter().any(|x| x == *a || x == "all"))
        .map(|a| a.to_string())
        .collect();
    if v.is_empty() {
        v.push("amd64".into());
    }
    v
}

/// Días que vale el índice desde que se firma. Pasados, apt lo rechaza: así nadie puede seguir sirviendo uno viejo, con versiones vulnerables.
/// El mismo plazo va en `Valid-Until-Max` del `solh.sources` de los equipos.
pub(super) const VALIDEZ_DIAS: u64 = 90;

/// Segundos que le quedan de validez a un `Release`; error si no caduca o ya caducó.
pub(super) fn vigencia(release: &str, ahora: u64) -> R<u64> {
    let hasta = release
        .lines()
        .find_map(|l| l.strip_prefix("Valid-Until: "))
        .ok_or("el Release no tiene caducidad (Valid-Until): «solh-repo indice»")?;
    let fin: u64 = ejecutar("date", &["-d", hasta, "+%s"], None, &[])?
        .trim()
        .parse()
        .map_err(|_| format!("fecha de caducidad no válida: «{hasta}»"))?;
    fin.checked_sub(ahora).filter(|s| *s > 0).ok_or_else(|| {
        format!("el índice caducó el {hasta}: «solh-repo indice» y vuelve a subirlo")
    })
}

pub fn indice(repo: &Path, gnupg: &Path, clave: Option<&str>) -> R<()> {
    if !repo.join("pool").is_dir() {
        return Err(format!(
            "{} no tiene pool/: primero «solh-repo construir»",
            repo.display()
        ));
    }
    let huella = match clave {
        Some(c) => c.to_string(),
        None => huella(gnupg)?.ok_or("no hay clave para firmar: «solh-repo clave-crear»")?,
    };
    let archs = arquitecturas_con_paquetes(repo);
    let dists = repo.join("dists").join(SUITE);
    let _ = fs::remove_dir_all(&dists);
    for arq in &archs {
        let dir = dists.join(COMPONENTE).join(format!("binary-{arq}"));
        fs::create_dir_all(&dir).map_err(e)?;
        // `Filename:` sale relativo a la raíz del repositorio porque se ejecuta desde ahí
        let paquetes = ejecutar(
            "apt-ftparchive",
            &["--arch", arq, "packages", "pool"],
            Some(repo),
            &[],
        )?;
        fs::write(dir.join("Packages"), &paquetes).map_err(e)?;
        ejecutar(
            "gzip",
            &["-9kn", dir.join("Packages").to_str().ok_or("ruta")?],
            None,
            &[],
        )?;
        ejecutar(
            "xz",
            &["-9ek", dir.join("Packages").to_str().ok_or("ruta")?],
            None,
            &[],
        )?;
    }
    let lista = archs.join(" ");
    let opciones = [
        "APT::FTPArchive::Release::Origin=SOLH".to_string(),
        "APT::FTPArchive::Release::Label=SOLH".to_string(),
        format!("APT::FTPArchive::Release::Suite={SUITE}"),
        format!("APT::FTPArchive::Release::Codename={SUITE}"),
        format!("APT::FTPArchive::Release::Architectures={lista}"),
        format!("APT::FTPArchive::Release::Components={COMPONENTE}"),
        "APT::FTPArchive::Release::Description=Programas de SOLH".to_string(),
        format!(
            "APT::FTPArchive::Release::ValidTime={}",
            VALIDEZ_DIAS * 86400
        ),
    ];
    let mut args: Vec<&str> = Vec::new();
    for o in &opciones {
        args.push("-o");
        args.push(o);
    }
    args.extend(["release", dists.to_str().ok_or("ruta")?]);
    let release = ejecutar("apt-ftparchive", &args, Some(repo), &[])?;
    fs::write(dists.join("Release"), release).map_err(e)?;
    let (release_p, gpg_p, inrelease_p) = (
        dists.join("Release"),
        dists.join("Release.gpg"),
        dists.join("InRelease"),
    );
    gpg(
        gnupg,
        &[
            "--local-user",
            &huella,
            "--armor",
            "--detach-sign",
            "--output",
            gpg_p.to_str().ok_or("ruta")?,
            release_p.to_str().ok_or("ruta")?,
        ],
    )?;
    gpg(
        gnupg,
        &[
            "--local-user",
            &huella,
            "--clearsign",
            "--output",
            inrelease_p.to_str().ok_or("ruta")?,
            release_p.to_str().ok_or("ruta")?,
        ],
    )?;
    // La clave pública que se instala en los clientes (apt acepta un llavero binario en Signed-By).
    let salida = Command::new("gpg")
        .args([
            "--homedir",
            gnupg.to_str().ok_or("ruta")?,
            "--batch",
            "--export",
            &huella,
        ])
        .output()
        .map_err(e)?;
    if !salida.status.success() || salida.stdout.is_empty() {
        return Err("no se pudo exportar la clave pública".into());
    }
    fs::write(repo.join("solh.gpg"), &salida.stdout).map_err(e)?;
    let armada = ejecutar(
        "gpg",
        &[
            "--homedir",
            gnupg.to_str().ok_or("ruta")?,
            "--batch",
            "--armor",
            "--export",
            &huella,
        ],
        None,
        &[],
    )?;
    fs::write(repo.join("solh.asc"), armada).map_err(e)?;
    Ok(())
}

// ---------------------------------------------------------------- verificar

pub fn verificar(repo: &Path) -> R<Vec<String>> {
    let dists = repo.join("dists").join(SUITE);
    let clave = repo.join("solh.gpg");
    if !clave.is_file() || !dists.join("InRelease").is_file() {
        return Err("el repositorio no está indexado: «solh-repo indice»".into());
    }
    // Un llavero y una carpeta de gpg temporales: se verifica como un cliente que solo tiene solh.gpg.
    let tmp = carpeta_temporal("verificar");
    let _ = fs::remove_dir_all(&tmp);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&tmp)
        .map_err(e)?;
    let resultado = (|| -> R<Vec<String>> {
        let mut informe = Vec::new();
        let k = clave.to_str().ok_or("ruta")?;
        let h = tmp.to_str().ok_or("ruta")?;
        ejecutar(
            "gpg",
            &[
                "--homedir",
                h,
                "--batch",
                "--no-default-keyring",
                "--keyring",
                k,
                "--verify",
                dists.join("InRelease").to_str().ok_or("ruta")?,
            ],
            None,
            &[],
        )?;
        informe.push("InRelease: firma válida".into());
        ejecutar(
            "gpg",
            &[
                "--homedir",
                h,
                "--batch",
                "--no-default-keyring",
                "--keyring",
                k,
                "--verify",
                dists.join("Release.gpg").to_str().ok_or("ruta")?,
                dists.join("Release").to_str().ok_or("ruta")?,
            ],
            None,
            &[],
        )?;
        informe.push("Release.gpg: firma válida".into());
        // cada archivo que lista el Release existe, con su tamaño y su SHA256
        let release = fs::read_to_string(dists.join("Release")).map_err(e)?;
        let ahora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(e)?
            .as_secs();
        informe.push(format!(
            "Release: vigente {} días más",
            vigencia(&release, ahora)? / 86400
        ));
        let mut en_sha = false;
        let mut n = 0;
        for l in release.lines() {
            if l.starts_with("SHA256:") {
                en_sha = true;
                continue;
            }
            if !l.starts_with(' ') {
                en_sha = false;
                continue;
            }
            if !en_sha {
                continue;
            }
            let c: Vec<&str> = l.split_whitespace().collect();
            if c.len() != 3 {
                continue;
            }
            let f = dists.join(c[2]);
            let tamano = fs::metadata(&f)
                .map_err(|x| format!("falta {}: {x}", c[2]))?
                .len();
            if tamano.to_string() != c[1] {
                return Err(format!("{}: el tamaño no coincide con el Release", c[2]));
            }
            let suma = ejecutar("sha256sum", &[f.to_str().ok_or("ruta")?], None, &[])?;
            if suma.split_whitespace().next() != Some(c[0]) {
                return Err(format!(
                    "{}: la suma SHA256 no coincide con el Release",
                    c[2]
                ));
            }
            n += 1;
        }
        informe.push(format!(
            "Release: {n} archivos con tamaño y SHA256 correctos"
        ));
        // cada paquete de los índices existe en el pool con la suma que dice
        for arq in ARQUITECTURAS {
            let p = dists
                .join(COMPONENTE)
                .join(format!("binary-{arq}/Packages"));
            let Ok(t) = fs::read_to_string(&p) else {
                continue;
            };
            for bloque in t.split("\n\n").filter(|b| !b.trim().is_empty()) {
                let campo = |c: &str| {
                    bloque
                        .lines()
                        .find_map(|l| l.strip_prefix(&format!("{c}: ")))
                        .unwrap_or("")
                        .to_string()
                };
                let (nombre, fichero, suma) =
                    (campo("Package"), campo("Filename"), campo("SHA256"));
                let real = ejecutar(
                    "sha256sum",
                    &[repo.join(&fichero).to_str().ok_or("ruta")?],
                    None,
                    &[],
                )?;
                if real.split_whitespace().next() != Some(suma.as_str()) {
                    return Err(format!(
                        "{nombre}: el .deb no coincide con el índice ({fichero})"
                    ));
                }
                informe.push(format!(
                    "{nombre} {} ({arq}): {fichero} correcto",
                    campo("Version")
                ));
            }
        }
        Ok(informe)
    })();
    let _ = fs::remove_dir_all(&tmp);
    resultado
}
