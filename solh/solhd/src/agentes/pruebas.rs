use super::*;

/// Estas pruebas miran el sistema de verdad (binarios de prueba en una carpeta temporal).
fn reales() -> Sistema {
    std::sync::Arc::new(crate::ordenes::Reales)
}

fn carpeta_prueba(n: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("solh-agentes-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}
#[test]
fn desinstala_un_paquete_incompleto_del_usuario() {
    let casa = carpeta_prueba("desinstalar");
    let paquete = casa.join(".npm-global/lib/node_modules/@openai/codex");
    std::fs::create_dir_all(&paquete).unwrap();
    let bin = casa.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let npm = bin.join("npm");
    std::fs::write(
        &npm,
        r#"#!/bin/sh
[ "$*" = "uninstall -g --ignore-scripts --prefix $HOME/.npm-global @openai/codex" ] || exit 1
rmdir "$HOME/.npm-global/lib/node_modules/@openai/codex"
"#,
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(npm, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::entorno::con_casa(&casa, || {
        let agente = incluidos().into_iter().find(|a| a.id == "codex").unwrap();
        assert_eq!(gestores_instalados(&casa, &agente), (true, false));
        let p = Peticion {
            metodo: "POST".into(),
            ruta: "/api/agentes/desinstalar".into(),
            consulta: vec![("id".into(), "codex".into())],
            cabeceras: vec![],
            cuerpo: vec![],
        };
        // Simulado: se arma la misma orden, pero no se ejecuta.
        let simuladas = std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::ZERO));
        let sis: Sistema = simuladas.clone();
        assert_eq!(rutas(&p, &sis).unwrap().estado, 200);
        assert!(paquete.exists());
        let o = simuladas.anotadas().pop().unwrap();
        assert_eq!(
            (o.programa.as_str(), o.args.last().map(String::as_str)),
            ("/bin/sh", Some("@openai/codex")),
            "el paquete va como argumento, nunca pegado a la línea"
        );
        assert!(o.args[1].contains("npm uninstall -g --ignore-scripts"));
        assert!(desinstalar(
            &p,
            &(std::sync::Arc::new(crate::ordenes::Reales) as Sistema)
        )
        .is_ok());
        assert_eq!(gestores_instalados(&casa, &agente), (false, false));
    });
    std::fs::remove_dir_all(casa).unwrap();
}

fn agentes_de(ruta: &Path) -> Vec<String> {
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(ruta).unwrap()).expect("JSON válido");
    v["agentes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].as_str().unwrap().to_string())
        .collect()
}
fn sobran_temporales(d: &Path) -> bool {
    std::fs::read_dir(d)
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
}

#[test]
fn guardado_atomico_crea_reemplaza_y_sobrevive_a_un_fallo() {
    use std::os::unix::fs::PermissionsExt;
    let d = carpeta_prueba("atomico");
    let ruta = d.join("solh/agentes.json");
    let dos = br#"{"agentes":[{"id":"uno","nombre":"Uno","comando":"uno"},{"id":"dos","nombre":"Dos","comando":"dos"}]}"#;
    // creación inicial (con la carpeta inexistente) y permisos privados
    guardar_config(&ruta, dos, &|| Ok(())).unwrap();
    assert_eq!(agentes_de(&ruta), ["uno", "dos"]);
    assert_eq!(
        std::fs::metadata(&ruta).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // reemplazo
    guardar_config(
        &ruta,
        br#"{"agentes":[{"id":"tres","nombre":"Tres","comando":"tres"}]}"#,
        &|| Ok(()),
    )
    .unwrap();
    assert_eq!(agentes_de(&ruta), ["tres"]);
    // fallo justo antes del reemplazo: el error llega y la versión anterior sigue completa y válida
    let r = guardar_config(&ruta, dos, &|| {
        Err(std::io::Error::other("disco lleno simulado"))
    });
    assert!(r.is_err());
    assert_eq!(agentes_de(&ruta), ["tres"]);
    assert!(
        !sobran_temporales(ruta.parent().unwrap()),
        "no quedan temporales"
    );
    // no escribe a través de un enlace simbólico
    let otro = d.join("otro.json");
    std::fs::write(&otro, b"{}").unwrap();
    let enlace = d.join("solh/enlace.json");
    std::os::unix::fs::symlink(&otro, &enlace).unwrap();
    assert!(guardar_config(&enlace, dos, &|| Ok(())).is_err());
    assert_eq!(std::fs::read(&otro).unwrap(), b"{}");
    let _ = std::fs::remove_dir_all(&d);
}
#[test]
fn herramientas_solo_aceptan_instaladores_conocidos() {
    assert!(instalador_herramienta("openspec")
        .unwrap()
        .contains("npm install -g @fission-ai/openspec@latest"));
    let gentle = instalador_herramienta("gentle-ai").unwrap();
    assert!(
        !gentle.contains("install.sh") && !gentle.contains("| bash"),
        "no se ejecuta un script bajado de internet"
    );
    assert!(gentle.contains("pipefail") && gentle.contains("sha256sum -c"));
    assert!(
        gentle.contains(&format!("v={VERSION_GENTLE_AI}\n")),
        "la orden y VERSION_GENTLE_AI dicen la misma versión"
    );
    assert_eq!(
        ultima_version_herramienta(
            "gentle-ai",
            &(std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::ZERO)) as Sistema)
        )
        .as_deref(),
        Some(VERSION_GENTLE_AI)
    );
    assert_eq!(instalador_herramienta("gentle-ai; bash"), None);
    assert!(
        instalador_herramienta("rea")
            .unwrap()
            .contains("npm install -g rea-agents@latest"),
        "REA es una herramienta opcional más"
    );
    assert_eq!(instalador_herramienta("rea; bash"), None);
    assert!(
        gentle.contains("\"$HOME/.local/bin/gentle-ai\"") && !gentle.contains("sudo"),
        "sin sudo ni Homebrew: la Tienda lo ejecuta sin terminal"
    );
}

#[test]
fn herramientas_se_quitan_solo_de_donde_las_deja_solh() {
    assert!(desinstalador_herramienta("openspec")
        .unwrap()
        .contains(r#"--prefix "$HOME/.npm-global" @fission-ai/openspec"#));
    assert!(desinstalador_herramienta("rea")
        .unwrap()
        .ends_with(" rea-agents"));
    assert_eq!(
        desinstalador_herramienta("gentle-ai").unwrap(),
        r#"rm -f -- "$HOME/.local/bin/gentle-ai""#
    );
    assert_eq!(desinstalador_herramienta("gentle-ai; bash"), None);
    let d = carpeta_prueba("version-herramienta");
    let paquete = d.join(".npm-global/lib/node_modules/@fission-ai/openspec");
    std::fs::create_dir_all(&paquete).unwrap();
    std::fs::write(
        paquete.join("package.json"),
        br#"{"name":"@fission-ai/openspec","version":"1.2.3"}"#,
    )
    .unwrap();
    assert_eq!(
        version_herramienta(&d, "openspec", Some("@fission-ai/openspec"), &reales()).as_deref(),
        Some("1.2.3")
    );
    assert_eq!(
        version_herramienta(&d, "rea", Some("rea-agents"), &reales()),
        None
    );
    assert_eq!(version_herramienta(&d, "gentle-ai", None, &reales()), None);
    // Un binario suelto en ~/.local/bin: la versión sale de «--version».
    std::fs::create_dir_all(d.join(".local/bin")).unwrap();
    let binario = d.join(".local/bin/gentle-ai");
    std::fs::write(&binario, "#!/bin/sh\necho 'gentle-ai 5.0.0'\n").unwrap();
    std::fs::set_permissions(
        &binario,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    // Otro test del mismo proceso puede hacer fork con el script aún abierto para escribir: Linux rechaza ejecutarlo («Text file busy»). Se reintenta unos instantes.
    let version = (0..20).find_map(|_| {
        let v = version_herramienta(&d, "gentle-ai", None, &reales());
        if v.is_none() {
            std::thread::sleep(Duration::from_millis(50));
        }
        v
    });
    assert_eq!(version.as_deref(), Some("5.0.0"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn compara_versiones_de_herramientas() {
    assert_eq!(
        version_de_salida("gentle-ai 5.0.0\n").as_deref(),
        Some("5.0.0")
    );
    assert_eq!(version_de_salida("v5.1.2").as_deref(), Some("5.1.2"));
    assert_eq!(version_de_salida("sin versión"), None);
    assert!(
        es_mas_nueva("5.10.0", "5.9.1")
            && es_mas_nueva("v5.0.1", "5.0.0")
            && es_mas_nueva("1.3.0", "1.2.9-beta")
    );
    assert!(
        !es_mas_nueva("5.0.0", "5.0.0")
            && !es_mas_nueva("v5.0.0", "5.0.0")
            && !es_mas_nueva("4.9.9", "5.0.0")
    );
    assert!(ultima_version_herramienta(
        "otra",
        &(std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::ZERO)) as Sistema)
    )
    .is_none());
    assert!(ids_herramientas().any(|h| h == "gentle-ai"));
}

#[test]
fn detecta_y_valida() {
    let d = std::env::temp_dir().join(format!("solh-ag-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join(".local/bin")).unwrap();
    crate::entorno::con_casa(&d, || {
        assert!(
            !disponible("agente-que-no-existe-xyz", &reales())
                && disponible("ls", &reales())
                && !disponible("  ", &reales())
        );
        std::fs::write(d.join(".local/bin/miagente"), "#!/bin/sh\n").unwrap();
        std::process::Command::new("chmod")
            .args(["+x", d.join(".local/bin/miagente").to_str().unwrap()])
            .status()
            .unwrap();
        assert!(
            disponible("miagente --flag", &reales()),
            "~/.local/bin debe estar en el PATH"
        );
        let pet = |c: &str| Peticion {
            metodo: "POST".into(),
            ruta: String::new(),
            consulta: vec![],
            cabeceras: vec![],
            cuerpo: c.as_bytes().to_vec(),
        };
        assert!(guardar(&pet(
            r#"{"agentes":[{"id":"claude","nombre":"x","comando":"y"}]}"#
        ))
        .is_err());
        assert!(guardar(&pet(
            r#"{"agentes":[{"id":"Mal Id","nombre":"x","comando":"y"}]}"#
        ))
        .is_err());
        guardar(&pet(
            r#"{"agentes":[{"id":"mio","nombre":"Mío","comando":"miagente --x"}]}"#,
        ))
        .unwrap();
        let l = lista(&reales()).unwrap();
        assert_eq!(l["agentes"].as_array().unwrap().len(), 4);
        assert_eq!(l["agentes"][3]["instalado"], true);
        assert_eq!(orden_de("mio").as_deref(), Some("miagente --x"));
        assert!(
            paquete_valido("@openai/codex")
                && paquete_valido("foo@1.2.3")
                && paquete_valido("@a/b@latest")
                && !paquete_valido("a;rm -rf")
                && !paquete_valido("@a")
                && !paquete_valido("-x")
                && !paquete_valido("a b")
        );
        assert!(guardar(&pet(
            r#"{"agentes":[{"id":"mio","nombre":"M","comando":"x","paquete":"x;y"}]}"#
        ))
        .is_err());
        guardar(&pet(r#"{"agentes":[{"id":"mio","nombre":"Mío","comando":"miagente","paquete":"@scope/miagente"}]}"#)).unwrap();
        assert!(instalador_de("mio").unwrap().contains("@scope/miagente"));
        assert!(carpeta_valida("/etc").is_err() && carpeta_valida(d.to_str().unwrap()).is_ok());
    });
    let _ = std::fs::remove_dir_all(&d);
}
