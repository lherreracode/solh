use super::*;

#[test]
fn adjuntos_por_contenido_y_rutas_anteriores() {
    con_base_temporal(|| {
        let c = abrir().unwrap();
        let primero = vec![1; 65537];
        let mut segundo = primero.clone();
        segundo[65536] = 2;
        for (uid, nombre, datos) in [
            (1, "uno.txt", &primero),
            (2, "dos.txt", &primero),
            (3, "uno.txt", &segundo),
        ] {
            let cantidad = guardar_cuerpo(
                "a",
                "inbox",
                uid,
                b"",
                &[(nombre.into(), "text/plain".into(), datos.clone())],
                "",
                "",
            )
            .unwrap();
            assert_eq!(cantidad, 1);
        }
        let dir = config::dir_datos().join("adjuntos");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
        let antigua = dir.join("1234567890abcdef-viejo.txt");
        fs::write(&antigua, b"anterior").unwrap();
        c.execute(
            "INSERT INTO adjuntos VALUES('a','inbox',4,0,'viejo.txt','text/plain',8,?1)",
            [antigua.to_str().unwrap()],
        )
        .unwrap();
        for (uid, nombre, datos) in [
            (1, "uno.txt", primero.as_slice()),
            (2, "dos.txt", &primero),
            (3, "uno.txt", &segundo),
            (4, "viejo.txt", b"anterior"),
        ] {
            let (original, _, leido) = adjunto_archivo("a", "inbox", uid, 0).unwrap();
            assert_eq!(original, nombre);
            assert_eq!(leido, datos);
        }
    });
}

#[test]
fn dos_escrituras_publican_un_solo_adjunto() {
    let dir = tempfile::tempdir().unwrap();
    let destino = dir.path().join("compartido");
    let datos = vec![7; 1024 * 1024];
    let barrera = std::sync::Barrier::new(2);
    std::thread::scope(|hilos| {
        for _ in 0..2 {
            hilos.spawn(|| {
                barrera.wait();
                guardar_adjunto(&destino, &datos).unwrap();
                assert_eq!(fs::read(&destino).unwrap(), datos);
            });
        }
    });
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn consulta_de_escape() {
    let patron = format!("%{}%", "50%_off".replace('%', "\\%").replace('_', "\\_"));
    assert_eq!(patron, "%50\\%\\_off%");
}

#[test]
fn la_cola_guarda_estados_y_recupera_el_mensaje_completo() {
    con_base_temporal(|| {
        let pet = json!({
            "cuenta": "c1", "para": "a@b.local", "asunto": "Con adjunto",
            "texto": "hola", "html": "<b>hola</b>", "adjuntos": [{"nombre": "x.txt", "datos": "eA=="}]
        });
        registrar_salida("e1", "c1", &pet, "pendiente", "corte").unwrap();
        // Recién registrada y con `proximo=0`, la cola la recoge en el primer barrido.
        assert_eq!(salida_pendiente("c1").len(), 1);
        assert_eq!(
            envio_reintentable("e1").unwrap().datos["html"],
            "<b>hola</b>"
        );
        assert_eq!(atencion("c1"), 1);

        actualizar_salida("e1", "sin_confirmar", "sin respuesta", 1, 0).unwrap();
        // «Sin confirmar» exige revisión: no sale sola en el barrido ni se reenvía sin forzar.
        assert!(salida_pendiente("c1").is_empty());
        assert!(envio_reintentable("e1").is_none());
        assert!(envio_revision("e1").is_some());
        assert_eq!(atencion("c1"), 1);

        // Un rechazo del servidor con espera futura tampoco se reintenta antes de tiempo.
        actualizar_salida("e1", "pendiente", "buzón lleno", 2, ahora() + 60_000).unwrap();
        assert!(salida_pendiente("c1").is_empty());
        actualizar_salida("e1", "pendiente", "buzón lleno", 2, ahora() - 1).unwrap();
        assert_eq!(salida_pendiente("c1").len(), 1);

        revision_interrumpidos().unwrap();
        assert_eq!(salida("c1")[0]["estado"], "pendiente"); // la de arriba sigue vencida
        actualizar_salida("e1", "enviando", "", 2, 0).unwrap();
        revision_interrumpidos().unwrap();
        assert_eq!(salida("c1")[0]["estado"], "sin_confirmar");

        borrar_salida("e1").unwrap();
        assert_eq!(atencion("c1"), 0);
    });
}

#[test]
fn las_operaciones_pendientes_tienen_alcance_por_carpeta_y_uidvalidez() {
    con_base_temporal(|| {
        encolar_pendiente(
            "c1",
            "INBOX",
            7,
            Some(11),
            "marcar",
            "{\"flag\":\"\\\\Seen\"}",
        )
        .unwrap();
        encolar_pendiente(
            "c1",
            "Archivo",
            8,
            Some(12),
            "mover",
            "{\"destino\":\"Papelera\"}",
        )
        .unwrap();
        // La misma operación se reemplaza, no se duplica.
        encolar_pendiente(
            "c1",
            "INBOX",
            7,
            Some(11),
            "marcar",
            "{\"flag\":\"\\\\Flagged\"}",
        )
        .unwrap();
        assert_eq!(pendientes("c1").len(), 2);
        assert_eq!(pendientes_de("c1", "INBOX").len(), 1);
        assert_eq!(pendientes_de("c1", "INBOX")[0].uidvalidez, Some(11));
        assert_eq!(
            pendientes_de("c1", "INBOX")[0].datos,
            "{\"flag\":\"\\\\Flagged\"}"
        );
        assert_eq!(
            pendientes_carpetas("c1"),
            vec!["Archivo".to_string(), "INBOX".to_string()]
        );
        assert_eq!(atencion("c1"), 2);

        // Si UIDVALIDITY cambia, solo se descartan las operaciones de esa carpeta.
        descartar_pendientes("c1", "INBOX").unwrap();
        assert_eq!(pendientes("c1").len(), 1);
        assert_eq!(pendientes_carpetas("c1"), vec!["Archivo".to_string()]);

        let id = pendientes_de("c1", "Archivo")[0].id;
        resolver_pendiente(id).unwrap();
        assert_eq!(atencion("c1"), 0);

        encolar_pendiente("c1", "INBOX", 9, None, "marcar", "{}").unwrap();
        olvidar_cuenta("c1").unwrap();
        assert!(pendientes("c1").is_empty());
    });
}

#[test]
fn una_base_de_la_etapa_anterior_se_migra_al_abrir() {
    con_base_temporal(|| {
        config::preparar_directorios().unwrap();
        let c = Connection::open(ruta()).unwrap();
        c.execute_batch(
                "CREATE TABLE salida(id TEXT PRIMARY KEY, cuenta TEXT, para TEXT, cc TEXT, cco TEXT,
                   asunto TEXT, texto TEXT, adjuntos TEXT, estado TEXT, error TEXT, creado INTEGER, actualizado INTEGER);
                 INSERT INTO salida(id,cuenta,para,asunto,texto,adjuntos,estado,error,creado,actualizado)
                 VALUES('vieja','c1','a@b','asunto','texto','[]','enviado','',1,1);",
            ).unwrap();
        drop(c);
        abrir().unwrap();
        assert_eq!(salida("c1").len(), 1);
        assert_eq!(salida("c1")[0]["intentos"], 0);
        registrar_salida("nueva", "c1", &json!({"para": "b@c"}), "pendiente", "").unwrap();
        assert_eq!(salida_pendiente("c1").len(), 1);
    });
}
