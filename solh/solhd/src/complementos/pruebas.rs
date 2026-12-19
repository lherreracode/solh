use super::*;
use std::os::unix::net::UnixListener;

const BUENO: &str = r##"{"id":"discos","nombre":"Discos","icono":"disk","color":["#8fd3c8","#2f8f83"],"version":"1.0.0",
        "modulo":"apps/discos/discos.js","css":["apps/discos/discos.css"],"servicio":{"ejecutable":"/usr/bin/solh-discos"}}"##;

fn carpeta(nombre: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("solh-comp-{nombre}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn peticion(metodo: &str, ruta: &str, origen: Option<&str>, cuerpo: &str) -> Peticion {
    Peticion {
        metodo: metodo.into(),
        ruta: ruta.into(),
        consulta: vec![("id".into(), "t1".into())],
        cabeceras: origen
            .map(|o| vec![("origin".to_string(), o.to_string())])
            .unwrap_or_default(),
        cuerpo: cuerpo.as_bytes().to_vec(),
    }
}

#[test]
fn la_carpeta_de_sockets_de_respaldo_es_propia_y_privada() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let base = std::env::temp_dir().join(format!("solh-comp-respaldo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let uid = std::fs::metadata(&base).unwrap().uid();
    let dir = base.join("s");
    assert_eq!(carpeta_propia(&dir, uid), Some(dir.clone()));
    assert_eq!(
        std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(carpeta_propia(&dir, uid + 1), None, "de otro usuario");
    let enlace = base.join("enlace");
    std::os::unix::fs::symlink(&dir, &enlace).unwrap();
    assert_eq!(carpeta_propia(&enlace, uid), None);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn los_manifiestos_del_repo_son_validos_y_declaran_sus_pedidos() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../profiles/kiosk/apps");
    let mut ids = Vec::new();
    for e in std::fs::read_dir(&raiz).unwrap().flatten() {
        let c = leer_manifiesto(&std::fs::read_to_string(e.path()).unwrap())
            .unwrap_or_else(|m| panic!("{}: {m}", e.path().display()));
        ids.push(c.id.clone());
        if c.id == "editor" {
            let pedidos = c.atiende["solh:abrir-editor"].as_array().unwrap();
            assert_eq!(pedidos.len(), 3);
            assert!(pedidos.contains(&json!({ "metodo": "abrirRemoto", "argumento": "remoto" })));
            assert_eq!(c.precarga.as_deref(), Some("/api/lsp/catalogo"));
        }
    }
    ids.sort();
    assert_eq!(ids, ["docker", "editor"]);
}

#[test]
fn atiende_y_precarga_se_validan_y_se_normalizan() {
    let con = |extra: &str| {
        leer_manifiesto(&format!(
            r#"{{"id":"editor","nombre":"Editor","icono":"editor","modulo":"apps/editor/editor.js","servicio":{{"ejecutable":"/usr/lib/solh/solh-editor","prefijos":["/api/lsp"]}}{extra}}}"#
        ))
    };
    let c = con(r#","atiende":{"solh:abrir-editor":[{"metodo":"abrirProyecto","argumento":"ruta","si":"proyecto"},{"metodo":"abrirArchivo","argumento":"ruta"}],
            "solh:abrir-oficina":{"metodo":"abrir","argumento":"ruta","extensiones":["xlsx"],"otro":1}},"precarga":"/api/lsp/catalogo""#).unwrap();
    assert_eq!(
        c.atiende["solh:abrir-editor"][0],
        json!({"metodo": "abrirProyecto", "argumento": "ruta", "si": "proyecto"})
    );
    assert_eq!(
        c.atiende["solh:abrir-oficina"],
        json!([{"metodo": "abrir", "argumento": "ruta", "extensiones": ["xlsx"]}]),
        "uno solo se vuelve lista y lo desconocido se descarta"
    );
    assert_eq!(c.precarga.as_deref(), Some("/api/lsp/catalogo"));
    assert_eq!(json_de(&c)["atiende"], c.atiende);
    assert_eq!(con("").unwrap().atiende, json!({}));
    for malo in [
        r#","atiende":{"abrir":{"metodo":"a"}}"#,
        r#","atiende":{"solh:x":{"metodo":"__proto__"}}"#,
        r#","atiende":{"solh:x":{"metodo":"a.b"}}"#,
        r#","atiende":{"solh:x":{"metodo":"a","si":"!!b"}}"#,
        r#","atiende":{"solh:x":{"metodo":"a","extensiones":["XLSX"]}}"#,
        r#","atiende":{"solh:x":[]}"#,
        r#","atiende":["solh:x"]"#,
        r#","precarga":"/api/tienda/instalar""#,
        r#","precarga":"/api/lsp/../apps""#,
        r#","precarga":"/api/lsp?x=1""#,
    ] {
        assert!(con(malo).is_err(), "{malo}");
    }
}

#[test]
fn un_manifiesto_valido_se_lee_completo() {
    let c = leer_manifiesto(BUENO).unwrap();
    assert_eq!(
        (c.id.as_str(), c.nombre.as_str(), c.modulo.as_str()),
        ("discos", "Discos", "apps/discos/discos.js")
    );
    assert_eq!(c.css, ["apps/discos/discos.css"]);
    assert_eq!(c.servicio.as_deref(), Some("/usr/bin/solh-discos"));
    assert_eq!(c.color.unwrap()[1], "#2f8f83");
    // sin servicio ni color también vale (una app que es solo interfaz)
    let minimo =
        r#"{"id":"notas","nombre":"Notas","icono":"texto","modulo":"apps/notas/notas.js"}"#;
    assert!(leer_manifiesto(minimo).unwrap().servicio.is_none());
}

#[test]
fn un_manifiesto_no_puede_salirse_de_su_carpeta_ni_apuntar_a_cualquier_programa() {
    let malo = |de: &str, a: &str| leer_manifiesto(&BUENO.replace(de, a)).unwrap_err();
    assert!(malo("\"id\":\"discos\"", "\"id\":\"Discos\"").contains("identificador"));
    assert!(malo("apps/discos/discos.js", "apps/otra/discos.js").contains("módulo"));
    assert!(malo("apps/discos/discos.js", "apps/discos/../../api.js").contains("módulo"));
    assert!(malo("apps/discos/discos.js", "/etc/passwd").contains("módulo"));
    assert!(malo("apps/discos/discos.js", "apps/discos/discos.html").contains("módulo"));
    assert!(malo("apps/discos/discos.css", "apps/discos/../x.css").contains("estilos"));
    assert!(malo("/usr/bin/solh-discos", "/bin/sh").contains("ejecutable"));
    assert!(malo("/usr/bin/solh-discos", "/usr/bin/../../bin/sh").contains("ejecutable"));
    assert!(malo("/usr/bin/solh-discos", "/tmp/solh-discos").contains("ejecutable"));
    assert!(malo("#8fd3c8", "rojo").contains("color"));
    assert!(malo("\"icono\":\"disk\"", "\"icono\":\"\"").contains("icono"));
    assert!(leer_manifiesto("{").is_err());
}

#[test]
fn al_iniciar_solo_vale_para_complementos_con_servicio_y_se_arrancan_solos() {
    let c = leer_manifiesto(&BUENO.replace(
        "\"ejecutable\":\"/usr/bin/solh-discos\"",
        "\"ejecutable\":\"/usr/bin/solh-discos\",\"al_iniciar\":true",
    ))
    .unwrap();
    assert!(c.al_iniciar && c.servicio.is_some());
    assert!(
        !leer_manifiesto(BUENO).unwrap().al_iniciar,
        "por omisión no se arranca solo"
    );
    assert!(leer_manifiesto(&BUENO.replace(
        "\"ejecutable\":\"/usr/bin/solh-discos\"",
        "\"ejecutable\":\"/usr/bin/solh-discos\",\"al_iniciar\":\"si\""
    ))
    .unwrap_err()
    .contains("al_iniciar"));
    let sin_servicio = r#"{"id":"notas","nombre":"Notas","icono":"texto","modulo":"apps/notas/notas.js","servicio":{"al_iniciar":true}}"#;
    assert!(leer_manifiesto(sin_servicio)
        .unwrap_err()
        .contains("servicio"));
    // con un servicio de mentira ya escuchando, «arrancar» lo encuentra y no lanza nada
    let (apps, socks) = (carpeta("inicio-a"), carpeta("inicio-s"));
    std::fs::write(
        apps.join("discos.json"),
        BUENO.replace(
            "\"ejecutable\":\"/usr/bin/solh-discos\"",
            "\"ejecutable\":\"/usr/bin/solh-discos\",\"al_iniciar\":true",
        ),
    )
    .unwrap();
    let _escucha = UnixListener::bind(socket_de(&socks, "discos")).unwrap();
    assert_eq!(arrancar_al_iniciar(&apps, &socks), 1);
    std::fs::write(apps.join("discos.json"), BUENO).unwrap();
    assert_eq!(
        arrancar_al_iniciar(&apps, &socks),
        0,
        "los que no lo piden no se arrancan"
    );
    let _ = std::fs::remove_dir_all(&apps);
    let _ = std::fs::remove_dir_all(&socks);
}

#[test]
fn un_complemento_puede_atender_varios_prefijos_de_la_api_pero_no_los_del_nucleo() {
    let con = |extra: &str| {
        leer_manifiesto(&BUENO.replace(
            "\"ejecutable\":\"/usr/bin/solh-discos\"",
            &format!("\"ejecutable\":\"/usr/bin/solh-discos\",\"prefijos\":{extra}"),
        ))
    };
    let c = con(r#"["/api/git","/api/lsp"]"#).unwrap();
    assert_eq!(c.prefijos, ["/api/git", "/api/lsp"]);
    assert!(
        atiende(&c, "/api/discos")
            && atiende(&c, "/api/git")
            && atiende(&c, "/api/git/estado")
            && atiende(&c, "/api/lsp/abrir")
    );
    assert!(
        !atiende(&c, "/api/gitx")
            && !atiende(&c, "/api/otra")
            && !atiende(&c, "/api/archivos/lista")
    );
    for malo in [
        r#"["/api/archivos"]"#,
        r#"["/api/apps"]"#,
        r#"["/api/terminal"]"#,
        r#"["/api/a/b"]"#,
        r#"["git"]"#,
        r#"["/api/"]"#,
        r#"["/api/Git"]"#,
        r#"["/etc"]"#,
        r#"[1]"#,
    ] {
        assert!(con(malo).is_err(), "{malo}");
    }
    assert!(con(r#"["/api/a1","/api/a2","/api/a3","/api/a4","/api/a5","/api/a6","/api/a7","/api/a8","/api/a9"]"#).is_err(), "hasta 8");
    let sin_servicio = r#"{"id":"notas","nombre":"Notas","icono":"texto","modulo":"apps/notas/notas.js","servicio":{"prefijos":["/api/x"]}}"#;
    assert!(
        leer_manifiesto(sin_servicio).is_err(),
        "los prefijos necesitan un servicio"
    );
}

#[test]
fn solo_cuentan_los_manifiestos_validos_con_el_nombre_de_su_id() {
    let d = carpeta("lista");
    std::fs::write(d.join("discos.json"), BUENO).unwrap();
    std::fs::write(d.join("roto.json"), "{").unwrap();
    std::fs::write(d.join("otro.json"), BUENO).unwrap(); // el nombre no coincide con el id
    std::fs::write(d.join("notas.txt"), BUENO).unwrap();
    let v = instalados_en(&d);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].id, "discos");
    assert!(instalados_en(&d.join("no-existe")).is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn la_lista_de_apps_y_el_reenvio_al_servicio() {
    let (apps, socks, shell) = (carpeta("apps"), carpeta("socks"), carpeta("shell"));
    std::fs::write(apps.join("discos.json"), BUENO).unwrap();
    // Un manifiesto que quedó sin su interfaz (paquete viejo, o `--dev` con el shell del proyecto) no se lista: abrirlo fallaría.
    std::fs::write(
        apps.join("agentes.json"),
        BUENO.replace("discos", "agentes"),
    )
    .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(
            &atender(
                &peticion("GET", "/api/apps", None, ""),
                7878,
                &[],
                &apps,
                &socks,
                &shell
            )
            .unwrap()
            .cuerpo
        )
        .unwrap()["apps"],
        json!([])
    );
    std::fs::create_dir_all(shell.join("apps/discos")).unwrap();
    std::fs::write(
        shell.join("apps/discos/discos.js"),
        "export function montar() {}",
    )
    .unwrap();
    let r = atender(
        &peticion("GET", "/api/apps", None, ""),
        7878,
        &[],
        &apps,
        &socks,
        &shell,
    )
    .unwrap();
    let j: Value = serde_json::from_slice(&r.cuerpo).unwrap();
    assert_eq!(
        j["apps"].as_array().unwrap().len(),
        1,
        "solo Discos, que sí tiene su módulo"
    );
    assert_eq!(j["apps"][0]["id"], "discos");
    assert_eq!(j["apps"][0]["modulo"], "apps/discos/discos.js");
    assert!(
        j["apps"][0].get("servicio").is_none(),
        "el ejecutable no se le muestra al shell"
    );
    assert_eq!(
        atender(
            &peticion("POST", "/api/apps", None, ""),
            7878,
            &[],
            &apps,
            &socks,
            &shell
        )
        .unwrap()
        .estado,
        405
    );

    // un servicio de mentira escuchando en el socket que `solhd` espera
    let escucha = UnixListener::bind(socket_de(&socks, "discos")).unwrap();
    let hilo = std::thread::spawn(move || {
        let mut vistas = Vec::new();
        for flujo in escucha.incoming().take(2).flatten() {
            let mut linea = String::new();
            BufReader::new(&flujo).read_line(&mut linea).unwrap();
            vistas.push(linea.clone());
            let mut flujo = flujo;
            writeln!(
                flujo,
                "{}",
                json!({ "estado": 202, "cuerpo": r#"{"hecho":true}"# })
            )
            .unwrap();
        }
        vistas
    });
    let local = Some("http://127.0.0.1:7878");
    let get = atender(
        &peticion("GET", "/api/discos", None, ""),
        7878,
        &[],
        &apps,
        &socks,
        &shell,
    )
    .unwrap();
    assert_eq!(
        (get.estado, get.cuerpo.as_slice()),
        (202, br#"{"hecho":true}"#.as_slice()),
        "se devuelve el estado y el cuerpo del servicio"
    );
    let post = atender(
        &peticion("POST", "/api/discos/formatear", local, r#"{"a":1}"#),
        7878,
        &[],
        &apps,
        &socks,
        &shell,
    )
    .unwrap();
    assert_eq!(post.estado, 202);
    let vistas = hilo.join().unwrap();
    let pedido: Value = serde_json::from_str(&vistas[1]).unwrap();
    assert_eq!(
        (
            pedido["metodo"].as_str(),
            pedido["ruta"].as_str(),
            pedido["cuerpo"].as_str()
        ),
        (
            Some("POST"),
            Some("/api/discos/formatear"),
            Some(r#"{"a":1}"#)
        )
    );
    assert_eq!(pedido["consulta"][0][0], "id");

    // lo que no es del complemento no se toca, y un POST de otro origen no llega al servicio
    assert!(atender(
        &peticion("GET", "/api/otra", None, ""),
        7878,
        &[],
        &apps,
        &socks,
        &shell
    )
    .is_none());
    assert!(
        atender(
            &peticion("GET", "/api/discosx", None, ""),
            7878,
            &[],
            &apps,
            &socks,
            &shell
        )
        .is_none(),
        "el prefijo es exacto"
    );
    assert_eq!(
        atender(
            &peticion("POST", "/api/discos/formatear", None, "{}"),
            7878,
            &[],
            &apps,
            &socks,
            &shell
        )
        .unwrap()
        .estado,
        403
    );
    assert_eq!(
        atender(
            &peticion(
                "POST",
                "/api/discos/formatear",
                Some("https://example.com"),
                "{}"
            ),
            7878,
            &[],
            &apps,
            &socks,
            &shell
        )
        .unwrap()
        .estado,
        403
    );
    let _ = std::fs::remove_dir_all(&apps);
    let _ = std::fs::remove_dir_all(&socks);
}

#[test]
fn el_pedido_va_en_una_sola_linea_con_el_cuerpo_intacto() {
    let cuerpo = "{\"texto\":\"dos\nlíneas \\ y \u{1}\"}\r\n".repeat(2000);
    let mut salida = Vec::new();
    escribir_pedido(
        &mut salida,
        &peticion("POST", "/api/discos/x", None, &cuerpo),
    )
    .unwrap();
    assert_eq!(salida.iter().filter(|b| **b == b'\n').count(), 1);
    assert_eq!(salida.last(), Some(&b'\n'));
    let v: Value = serde_json::from_slice(&salida).unwrap();
    assert_eq!(
        v,
        json!({ "metodo": "POST", "ruta": "/api/discos/x", "consulta": [["id", "t1"]], "cuerpo": cuerpo })
    );
}

#[test]
fn varios_pedidos_juntos_arrancan_una_sola_instancia_del_servicio() {
    let dir = carpeta("una-instancia");
    let (socket, cuenta) = (dir.join("solh-editor.sock"), dir.join("arranques"));
    // Un «servicio» que solo anota que lo lanzaron; el socket lo abre la prueba cuando ve el primer arranque.
    let programa = dir.join("servicio.sh");
    std::fs::write(
        &programa,
        format!("#!/bin/sh\necho x >> '{}'\nsleep 3\n", cuenta.display()),
    )
    .unwrap();
    std::fs::set_permissions(
        &programa,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    let c = leer_manifiesto(BUENO).unwrap();
    let hilos: Vec<_> = (0..4)
        .map(|_| {
            let (c, socket, programa) = (c.clone(), socket.clone(), programa.display().to_string());
            std::thread::spawn(move || conectar(&c, &socket, &programa, &[]).is_ok())
        })
        .collect();
    let limite = Instant::now() + Duration::from_secs(10);
    while !cuenta.exists() && Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(400)); // margen para que, sin el cerrojo, los demás pedidos lancen el suyo
    let escucha = UnixListener::bind(&socket).unwrap();
    assert!(
        hilos.into_iter().all(|h| h.join().unwrap()),
        "todos los pedidos llegan al servicio"
    );
    drop(escucha);
    assert_eq!(
        std::fs::read_to_string(&cuenta).unwrap().lines().count(),
        1,
        "una sola instancia para todos"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn si_el_servicio_no_arranca_se_avisa_y_no_se_cuelga() {
    let (apps, socks, shell) = (
        carpeta("sinsrv-a"),
        carpeta("sinsrv-s"),
        carpeta("sinsrv-shell"),
    );
    // Un ejecutable que no existe ni en la máquina de pruebas ni en la instalada: el resultado no debe depender de qué complementos haya.
    std::fs::write(
        apps.join("discos.json"),
        BUENO.replace(
            "/usr/bin/solh-discos",
            "/usr/bin/solh-inexistente-de-prueba",
        ),
    )
    .unwrap();
    let inicio = Instant::now();
    let r = atender(
        &peticion("GET", "/api/discos", None, ""),
        7878,
        &[],
        &apps,
        &socks,
        &shell,
    )
    .unwrap();
    assert_eq!(r.estado, 503);
    assert!(String::from_utf8_lossy(&r.cuerpo).contains("Discos"));
    assert!(inicio.elapsed() < Duration::from_secs(7));
    let _ = std::fs::remove_dir_all(&apps);
    let _ = std::fs::remove_dir_all(&socks);
}
