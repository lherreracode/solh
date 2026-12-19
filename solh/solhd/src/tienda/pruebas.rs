use super::*;

const CAT: &str = r##"{"categorias":[{"id":"multimedia","nombre":"Multimedia","icono":"reproductor"}],
        "apps":[{"id":"vlc","nombre":"VLC","descripcion":"Reproductor.","categoria":"multimedia","paquetes":["vlc"],"comando":["vlc"],"color":"#f08c1a","destacado":true},
                {"id":"htop","nombre":"htop","descripcion":"Monitor.","categoria":"multimedia","paquetes":["htop"]}]}"##;

#[test]
fn el_catalogo_de_verdad_se_lee_y_es_coherente() {
    let t = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../profiles/kiosk/tienda/catalogo.json"),
    )
    .unwrap();
    let c = leer_catalogo(&t).unwrap();
    assert!(c.programas.len() >= 5 && c.categorias.len() >= 5);
    assert!(c.programas.iter().any(|p| p.destacado));
    // Todos los programas con paquetes de verdad: nada del catálogo es una opción de apt disfrazada.
    assert!(c
        .programas
        .iter()
        .all(|p| p.paquetes.iter().all(|q| paquete_valido(q))));
    assert!(
        c.programas
            .iter()
            .find(|p| p.id == "ia")
            .is_some_and(|p| p.requiere_nvidia),
        "IA LH solo se ofrece con placa NVIDIA"
    );
    for (id, paquete) in [("documentos", "solh-documentos"), ("hojas", "solh-hojas")] {
        let p = c.programas.iter().find(|p| p.id == id).unwrap();
        assert_eq!(p.app.as_deref(), Some(id));
        assert_eq!(p.paquetes, [paquete]);
    }
    // OpenSpec, REA y Gentle AI: herramientas de agentes.rs, sin paquetes apt ni ventana propia (se usan desde la Terminal o el panel del Editor).
    for h in ["openspec", "rea", "gentle-ai"] {
        let p = c
            .programas
            .iter()
            .find(|p| p.herramienta.as_deref() == Some(h))
            .unwrap_or_else(|| panic!("falta {h} en la Tienda"));
        assert!(
            p.paquetes.is_empty() && p.comando.is_empty() && p.app.is_none(),
            "{h}"
        );
        assert!(
            crate::agentes::orden_herramienta(h, false).is_some()
                && crate::agentes::orden_herramienta(h, true).is_some(),
            "{h}"
        );
    }
}

#[test]
fn las_herramientas_no_son_paquetes_y_se_validan() {
    let cat = CAT.replace(r#"{"id":"htop""#, r#"{"id":"openspec","nombre":"OpenSpec","descripcion":"Specs.","categoria":"multimedia","herramienta":"openspec"},{"id":"htop""#);
    let c = leer_catalogo(&cat).unwrap();
    let p = c.programas.iter().find(|p| p.id == "openspec").unwrap();
    assert_eq!(p.herramienta.as_deref(), Some("openspec"));
    let malo = |de: &str, a: &str| leer_catalogo(&cat.replace(de, a)).unwrap_err();
    assert!(malo(
        r#""herramienta":"openspec""#,
        r#""herramienta":"x; rm -rf ~""#
    )
    .contains("herramienta"));
    assert!(malo(
        r#""herramienta":"openspec""#,
        r#""herramienta":"openspec","paquetes":["vlc"]"#
    )
    .contains("a la vez"));
    assert!(malo(
        r#""herramienta":"openspec""#,
        r#""herramienta":"openspec","comando":["openspec"]"#
    )
    .contains("comando"));
    assert!(
        malo(r#","herramienta":"openspec""#, "").contains("paquetes"),
        "sin herramienta hacen falta paquetes"
    );
    // El estado sale de agentes.rs: solo cuentan las instaladas y la versión es opcional.
    let estado = herramientas_de(
        &json!({"herramientas": [{"id": "openspec", "instalado": true, "version": "1.2.3"}, {"id": "rea", "instalado": false}, {"id": "gentle-ai", "instalado": true, "version": null}]}),
    );
    assert_eq!(estado.get("openspec").map(String::as_str), Some("1.2.3"));
    assert!(!estado.contains_key("rea") && estado.get("gentle-ai").is_some_and(|v| v.is_empty()));
    let sin = HashMap::new();
    let j = json_programa(p, &sin, &estado, &sin, &[]);
    assert_eq!(
        (
            j["instalado"].as_bool(),
            j["version"].as_str(),
            j["herramienta"].as_bool(),
            j["abrible"].as_bool()
        ),
        (Some(true), Some("1.2.3"), Some(true), Some(false)),
        "sin app propia no hay «Abrir»"
    );
    assert_eq!(
        j["actualizable"], false,
        "sin saber la última versión no se ofrece actualizar"
    );
    assert_eq!(json_programa(p, &sin, &sin, &sin, &[])["instalado"], false);
    // Recién instalada (la última) no hay nada que actualizar; con una versión posterior publicada, sí.
    let misma: HashMap<String, String> = [("openspec".to_string(), "1.2.3".to_string())].into();
    assert_eq!(
        json_programa(p, &sin, &estado, &misma, &[])["actualizable"],
        false
    );
    let nueva: HashMap<String, String> = [("openspec".to_string(), "1.3.0".to_string())].into();
    let j = json_programa(p, &sin, &estado, &nueva, &[]);
    assert_eq!(
        (j["actualizable"].as_bool(), j["version_nueva"].as_str()),
        (Some(true), Some("1.3.0"))
    );
}

#[test]
fn valida_cada_entrada_del_catalogo() {
    let ok = leer_catalogo(CAT).unwrap();
    assert_eq!(ok.programas[0].comando, ["vlc"]);
    assert_eq!(ok.programas[0].color.as_deref(), Some("#f08c1a"));
    assert!(!ok.programas[1].destacado && ok.programas[1].comando.is_empty());
    let malo = |de: &str, a: &str| leer_catalogo(&CAT.replace(de, a)).unwrap_err();
    assert!(malo("\"id\":\"vlc\"", "\"id\":\"Vlc\"").contains("Identificador"));
    assert!(malo("\"id\":\"htop\"", "\"id\":\"vlc\"").contains("repetido"));
    assert!(malo("\"paquetes\":[\"vlc\"]", "\"paquetes\":[\"--malo\"]").contains("paquetes"));
    assert!(malo("\"paquetes\":[\"vlc\"]", "\"paquetes\":[]").contains("paquetes"));
    assert!(malo(
        "\"categoria\":\"multimedia\",\"paquetes\":[\"vlc\"]",
        "\"categoria\":\"nada\",\"paquetes\":[\"vlc\"]"
    )
    .contains("no existe"));
    assert!(malo("#f08c1a", "rojo").contains("color"));
    assert!(malo("[\"vlc\"],\"color\"", "[\"/tmp/x\"],\"color\"").contains("comando"));
    assert!(leer_catalogo("{").is_err() && leer_catalogo("{}").is_err());
}

#[test]
fn lo_que_requiere_nvidia_solo_se_ve_con_nvidia_o_si_ya_esta_instalado() {
    let cat = CAT.replace(
        r#""paquetes":["htop"]"#,
        r#""paquetes":["htop"],"requiere":"nvidia""#,
    );
    let c = leer_catalogo(&cat).unwrap();
    let (vlc, htop) = (&c.programas[0], &c.programas[1]);
    assert!(!vlc.requiere_nvidia && htop.requiere_nvidia);
    let nada = HashMap::new();
    let con_htop: HashMap<String, String> = [("htop".to_string(), "3.4".to_string())].into();
    assert!(visible(vlc, false, &nada), "lo demás se ve siempre");
    assert!(visible(htop, true, &nada), "con NVIDIA se ofrece");
    assert!(!visible(htop, false, &nada), "sin NVIDIA no se ofrece");
    assert!(
        visible(htop, false, &con_htop),
        "instalado se sigue viendo, para poder quitarlo"
    );
    assert!(
        leer_catalogo(&cat.replace(r#""requiere":"nvidia""#, r#""requiere":"amd""#))
            .unwrap_err()
            .contains("requiere")
    );
}

#[test]
fn detecta_la_placa_nvidia_y_no_su_audio_hdmi() {
    use solh_comun::drivers::Dispositivo;
    struct Con(Vec<Dispositivo>);
    impl crate::lecturas::Lecturas for Con {
        fn hardware(&self) -> crate::lecturas::Hardware {
            crate::lecturas::Hardware {
                pci: self.0.clone(),
                usb: vec![],
                cpuinfo: String::new(),
            }
        }
        fn usb_en_vivo(&self) -> bool {
            false
        }
        fn indices_apt(&self) -> bool {
            true
        }
        fn es_bloque(&self, _: &std::path::Path) -> bool {
            false
        }
        fn sysfs_de_bloque(&self, _: &str) -> Option<std::path::PathBuf> {
            None
        }
    }
    let d = |vendor, clase| Dispositivo {
        ranura: "0000:01:00.0".into(),
        vendor,
        device: 0x2484,
        clase,
        controlador: None,
    };
    let equipo = |v: Vec<Dispositivo>| -> Equipo { std::sync::Arc::new(Con(v)) };
    assert!(hay_nvidia(&equipo(vec![
        d(0x8086, 0x030000),
        d(0x10de, 0x030000)
    ])));
    assert!(
        hay_nvidia(&equipo(vec![d(0x10de, 0x030200)])),
        "también como controlador 3D"
    );
    assert!(
        !hay_nvidia(&equipo(vec![d(0x10de, 0x040300)])),
        "el audio HDMI de NVIDIA no es una placa de video"
    );
    assert!(!hay_nvidia(&equipo(vec![
        d(0x1002, 0x030000),
        d(0x8086, 0x030000)
    ])));
}

#[test]
fn lee_lo_instalado_de_dpkg() {
    let s = "vlc\tinstalled\t3.0.21-1\nhtop\tconfig-files\t3.4\nremmina\tinstalled\t1.4\nxx\tnot-installed\t\n";
    let m = instalados_de(s);
    assert_eq!(m.get("vlc").map(String::as_str), Some("3.0.21-1"));
    assert!(
        m.contains_key("remmina") && !m.contains_key("htop") && !m.contains_key("xx"),
        "solo los instalados de verdad: {m:?}"
    );
}

#[test]
fn avisa_una_vez_por_version_nueva_del_nucleo() {
    let a = |p: &str, v: &str| Actualizable {
        paquete: p.into(),
        nueva: v.into(),
        actual: "1".into(),
    };
    let mut avisado = String::new();
    assert_eq!(
        aviso_de_nucleo(&mut avisado, &[a("vlc", "2")]),
        None,
        "lo de Debian no avisa"
    );
    let texto = aviso_de_nucleo(
        &mut avisado,
        &[a("solh-cef", "2"), a("vlc", "2"), a("solh-base", "3")],
    )
    .unwrap();
    assert!(
        texto.contains("solh-base 3, solh-cef 2") && !texto.contains("vlc"),
        "{texto}"
    );
    assert_eq!(
        aviso_de_nucleo(&mut avisado, &[a("solh-base", "3"), a("solh-cef", "2")]),
        None,
        "no se repite"
    );
    assert!(
        aviso_de_nucleo(&mut avisado, &[a("solh-cef", "4")]).is_some(),
        "otra versión vuelve a avisar"
    );
    assert_eq!(
        aviso_de_nucleo(&mut avisado, &[]),
        None,
        "ya actualizado: nada que decir"
    );
}

#[test]
fn lee_las_actualizaciones_de_apt() {
    let s = "Listing...\nvlc/stable-security 3.0.21-1~deb13u2 amd64 [upgradable from: 3.0.21-1~deb13u1]\nlibssl3t64/stable 3.5.1-1+deb13u2 amd64 [upgradable from: 3.5.1-1+deb13u1]\nbasura sin barra\n";
    let a = actualizables_de(s);
    assert_eq!(a.len(), 2);
    assert_eq!(
        (
            a[0].paquete.as_str(),
            a[0].nueva.as_str(),
            a[0].actual.as_str()
        ),
        ("vlc", "3.0.21-1~deb13u2", "3.0.21-1~deb13u1")
    );
    assert_eq!(a[1].paquete, "libssl3t64");
    assert!(actualizables_de("Listing... Done\n").is_empty());
}

#[test]
fn cada_operacion_se_traduce_a_una_orden_del_ayudante() {
    let c = leer_catalogo(CAT).unwrap();
    assert_eq!(
        plan(&c, "instalar", Some("vlc")).unwrap().0,
        ["instalar", "vlc"]
    );
    assert_eq!(
        plan(&c, "quitar", Some("htop")).unwrap().0,
        ["quitar", "htop"]
    );
    assert_eq!(
        plan(&c, "actualizar", Some("vlc")).unwrap().0,
        ["actualizar", "vlc"]
    );
    assert_eq!(plan(&c, "actualizar-todo", None).unwrap().0, ["actualizar"]);
    assert_eq!(plan(&c, "indices", None).unwrap().0, ["indices"]);
    assert!(
        plan(&c, "instalar", Some("nmap")).is_err(),
        "un programa que no está en el catálogo no se instala"
    );
    assert!(plan(&c, "instalar", None).is_err() && plan(&c, "formatear", Some("vlc")).is_err());
    let completo = leer_catalogo(&CAT.replace(
        "\"destacado\":true",
        "\"destacado\":true,\"con_recomendados\":true",
    ))
    .unwrap();
    assert_eq!(
        plan(&completo, "instalar", Some("vlc")).unwrap().0,
        ["instalar-completo", "vlc"]
    );
}

#[test]
fn simulado_instala_quita_y_no_deja_dos_operaciones_a_la_vez() {
    let dir = std::env::temp_dir().join(format!("solh-tienda-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let con_herramienta = CAT.replace(r#"{"id":"htop""#, r#"{"id":"openspec","nombre":"OpenSpec","descripcion":"Specs.","categoria":"multimedia","herramienta":"openspec"},{"id":"htop""#);
    std::fs::write(dir.join("c.json"), con_herramienta).unwrap();
    // El entorno es de todo el proceso: este es el único test que usa SOLH_CATALOGO.
    // SAFETY: set_var no es seguro si otro hilo lee el entorno a la vez. Solo este test escribe SOLH_CATALOGO y ningún otro la lee; es un riesgo aceptado en las pruebas.
    unsafe { std::env::set_var("SOLH_CATALOGO", dir.join("c.json")) };
    // Con una pausa entre líneas, la operación dura lo suficiente para ver que no entra otra a la vez.
    let simuladas =
        std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::from_millis(60)));
    let sis: Sistema = simuladas.clone();
    let equipo: Equipo = std::sync::Arc::new(crate::lecturas::LecturasSimuladas);
    let esperar = |t: &str| {
        for _ in 0..100 {
            let r = crate::trabajos::trabajo(&Peticion {
                metodo: "GET".into(),
                ruta: String::new(),
                consulta: vec![("id".into(), t.into())],
                cabeceras: vec![],
                cuerpo: vec![],
            })
            .unwrap();
            if r["fin"] == true {
                return r;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("no terminó")
    };
    let estado = |id: &str| {
        catalogo_json(&sis, &equipo).unwrap()["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .unwrap()["instalado"]
            .as_bool()
            .unwrap()
    };
    assert!(
        estado("vlc") && estado("htop"),
        "vlc y htop empiezan instalados en el simulado"
    );
    let r = lanzar("quitar", Some("htop"), &sis).unwrap();
    assert_eq!(
        lanzar("indices", None, &sis).unwrap_err().codigo(),
        409,
        "mientras corre una operación no entra otra"
    );
    assert_eq!(catalogo_json(&sis, &equipo).unwrap()["ocupado"], true);
    let fin = esperar(r["trabajo"].as_str().unwrap());
    assert!(fin["ok"] == true && fin["lineas"].as_array().unwrap().len() >= 4);
    assert!(!estado("htop"), "tras quitarlo ya no figura instalado");
    let r = lanzar("instalar", Some("htop"), &sis).unwrap();
    esperar(r["trabajo"].as_str().unwrap());
    assert!(estado("htop"));
    assert_eq!(catalogo_json(&sis, &equipo).unwrap()["ocupado"], false);
    assert_eq!(
        lanzar("instalar", Some("no-existe"), &sis)
            .unwrap_err()
            .codigo(),
        404
    );
    // Una herramienta para agentes se instala y se quita igual (en el simulado, sin ejecutar nada).
    assert!(!estado("openspec"));
    let r = lanzar("instalar", Some("openspec"), &sis).unwrap();
    esperar(r["trabajo"].as_str().unwrap());
    assert!(estado("openspec"));
    let r = lanzar("quitar", Some("openspec"), &sis).unwrap();
    esperar(r["trabajo"].as_str().unwrap());
    assert!(!estado("openspec"));

    assert_eq!(
        abrir("htop", &sis).unwrap_err().codigo(),
        400,
        "sin ventana no se abre"
    );
    assert_eq!(abrir("vlc", &sis).unwrap()["simulado"], true);
    let a = actualizaciones_json(
        &sis,
        &(std::sync::Arc::new(crate::lecturas::LecturasSimuladas) as Equipo),
    )
    .unwrap();
    assert_eq!(a["indices"], true);
    assert_eq!(
        pendientes_json()["pendientes"],
        a["actualizaciones"].as_array().unwrap().len(),
        "el contador del aviso es lo pendiente"
    );
    assert_eq!(
        buscar_ahora(&sis),
        Ok(a["actualizaciones"].as_array().unwrap().len())
    );
    assert!(
        pendientes_json()["ultima_busqueda"].is_u64(),
        "una búsqueda deja anotada su hora"
    );
    let en_curso = lanzar("indices", None, &sis).unwrap();
    assert!(
        buscar_ahora(&sis).is_err(),
        "la búsqueda automática no se mete en una operación en curso"
    );
    esperar(en_curso["trabajo"].as_str().unwrap());
    assert!(a["actualizaciones"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["paquete"] == "vlc" && x["programa"] == "VLC"));
    // Lo que se habría ejecutado: apt por el ayudante con sudo; la herramienta como el usuario; abrir, el comando del catálogo.
    let lineas: Vec<String> = simuladas.anotadas().iter().map(|o| o.linea()).collect();
    let ayudante = ayudante();
    for esperada in [
        format!("sudo -n {ayudante} tienda quitar htop"),
        format!("sudo -n {ayudante} tienda instalar htop"),
        format!("sudo -n {ayudante} tienda indices"),
        "vlc".into(),
    ] {
        assert!(
            lineas.contains(&esperada),
            "falta «{esperada}» en {lineas:?}"
        );
    }
    assert!(
        lineas
            .iter()
            .any(|l| l.starts_with("/bin/bash -c ") && l.contains("openspec")),
        "{lineas:?}"
    );
    assert!(
        !lineas
            .iter()
            .any(|l| l.contains("tienda instalar openspec")),
        "una herramienta nunca pasa por apt"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn la_vigilancia_busca_cada_periodo_y_reintenta_antes_si_falla() {
    use std::sync::atomic::AtomicUsize;
    let llamadas = AtomicUsize::new(0);
    let (ms, inicio) = (Duration::from_millis, std::time::Instant::now());
    // 1.ª búsqueda sin red (falla), 2.ª y 3.ª bien: tras el fallo espera el reintento (corto), tras un éxito espera el período (largo)
    let buenas = vigilar(ms(1), ms(120), ms(5), Some(3), &|| {
        if llamadas.fetch_add(1, Ordering::SeqCst) == 0 {
            Err("sin red".into())
        } else {
            Ok(2)
        }
    });
    assert_eq!((buenas, llamadas.load(Ordering::SeqCst)), (2, 3));
    let total = inicio.elapsed();
    assert!(
        total >= ms(120) && total < ms(1000),
        "esperó el período tras el éxito y el reintento corto tras el fallo: {total:?}"
    );
}

#[test]
fn ids_y_paquetes_no_aceptan_opciones_ni_rutas() {
    for ok in ["vlc", "0ad", "obs-studio", "a1"] {
        assert!(id_valido(ok), "{ok}");
    }
    for mal in ["", "-x", "A", "a b", "a/b", "a_b", &"a".repeat(41)] {
        assert!(!id_valido(mal), "{mal}");
    }
}
