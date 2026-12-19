use super::*;

fn xs() -> X {
    std::sync::Arc::new(crate::servidor_x::XSimulado::default())
}
fn brillo_simulado() -> Brillo {
    std::sync::Arc::new(crate::retroiluminacion::RetroiluminacionSimulada::default())
}

#[test]
fn valida_fecha_y_hora() {
    assert_eq!(
        validar_fecha_hora("2026-11-18", "14:05").unwrap(),
        "2026-11-18 14:05:00"
    );
    assert_eq!(
        validar_fecha_hora("2028-02-29", "23:59:59").unwrap(),
        "2028-02-29 23:59:59"
    );
    for (f, h) in [
        ("2027-02-29", "10:00"),
        ("2026-13-01", "10:00"),
        ("2026-11-18", "24:00"),
        ("2026-11-18", "10:60"),
        ("x", "10:00"),
        ("2026-11-18", "a:b"),
        ("1969-01-01", "10:00"),
        ("2026-11-18; rm", "10:00"),
    ] {
        assert!(validar_fecha_hora(f, h).is_err(), "{} {}", f, h);
    }
}

#[test]
fn usuario_fecha_y_direcciones_del_sistema() {
    let u = usuario_actual().expect("hay un usuario");
    assert!(!u.is_empty() && !u.contains(['\n', ':']));
    let f = fecha_iso_local();
    assert!(
        f.len() == 19 && f.as_bytes()[10] == b'T' && f.starts_with("20"),
        "{f}"
    );
    // la interfaz de bucle local siempre tiene 127.0.0.1/8; una que no existe no tiene nada
    assert!(
        ipv4_de("lo").contains(&"127.0.0.1/8".to_string()),
        "{:?}",
        ipv4_de("lo")
    );
    assert!(ipv4_de("no-existe").is_empty());
}

#[test]
fn bloqueo_valida_minutos() {
    for malo in ["", "x", "7", "-1", "10; reboot", "3600"] {
        assert_eq!(
            fijar_bloqueo(malo, &xs()).unwrap_err().codigo(),
            400,
            "{malo}"
        );
    }
    assert!(fijar_bloqueo("0", &xs()).is_ok() && fijar_bloqueo("15", &xs()).is_ok());
}

#[test]
fn clave_valida_entradas() {
    let simuladas = std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let c = |a: &str, n: &str| {
        cambiar_clave(
            format!("{{\"actual\":{:?},\"nueva\":{:?}}}", a, n).as_bytes(),
            &sis,
        )
    };
    assert_eq!(c("", "buena-clave-1").unwrap_err().codigo(), 400);
    assert_eq!(c("admin", "abc").unwrap_err().codigo(), 400);
    assert_eq!(c("admin", "admin").unwrap_err().codigo(), 400);
    assert_eq!(c("admin", "con\nsalto-largo").unwrap_err().codigo(), 400);
    assert_eq!(
        cambiar_clave(b"no es json", &sis).unwrap_err().codigo(),
        400
    );
    assert!(
        simuladas.anotadas().is_empty(),
        "lo inválido no llega a sudo"
    );
    let casa = std::env::temp_dir().join(format!("solh-clave-{}", std::process::id()));
    let _ = fs::remove_dir_all(&casa);
    fs::create_dir_all(&casa).unwrap();
    crate::entorno::con_casa(&casa, || {
        assert!(!clave_cambiada());
        // sudo rechaza la contraseña actual: 403 y no se marca nada.
        simuladas.preparar(Err(Fallo::Salio {
            codigo: Some(1),
            errores: "sudo: 1 incorrect password attempt\n".into(),
        }));
        assert_eq!(c("admin", "una-clave-nueva").unwrap_err().codigo(), 403);
        simuladas.preparar(Err(Fallo::Vencio));
        assert_eq!(c("admin", "una-clave-nueva").unwrap_err().codigo(), 504);
        assert!(!clave_cambiada());
        assert_eq!(c("admin", "una-clave-nueva").unwrap()["ok"], true);
        assert!(clave_cambiada());
    });
    let o = simuladas.anotadas().pop().unwrap();
    assert_eq!(o.linea(), "sudo -k -S -p  /usr/sbin/chpasswd");
    let usuario = usuario_actual().unwrap();
    assert_eq!(
        o.entrada.as_deref(),
        Some(format!("admin\n{usuario}:una-clave-nueva\n").as_bytes()),
        "las contraseñas van por la entrada, nunca como argumentos"
    );
    let _ = fs::remove_dir_all(&casa);
}

#[test]
fn ssh_exige_la_clave_y_la_pasa_por_la_entrada() {
    let simuladas = std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    for malo in [
        &b"x"[..],
        br#"{"activar":true}"#,
        br#"{"clave":"abcd"}"#,
        br#"{"activar":"si","clave":"abcd"}"#,
    ] {
        assert_eq!(cambiar_ssh(malo, &sis).unwrap_err().codigo(), 400);
    }
    assert!(
        simuladas.anotadas().is_empty(),
        "lo inválido no llega a sudo"
    );
    simuladas.preparar(Err(Fallo::Salio {
        codigo: Some(1),
        errores: "sudo: 1 incorrect password attempt\n".into(),
    }));
    assert_eq!(
        cambiar_ssh(br#"{"activar":true,"clave":"mala"}"#, &sis)
            .unwrap_err()
            .codigo(),
        403
    );
    assert_eq!(
        cambiar_ssh(br#"{"activar":false,"clave":"buena"}"#, &sis).unwrap()["activo"],
        false
    );
    let o = simuladas.anotadas().pop().unwrap();
    assert_eq!(
        o.linea(),
        "sudo -k -S -p  /usr/local/sbin/solh-admin ssh apagar"
    );
    assert_eq!(o.entrada.as_deref(), Some(&b"buena\n"[..]));
    assert_eq!(ssh_estado(&sis)["activo"], false);
    simuladas.preparar(Ok("inactive\nactive\n".into()));
    assert_eq!(ssh_estado(&sis)["activo"], true, "basta con el socket");
    assert_eq!(
        simuladas.anotadas().pop().unwrap().linea(),
        "systemctl is-active ssh.service ssh.socket"
    );
    simuladas.preparar(Err(Fallo::Salio {
        codigo: Some(3),
        errores: String::new(),
    }));
    assert_eq!(ssh_estado(&sis)["activo"], false);
    for fallo in [
        Fallo::Vencio,
        Fallo::Salio {
            codigo: Some(1),
            errores: "Failed to connect to bus".into(),
        },
    ] {
        simuladas.preparar(Err(fallo));
        assert!(
            ssh_estado(&sis)["activo"].is_null(),
            "sin respuesta no se afirma que esté apagado"
        );
    }
}

#[test]
fn parsea_distribuciones_de_teclado() {
    let d = parsear_base_lst("! model\n  pc105  Generic\n\n! layout\n  es      Spanish\n  latam   Spanish (Latin American)\n\n! variant\n  winkeys   cn: Chinese (Winkeys)\n  deadtilde es: Spanish (dead tilde)\n\n! option\n  grp  Group\n");
    assert_eq!(
        d.layouts,
        vec![
            ("es".to_string(), "Spanish".to_string()),
            ("latam".to_string(), "Spanish (Latin American)".to_string())
        ]
    );
    assert_eq!(d.variantes.len(), 2);
    assert_eq!(
        d.variantes[1],
        (
            "deadtilde".to_string(),
            "es".to_string(),
            "Spanish (dead tilde)".to_string()
        )
    );
    assert_eq!(
        parsear_teclado_guardado("latam deadtilde\n"),
        Some(("latam".to_string(), "deadtilde".to_string()))
    );
    assert_eq!(
        parsear_teclado_guardado("es\n"),
        Some(("es".to_string(), String::new()))
    );
    for malo in ["", "us;rm", "es x y", "es ../x"] {
        assert_eq!(parsear_teclado_guardado(malo), None, "{malo:?}");
    }
}

#[test]
fn agrupa_los_modos_por_tamano() {
    use solh_comun::pantalla::Modo;
    let m = |id, ancho, alto, frecuencia| Modo {
        id,
        ancho,
        alto,
        frecuencia,
    };
    let g = agrupar_modos(&[
        m(1, 1920, 1080, 59.96),
        m(2, 1280, 800, 59.99),
        m(3, 1280, 800, 60.0),
        m(4, 1280, 800, 59.994),
    ]);
    assert_eq!(
        g,
        vec![
            (1920, 1080, vec!["59.96".to_string()]),
            (1280, 800, vec!["59.99".to_string(), "60.00".to_string()])
        ]
    );
    assert!(agrupar_modos(&[]).is_empty());
}

#[test]
fn rechaza_entradas_peligrosas() {
    assert_eq!(validar_teclado("es; reboot", "").unwrap_err().codigo(), 400);
    assert_eq!(
        fijar_pantalla("X", 1, 1, "60", "normal; rm", &xs())
            .unwrap_err()
            .codigo(),
        400
    );
    let b = brillo_simulado();
    assert_eq!(fijar_brillo(101, &b).unwrap_err().codigo(), 400);
    assert_eq!(brillo(&b)["porcentaje"], 60, "lo rechazado no cambió nada");
}

#[test]
fn el_brillo_se_calcula_sobre_el_maximo_y_nunca_apaga_la_pantalla() {
    let b = brillo_simulado();
    assert_eq!(
        fijar_brillo(40, &b).unwrap(),
        json!({"ok": true, "simulado": true})
    );
    assert_eq!(brillo(&b), json!({"porcentaje": 40, "modificable": true}));
    fijar_brillo(0, &b).unwrap();
    assert_eq!(brillo(&b)["porcentaje"], 5, "0 % queda en el mínimo");
}

#[test]
fn convierte_la_puerta_de_enlace() {
    assert_eq!(hex_a_ip("0202000A").unwrap(), "10.0.2.2");
}
