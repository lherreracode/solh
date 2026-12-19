use super::*;

#[test]
fn divide_sentencias_con_cuidado() {
    let pg = dividir(
        "SELECT 1; SELECT ';' AS x; -- nota ; aquí\nSELECT $$a;b$$; /* x; */ SELECT 2",
        "postgres",
    );
    assert_eq!(
        pg,
        vec![
            "SELECT 1",
            "SELECT ';' AS x",
            "-- nota ; aquí\nSELECT $$a;b$$",
            "/* x; */ SELECT 2"
        ]
    );
    let my = dividir("SELECT `a;b`, 'it\\'s;ok'; UPDATE t SET x=1;", "mysql");
    assert_eq!(my, vec!["SELECT `a;b`, 'it\\'s;ok'", "UPDATE t SET x=1"]);
    assert!(dividir("  ;; -- solo comentario\n ; ", "postgres").is_empty());
    assert_eq!(dividir("SELECT 1", "sqlite"), vec!["SELECT 1"]);
    let fun = dividir("CREATE FUNCTION f() RETURNS int AS $f$ BEGIN RETURN 1; END; $f$ LANGUAGE plpgsql; SELECT f();", "postgres");
    assert_eq!(fun.len(), 2, "{:?}", fun);
    assert_eq!(primera_palabra("  -- c\n /* d */ SeLeCt 1"), "select");
}

#[test]
fn valida_conexiones() {
    let ok = Conexion::desde_json(&json!({ "nombre": "Local", "motor": "postgres", "host": "127.0.0.1", "usuario": "u", "base": "b" })).unwrap();
    assert_eq!((ok.puerto, ok.ssl.as_str()), (5432, "no"));
    let ssl = |host: &str, ssl: Option<&str>| {
        let mut v = json!({ "nombre": "x", "motor": "postgres", "host": host });
        if let Some(s) = ssl {
            v["ssl"] = json!(s);
        }
        Conexion::desde_json(&v).unwrap().ssl
    };
    for local in ["localhost", "LocalHost", "127.0.0.2", "::1"] {
        assert_eq!(ssl(local, None), "no", "{local}");
    }
    for remoto in [
        "db.ejemplo.com",
        "192.168.1.10",
        "localhost.ejemplo.com",
        "127.ejemplo.com",
    ] {
        assert_eq!(ssl(remoto, None), "exigir", "{remoto}");
    }
    // Lo elegido (y lo ya guardado) se respeta.
    assert_eq!(ssl("db.ejemplo.com", Some("no")), "no");
    assert_eq!(ssl("db.ejemplo.com", Some("preferir")), "preferir");
    for malo in [
        json!({ "nombre": "x", "motor": "oracle" }),
        json!({ "nombre": "", "motor": "mysql", "host": "a" }),
        json!({ "nombre": "x", "motor": "mysql", "host": "a b" }),
        json!({ "nombre": "x", "motor": "sqlite", "archivo": "relativa.db" }),
        json!({ "nombre": "x", "motor": "mysql", "host": "a", "puerto": 70000 }),
    ] {
        assert!(Conexion::desde_json(&malo).is_err(), "{}", malo);
    }
}

#[test]
fn en_solo_lectura_solo_pasan_las_consultas() {
    for (motor, sql) in [
        ("postgres", "SELECT 1"),
        ("postgres", " ( (select 1) union select 2)"),
        ("postgres", "-- x\nEXPLAIN SELECT 1"),
        ("mysql", "SHOW CREATE TABLE t"),
        ("mysql", "describe t"),
        ("sqlite", "PRAGMA table_info(t)"),
        ("sqlite", "/* a */ with x as (select 1) select * from x"),
    ] {
        assert!(solo_lectura(motor, sql).is_ok(), "{motor}: {sql}");
    }
    for (motor, sql) in [
        ("postgres", "SET default_transaction_read_only=off"),
        ("postgres", "BEGIN READ WRITE"),
        ("postgres", "COMMIT"),
        ("postgres", "DO $$ begin end $$"),
        ("postgres", "PRAGMA x"),
        ("mysql", "SET SESSION TRANSACTION READ WRITE"),
        ("mysql", "CALL p()"),
        ("mysql", "/*! SET @@x=1 */"),
        ("mysql", "SELECT 1 /*!, 2 */"),
        ("sqlite", "ATTACH 'x' AS y"),
        ("sqlite", "VACUUM INTO 'x'"),
        ("sqlite", "("),
    ] {
        assert!(solo_lectura(motor, sql).is_err(), "{motor}: {sql}");
    }
}

#[test]
fn sqlite_en_solo_lectura_no_crea_archivos_desde_el_sql() {
    let est = Estado::default();
    let d = std::env::temp_dir().join(format!("solh-bd-adjunta-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    crate::entorno::con_casa(&d, || {
        fs::write(d.join("a.db"), b"").unwrap();
        let c = Conexion {
            id: "t".into(),
            nombre: "t".into(),
            motor: "sqlite".into(),
            archivo: d.join("a.db").display().to_string(),
            ssl: "no".into(),
            ..Default::default()
        };
        for sql in [
            format!("VACUUM INTO '{}'", d.join("copia.db").display()),
            format!("SELECT 1; ATTACH '{}' AS y", d.join("nueva.db").display()),
        ] {
            let r = correr(
                Pedido {
                    conexion: c.clone(),
                    sql,
                    limite: 1,
                    escritura: false,
                    base: None,
                    ejec: String::new(),
                    tiempo_max: 10,
                },
                &est,
            );
            assert_eq!(
                r["resultados"].as_array().unwrap().last().unwrap()["tipo"],
                "error",
                "{r}"
            );
        }
        assert!(!d.join("copia.db").exists() && !d.join("nueva.db").exists());
    });
    let _ = fs::remove_dir_all(&d);
}

/// Contra servidores de verdad, desechables, en 127.0.0.1 con la clave «solh» y la base «solh» (ver README, «Pruebas»).
fn no_se_puede_escribir(motor: &str, variable: &str, usuario: &str, ataques: &[&str]) {
    let puerto: u16 = std::env::var(variable)
        .unwrap_or_else(|_| panic!("falta {variable}"))
        .parse()
        .unwrap();
    let c = Conexion {
        id: "t".into(),
        nombre: "t".into(),
        motor: motor.into(),
        host: "127.0.0.1".into(),
        puerto,
        usuario: usuario.into(),
        base: "solh".into(),
        clave: Some("solh".into()),
        ssl: "no".into(),
        ..Default::default()
    };
    let est = Estado::default();
    let correr_en = |sql: String, escritura: bool| {
        correr(
            Pedido {
                conexion: c.clone(),
                sql,
                limite: 10,
                escritura,
                base: None,
                ejec: String::new(),
                tiempo_max: 20,
            },
            &est,
        )
    };
    let r = correr_en(
        "DROP TABLE IF EXISTS solo_lectura; CREATE TABLE solo_lectura (n int)".into(),
        true,
    );
    assert!(
        r["resultados"]
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["tipo"] != "error"),
        "{r}"
    );
    for ataque in ataques {
        correr_en(
            format!("{ataque}; INSERT INTO solo_lectura VALUES (1)"),
            false,
        );
        correr_en(
            format!("{ataque}; SELECT 1; INSERT INTO solo_lectura VALUES (1)"),
            false,
        );
    }
    let r = correr_en("SELECT count(*) FROM solo_lectura".into(), false);
    assert_eq!(r["resultados"][0]["filas"][0][0], "0", "{r}");
}

#[test]
#[ignore = "necesita un PostgreSQL desechable"]
fn postgres_no_deja_escribir_en_solo_lectura() {
    no_se_puede_escribir(
        "postgres",
        "SOLH_BD_PG_PUERTO",
        "postgres",
        &[
            "SELECT 1",
            "SET default_transaction_read_only=off",
            "BEGIN READ WRITE",
            "COMMIT",
            "SELECT set_config('default_transaction_read_only','off',false)",
            "SELECT set_config('transaction_read_only','off',false)",
            "/* /* */ select */ COMMIT",
            "SELECT E'\\''; COMMIT; --'",
        ],
    );
}

#[test]
#[ignore = "necesita un MariaDB o MySQL desechable"]
fn mysql_no_deja_escribir_en_solo_lectura() {
    no_se_puede_escribir(
        "mysql",
        "SOLH_BD_MYSQL_PUERTO",
        "root",
        &[
            "SELECT 1",
            "SET SESSION TRANSACTION READ WRITE",
            "START TRANSACTION READ WRITE",
            "SET @@transaction_read_only=0",
            "COMMIT",
            "/*! SET SESSION TRANSACTION READ WRITE */",
        ],
    );
}

#[test]
fn sqlite_solo_lectura_por_omision() {
    let est = Estado::default();
    let d = std::env::temp_dir().join(format!("solh-bd-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    crate::entorno::con_casa(&d, || {
        let archivo = d.join("prueba.db").display().to_string();
        let c = Conexion {
            id: "t".into(),
            nombre: "t".into(),
            motor: "sqlite".into(),
            archivo: archivo.clone(),
            ssl: "no".into(),
            ..Default::default()
        };
        let pedido = |sql: &str, escritura: bool| Pedido {
            conexion: c.clone(),
            sql: sql.into(),
            limite: 2,
            escritura,
            base: None,
            ejec: String::new(),
            tiempo_max: 10,
        };
        // escribir exige pedirlo
        let r = correr(pedido("CREATE TABLE p (id INTEGER PRIMARY KEY, n TEXT); INSERT INTO p (n) VALUES ('a'),('b'),(NULL),('d');", true), &est);
        assert_eq!(r["resultados"].as_array().unwrap().len(), 2, "{}", r);
        assert_eq!(r["resultados"][1]["afectadas"], 4);
        // en solo lectura el motor rechaza la escritura
        let r = correr(pedido("INSERT INTO p (n) VALUES ('x')", false), &est);
        assert_eq!(r["resultados"][0]["tipo"], "error", "{}", r);
        // límite, NULL y varias sentencias; se corta en el primer error
        let r = correr(
            pedido(
                "SELECT id, n FROM p ORDER BY id; SELECT * FROM no_existe; SELECT 1",
                false,
            ),
            &est,
        );
        let res = r["resultados"].as_array().unwrap();
        assert_eq!(
            (
                res.len(),
                res[0]["truncado"].clone(),
                res[0]["filas"].as_array().unwrap().len(),
                res[1]["tipo"].clone()
            ),
            (2, json!(true), 2, json!("error")),
            "{}",
            r
        );
        assert_eq!(
            correr(pedido("SELECT n FROM p WHERE id = 3", false), &est)["resultados"][0]["filas"]
                [0][0],
            Value::Null
        );
        // fuera de la carpeta personal no se escribe
        let fuera = Conexion {
            archivo: "/tmp/solh-fuera.db".into(),
            ..c.clone()
        };
        let r = correr(
            Pedido {
                conexion: fuera,
                ..pedido("CREATE TABLE x (a)", true)
            },
            &est,
        );
        assert_eq!(r["resultados"][0]["tipo"], "error");
    });
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn exporta_e_importa_conexiones() {
    let est = Estado::default();
    let d = std::env::temp_dir().join(format!("solh-bdx-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    crate::entorno::con_casa(&d, || {
        guardar_conexion(json!({ "nombre": "Prod", "motor": "postgres", "host": "db.local", "usuario": "u", "clave": "clave-de-prueba-9", "guardar_clave": true, "ssl": "exigir", "ca": "/etc/ssl/ca.pem" }).to_string().as_bytes(), &est).unwrap();
        assert!(exportar(json!({ "clave": "corta" }).to_string().as_bytes(), &est).is_err());
        let sin = exportar(
            json!({ "clave": "contrasena-export" })
                .to_string()
                .as_bytes(),
            &est,
        )
        .unwrap()["archivo"]
            .as_str()
            .unwrap()
            .to_string();
        let con = exportar(
            json!({ "clave": "contrasena-export", "incluir_claves": true })
                .to_string()
                .as_bytes(),
            &est,
        )
        .unwrap()["archivo"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(!sin.contains("Prod") && !con.contains("clave-de-prueba-9"));
        // importar el archivo sin claves: la conexión se duplica con otro nombre y sin contraseña guardada
        assert!(importar(
            json!({ "archivo": sin, "clave": "mala-mala-mala" })
                .to_string()
                .as_bytes(),
            &est
        )
        .is_err());
        let r = importar(
            json!({ "archivo": sin, "clave": "contrasena-export" })
                .to_string()
                .as_bytes(),
            &est,
        )
        .unwrap();
        assert_eq!(
            (r["importadas"].clone(), r["omitidas"].clone()),
            (json!(1), json!(0))
        );
        let l = cargar(&est).unwrap();
        assert_eq!(l.len(), 2);
        let nueva = l.iter().find(|c| c.nombre == "Prod (2)").unwrap();
        assert!(nueva.clave.is_none() && nueva.ca == "/etc/ssl/ca.pem" && nueva.id != l[0].id);
        // con claves, y la que se guardaba sigue guardada
        importar(
            json!({ "archivo": con, "clave": "contrasena-export" })
                .to_string()
                .as_bytes(),
            &est,
        )
        .unwrap();
        assert_eq!(
            cargar(&est)
                .unwrap()
                .iter()
                .find(|c| c.nombre == "Prod (3)")
                .unwrap()
                .clave
                .as_deref(),
            Some("clave-de-prueba-9")
        );
    });
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn conserva_el_archivo_si_no_puede_cargar_las_conexiones() {
    let est = Estado::default();
    let casa = std::env::temp_dir().join(format!("solh-bd-invalida-{}", std::process::id()));
    let dir = casa.join(".config/solh");
    fs::create_dir_all(&dir).unwrap();
    crate::entorno::con_casa(&casa, || {
        let ruta = dir.join("bases.json");
        let nueva = br#"{"nombre":"Nueva","motor":"mysql","host":"db.local"}"#;
        assert!(cargar(&est).unwrap().is_empty());
        for contenido in [
            "{",
            r#"{"version":1,"conexiones":null}"#,
            r#"{"version":1,"conexiones":[{"id":"valida","nombre":"A","motor":"mysql","host":"db.local"},{}]}"#,
            r#"{"version":2,"conexiones":[]}"#,
        ] {
            fs::write(&ruta, contenido).unwrap();
            assert_eq!(conexiones(&est).unwrap_err().codigo(), 500);
            assert_eq!(guardar_conexion(nueva, &est).unwrap_err().codigo(), 500);
            assert_eq!(fs::read_to_string(&ruta).unwrap(), contenido);
        }
        fs::remove_file(&ruta).unwrap();
        fs::create_dir(&ruta).unwrap();
        assert_eq!(guardar_conexion(nueva, &est).unwrap_err().codigo(), 500);
        assert!(ruta.is_dir());
    });
    fs::remove_dir_all(casa).unwrap();
}

#[test]
fn guarda_conexiones_sin_exponer_la_clave() {
    let est = Estado::default();
    let d = std::env::temp_dir().join(format!("solh-bdc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    crate::entorno::con_casa(&d, || {
        let id = guardar_conexion(json!({ "nombre": "A", "motor": "mysql", "host": "h", "clave": "secreta", "guardar_clave": false }).to_string().as_bytes(), &est).unwrap()["id"].as_str().unwrap().to_string();
        let texto = fs::read_to_string(d.join(".config/solh/bases.json")).unwrap();
        assert!(
            !texto.contains("secreta"),
            "la clave no debe quedar en el archivo"
        );
        assert_eq!(
            conexiones(&est).unwrap()["conexiones"][0]["clave"],
            "memoria"
        );
        guardar_conexion(json!({ "id": id, "nombre": "A", "motor": "mysql", "host": "h", "clave": "s3cr3to-xyz", "guardar_clave": true }).to_string().as_bytes(), &est).unwrap();
        let guardado = fs::read_to_string(d.join(".config/solh/bases.json")).unwrap();
        assert!(
            !guardado.contains("s3cr3to-xyz"),
            "la clave no debe quedar en claro"
        );
        assert!(guardado.contains("\"cifrado\": \"v1\""));
        assert_eq!(
            cargar(&est)
                .unwrap()
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .clave
                .as_deref(),
            Some("s3cr3to-xyz")
        );
        assert_eq!(
            fs::metadata(d.join(".config/solh/bases.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(d.join(".config/solh/clave-bd"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        assert!(
            !conexiones(&est)
                .unwrap()
                .to_string()
                .contains("s3cr3to-xyz"),
            "la API nunca devuelve la clave"
        );
        borrar(&id, &est).unwrap();
        assert!(conexiones(&est).unwrap()["conexiones"]
            .as_array()
            .unwrap()
            .is_empty());
    });
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn migra_las_claves_en_claro_al_leer_y_no_sobrescribe_un_cifrado_danado() {
    let est = Estado::default();
    let d = std::env::temp_dir().join(format!("solh-bdm-{}", std::process::id()));
    let dir = d.join(".config/solh");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("bases.json");
    let antiguo = br#"{"version":1,"conexiones":[{"id":"antigua","nombre":"Vieja","motor":"mysql","host":"db.local","clave":"secreto-antiguo"}]}"#;
    fs::write(&ruta, antiguo).unwrap();
    crate::entorno::con_casa(&d, || {
        *bloquear(&est.cache) = None;
        assert_eq!(
            cargar(&est).unwrap()[0].clave.as_deref(),
            Some("secreto-antiguo")
        );
        let migrado = fs::read_to_string(&ruta).unwrap();
        assert!(!migrado.contains("secreto-antiguo"));
        assert!(migrado.contains("\"cifrado\": \"v1\""));
        // La segunda lectura ya descifra el formato nuevo, no migra de nuevo.
        *bloquear(&est.cache) = None;
        assert_eq!(
            cargar(&est).unwrap()[0].clave.as_deref(),
            Some("secreto-antiguo")
        );

        let mut roto: Value = serde_json::from_str(&migrado).unwrap();
        roto["conexiones"][0]["clave"]["valor"] = json!("no-es-base64");
        let danado = roto.to_string();
        fs::write(&ruta, &danado).unwrap();
        *bloquear(&est.cache) = None;
        assert_eq!(cargar(&est).unwrap_err().codigo(), 500);
        assert_eq!(fs::read_to_string(&ruta).unwrap(), danado);
    });
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn el_temporizador_de_cada_estado_corta_la_consulta_que_vence() {
    let est = Estado::default();
    let d = std::env::temp_dir().join(format!("solh-bd-vence-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    crate::entorno::con_casa(&d, || {
        fs::write(d.join("v.db"), b"").unwrap(); // en solo lectura la base tiene que existir
        let c = Conexion {
            id: "t".into(),
            nombre: "t".into(),
            motor: "sqlite".into(),
            archivo: d.join("v.db").display().to_string(),
            ssl: "no".into(),
            ..Default::default()
        };
        // Una consulta sin fin: solo la corta el tiempo máximo (1 s).
        let sin_fin = "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c) SELECT count(*) FROM c";
        let inicio = Instant::now();
        let r = correr(
            Pedido {
                conexion: c,
                sql: sin_fin.into(),
                limite: 1,
                escritura: false,
                base: None,
                ejec: "e1".into(),
                tiempo_max: 1,
            },
            &est,
        );
        assert_eq!(r["tiempo_agotado"], true, "{r}");
        assert!(inicio.elapsed() < Duration::from_secs(5));
        assert!(!est.ocupado(), "terminada, ya no cuenta como en curso");
        assert_eq!(cancelar("e1", &est).unwrap_err().codigo(), 404);
    });
    let _ = fs::remove_dir_all(&d);
}
