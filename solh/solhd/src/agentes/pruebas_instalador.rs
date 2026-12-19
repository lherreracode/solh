use super::*;
fn correr(bin: &std::path::Path, home: &std::path::Path, cmd: &str) -> (String, bool) {
    let o = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(cmd)
        .env("HOME", home)
        .env("PATH", bin.display().to_string())
        .output()
        .unwrap();
    (
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
        o.status.success(),
    )
}
#[test]
fn elige_pnpm_luego_npm_y_avisa_si_faltan() {
    let d = std::env::temp_dir().join(format!("solh-inst-{}", std::process::id()));
    let (bin, home) = (d.join("bin"), d.join("home"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    // Solo `mkdir` real: así nunca se ejecuta un npm/pnpm verdadero del equipo.
    std::os::unix::fs::symlink("/usr/bin/mkdir", bin.join("mkdir")).unwrap();
    let orden = orden_paquete("@openai/codex", None).unwrap();
    let (s, ok) = correr(&bin, &home, &orden);
    assert!(!ok && s.contains("Falta npm o pnpm"), "{}", s);
    let falso = |n: &str| {
        let f = bin.join(n);
        std::fs::write(&f, "#!/bin/sh\necho \"$0 $@ PNPM_HOME=$PNPM_HOME\"\n").unwrap();
        std::process::Command::new("chmod")
            .args(["+x", f.to_str().unwrap()])
            .status()
            .unwrap();
    };
    for nombre in ["awk", "mktemp", "rm"] {
        std::os::unix::fs::symlink(format!("/usr/bin/{nombre}"), bin.join(nombre)).unwrap();
    }
    falso("npm");
    let (s, ok) = correr(&bin, &home, &orden);
    assert!(
        ok && s.contains("install -g --prefix") && s.contains(".npm-global @openai/codex"),
        "{}",
        s
    );
    let instalador = instalar_incluido("@openai/codex", "codex").unwrap();
    falso("df");
    std::fs::write(bin.join("df"), "#!/bin/sh\necho x x x 12\n").unwrap();
    let (salida, completo) = correr(&bin, &home, &instalador);
    assert!(
        !completo && salida.contains("Espacio insuficiente") && !salida.contains("npm install")
    );
    std::fs::write(bin.join("df"), "#!/bin/sh\necho x x x 2097152\n").unwrap();
    let (salida, completo) = correr(&bin, &home, &instalador);
    assert!(!completo && salida.contains("La instalación quedó incompleta"));
    falso("codex");
    assert!(
        !correr(&bin, &home, &instalador).1,
        "otra copia en PATH no valida la instalación"
    );
    let destino = home.join(".npm-global/bin");
    std::fs::create_dir_all(&destino).unwrap();
    std::fs::copy(bin.join("codex"), destino.join("codex")).unwrap();
    assert!(salida.contains("--include=optional @openai/codex@latest"));
    assert!(correr(&bin, &home, &instalador).1);
    falso("pnpm");
    falso("claude");
    std::fs::copy(bin.join("claude"), destino.join("claude")).unwrap();
    let (salida, completo) = correr(
        &bin,
        &home,
        &instalar_incluido("@anthropic-ai/claude-code", "claude").unwrap(),
    );
    assert!(completo && salida.contains("npm install -g") && salida.contains("--include=optional --ignore-scripts=false --allow-scripts=@anthropic-ai/claude-code"));

    let (s, ok) = correr(&bin, &home, &orden);
    assert!(
        ok && s.contains("add -g @openai/codex") && s.contains(".local/share/pnpm"),
        "{}",
        s
    );
    // Agente que exige Node 22 con Node 20 instalado: instala node@22 antes que el paquete.
    let f = bin.join("node");
    std::fs::write(&f, "#!/bin/sh\necho 20\n").unwrap();
    std::process::Command::new("chmod")
        .args(["+x", f.to_str().unwrap()])
        .status()
        .unwrap();
    let (s, ok) = correr(
        &bin,
        &home,
        &orden_paquete("@anthropic-ai/claude-code", Some(22)).unwrap(),
    );
    let (pos_nodo, pos_pkg) = (
        s.find("node@22 PNPM_HOME").or(s.find("add -g node@22")),
        s.find("@anthropic-ai/claude-code"),
    );
    assert!(
        ok && s.contains("necesita Node 22")
            && pos_nodo.is_some()
            && pos_pkg.is_some()
            && pos_nodo < pos_pkg,
        "{}",
        s
    );
    let _ = std::fs::remove_dir_all(&d);
}
