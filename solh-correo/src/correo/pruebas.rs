use super::*;

/// Piezas de ejemplo (buzón en memoria, órdenes simuladas) y las de verdad (para acciones que no salen a la red).
fn sim() -> Piezas {
    Piezas {
        red: Arc::new(servidores::ServidoresDeEjemplo::default()),
        ordenes: Arc::new(solh_complemento::ordenes::Simuladas::nuevas(Duration::ZERO)),
        estado: Arc::default(),
    }
}
fn reales() -> Piezas {
    Piezas {
        red: Arc::new(servidores::Red),
        ordenes: Arc::new(solh_complemento::ordenes::Reales),
        estado: Arc::default(),
    }
}
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

/// Sirve varias conexiones con el mismo guion: `enviar_con_reintentos` abre más de una.
fn servidor_falso<F>(veces: usize, guion: F) -> (u16, std::thread::JoinHandle<()>)
where
    F: Fn(&mut TcpStream) + Send + 'static,
{
    let oyente = TcpListener::bind("127.0.0.1:0").expect("se puede escuchar en localhost");
    let puerto = oyente.local_addr().unwrap().port();
    let hilo = std::thread::spawn(move || {
        for _ in 0..veces {
            if let Ok((mut flujo, _)) = oyente.accept() {
                guion(&mut flujo);
            }
        }
    });
    (puerto, hilo)
}

fn cuenta_email(puerto_smtp: u16) -> config::Cuenta {
    config::Cuenta {
        id: "c1".into(),
        nombre: "Demo".into(),
        email: "yo@solh.local".into(),
        imap: config::Servidor {
            host: "127.0.0.1".into(),
            puerto: 1,
            tls: "ninguno".into(),
        },
        smtp: config::Servidor {
            host: "127.0.0.1".into(),
            puerto: puerto_smtp,
            tls: "ninguno".into(),
        },
        usuario: "yo@solh.local".into(),
        secreto: "".into(),
        firma: "".into(),
        firmas: Vec::new(),
        firma_activa: String::new(),
        creada: ahora(),
        auth: "password".into(),
        oauth: config::OAuth::default(),
        oauth_datos: String::new(),
        token_caduca: 0,
    }
}

fn armado_prueba() -> Armado {
    Armado {
        mensaje: b"Subject: x\r\n\r\nhola\r\n".to_vec(),
        todos: vec!["a@b.local".to_string()],
    }
}

fn registrar(id: &str) {
    almacen::registrar_salida(
        id,
        "c1",
        &json!({"cuenta": "c1", "para": "a@b.local", "texto": "hola"}),
        "enviando",
        "",
    )
    .unwrap();
}

/// Saluda y acepta hasta `DATA`, inclusive; devuelve el lector para continuar el guion.
fn hasta_data(flujo: &mut TcpStream, lector: &mut BufReader<TcpStream>) {
    let orden = |lector: &mut BufReader<TcpStream>| {
        let mut linea = String::new();
        assert!(
            lector.read_line(&mut linea).unwrap() > 0,
            "el cliente cerró antes de tiempo"
        );
    };
    flujo.write_all(b"220 listo\r\n").unwrap();
    orden(lector); // EHLO
    flujo.write_all(b"250-solh\r\n250 AUTH PLAIN\r\n").unwrap();
    orden(lector); // AUTH PLAIN
    flujo.write_all(b"235 autenticado\r\n").unwrap();
    orden(lector); // MAIL FROM
    flujo.write_all(b"250 de acuerdo\r\n").unwrap();
    orden(lector); // RCPT TO
    flujo.write_all(b"250 de acuerdo\r\n").unwrap();
    orden(lector); // DATA
    flujo.write_all(b"354 adelante\r\n").unwrap();
}

fn leer_cuerpo(lector: &mut BufReader<TcpStream>) {
    for _ in 0..1000 {
        let mut linea = Vec::new();
        if lector.read_until(b'\n', &mut linea).unwrap() == 0 || linea == b".\r\n" {
            break;
        }
    }
}

#[test]
fn un_corte_antes_de_la_aceptacion_queda_en_la_cola() {
    let pr = reales();
    almacen::con_base_temporal(|| {
        // El servidor cierra sin saludar en los tres intentos: no se envió ningún byte del mensaje.
        let (puerto, hilo) = servidor_falso(3, |_| {});
        registrar("e1");
        let r = entregar(
            &cuenta_email(puerto),
            "clave",
            "e1",
            &json!({}),
            &armado_prueba(),
            0,
            &pr,
        )
        .unwrap();
        assert_eq!(r["estado"], "pendiente");
        assert_eq!(r["ok"], false);
        assert_eq!(almacen::salida("c1")[0]["estado"], "pendiente");
        assert_eq!(almacen::atencion("c1"), 1);
        hilo.join().unwrap();
    });
}

#[test]
fn un_corte_despues_del_punto_exige_revision_y_no_reenvia() {
    let pr = reales();
    almacen::con_base_temporal(|| {
        let (puerto, hilo) = servidor_falso(1, |flujo| {
            let mut lector = BufReader::new(flujo.try_clone().unwrap());
            hasta_data(flujo, &mut lector);
            leer_cuerpo(&mut lector);
            // Se corta sin responder: pudo haber aceptado el mensaje.
        });
        registrar("e2");
        let r = entregar(
            &cuenta_email(puerto),
            "clave",
            "e2",
            &json!({}),
            &armado_prueba(),
            0,
            &pr,
        )
        .unwrap();
        assert_eq!(r["estado"], "sin_confirmar");
        assert_eq!(r["ok"], false);
        assert!(
            almacen::envio_reintentable("e2").is_none(),
            "sin confirmar no se reenvía automáticamente"
        );
        assert!(almacen::envio_revision("e2").is_some());
        hilo.join().unwrap();
    });
}

#[test]
fn fallar_la_copia_a_enviados_no_reenvia_el_mensaje() {
    let pr = reales();
    almacen::con_base_temporal(|| {
        let (puerto, hilo) = servidor_falso(1, |flujo| {
            let mut lector = BufReader::new(flujo.try_clone().unwrap());
            hasta_data(flujo, &mut lector);
            leer_cuerpo(&mut lector);
            flujo.write_all(b"250 aceptado\r\n").unwrap();
            let mut linea = String::new();
            let _ = lector.read_line(&mut linea); // QUIT
            flujo.write_all(b"221 adios\r\n").unwrap();
        });
        // Hay una carpeta Enviados, pero IMAP apunta a un puerto cerrado: la copia falla.
        almacen::guardar_carpetas("c1", &[("Enviados".into(), "/".into(), "\\Sent".into())])
            .unwrap();
        registrar("e3");
        let r = entregar(
            &cuenta_email(puerto),
            "clave",
            "e3",
            &json!({}),
            &armado_prueba(),
            0,
            &pr,
        )
        .unwrap();
        assert_eq!(r["estado"], "enviado");
        assert_eq!(r["ok"], true);
        assert_eq!(
            r["aviso"],
            "El mensaje se envió, pero no se pudo copiar en Enviados."
        );
        assert!(
            almacen::salida_pendiente("c1").is_empty(),
            "la cola no debe reenviar un mensaje ya entregado"
        );
        hilo.join().unwrap();
    });
}

#[test]
fn direcciones_validas_y_errores() {
    let d = direcciones("Ada <ada@example.com>, b@example.com; mala").unwrap_err();
    assert_eq!(d.codigo(), 400);
    let d = direcciones("Ada <ada@example.com>, b@example.com").unwrap();
    assert_eq!(d.len(), 2);
}

#[test]
fn cabeceras_sin_saltos() {
    assert_eq!(
        cabecera_segura(" <a@b>\r\nBcc: x"),
        Some("<a@b>Bcc: x".to_string())
    );
    assert_eq!(cabecera_segura("   "), None);
}

#[test]
fn con_los_servidores_de_ejemplo_corre_el_mismo_camino_que_con_uno_de_verdad() {
    almacen::con_base_temporal(|| {
        let ejemplo = servidores::ServidoresDeEjemplo::default();
        let s = Arc::new(solh_complemento::ordenes::Simuladas::nuevas(Duration::ZERO));
        let piezas = Piezas {
            red: Arc::new(ejemplo.clone()),
            ordenes: s.clone(),
            estado: Arc::default(),
        };
        // La contraseña solo en memoria: es del estado de estas piezas, así que otra prueba que importe una configuración (y vacíe
        // las contraseñas de su propio estado) ya no se la borra.
        let c = cuenta_de("demo", "yo@solh.local", 1);
        config::guardar(&c).unwrap();
        piezas.estado.recordar_clave("demo", "cualquiera");
        let pedir = |metodo: &str, accion: &str, datos: Value, consulta: &[(&str, &str)]| {
            manejar(&peticion_prueba(metodo, datos, consulta), accion, &piezas)
        };
        // Probar la cuenta: IMAP y SMTP responden.
        let r = pedir("POST", "probar", json!({ "id": "demo", "nombre": "Demo", "email": "yo@solh.local", "imap": { "host": "imap.ejemplo" }, "smtp": { "host": "smtp.ejemplo" } }), &[]).unwrap();
        assert_eq!(
            (r["ok"].as_bool(), r["simulado"].as_bool()),
            (Some(true), Some(true)),
            "{r}"
        );
        // Sincronizar baja carpetas y cabeceras por el camino real (sincronizar_red), en segundo plano.
        let t = pedir("POST", "sincronizar", json!({}), &[("cuenta", "demo")]).unwrap();
        let id = t["trabajo"].as_str().unwrap().to_string();
        let mut fin = Value::Null;
        for _ in 0..200 {
            fin = pedir("GET", "trabajo", json!({}), &[("id", &id)]).unwrap();
            if fin["fin"] == true {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            (fin["fin"].as_bool(), fin["error"].as_str()),
            (Some(true), Some("")),
            "{fin}"
        );
        let carpetas = pedir("GET", "carpetas", json!({}), &[("cuenta", "demo")]).unwrap();
        assert_eq!(
            carpetas["carpetas"].as_array().unwrap().len(),
            3,
            "{carpetas}"
        );
        let lista = pedir(
            "GET",
            "mensajes",
            json!({}),
            &[("cuenta", "demo"), ("carpeta", "INBOX")],
        )
        .unwrap();
        assert_eq!(
            lista["mensajes"].as_array().map(Vec::len),
            Some(4),
            "{lista}"
        );
        // Abrir descarga el cuerpo del servidor y lo marca como leído también allá.
        let m = pedir(
            "GET",
            "mensaje",
            json!({}),
            &[
                ("cuenta", "demo"),
                ("carpeta", "INBOX"),
                ("uid", "3"),
                ("marcar", "1"),
            ],
        )
        .unwrap();
        assert_eq!(
            (m["asunto"].as_str(), m["aviso"].as_str()),
            (Some("Factura de noviembre"), Some("")),
            "{m}"
        );
        assert_eq!(m["adjuntos"].as_array().map(Vec::len), Some(1));
        // Estrella y mover a la Papelera: sin avisos de «pendiente» porque el servidor respondió.
        let r = pedir(
            "POST",
            "marcar",
            json!({ "cuenta": "demo", "carpeta": "INBOX", "uid": 2, "estrella": true }),
            &[],
        )
        .unwrap();
        assert_eq!(
            (r["pendiente"].as_bool(), r["flags"].as_str()),
            (Some(false), Some("\\Flagged")),
            "{r}"
        );
        let r = pedir(
            "POST",
            "mover",
            json!({ "cuenta": "demo", "carpeta": "INBOX", "uid": 2, "destino": "Papelera" }),
            &[],
        )
        .unwrap();
        assert!(r.get("pendiente").is_none(), "{r}");
        // Carpeta nueva en el servidor.
        assert_eq!(
            pedir(
                "POST",
                "carpeta/crear",
                json!({ "nombre": "Facturas" }),
                &[("cuenta", "demo")]
            )
            .unwrap()["ok"],
            true
        );
        assert!(
            pedir("GET", "carpetas", json!({}), &[("cuenta", "demo")]).unwrap()["carpetas"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["nombre"] == "Facturas")
        );
        // Enviar: pasa por el SMTP de ejemplo y queda una copia en Enviados del servidor.
        let r = pedir("POST", "enviar", json!({ "cuenta": "demo", "para": "ada@example.com", "asunto": "Hola", "texto": "Prueba" }), &[]).unwrap();
        assert_eq!(
            (
                r["estado"].as_str(),
                r["simulado"].as_bool(),
                r["aviso"].as_str()
            ),
            (Some("enviado"), Some(true), Some("")),
            "{r}"
        );
        assert_eq!(ejemplo.enviados(), [vec!["ada@example.com".to_string()]]);
        // Guardar y abrir un adjunto: xdg-open va por las órdenes (aquí simuladas, sin lanzar nada).
        let r = pedir(
            "POST",
            "adjunto/abrir",
            json!({ "cuenta": "demo", "carpeta": "INBOX", "uid": 3, "indice": 0 }),
            &[],
        )
        .unwrap();
        let ruta = r["ruta"].as_str().unwrap();
        assert!(
            ruta.contains("/solh-adjuntos/notas") && ruta.ends_with(".txt"),
            "{r}"
        );
        let _ = fs::remove_file(ruta);
        assert!(s.anotadas().iter().any(|o| o.programa == "xdg-open"));
    });
}

#[test]
fn adjunto_abrir_en_simulado_guarda_sin_lanzar_programa_externo() {
    let pz = sim();
    almacen::con_base_temporal(|| {
        let c = cuenta_de("adj", "adj@solh.local", 1);
        config::guardar(&c).unwrap();
        let crudo = servidores::mensaje_demo(7, "Notas", "yo@solh.local", "Cuerpo", true);
        guardar_descargado(&c.id, "INBOX", 7, &crudo, "").unwrap();
        assert!(almacen::adjunto_archivo(&c.id, "INBOX", 7, 0).is_some());
        let p = peticion_prueba(
            "POST",
            json!({"cuenta": "adj", "carpeta": "INBOX", "uid": 7, "indice": 0}),
            &[],
        );
        let respuesta = guardar_adjunto(&p, &pz, true).unwrap();
        let ruta = PathBuf::from(respuesta["ruta"].as_str().unwrap());
        assert!(ruta.is_file(), "el adjunto se guarda aunque no se abra");
        assert_eq!(fs::read(&ruta).unwrap(), "Notas de la reunión.".as_bytes());
        let _ = fs::remove_file(&ruta); // es la carpeta temporal de la app: no se deja la copia de cada corrida
    });
}

#[test]
fn nombre_de_adjunto_unico() {
    let dir = std::env::temp_dir().join(format!("solh-adj-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let a = unico(&dir, "informe.pdf");
    assert_eq!(a.file_name().unwrap(), "informe.pdf");
    fs::write(&a, b"x").unwrap();
    let b = unico(&dir, "informe.pdf");
    assert_eq!(b.file_name().unwrap(), "informe (2).pdf");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn ajusta_marcas() {
    assert_eq!(
        ajustar_flag("\\Seen \\Flagged", "\\Seen", false),
        "\\Flagged"
    );
    assert_eq!(ajustar_flag("", "\\Flagged", true), "\\Flagged");
}

#[test]
fn reintentos_se_agotan_y_se_recuperan() {
    let mut intentos = 0;
    let r = con_reintentos(3, || {
        intentos += 1;
        if intentos < 3 {
            Err("corte momentáneo".to_string())
        } else {
            Ok(7)
        }
    });
    assert_eq!(r, Ok(7));
    assert_eq!(intentos, 3);

    let mut intentos = 0;
    let r: Result<(), String> = con_reintentos(2, || {
        intentos += 1;
        Err("sigue cortado".to_string())
    });
    assert_eq!(r, Err("sigue cortado".to_string()));
    assert_eq!(intentos, 2);
}

#[test]
fn la_espera_de_la_cola_crece_y_tiene_tope() {
    assert!(espera_envio(0) < espera_envio(1));
    assert!(espera_envio(1) < espera_envio(2));
    assert_eq!(espera_envio(20), ahora() + 1800 * 1000);
}

// --- Etapa 3: varias cuentas, OAuth, bandeja unificada y archivo local -------------------------------

/// Lee una orden del servidor falso sin dejar el buffer prestado: así se puede guardar para comparar.
fn leer_orden(lector: &mut BufReader<TcpStream>) -> String {
    let mut linea = String::new();
    assert!(
        lector.read_line(&mut linea).unwrap() > 0,
        "el cliente cerró antes de tiempo"
    );
    linea.trim_end().to_string()
}

fn cuenta_de(id: &str, email: &str, puerto_smtp: u16) -> config::Cuenta {
    let mut c = cuenta_email(puerto_smtp);
    c.id = id.to_string();
    c.nombre = id.to_string();
    c.email = email.to_string();
    c.usuario = email.to_string();
    c
}

fn registrar_salida_prueba(id: &str, cuenta: &str, para: &str, estado: &str) {
    almacen::registrar_salida(
        id,
        cuenta,
        &json!({"cuenta": cuenta, "para": para, "texto": "hola"}),
        estado,
        "",
    )
    .unwrap();
}

fn peticion_prueba(metodo: &str, datos: Value, consulta: &[(&str, &str)]) -> Peticion {
    Peticion {
        metodo: metodo.to_string(),
        ruta: "/api/correo/importar".to_string(),
        consulta: consulta
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        cabeceras: vec![("host".into(), "127.0.0.1:7878".into())],
        cuerpo: serde_json::to_vec(&datos).unwrap(),
    }
}

fn cabecera_prueba(uid: i64, asunto: &str, fecha: i64, leido: bool) -> almacen::Cabecera {
    almacen::Cabecera {
        uid,
        asunto: asunto.into(),
        de: format!("{}@ejemplo.local", asunto),
        para: "yo@solh.local".into(),
        cc: String::new(),
        fecha,
        tamano: 100,
        flags: if leido {
            "\\Seen".into()
        } else {
            String::new()
        },
        extracto: asunto.into(),
    }
}

#[test]
fn dos_cuentas_envian_con_su_propio_remitente_y_destino() {
    let pr = reales();
    almacen::con_base_temporal(|| {
        let visto = Arc::new(Mutex::new(Vec::<String>::new()));
        let (puerto, hilo) = servidor_falso(2, {
            let visto = Arc::clone(&visto);
            move |flujo| {
                let mut lector = BufReader::new(flujo.try_clone().unwrap());
                flujo.write_all(b"220 listo\r\n").unwrap();
                leer_orden(&mut lector); // EHLO
                flujo.write_all(b"250-solh\r\n250 AUTH PLAIN\r\n").unwrap();
                leer_orden(&mut lector); // AUTH PLAIN
                flujo.write_all(b"235 autenticado\r\n").unwrap();
                visto.lock().unwrap().push(leer_orden(&mut lector)); // MAIL FROM
                flujo.write_all(b"250 bien\r\n").unwrap();
                visto.lock().unwrap().push(leer_orden(&mut lector)); // RCPT TO
                flujo.write_all(b"250 bien\r\n").unwrap();
                leer_orden(&mut lector); // DATA
                flujo.write_all(b"354 adelante\r\n").unwrap();
                leer_cuerpo(&mut lector);
                flujo.write_all(b"250 aceptado\r\n").unwrap();
                leer_orden(&mut lector); // QUIT
                flujo.write_all(b"221 adios\r\n").unwrap();
            }
        });
        for (id, email, destino) in [
            ("c1", "uno@solh.local", "destino1@ejemplo.local"),
            ("c2", "dos@solh.local", "destino2@ejemplo.local"),
        ] {
            let c = cuenta_de(id, email, puerto);
            registrar_salida_prueba(id, &c.id, destino, "enviando");
            let armado = armar(
                &c,
                &json!({"para": destino, "asunto": "hola", "texto": "mensaje"}),
            )
            .unwrap();
            assert_eq!(armado.todos, vec![destino.to_string()]);
            let r = entregar(&c, "clave", id, &json!({}), &armado, 0, &pr).unwrap();
            assert_eq!(
                r["estado"], "enviado",
                "cada cuenta entrega por su propio servidor"
            );
        }
        hilo.join().unwrap();
        const ESPERADO: [&str; 4] = [
            "MAIL FROM:<uno@solh.local>",
            "RCPT TO:<destino1@ejemplo.local>",
            "MAIL FROM:<dos@solh.local>",
            "RCPT TO:<destino2@ejemplo.local>",
        ];
        let visto = visto.lock().unwrap();
        for orden in ESPERADO {
            assert!(
                visto.iter().any(|l| l == orden),
                "no se vio «{}» en {:?}",
                orden,
                visto
            );
        }
    });
}

#[test]
fn estado_reune_contadores_de_dos_cuentas_y_avisa_de_token_caducado() {
    let pz = sim();
    almacen::con_base_temporal(|| {
        let c1 = cuenta_de("c1", "uno@solh.local", 1);
        let mut c2 = cuenta_de("c2", "dos@solh.local", 2);
        c2.auth = "oauth2".into();
        c2.oauth.nombre = "Demo".into();
        c2.oauth_datos =
            config::cifrar_datos(&json!({"access": "viejo", "refresh": "r", "secreto": "s"}))
                .unwrap();
        c2.token_caduca = ahora() - 1000;
        config::guardar(&c1).unwrap();
        config::guardar(&c2).unwrap();
        for id in ["c1", "c2"] {
            almacen::guardar_carpetas(id, &[("INBOX".into(), "/".into(), "\\Inbox".into())])
                .unwrap();
        }
        almacen::guardar_cabeceras(
            "c1",
            "INBOX",
            &[
                cabecera_prueba(1, "uno", 30, false),
                cabecera_prueba(2, "dos", 20, true),
            ],
        )
        .unwrap();
        almacen::guardar_cabeceras("c2", "INBOX", &[cabecera_prueba(3, "tres", 10, false)])
            .unwrap();
        registrar_salida_prueba("s1", "c1", "a@b.local", "pendiente");
        registrar_salida_prueba("s2", "c2", "a@b.local", "sin_confirmar");

        let e = estado(&pz).unwrap();
        assert_eq!(e["configurada"], true);
        assert_eq!(e["cuentas"].as_array().unwrap().len(), 2);
        assert_eq!(e["sin_leer"], 2, "el total reúne las dos bandejas");
        assert_eq!(e["atencion"], 2);
        let primera = &e["cuentas"][0];
        assert_eq!(primera["sin_leer"], 1);
        assert_eq!(primera["atencion"], 1);
        assert_eq!(primera["token_caducado"], false);
        assert!(
            primera["secreto"].is_null(),
            "la interfaz nunca recibe secretos"
        );
        let segunda = &e["cuentas"][1];
        assert_eq!(segunda["token_caducado"], true);
        assert_eq!(segunda["tiene_token"], true);
        assert!(segunda["oauth_datos"].is_null());
    });
}

#[test]
fn bandeja_unificada_mezcla_cuentas_ordena_y_busca() {
    let pr = reales();
    almacen::con_base_temporal(|| {
        for id in ["c1", "c2"] {
            config::guardar(&cuenta_de(id, &format!("{}@solh.local", id), 1)).unwrap();
            almacen::guardar_carpetas(id, &[("INBOX".into(), "/".into(), "\\Inbox".into())])
                .unwrap();
        }
        // Una carpeta sin flag de bandeja no debe aparecer en la vista unificada.
        almacen::guardar_carpetas("c1", &[("Archivo".into(), "/".into(), "\\Archive".into())])
            .unwrap();
        almacen::guardar_cabeceras("c1", "INBOX", &[cabecera_prueba(1, "viejo", 10, true)])
            .unwrap();
        almacen::guardar_cabeceras(
            "c1",
            "Archivo",
            &[cabecera_prueba(9, "archivado", 99, true)],
        )
        .unwrap();
        almacen::guardar_cabeceras("c2", "INBOX", &[cabecera_prueba(4, "nuevo", 20, false)])
            .unwrap();

        let todas = almacen::mensajes_unificados(20, None, "");
        assert_eq!(todas.len(), 2);
        assert_eq!(
            todas[0]["asunto"], "nuevo",
            "se ordena por fecha, no por cuenta"
        );
        assert_eq!(todas[0]["cuenta"], "c2");
        assert_eq!(todas[1]["cuenta"], "c1");
        assert_eq!(todas[1]["carpeta"], "INBOX");

        let buscadas = almacen::mensajes_unificados(20, None, "viejo");
        assert_eq!(buscadas.len(), 1);
        assert_eq!(buscadas[0]["cuenta"], "c1");
        // `desde` es el cursor de «cargar más antiguos»: solo devuelve fechas anteriores.
        let mas_antiguos = almacen::mensajes_unificados(20, Some(15), "");
        assert_eq!(mas_antiguos.len(), 1);
        assert_eq!(mas_antiguos[0]["asunto"], "viejo");

        // La ruta HTTP entrega la procedencia para que cada acción vuelva a su cuenta.
        let r = manejar(
            &peticion_prueba("GET", json!({}), &[("limite", "20")]),
            "unificado",
            &pr,
        )
        .unwrap();
        assert_eq!(r["unificado"], true);
        assert_eq!(r["mensajes"][0]["cuenta"], "c2");
    });
}

#[test]
fn token_sin_autorizar_pide_reautorizacion_y_el_callback_lo_deja_vigente() {
    let pz = sim();
    almacen::con_base_temporal(|| {
        let mut c = cuenta_de("c2", "dos@solh.local", 1);
        c.auth = "oauth2".into();
        c.oauth.nombre = "Demo".into();
        c.oauth.autorizar = "https://proveedor.local/autorizar".into();
        c.oauth.token = "https://proveedor.local/token".into();
        c.oauth.cliente = "app solh".into();
        c.oauth.alcances = "email".into();
        config::guardar(&c).unwrap();

        let e = token_cuenta(&c, &servidores::Red).unwrap_err();
        assert_eq!(e.codigo(), 401);
        assert!(e.mensaje().contains("Reautorizar cuenta"));

        let iniciado = oauth::iniciar(
            "c2",
            proveedor_de(&c),
            "secreto".into(),
            "127.0.0.1:7878",
            &pz.estado.oauth,
        )
        .unwrap();
        let url = iniciado["url"].as_str().unwrap();
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains(
            "redirect_uri=http%3A%2F%2F127.0.0.1%3A7878%2Fapi%2Fcorreo%2Foauth%2Fcallback"
        ));
        assert!(url.contains("client_id=app+solh"));
        let estado_inicio = texto(&iniciado, "estado").to_string();

        // El `state` se consume una sola vez: un callback repetido no puede robar el token.
        let callback = oauth::callback(
            &estado_inicio,
            Some("demo"),
            None,
            pz.red.as_ref(),
            &pz.estado.oauth,
        )
        .unwrap();
        assert_eq!(callback["cuenta"], "c2");
        assert_eq!(callback["tokens"]["access"], "demo-token");
        assert!(oauth::callback(
            &estado_inicio,
            Some("demo"),
            None,
            pz.red.as_ref(),
            &pz.estado.oauth
        )
        .is_err());

        // La ruta HTTP guarda los tokens cifrados y actualiza la fecha de caducidad.
        let p = peticion_prueba(
            "GET",
            json!({}),
            &[("code", "demo2"), ("state", "otro-estado")],
        );
        let otro = oauth::iniciar(
            "c2",
            proveedor_de(&c),
            String::new(),
            "127.0.0.1:7878",
            &pz.estado.oauth,
        )
        .unwrap();
        let p = Peticion {
            consulta: vec![
                ("code".into(), "demo2".into()),
                ("state".into(), texto(&otro, "estado").into()),
            ],
            ..p
        };
        let r = manejar(&p, "oauth/callback", &pz).unwrap();
        assert_eq!(r["ok"], true);
        let guardada = config::buscar("c2").unwrap();
        assert!(guardada.token_caduca > ahora());
        assert_eq!(
            token_cuenta(&guardada, &servidores::Red).unwrap(),
            "demo-token"
        );
        let tokens = config::descifrar_datos(&guardada.oauth_datos).unwrap();
        assert_eq!(tokens["refresh"], "demo-refresh");
        assert!(
            !guardada.oauth_datos.contains("demo-token"),
            "el token no se guarda en claro"
        );
        assert!(
            guardada.publica()["oauth_datos"].is_null(),
            "la interfaz no recibe los tokens"
        );
        assert_eq!(estado(&pz).unwrap()["cuentas"][0]["token_caducado"], false);

        // Si el token caduca y el proveedor no está disponible, se pide reautorizar sin usarlo.
        let mut caducada = guardada.clone();
        caducada.oauth.token = "https://127.0.0.1:1/token".into();
        caducada.token_caduca = ahora() - 1;
        config::guardar(&caducada).unwrap();
        let e = token_cuenta(&caducada, &servidores::Red).unwrap_err();
        assert_eq!(e.codigo(), 401);
        assert!(e.mensaje().contains("Reautorizar cuenta"));
        assert_eq!(estado(&pz).unwrap()["cuentas"][0]["token_caducado"], true);
    });
}

#[test]
fn importar_y_exportar_eml_y_mbox_en_el_archivo_local() {
    let pr = reales();
    almacen::con_base_temporal(|| {
        config::guardar(&cuenta_de("c1", "uno@solh.local", 1)).unwrap();
        let eml = b"From: Alguien <alguien@ejemplo.local>\r\nTo: uno@solh.local\r\nSubject: Prueba\r\nDate: Tue, 01 Jan 2019 10:00:00 +0000\r\n\r\nhola\r\n";
        let datos = STANDARD.encode(eml);
        let r = manejar(
            &peticion_prueba(
                "POST",
                json!({"cuenta": "c1", "archivos": [{"nombre": "uno.eml", "datos": datos}]}),
                &[],
            ),
            "importar",
            &pr,
        )
        .unwrap();
        assert_eq!(r["importados"], 1);
        assert_eq!(r["carpeta"], "Archivo local");
        let carpetas = almacen::carpetas("c1");
        assert!(carpetas.iter().any(|c| c["nombre"] == "Archivo local"));
        let mensajes = almacen::mensajes("c1", "Archivo local", 10, None, "");
        assert_eq!(mensajes.len(), 1);
        assert!(
            mensajes[0]["uid"].as_i64().unwrap() < 0,
            "el archivo local no usa UIDs del servidor"
        );
        assert_eq!(mensajes[0]["asunto"], "Prueba");
        assert_eq!(
            almacen::crudo("c1", "Archivo local", mensajes[0]["uid"].as_i64().unwrap()).unwrap(),
            eml
        );

        let mbox = format!("From alguien@ejemplo.local Tue Jan  1 10:00:00 2019\r\n{}\r\nFrom otro@ejemplo.local Tue Jan  1 11:00:00 2019\r\n{}\r\n",
                String::from_utf8_lossy(eml), String::from_utf8_lossy(eml));
        let r = manejar(
                &peticion_prueba("POST", json!({"cuenta": "c1", "archivos": [{"nombre": "dos.mbox", "datos": STANDARD.encode(mbox)}]}), &[]),
                "importar", &pr,
            ).unwrap();
        assert_eq!(r["importados"], 2, "un mbox separa sus mensajes");

        let uid = almacen::mensajes("c1", "Archivo local", 10, None, "")[0]["uid"]
            .as_i64()
            .unwrap();
        let exportado = manejar(
                &peticion_prueba("POST", json!({"cuenta": "c1", "carpeta": "Archivo local", "uid": uid, "formato": "eml", "asunto": "Prueba"}), &[]),
                "exportar", &pr,
            ).unwrap();
        let ruta = PathBuf::from(exportado["ruta"].as_str().unwrap());
        assert_eq!(ruta.extension().unwrap(), "eml");
        assert!(ruta.exists());
        assert_eq!(fs::read(&ruta).unwrap(), eml);

        let uids: Vec<i64> = almacen::mensajes("c1", "Archivo local", 10, None, "")
            .iter()
            .map(|m| m["uid"].as_i64().unwrap())
            .collect();
        let exportado = manejar(
                &peticion_prueba("POST", json!({"cuenta": "c1", "carpeta": "Archivo local", "uids": uids, "formato": "mbox"}), &[]),
                "exportar", &pr,
            ).unwrap();
        let ruta = PathBuf::from(exportado["ruta"].as_str().unwrap());
        assert_eq!(ruta.extension().unwrap(), "mbox");
        let texto = fs::read_to_string(&ruta).unwrap();
        assert_eq!(texto.matches("From solh@localhost ").count(), 3);
        assert!(!texto.contains("\nFrom: Alguien") || texto.contains("\r\nFrom: Alguien"));
    });
}

#[test]
fn importa_un_perfil_thunderbird_sin_duplicar_cuentas() {
    let perfil = tempfile::tempdir().unwrap();
    fs::write(
        perfil.path().join("prefs.js"),
        r#"
user_pref("mail.accountmanager.accounts", "account1,account2");
user_pref("mail.account.account1.server", "server1");
user_pref("mail.account.account1.identities", "id1");
user_pref("mail.account.account2.server", "server2");
user_pref("mail.account.account2.identities", "id2");
user_pref("mail.identity.id1.useremail", "imap@ejemplo.com");
user_pref("mail.identity.id2.useremail", "pop@ejemplo.com");
user_pref("mail.server.server1.type", "imap");
user_pref("mail.server.server1.hostname", "imap.ejemplo.com");
user_pref("mail.server.server1.socketType", 3);
user_pref("mail.server.server1.authMethod", 10);
user_pref("mail.server.server2.type", "pop3");
user_pref("mail.smtp.defaultserver", "smtp1");
user_pref("mail.smtpserver.smtp1.hostname", "smtp.ejemplo.com");
user_pref("mail.smtpserver.smtp1.try_ssl", 2);
"#,
    )
    .unwrap();

    let ruta = perfil.path().canonicalize().unwrap();
    let datos = tempfile::tempdir().unwrap();
    crate::entorno::con_vars(
        [
            ("HOME", ruta.as_path()),
            ("XDG_DATA_HOME", datos.path()),
            ("XDG_CONFIG_HOME", datos.path()),
        ],
        || {
            let pr = reales();
            // Con una cuenta POP3 primero pregunta, sin importar nada.
            let sin_elegir = peticion_prueba("POST", json!({"ruta": perfil.path()}), &[]);
            let pregunta = manejar(&sin_elegir, "config/thunderbird", &pr).unwrap();
            assert_eq!(pregunta["pregunta"], "pop3");
            assert_eq!(pregunta["cuentas"], json!(["pop@ejemplo.com"]));
            assert!(config::cuentas().is_empty());
            let p = peticion_prueba(
                "POST",
                json!({"ruta": perfil.path(), "pop3": "omitir"}),
                &[],
            );
            let resultado = manejar(&p, "config/thunderbird", &pr).unwrap();
            assert_eq!(resultado["cuentas"], 1);
            assert_eq!(resultado["oauth"], 1);
            assert_eq!(
                resultado["omitidas"],
                json!([{"email": "pop@ejemplo.com", "motivo": "POP3: se deja en Thunderbird"}])
            );
            let cuentas = config::cuentas();
            assert_eq!(cuentas[0].imap.puerto, 993);
            assert_eq!(cuentas[0].smtp.puerto, 587);
            assert_eq!(cuentas[0].secreto, "");
            assert_eq!(
                manejar(&p, "config/thunderbird", &pr).unwrap()["cuentas"],
                0
            );
            assert_eq!(config::cuentas().len(), 1);
        },
    );
}

#[test]
fn exportar_e_importar_configuracion_con_secretos() {
    let pr = reales();
    almacen::con_base_temporal(|| {
        let mut cuenta = cuenta_de("c1", "uno@solh.local", 2525);
        cuenta.secreto = config::cifrar("clave-secreta").unwrap();
        cuenta.oauth_datos = config::cifrar_datos(&json!({"access_token": "abc"})).unwrap();
        cuenta.token_caduca = 123;
        config::guardar(&cuenta).unwrap();
        contactos::guardar(&json!({"nombre": "Ada", "email": "ada@solh.local"})).unwrap();
        filtros::guardar(&json!({
            "nombre": "Regla", "campo": "de", "condicion": "contiene",
            "valor": "ada", "accion": "leido", "activo": true,
        }))
        .unwrap();

        let exportado = manejar(
            &peticion_prueba("POST", json!({}), &[]),
            "config/exportar",
            &pr,
        )
        .unwrap();
        let ruta = PathBuf::from(exportado["ruta"].as_str().unwrap());
        assert_eq!(ruta.extension().unwrap(), "json");
        assert_eq!(exportado["secretos"], 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&ruta).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        let copia: Value = serde_json::from_slice(&fs::read(&ruta).unwrap()).unwrap();
        assert_eq!(copia["formato"], "solh-correo-config");
        assert_eq!(copia["cuentas"][0]["secreto"], "clave-secreta");
        let tokens: Value =
            serde_json::from_str(copia["cuentas"][0]["oauth_datos"].as_str().unwrap()).unwrap();
        assert_eq!(tokens["access_token"], "abc");
        assert_eq!(copia["contactos"].as_array().unwrap().len(), 1);
        assert_eq!(copia["filtros"].as_array().unwrap().len(), 1);

        config::borrar("c1").unwrap();
        almacen::olvidar_cuenta("c1").unwrap();
        let id_contacto = contactos::listar("", 10)[0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        contactos::borrar(&id_contacto).unwrap();
        let id_filtro = filtros::listar(None)[0]["id"].as_str().unwrap().to_string();
        filtros::borrar(&id_filtro).unwrap();
        assert!(config::cuentas().is_empty());
        assert!(contactos::listar("", 10).is_empty());
        assert!(filtros::listar(None).is_empty());

        let importado = manejar(
            &peticion_prueba("POST", json!({"config": copia, "modo": "reemplazar"}), &[]),
            "config/importar",
            &pr,
        )
        .unwrap();
        assert_eq!(importado["cuentas"], 1);
        assert_eq!(importado["contactos"], 1);
        assert_eq!(importado["filtros"], 1);
        assert_eq!(importado["secretos"], 2);
        let restaurada = config::buscar("c1").unwrap();
        assert_eq!(
            config::descifrar(&restaurada.secreto).unwrap(),
            "clave-secreta"
        );
        assert_eq!(
            config::descifrar_datos(&restaurada.oauth_datos).unwrap()["access_token"],
            "abc"
        );
        assert_eq!(restaurada.token_caduca, 123);
        assert_eq!(contactos::listar("", 10).len(), 1);
        assert_eq!(filtros::listar(None).len(), 1);
    });
}

#[test]
fn importar_configuracion_valida_la_copia_y_fusiona_sin_borrar_secretos() {
    let pr = reales();
    almacen::con_base_temporal(|| {
        let mut primera = cuenta_de("c1", "uno@solh.local", 2525);
        primera.secreto = config::cifrar("clave-local").unwrap();
        config::guardar(&primera).unwrap();
        config::guardar(&cuenta_de("c2", "dos@solh.local", 2526)).unwrap();
        let secreto_antes = config::buscar("c1").unwrap().secreto.clone();

        let invalida = manejar(
            &peticion_prueba(
                "POST",
                json!({"config": {"formato": "otra"}, "modo": "fusionar"}),
                &[],
            ),
            "config/importar",
            &pr,
        );
        assert!(invalida.is_err());
        let sin_contactos = json!({
            "formato": "solh-correo-config", "version": 1, "secretos": false,
            "cuentas": [], "filtros": [],
        });
        assert!(manejar(
            &peticion_prueba(
                "POST",
                json!({"config": sin_contactos, "modo": "fusionar"}),
                &[]
            ),
            "config/importar",
            &pr,
        )
        .is_err());

        let mut sin_secreto = primera.a_json();
        sin_secreto["secreto"] = json!("");
        let copia = json!({
            "formato": "solh-correo-config", "version": 1, "secretos": false,
            "cuentas": [sin_secreto], "contactos": [], "filtros": [],
        });
        let r = manejar(
            &peticion_prueba("POST", json!({"config": copia, "modo": "fusionar"}), &[]),
            "config/importar",
            &pr,
        )
        .unwrap();
        assert_eq!(r["cuentas"], 1);
        assert_eq!(
            config::cuentas().len(),
            2,
            "fusionar no borra la cuenta ausente de la copia"
        );
        assert_eq!(config::buscar("c1").unwrap().secreto, secreto_antes);
        assert!(config::buscar("c2").is_some());
    });
}

#[test]
fn xoauth2_se_envia_tanto_por_smtp_como_por_imap() {
    almacen::con_base_temporal(|| {
        let smtp = Arc::new(Mutex::new(String::new()));
        let (puerto, hilo) = servidor_falso(1, {
            let smtp = Arc::clone(&smtp);
            move |flujo| {
                let mut lector = BufReader::new(flujo.try_clone().unwrap());
                flujo.write_all(b"220 listo\r\n").unwrap();
                leer_orden(&mut lector); // EHLO
                flujo
                    .write_all(b"250-solh\r\n250 AUTH XOAUTH2\r\n")
                    .unwrap();
                *smtp.lock().unwrap() = leer_orden(&mut lector); // AUTH XOAUTH2
                flujo.write_all(b"235 autenticado\r\n").unwrap();
                let _ = flujo.write_all(b"221 adios\r\n");
            }
        });
        let destino = smtp::Destino {
            host: "127.0.0.1".into(),
            puerto,
            tls: "ninguno".into(),
            usuario: "yo@solh.local".into(),
            clave: "token-de-acceso".into(),
            de_email: "yo@solh.local".into(),
            oauth: true,
        };
        smtp::verificar(&destino).unwrap();
        hilo.join().unwrap();
        let linea = smtp.lock().unwrap().clone();
        assert!(
            linea.starts_with("AUTH XOAUTH2 "),
            "se usó XOAUTH2: {}",
            linea
        );
        let credencial = STANDARD
            .decode(linea.trim_start_matches("AUTH XOAUTH2 "))
            .unwrap();
        let credencial = String::from_utf8(credencial).unwrap();
        assert!(credencial.contains("user=yo@solh.local"));
        assert!(credencial.contains("auth=Bearer token-de-acceso"));

        let imap = Arc::new(Mutex::new(String::new()));
        let (puerto_imap, hilo_imap) = servidor_falso(1, {
            let imap = Arc::clone(&imap);
            move |flujo| {
                let mut lector = BufReader::new(flujo.try_clone().unwrap());
                flujo.write_all(b"* OK listo\r\n").unwrap();
                let linea = leer_orden(&mut lector);
                *imap.lock().unwrap() = linea.clone();
                let etiqueta = linea.split_whitespace().next().unwrap_or("a0001");
                flujo
                    .write_all(format!("{} OK autenticado\r\n", etiqueta).as_bytes())
                    .unwrap();
            }
        });
        let mut conexion = imap::Conexion::abrir("127.0.0.1", puerto_imap, "ninguno").unwrap();
        conexion
            .autenticar_oauth("yo@solh.local", "token-de-acceso")
            .unwrap();
        hilo_imap.join().unwrap();
        let linea = imap.lock().unwrap().clone();
        assert!(
            linea.contains(" AUTHENTICATE XOAUTH2 "),
            "se usó XOAUTH2 en IMAP: {}",
            linea
        );
        let credencial = STANDARD
            .decode(linea.split(" AUTHENTICATE XOAUTH2 ").nth(1).unwrap())
            .unwrap();
        assert!(String::from_utf8(credencial)
            .unwrap()
            .contains("auth=Bearer token-de-acceso"));
    });
}

/// Servidor SMTP que, mientras «manda», mira la fila y vuelve a vaciar la cola, como hacen a la vez el hilo de 60 s,
/// el fin de una sincronización y «Reintentar».
#[derive(Default)]
struct SmtpEspia {
    mandados: std::sync::atomic::AtomicUsize,
    estado_al_mandar: Mutex<String>,
}
impl servidores::Servidores for SmtpEspia {
    fn imap(&self, _: &str, _: u16, _: &str) -> Result<Box<dyn servidores::Buzon>, String> {
        unimplemented!()
    }
    fn smtp_verificar(&self, _: &smtp::Destino) -> Result<(), smtp::Fallo> {
        unimplemented!()
    }
    fn smtp_enviar(&self, _: &smtp::Destino, _: &[u8], _: &[String]) -> Result<(), smtp::Fallo> {
        if self.mandados.fetch_add(1, Ordering::SeqCst) == 0 {
            *self.estado_al_mandar.lock().unwrap() =
                texto(&almacen::salida("c1")[0], "estado").to_string();
            let otro = Piezas {
                red: Arc::new(SmtpEspia {
                    mandados: 1.into(),
                    ..Default::default()
                }),
                ..sim()
            };
            assert_eq!(
                procesar_salida(&cuenta_email(1), "clave", &otro),
                0,
                "se mandó dos veces"
            );
            assert!(
                almacen::salida_en_espera("c1"),
                "el servicio no debe apagarse a mitad de un envío"
            );
        }
        Ok(())
    }
    fn oauth_token(&self, _: &str, _: &[(String, String)]) -> Result<Value, String> {
        unimplemented!()
    }
    fn url_autorizacion(&self, url: String, _: &str, _: &str) -> String {
        url
    }
}

#[test]
fn un_reintento_reserva_la_fila_antes_de_mandar() {
    almacen::con_base_temporal(|| {
        registrar_salida_prueba("e1", "c1", "a@b.local", "pendiente");
        let espia = Arc::new(SmtpEspia::default());
        let piezas = Piezas {
            red: espia.clone(),
            ..sim()
        };
        assert_eq!(procesar_salida(&cuenta_email(1), "clave", &piezas), 1);
        // S8-1: si el proceso muere acá, al arrancar va a revisión en vez de mandarse de nuevo.
        assert_eq!(*espia.estado_al_mandar.lock().unwrap(), "enviando");
        assert_eq!(almacen::salida("c1")[0]["estado"], "enviado");
    });
}
