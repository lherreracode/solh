use super::*;

/// `solh-base` se compila con `aislar-pruebas` en las pruebas de solhd (ver `[dev-dependencies]`): sin eso, una prueba que se olvide de aislarse
/// escribiría en la carpeta personal de quien las corre.
#[test]
fn las_pruebas_nunca_ven_la_casa_real() {
    let real = std::env::var_os("HOME");
    assert!(
        entorno::var_os("HOME").is_some() && entorno::var_os("HOME") != real,
        "sin aislar, la casa es una temporal de las pruebas"
    );
    assert!(
        entorno::var_os("DISPLAY").is_none() && entorno::var_os("XDG_CONFIG_HOME").is_none(),
        "sin sesión gráfica ni configuración real"
    );
}

#[test]
fn los_complementos_se_prueban_al_final_y_cada_grupo_esta_una_vez() {
    assert_eq!(
        GRUPOS.last().map(|g| g.0),
        Some("complementos"),
        "un paquete instalado no puede tapar una ruta de solhd"
    );
    let nombres: std::collections::HashSet<_> = GRUPOS.iter().map(|g| g.0).collect();
    assert_eq!(nombres.len(), GRUPOS.len());
}
fn config() -> Config {
    Config::simulada(
        7878,
        PathBuf::from("/nada"),
        "abc".into(),
        std::time::Duration::ZERO,
    )
}
fn peticion(metodo: &str, ruta: &str, cabeceras: &[(&str, &str)]) -> Peticion {
    Peticion {
        metodo: metodo.into(),
        ruta: ruta.into(),
        consulta: vec![],
        cabeceras: cabeceras
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        cuerpo: Vec::new(),
    }
}
#[test]
fn solo_la_api_con_token_puede_mandar_un_cuerpo_grande() {
    let c = config();
    let host = ("host", "localhost:7878");
    let token = ("x-solh-token", "abc");
    let estado = |ruta: &str, cabeceras: &[(&str, &str)]| {
        autorizar_cuerpo(&c, &peticion("POST", ruta, cabeceras))
            .err()
            .map(|e| e.0)
    };
    assert_eq!(estado("/api/editor", &[host, token]), None);
    assert_eq!(estado("/api/editor", &[host]), Some(401));
    assert_eq!(estado("/api/editor", &[token]), Some(421));
    assert_eq!(
        estado(
            "/api/editor",
            &[host, token, ("origin", "http://ejemplo.com")]
        ),
        Some(403)
    );
    assert_eq!(estado("/index.html", &[host, token]), Some(413));
    assert_eq!(estado("/api/correo/oauth/callback", &[host]), Some(413));
}

#[test]
fn un_panic_no_impide_responder_la_peticion_siguiente() {
    let mutex = std::sync::Mutex::new(42);
    let fallo = responder_sin_caer(|| {
        let _guardia = bloquear(&mutex);
        panic!("fallo simulado en una petición");
    });
    assert_eq!(fallo.estado, 500);
    assert!(mutex.is_poisoned());
    assert_eq!(*bloquear(&mutex), 42);

    let c = config();
    let ping = peticion(
        "GET",
        "/api/ping",
        &[("host", "localhost:7878"), ("x-solh-token", "abc")],
    );
    assert_eq!(responder_sin_caer(|| enrutar(&c, &ping)).estado, 200);
}

#[test]
fn sistema_conserva_los_tipos_del_panel() {
    let c = config();
    let host = ("host", "localhost:7878");
    let token = ("x-solh-token", "abc");
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/sistema", &[host])).estado,
        401
    );
    let r = enrutar(&c, &peticion("GET", "/api/sistema", &[host, token]));
    assert_eq!(r.estado, 200);
    let datos: serde_json::Value = serde_json::from_slice(&r.cuerpo).unwrap();
    assert_eq!(datos.as_object().unwrap().len(), 15);
    assert!(datos["gpus"].is_array());
    assert!(
        datos["discos_sin_montar"].is_array(),
        "los discos sin montar con actividad van en una lista aparte"
    );
    // GPU: nulo si el equipo no da datos; si los da, el origen conocido y números donde corresponde.
    let gpu = datos.get("gpu").unwrap();
    assert!(
        gpu.is_null()
            || (matches!(gpu["origen"].as_str(), Some("amdgpu" | "i915" | "nvidia"))
                && gpu
                    .as_object()
                    .unwrap()
                    .values()
                    .all(|v| v.is_null() || v.is_string() || v.is_u64())),
        "{gpu}"
    );
    for campo in ["ahora_ms", "nucleos"] {
        assert!(datos[campo].is_i64(), "{campo}");
    }
    assert!(datos["equipo"].is_string());
    let cpu = datos.get("cpu").unwrap();
    assert!(cpu.is_null() || cpu.is_number());
    for nucleo in ["cpu_por_nucleo", "cpu_por_nucleo_fisico"]
        .into_iter()
        .flat_map(|campo| datos[campo].as_array().unwrap())
    {
        assert!(nucleo["id"].is_u64());
        assert!(
            nucleo["uso"].is_null()
                || nucleo["uso"]
                    .as_f64()
                    .is_some_and(|uso| (0.0..=100.0).contains(&uso))
        );
    }
    for (grupo, campos) in [
        (
            "memoria",
            &["total", "usada", "swap_total", "swap_usada"][..],
        ),
        ("temperatura", &["celsius"][..]),
        ("bateria", &["porcentaje", "cantidad"][..]),
        ("red", &["rx_por_s", "tx_por_s"][..]),
        (
            "disco_io",
            &["lectura_por_s", "escritura_por_s", "actividad_porcentaje"][..],
        ),
    ] {
        let medidas = datos.get(grupo).unwrap();
        if !medidas.is_null() {
            for campo in campos {
                let medida = medidas.get(campo).unwrap();
                assert!(
                    medida.is_number() || (matches!(grupo, "red" | "disco_io") && medida.is_null()),
                    "{grupo}.{campo}"
                );
            }
        }
    }
    for disco in datos["discos"].as_array().unwrap() {
        assert!(disco["montaje"].is_string() && disco["total"].is_i64() && disco["libre"].is_i64());
    }
}

#[test]
fn rutas_de_ajustes_conservan_validacion_y_simulacion() {
    let c = config();
    let host = ("host", "localhost:7878");
    let token = ("x-solh-token", "abc");
    let local = ("origin", "http://localhost:7878");
    let externo = ("origin", "https://otro.example");
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/ajustes/bloqueo", &[host])).estado,
        401
    );
    let bloqueo = enrutar(&c, &peticion("GET", "/api/ajustes/bloqueo", &[host, token]));
    assert_eq!(bloqueo.estado, 200);
    let estado: serde_json::Value = serde_json::from_slice(&bloqueo.cuerpo).unwrap();
    assert_eq!(
        estado["opciones"],
        serde_json::json!([0, 1, 2, 5, 10, 15, 30, 60])
    );
    assert!(estado["minutos"].is_u64() && estado["clave_cambiada"].is_boolean());
    let disponible = estado["disponible"].as_bool().unwrap();
    let motivo = estado.get("motivo").unwrap();
    assert!(if disponible {
        motivo.is_null()
    } else {
        motivo.is_string()
    });
    assert_eq!(
        enrutar(
            &c,
            &peticion("GET", "/api/ajustes/hora/ntp", &[host, token])
        )
        .estado,
        404
    );
    assert_eq!(
        enrutar(
            &c,
            &peticion("POST", "/api/ajustes/hora/ntp", &[host, token, externo])
        )
        .estado,
        403
    );
    for metodo in ["PUT", "DELETE", "PATCH"] {
        assert_eq!(
            enrutar(
                &c,
                &peticion(metodo, "/api/ajustes/hora/ntp", &[host, token, externo])
            )
            .estado,
            403,
            "{metodo} desde otro origen"
        );
    }

    for (ruta, campo, valor) in [
        ("/api/ajustes/hora/ntp", "activo", "1"),
        ("/api/ajustes/energia/perfil", "perfil", "balanced"),
    ] {
        let mut p = peticion("POST", ruta, &[host, token, local]);
        p.consulta.push((campo.into(), valor.into()));
        let respuesta = enrutar(&c, &p);
        assert_eq!(respuesta.estado, 200, "{ruta}");
        let cuerpo: serde_json::Value = serde_json::from_slice(&respuesta.cuerpo).unwrap();
        assert_eq!(cuerpo["simulado"], true, "{ruta}");
    }

    let mut fecha = peticion("POST", "/api/ajustes/hora/fecha", &[host, token, local]);
    fecha.consulta = vec![
        ("fecha".into(), "2028-02-29".into()),
        ("hora".into(), "10:00".into()),
    ];
    let respuesta = enrutar(&c, &fecha);
    assert_eq!(respuesta.estado, 200);
    assert_eq!(respuesta.cuerpo, br#"{"ok":true,"simulado":true}"#);
    fecha.consulta[0].1 = "2026-11-18; poweroff".into();
    assert_eq!(enrutar(&c, &fecha).estado, 400);

    let mut p = peticion(
        "POST",
        "/api/ajustes/pantalla/brillo",
        &[host, token, local],
    );
    p.consulta.push(("valor".into(), "101".into()));
    assert_eq!(enrutar(&c, &p).estado, 400);
}

#[test]
fn teclado_simulado_valida_distribucion_y_variante() {
    let c = config();
    let mut p = peticion(
        "POST",
        "/api/ajustes/teclado",
        &[("host", "localhost:7878"), ("x-solh-token", "abc")],
    );
    p.consulta = vec![
        ("layout".into(), "us".into()),
        ("variante".into(), "intl".into()),
    ];
    let respuesta = enrutar(&c, &p);
    if respuesta.estado == 503 {
        assert_eq!(
            respuesta.cuerpo,
            Respuesta::error(503, "Falta xkb-data.").cuerpo
        );
    } else {
        assert_eq!(respuesta.estado, 200);
        assert_eq!(respuesta.cuerpo, br#"{"ok":true,"simulado":true}"#);
        p.consulta[1].1 = "solh_inexistente".into();
        assert_eq!(enrutar(&c, &p).estado, 400);
    }
    p.consulta[0].1 = "us; reboot".into();
    assert_eq!(enrutar(&c, &p).estado, 400);
}

#[test]
fn sonido_y_energia_validan_antes_de_simular() {
    let c = config();
    let cabeceras = [("host", "localhost:7878"), ("x-solh-token", "abc")];
    let mut p = peticion("POST", "/api/ajustes/sonido", &cabeceras);
    p.consulta = vec![
        ("direccion".into(), "salida".into()),
        ("accion".into(), "volumen".into()),
        ("valor".into(), "50".into()),
    ];
    // En simulado responde lo mismo que en real (el estado del sonido después del cambio), marcado como simulado.
    let r: serde_json::Value = serde_json::from_slice(&enrutar(&c, &p).cuerpo).unwrap();
    assert_eq!(
        (r["simulado"].as_bool(), r["disponible"].as_bool()),
        (Some(true), Some(true))
    );
    p.consulta[2].1 = "101".into();
    assert_eq!(enrutar(&c, &p).estado, 400);
    p.ruta = "/api/ajustes/energia/perfil".into();
    p.consulta = vec![("perfil".into(), "balanced".into())];
    assert_eq!(
        enrutar(&c, &p).cuerpo,
        br#"{"perfil":"balanced","simulado":true}"#
    );
    p.consulta[0].1 = "unknown".into();
    assert_eq!(enrutar(&c, &p).estado, 400);
}

#[test]
fn wifi_simulado_valida_y_cambia_el_estado_de_ejemplo() {
    let c = config();
    let cabeceras = [("host", "localhost:7878"), ("x-solh-token", "abc")];
    let estado = || -> serde_json::Value {
        serde_json::from_slice(
            &enrutar(&c, &peticion("GET", "/api/ajustes/wifi", &cabeceras)).cuerpo,
        )
        .unwrap()
    };
    let e = estado();
    assert_eq!(
        (e["simulado"].as_bool(), e["activado"].as_bool()),
        (Some(true), Some(true))
    );
    let adaptador = e["adaptadores"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(e["adaptadores"][0]["estado"], 100);
    let accion = |accion: &str, cuerpo: serde_json::Value| {
        let mut p = peticion("POST", "/api/ajustes/wifi", &cabeceras);
        p.consulta = vec![("accion".into(), accion.into())];
        p.cuerpo = cuerpo.to_string().into_bytes();
        enrutar(&c, &p)
    };
    // Lo mismo que rechaza NetworkManager: adaptador desconocido, perfil inexistente, contraseña corta.
    assert_eq!(
        accion("scan", serde_json::json!({"adaptador": "/otro"})).estado,
        400
    );
    assert_eq!(
        accion(
            "perfil",
            serde_json::json!({"adaptador": adaptador, "perfil": "nada"})
        )
        .estado,
        400
    );
    let oficina = e["adaptadores"][0]["redes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["nombre"] == "Oficina")
        .unwrap()["ap"]
        .clone();
    assert_eq!(
        accion(
            "conectar",
            serde_json::json!({"adaptador": adaptador, "ap": "/no/existe"})
        )
        .estado,
        400
    );
    assert_eq!(accion("conectar", serde_json::json!({"adaptador": adaptador, "ssid": "Oculta", "seguridad": "psk", "clave": "corta"})).estado, 400);
    assert_eq!(accion("accion-rara", serde_json::json!({})).estado, 400);
    let ok = accion(
        "conectar",
        serde_json::json!({"adaptador": adaptador, "ap": oficina, "clave": "secreta"}),
    );
    assert_eq!(ok.cuerpo, br#"{"ok":true,"simulado":true}"#);
    let e = estado();
    let redes = e["adaptadores"][0]["redes"].as_array().unwrap();
    assert_eq!(
        (redes[0]["nombre"].as_str(), redes[0]["actual"].as_bool()),
        (Some("Oficina"), Some(true)),
        "la conectada va primero"
    );
    assert_eq!(e["adaptadores"][0]["perfiles"].as_array().unwrap().len(), 2);
    assert_eq!(
        accion(
            "olvidar",
            serde_json::json!({"adaptador": adaptador, "perfil": "sim-casa"})
        )
        .estado,
        200
    );
    assert_eq!(
        accion("radio", serde_json::json!({"activo": false})).estado,
        200
    );
    let e = estado();
    assert_eq!(
        (
            e["activado"].as_bool(),
            e["adaptadores"][0]["estado"].as_u64()
        ),
        (Some(false), Some(20))
    );
    assert_eq!(e["adaptadores"][0]["perfiles"].as_array().unwrap().len(), 1);
    // El cuerpo se lee igual que en real.
    let mut p = peticion("POST", "/api/ajustes/wifi", &cabeceras);
    p.consulta = vec![("accion".into(), "conectar".into())];
    p.cuerpo = b"json incompleto".to_vec();
    let invalido = enrutar(&c, &p);
    assert_eq!(invalido.estado, 400);
    assert_eq!(
        invalido.cuerpo,
        Respuesta::error(400, "Petición no válida.").cuerpo
    );
    p.cuerpo = vec![b'a'; 4097];
    assert_eq!(enrutar(&c, &p).estado, 413);
    p.cuerpo = b"json incompleto".to_vec();
    p.consulta = vec![("accion".into(), "estado".into())];
    let estado = enrutar(&c, &p);
    assert_eq!(estado.estado, 400);
    assert_eq!(
        estado.cuerpo,
        Respuesta::error(400, "Petición no válida.").cuerpo
    );
    p.consulta[0].1 = "desconocida".into();
    let desconocida = enrutar(&c, &p);
    assert_eq!(desconocida.estado, 400);
    assert_eq!(
        desconocida.cuerpo,
        Respuesta::error(400, "Acción Wi-Fi no válida.").cuerpo
    );
}

#[test]
fn las_rutas_de_los_complementos_pasan_por_el_mismo_control_de_acceso() {
    // Sin complemento instalado no existen (404), pero antes de eso el token y el origen se exigen igual que en el resto de la API.
    let c = config();
    let host = ("host", "localhost:7878");
    let token = ("x-solh-token", "abc");
    let externo = ("origin", "https://otro.example");
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/bd/conexiones", &[host])).estado,
        401,
        "sin token"
    );
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/correo/cuentas", &[host])).estado,
        401,
        "sin token"
    );
    assert_eq!(
        enrutar(
            &c,
            &peticion("POST", "/api/bd/conexion", &[host, token, externo])
        )
        .estado,
        403,
        "otro origen"
    );
    // el único camino sin token es el retorno de OAuth del navegador, y solo por GET
    assert_ne!(
        enrutar(&c, &peticion("GET", "/api/correo/oauth/callback", &[host])).estado,
        401
    );
    assert_eq!(
        enrutar(&c, &peticion("POST", "/api/correo/oauth/callback", &[host])).estado,
        401
    );
}

#[test]
fn git_y_lsp_son_del_complemento_pero_siguen_pidiendo_token_y_origen() {
    let c = config();
    let host = ("host", "localhost:7878");
    let token = ("x-solh-token", "abc");
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/git/estado", &[host])).estado,
        401
    );
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/lsp/catalogo", &[host])).estado,
        401
    );
    assert_eq!(
        enrutar(
            &c,
            &peticion(
                "POST",
                "/api/git/commit",
                &[host, token, ("origin", "https://otro.example")]
            )
        )
        .estado,
        403
    );
    // El mapa y la vigilancia del Editor viven bajo /api/editor: el núcleo ya no los toma ni responde 405 por ellos.
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/editor/mapa", &[host, token])).estado,
        404,
        "sin el complemento instalado"
    );
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/editor/vigilar", &[host, token])).estado,
        404
    );
}

#[test]
fn rutas_de_archivos_y_editor_conservan_autenticacion_y_metodos() {
    let c = config();
    let host = ("host", "localhost:7878");
    let token = ("x-solh-token", "abc");
    let remota = ("origin", "https://otro.example");
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/archivos/lugares", &[host])).estado,
        401
    );
    assert_eq!(
        enrutar(
            &c,
            &peticion("POST", "/api/editor/guardar", &[host, token, remota])
        )
        .estado,
        403
    );
    assert_eq!(
        enrutar(
            &c,
            &peticion("POST", "/api/archivos/crear", &[host, token, remota])
        )
        .estado,
        403
    );
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/editor/crear", &[host, token])).estado,
        405
    );
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/archivos/crear", &[host, token])).estado,
        404
    );

    let archivo = std::env::temp_dir().join(format!("solh-vista-rango-{}.png", std::process::id()));
    fs::write(&archivo, b"abcdef").unwrap();
    let mut p = peticion("GET", "/api/archivos/ver", &[host, ("range", "bytes=1-3")]);
    p.consulta = vec![
        ("ruta".into(), archivo.display().to_string()),
        ("t".into(), "abc".into()),
    ];
    let vista = enrutar(&c, &p);
    fs::remove_file(archivo).unwrap();
    assert_eq!(vista.estado, 206);
    assert_eq!(vista.cuerpo, b"bcd");
    assert!(vista
        .extra
        .contains(&("Content-Range", "bytes 1-3/6".into())));
    p.ruta = "/api/editor/leer".into();
    assert_eq!(enrutar(&c, &p).estado, 401);
}

#[test]
fn acciones_restantes_cubiertas_conservan_sus_respuestas() {
    let c = config();
    let cab = [
        ("host", "localhost:7878"),
        ("x-solh-token", "abc"),
        ("origin", "http://localhost:7878"),
    ];
    let mut p = peticion("POST", "/api/ajustes/bloqueo", &cab);
    p.consulta = vec![("minutos".into(), "5".into())];
    assert_eq!(enrutar(&c, &p).cuerpo, br#"{"ok":true,"simulado":true}"#);
    p.consulta[0].1 = "7".into();
    assert_eq!(enrutar(&c, &p).estado, 400);

    let mut p = peticion("POST", "/api/ajustes/clave", &cab);
    p.cuerpo = br#"{"actual":"abc12345","nueva":"xyz98765"}"#.to_vec();
    assert_eq!(enrutar(&c, &p).cuerpo, br#"{"ok":true,"simulado":true}"#);
    p.cuerpo = br#"{"actual":"abc12345","nueva":"abc12345"}"#.to_vec();
    assert_eq!(enrutar(&c, &p).estado, 400);

    // `zona` consulta timedate1 antes de simular; sin el servicio responde 503 sin cambios.
    let mut p = peticion("POST", "/api/ajustes/hora/zona", &cab);
    p.consulta = vec![("zona".into(), "UTC".into())];
    let zona = enrutar(&c, &p);
    assert!(matches!(zona.estado, 200 | 503), "zona: {}", zona.estado);
    if zona.estado == 200 {
        assert_eq!(zona.cuerpo, br#"{"ok":true,"simulado":true}"#);
    }

    // Pantalla y brillo validan igual en simulado; el brillo es el de la pantalla de ejemplo.
    let mut p = peticion("POST", "/api/ajustes/pantalla", &cab);
    p.consulta = vec![("rotacion".into(), "diagonal".into())];
    assert_eq!(enrutar(&c, &p).estado, 400);
    let mut p = peticion("POST", "/api/ajustes/pantalla/brillo", &cab);
    p.consulta = vec![("valor".into(), "40".into())];
    let brillo = enrutar(&c, &p);
    assert_eq!(
        (brillo.estado, brillo.cuerpo.as_slice()),
        (200, br#"{"ok":true,"simulado":true}"#.as_slice())
    );

    // Abrir una app exige una sesión Wayland también en simulado; con ella, la orden va a las órdenes de mentira.
    let mut p = peticion("POST", "/api/navegador/abrir", &cab);
    p.consulta = vec![("app".into(), "navegador".into())];
    assert_eq!(
        enrutar(&c, &p).cuerpo,
        Respuesta::error(503, "No hay una sesión gráfica Wayland.").cuerpo
    );
    let r: serde_json::Value = serde_json::from_slice(
        &crate::entorno::con_vars([("WAYLAND_DISPLAY", "wayland-0")], || enrutar(&c, &p)).cuerpo,
    )
    .unwrap();
    assert!(
        matches!(r["estado"].as_str(), Some("abierta" | "iniciando")) && r["simulado"] == true,
        "{r}"
    );
    p.consulta[0].1 = "desconocida".into();
    assert_eq!(enrutar(&c, &p).estado, 400);
}

#[test]
fn modo_simulado_conserva_respuestas_y_validaciones() {
    let c = config();
    let cabeceras = [
        ("host", "localhost:7878"),
        ("x-solh-token", "abc"),
        ("origin", "http://localhost:7878"),
    ];
    let listo = enrutar(&c, &peticion("POST", "/api/arranque/listo", &cabeceras));
    assert_eq!(
        (
            listo.estado,
            serde_json::from_slice::<serde_json::Value>(&listo.cuerpo).unwrap()
        ),
        (200, serde_json::json!({"ok": true}))
    );
    // En simulado la captura la «toma» el escritorio de mentira y se guarda de verdad (en una carpeta personal de prueba).
    let casa = std::env::temp_dir().join(format!("solh-capturas-rutas-{}", std::process::id()));
    let _ = fs::remove_dir_all(&casa);
    fs::create_dir_all(&casa).unwrap();
    let mut captura = peticion("POST", "/api/capturas", &cabeceras);
    crate::entorno::con_casa(&casa, || {
        crate::entorno::con_vars(
            [(
                "XDG_CONFIG_HOME",
                casa.join(".config").display().to_string(),
            )],
            || {
                assert_eq!(enrutar(&c, &captura).estado, 400, "sin modo");
                for modo in ["pantalla", "region"] {
                    captura.consulta = vec![("modo".into(), modo.into())];
                    let r: serde_json::Value =
                        serde_json::from_slice(&enrutar(&c, &captura).cuerpo).unwrap();
                    assert_eq!(r["simulado"], true, "{modo}: {r}");
                    let ruta = std::path::PathBuf::from(r["ruta"].as_str().unwrap());
                    assert!(
                        ruta.starts_with(fs::canonicalize(&casa).unwrap()) && ruta.is_file(),
                        "{modo}: {ruta:?}"
                    );
                }
            },
        )
    });
    let _ = fs::remove_dir_all(&casa);
    // Capturas valida el cuerpo también en simulado, igual que en real.
    captura.cuerpo = b"json incompleto".to_vec();
    assert_eq!(enrutar(&c, &captura).estado, 400);
    let real = Config {
        entorno_complementos: vec![],
        ordenes: Arc::new(ordenes::Reales),
        ..config()
    };
    assert_eq!(enrutar(&real, &captura).estado, 400);
    captura.cuerpo = vec![b'a'; 4097];
    assert_eq!(enrutar(&c, &captura).estado, 413);
    assert_eq!(enrutar(&real, &captura).estado, 413);
}

#[test]
fn archivos_y_editor_comparten_creacion_y_renombrado() {
    let casa = std::env::temp_dir().join(format!("solh-rutas-alias-{}", std::process::id()));
    let _ = fs::remove_dir_all(&casa);
    fs::create_dir(&casa).unwrap();
    crate::entorno::con_casa(&casa, || {
        let c = config();
        let llamar = |grupo: &str, accion: &str, archivo: &str, campo: &str, valor: &str| {
            let mut p = peticion(
                "POST",
                &format!("/api/{grupo}/{accion}"),
                &[("host", "localhost:7878"), ("x-solh-token", "abc")],
            );
            p.consulta = vec![
                ("ruta".into(), casa.join(archivo).display().to_string()),
                (campo.into(), valor.into()),
            ];
            enrutar(&c, &p)
        };
        let mut respuestas = Vec::new();
        for grupo in ["archivos", "editor"] {
            let crear = llamar(grupo, "crear", "a.txt", "tipo", "archivo");
            // La configuración simulada permite crear archivos locales.
            assert!(casa.join("a.txt").is_file());
            let repetido = llamar(grupo, "crear", "a.txt", "tipo", "archivo");
            assert_eq!(
                llamar(grupo, "crear", "ocupado.txt", "tipo", "archivo").estado,
                200
            );
            let ocupado = llamar(grupo, "renombrar", "a.txt", "nuevo", "ocupado.txt");
            let renombrar = llamar(grupo, "renombrar", "a.txt", "nuevo", "b.txt");
            assert_eq!(
                [
                    crear.estado,
                    repetido.estado,
                    ocupado.estado,
                    renombrar.estado
                ],
                [200, 409, 409, 200]
            );
            assert!(!casa.join("a.txt").exists());
            fs::remove_file(casa.join("b.txt")).unwrap();
            fs::remove_file(casa.join("ocupado.txt")).unwrap();
            respuestas.push([
                crear.cuerpo,
                repetido.cuerpo,
                ocupado.cuerpo,
                renombrar.cuerpo,
            ]);
        }
        assert_eq!(respuestas[0], respuestas[1]);
    });
    fs::remove_dir(&casa).unwrap();
}

#[test]
fn calculadora_responde_desde_la_api() {
    let c = config();
    let host = ("host", "127.0.0.1:7878");
    let ruta = "/api/calculadora";
    assert_eq!(enrutar(&c, &peticion("GET", ruta, &[host])).estado, 401);

    let mut p = peticion("GET", ruta, &[host, ("x-solh-token", "abc")]);
    p.consulta.push(("expresion".into(), "2 + 3 × 4".into()));
    let respuesta = enrutar(&c, &p);
    assert_eq!(respuesta.estado, 200);
    assert_eq!(respuesta.cuerpo, br#"{"resultado":"14"}"#);

    p.consulta[0].1 = "1/0".into();
    assert_eq!(enrutar(&c, &p).estado, 400);
}

#[test]
fn rechaza_host_ajeno_y_api_sin_token() {
    let c = config();
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/ping", &[("host", "evil.com")])).estado,
        421
    );
    assert_eq!(
        enrutar(
            &c,
            &peticion("GET", "/api/ping", &[("host", "127.0.0.1:7878")])
        )
        .estado,
        401
    );
    assert_eq!(
        enrutar(
            &c,
            &peticion(
                "GET",
                "/api/ping",
                &[("host", "127.0.0.1:7878"), ("x-solh-token", "mal")]
            )
        )
        .estado,
        401
    );
    let ping = enrutar(
        &c,
        &peticion(
            "GET",
            "/api/ping",
            &[("host", "localhost:7878"), ("x-solh-token", "abc")],
        ),
    );
    assert_eq!(ping.estado, 200);
    assert_eq!(ping.cuerpo, br#"{"ok":true}"#);
}
#[test]
fn energia_valida_origen_y_accion() {
    let c = config();
    let base = [("host", "127.0.0.1:7878"), ("x-solh-token", "abc")];
    let [host, token] = base;
    let origen_ajeno = ("origin", "http://evil.com");
    for accion in ["poweroff", "reboot", "bloquear"] {
        let ruta = format!("/api/sesion/{accion}");
        assert_eq!(enrutar(&c, &peticion("POST", &ruta, &[host])).estado, 401);
        assert_eq!(
            enrutar(&c, &peticion("POST", &ruta, &[host, token, origen_ajeno])).estado,
            403
        );
        let respuesta = enrutar(&c, &peticion("POST", &ruta, &base));
        // Bloquear exige solh-sesion y una sesión Wayland también en simulado: sin ellos responde 503 con el motivo.
        if accion == "bloquear" && respuesta.estado == 503 {
            assert!(
                String::from_utf8_lossy(&respuesta.cuerpo).contains("solh-sesion")
                    || String::from_utf8_lossy(&respuesta.cuerpo).contains("Wayland")
            );
        } else {
            assert_eq!(
                respuesta.estado,
                if accion == "bloquear" { 200 } else { 202 },
                "{ruta}"
            );
            assert_eq!(respuesta.cuerpo, br#"{"ok":true,"simulado":true}"#);
        }
        assert_eq!(enrutar(&c, &peticion("GET", &ruta, &base)).estado, 405);
    }
    assert_eq!(
        enrutar(&c, &peticion("POST", "/api/sesion/suspend", &base)).estado,
        404
    );
}
#[test]
fn navegador_exige_post_token_y_origen_local() {
    let c = config();
    let ruta = "/api/navegador/abrir";
    let host = ("host", "127.0.0.1:7878");
    let token = ("x-solh-token", "abc");
    let local = ("origin", "http://127.0.0.1:7878");
    let remoto = ("origin", "https://example.com");
    assert_eq!(
        enrutar(&c, &peticion("POST", ruta, &[host, local])).estado,
        401
    );
    assert_eq!(
        enrutar(&c, &peticion("POST", ruta, &[host, token, remoto])).estado,
        403
    );
    assert_eq!(
        enrutar(&c, &peticion("POST", ruta, &[host, token])).estado,
        403
    );
    assert_eq!(
        enrutar(&c, &peticion("GET", ruta, &[host, token])).estado,
        405
    );
    let mut desconocida = peticion("POST", ruta, &[host, token, local]);
    desconocida
        .consulta
        .push(("app".into(), "https://example.com".into()));
    assert_eq!(enrutar(&c, &desconocida).estado, 400);

    // Las rutas viejas para colocar un navegador externo dentro de la ventana del escritorio y mandarle teclas no existen.
    for ruta in [
        "/api/navegador/ubicar",
        "/api/navegador/reset",
        "/api/navegador/accion",
        "/api/navegador/descargas",
    ] {
        assert_eq!(
            enrutar(&c, &peticion("POST", ruta, &[host, token, local])).estado,
            404,
            "{ruta}"
        );
    }
    // En simulado abrir valida lo mismo que en real y lanza en las órdenes de mentira.
    let mut valida = peticion("POST", ruta, &[host, token, local]);
    valida.consulta.push(("app".into(), "navegador".into()));
    assert_eq!(
        crate::entorno::con_vars([("WAYLAND_DISPLAY", "wayland-0")], || enrutar(&c, &valida))
            .estado,
        200
    );
    // Con una dirección externa: la simulación valida igual que el modo real (solo http/https, sin credenciales ni opciones de línea de órdenes).
    let con_url = |u: &str| {
        let mut r = peticion("POST", ruta, &[host, token, local]);
        r.consulta
            .extend([("app".into(), "navegador".into()), ("url".into(), u.into())]);
        crate::entorno::con_vars([("WAYLAND_DISPLAY", "wayland-0")], || enrutar(&c, &r))
    };
    assert_eq!(
        con_url("https://example.com/a?b=c").cuerpo,
        br#"{"estado":"abierta","simulado":true}"#
    );
    for mala in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "--new-window",
        "https://u:p@example.com/",
        "https://example.com/ x",
    ] {
        assert_eq!(con_url(mala).estado, 400, "{mala}");
    }
}
#[test]
fn winbox_es_un_complemento_pero_sigue_exigiendo_token_y_origen() {
    let c = config();
    let host = ("host", "localhost:7878");
    let token = ("x-solh-token", "abc");
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/winbox/session", &[host])).estado,
        401
    );
    assert_eq!(
        enrutar(
            &c,
            &peticion(
                "POST",
                "/api/winbox/connect",
                &[host, token, ("origin", "http://evil.example")]
            )
        )
        .estado,
        403
    );
    assert_eq!(
        enrutar(&c, &peticion("GET", "/api/winbox/session", &[host, token])).estado,
        404,
        "sin el complemento instalado"
    );
}
#[test]
fn ia_red_del_editor_valida_sesion_y_origen() {
    let c = config();
    let ruta = "/api/editor/ia-red/modelos";
    let host = ("host", "localhost:7878");
    let token = ("x-solh-token", "abc");
    assert_eq!(enrutar(&c, &peticion("POST", ruta, &[host])).estado, 401);
    assert_eq!(
        enrutar(
            &c,
            &peticion(
                "POST",
                ruta,
                &[host, token, ("origin", "https://otro.example")]
            )
        )
        .estado,
        403
    );
    let mut p = peticion(
        "POST",
        ruta,
        &[host, token, ("origin", "http://localhost:7878")],
    );
    p.cuerpo = br#"{"servidor":"https://ia.lan:7879","clave":"prueba"}"#.to_vec();
    assert_eq!(enrutar(&c, &p).estado, 200);
}

#[test]
fn diagnostico_ia_exige_token_y_origen() {
    let c = config();
    let ruta = "/api/ia/estado";
    let host = ("host", "localhost:7878");
    let token = ("x-solh-token", "abc");
    assert_eq!(enrutar(&c, &peticion("GET", ruta, &[host])).estado, 401);
    assert_eq!(
        enrutar(
            &c,
            &peticion(
                "POST",
                ruta,
                &[host, token, ("origin", "http://evil.example")]
            )
        )
        .estado,
        403
    );
    assert_eq!(
        enrutar(&c, &peticion("GET", ruta, &[host, token])).estado,
        404,
        "sin el complemento instalado"
    );
}
#[test]
fn estatico_no_sale_de_la_raiz() {
    let p = peticion("GET", "/", &[]);
    assert_eq!(
        estatico(Path::new("/usr/share"), "/../etc/passwd", &p).estado,
        404
    );
    assert_eq!(
        estatico(Path::new("/usr/share"), "/a/../../etc/passwd", &p).estado,
        404
    );
}

/// Módulos que `main.js` carga al arrancar (sus `import`, recursivamente).
fn modulos_de_arranque(shell: &Path) -> Vec<String> {
    let mut vistos: Vec<String> = Vec::new();
    let mut cola = vec!["main.js".to_string()];
    while let Some(m) = cola.pop() {
        if vistos.contains(&m) {
            continue;
        }
        let texto = fs::read_to_string(shell.join(&m)).unwrap_or_else(|e| panic!("{m}: {e}"));
        for linea in texto.lines() {
            let l = linea.trim_start();
            if !(l.starts_with("import ") || l.starts_with("export ")) {
                continue;
            }
            // `import { a } from './x.js'`, `export { a } from './x.js'` e `import './x.js'`
            if let Some(i) = l.find("'./").or_else(|| l.find("\"./")) {
                let resto = &l[i + 3..];
                if let Some(f) = resto.find(['\'', '"']) {
                    cola.push(resto[..f].to_string());
                }
            }
        }
        vistos.push(m);
    }
    vistos
}

#[test]
fn el_index_precarga_todos_los_modulos_con_los_que_arranca_el_shell() {
    let shell = Path::new(env!("CARGO_MANIFEST_DIR")).join("../profiles/kiosk/shell");
    let html = fs::read_to_string(shell.join("index.html")).unwrap();
    let modulos = modulos_de_arranque(&shell);
    assert!(
        modulos.len() >= 12,
        "se esperaban los módulos de main.js: {modulos:?}"
    );
    for m in &modulos {
        assert!(
            html.contains(&format!("<link rel=\"modulepreload\" href=\"{m}\">")),
            "index.html no precarga {m}: añade <link rel=\"modulepreload\" href=\"{m}\">"
        );
    }
    // y no precarga módulos que ya no se usan al arrancar
    for l in html
        .lines()
        .filter(|l| l.starts_with("<link rel=\"modulepreload\""))
    {
        let m = l
            .split("href=\"")
            .nth(1)
            .and_then(|r| r.split('"').next())
            .unwrap();
        assert!(
            modulos.iter().any(|x| x == m),
            "index.html precarga {m}, que main.js no carga al arrancar"
        );
    }
}

#[test]
fn leer_un_estatico_frio_no_bloquea_a_los_demas() {
    use std::sync::mpsc;
    use std::time::{Duration, UNIX_EPOCH};
    let (inicia_a, a_empezo) = mpsc::channel::<()>();
    let (suelta_a, a_espera) = mpsc::channel::<()>();
    let lento = std::thread::spawn(move || {
        entrada_estatica(
            Path::new("/prueba/lento.js"),
            UNIX_EPOCH,
            3,
            "text/javascript",
            &|_| {
                inicia_a.send(()).unwrap();
                a_espera.recv_timeout(Duration::from_secs(5)).unwrap(); // «lee» hasta que se le avise
                Ok(b"lento".to_vec())
            },
        )
    });
    a_empezo
        .recv_timeout(Duration::from_secs(5))
        .expect("el hilo lento empezó a leer");
    // mientras A sigue leyendo, B (también fría) y un acceso a la caché se atienden sin esperarlo
    let b = entrada_estatica(
        Path::new("/prueba/rapido.js"),
        UNIX_EPOCH,
        5,
        "text/javascript",
        &|_| Ok(b"rapido".to_vec()),
    )
    .expect("B se leyó sin esperar a A");
    assert_eq!(b.2.as_slice(), b"rapido");
    let otra_vez = entrada_estatica(
        Path::new("/prueba/rapido.js"),
        UNIX_EPOCH,
        5,
        "text/javascript",
        &|_| panic!("ya estaba en la caché"),
    )
    .unwrap();
    assert!(
        Arc::ptr_eq(&b.2, &otra_vez.2),
        "la segunda vez sale de la caché, sin copiar"
    );
    suelta_a.send(()).unwrap();
    assert_eq!(lento.join().unwrap().unwrap().2.as_slice(), b"lento");
    // si el archivo cambia (otra fecha o tamaño) se vuelve a leer
    let nuevo = entrada_estatica(
        Path::new("/prueba/rapido.js"),
        UNIX_EPOCH + Duration::from_secs(1),
        5,
        "text/javascript",
        &|_| Ok(b"nuevo!".to_vec()),
    )
    .unwrap();
    assert_eq!(nuevo.2.as_slice(), b"nuevo!");
    // un archivo que no se puede leer no deja nada en la caché
    assert!(entrada_estatica(
        Path::new("/prueba/roto.js"),
        UNIX_EPOCH,
        1,
        "text/javascript",
        &|_| Err(std::io::Error::other("x"))
    )
    .is_none());
}

#[test]
fn estatico_etag_por_mtime_y_tamano_sin_cuerpo_clonado() {
    let raiz = std::env::temp_dir().join(format!("solh-estaticos-{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    fs::create_dir_all(&raiz).unwrap();
    fs::write(raiz.join("a.css"), b"hola").unwrap();
    let p = peticion("GET", "/a.css", &[]);
    let r = estatico(&raiz, "/a.css", &p);
    assert_eq!(r.estado, 200);
    assert_eq!(r.contenido(), b"hola");
    assert!(
        r.compartido.is_some(),
        "el estático debe servirse desde la caché sin copiarlo"
    );
    let etag = r
        .extra
        .iter()
        .find(|(k, _)| *k == "ETag")
        .unwrap()
        .1
        .clone();
    assert!(etag.starts_with('"') && etag.ends_with('"') && etag.contains('-'));
    let condicional = peticion("GET", "/a.css", &[("if-none-match", &etag)]);
    let no_modificado = estatico(&raiz, "/a.css", &condicional);
    assert_eq!(no_modificado.estado, 304);
    assert!(no_modificado.contenido().is_empty());
    fs::write(raiz.join("a.css"), b"hola mundo").unwrap();
    let cambiado = estatico(&raiz, "/a.css", &p);
    assert_ne!(
        etag,
        cambiado.extra.iter().find(|(k, _)| *k == "ETag").unwrap().1
    );
    fs::remove_dir_all(&raiz).unwrap();
}
