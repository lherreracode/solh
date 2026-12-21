use super::*;
fn pet(m: &str, q: &[(&str, &str)], cuerpo: &[u8]) -> Peticion {
    Peticion {
        metodo: m.into(),
        ruta: String::new(),
        consulta: q
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        cabeceras: vec![],
        cuerpo: cuerpo.to_vec(),
    }
}

#[test]
fn cerrar_termina_tambien_los_procesos_de_otros_grupos_de_la_sesion() {
    // Sesión nueva con un hijo en otro grupo (como hace una shell interactiva con cada orden).
    let mut lider = Command::new("sh");
    lider.args(["-c", "set -m; sleep 60 & wait"]);
    // SAFETY: pre_exec corre entre fork y exec: la clausura solo llama a setsid, que es seguro en ese punto.
    unsafe {
        lider.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut hijo = lider.spawn().unwrap();
    let sid = hijo.id() as i32;
    let mut n = 0;
    while procesos_de_sesion(sid).len() < 2 && n < 50 {
        std::thread::sleep(Duration::from_millis(20));
        n += 1;
    }
    assert!(procesos_de_sesion(sid).len() >= 2);
    terminar_sesion(sid);
    let _ = hijo.wait();
    let mut n = 0;
    while !procesos_de_sesion(sid).is_empty() && n < 200 {
        std::thread::sleep(Duration::from_millis(25));
        n += 1;
    }
    assert!(
        procesos_de_sesion(sid).is_empty(),
        "quedaron procesos de la sesión"
    );
}

#[test]
fn cerrar_termina_tambien_a_los_descendientes_que_abrieron_otra_sesion() {
    // Como un navegador que lanza un agente con `setsid`: queda fuera de la sesión de la terminal, pero sigue siendo su descendiente.
    let mut lider = Command::new("sh");
    lider.args(["-c", "setsid sleep 61 & wait"]);
    // SAFETY: pre_exec corre entre fork y exec: la clausura solo llama a setsid, que es seguro en ese punto.
    unsafe {
        lider.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut hijo = lider.spawn().unwrap();
    let sid = hijo.id() as i32;
    let escapado = || {
        tabla_procesos()
            .into_iter()
            .find(|x| x.1 == sid && x.2 != sid)
            .map(|x| x.0)
    };
    let mut n = 0;
    while escapado().is_none() && n < 100 {
        std::thread::sleep(Duration::from_millis(20));
        n += 1;
    }
    let pid = escapado().expect("no arrancó el proceso con sesión propia");
    terminar_sesion(sid);
    let _ = hijo.wait();
    let mut n = 0;
    while std::path::Path::new(&format!("/proc/{pid}")).exists() && n < 200 {
        std::thread::sleep(Duration::from_millis(25));
        n += 1;
    }
    // si quedó zombi (su padre ya murió y lo adoptó init), ya no ocupa memoria
    let estado = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    assert!(
        estado.is_empty()
            || estado
                .rsplit_once(')')
                .is_some_and(|(_, r)| r.trim_start().starts_with('Z')),
        "el proceso escapado sigue vivo"
    );
}

#[test]
fn recicla_las_mas_antiguas_y_conserva_la_terminal_activa() {
    con_sesiones_aisladas(|| {
        let nueva = || {
            abrir(&pet("POST", &[], b"")).unwrap()["id"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let activa = nueva();
        let mut terminadas = Vec::new();
        for _ in 0..20 {
            let id = nueva();
            escribir(&pet(
                "POST",
                &[("id", &id)],
                b"printf '%s%s\\n' salida -reciente; exit\n",
            ))
            .unwrap();
            let mut desde = "0".to_string();
            let mut recibida = Vec::new();
            loop {
                let r = leer(&pet("GET", &[("id", &id), ("desde", &desde)], b"")).unwrap();
                recibida.extend(STANDARD.decode(r["datos"].as_str().unwrap()).unwrap());
                desde = r["total"].to_string();
                if r["fin"] == true {
                    break;
                }
            }
            assert!(String::from_utf8_lossy(&recibida).contains("salida-reciente"));
            terminadas.push(id);
        }
        for id in &terminadas[..5] {
            assert_eq!(
                leer(&pet("GET", &[("id", id)], b"")).unwrap_err().codigo(),
                404
            );
        }
        for id in &terminadas[5..] {
            let r = leer(&pet("GET", &[("id", id)], b"")).unwrap();
            assert!(!STANDARD
                .decode(r["datos"].as_str().unwrap())
                .unwrap()
                .is_empty());
        }
        assert!(escribir(&pet("POST", &[("id", &activa)], b"exit\n")).is_ok());
        for id in std::iter::once(&activa).chain(terminadas.iter()) {
            cerrar(&pet("POST", &[("id", id)], b"")).unwrap();
        }
    });
}

#[test]
fn abrir_no_bloquea_el_registro_mientras_crea_el_pty() {
    con_sesiones_aisladas(|| {
        let activa = abrir(&pet("POST", &[], b"")).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        let (aviso, espera) = std::sync::mpsc::channel();
        let registro = PRUEBA_SESIONES.with(|r| r.borrow().clone());
        let hilo = std::thread::spawn(move || {
            PRUEBA_SESIONES.with(|r| *r.borrow_mut() = registro);
            AVISO_DEMORA.with(|a| *a.borrow_mut() = Some(aviso));
            abrir(&pet("POST", &[("demora_prueba", "500")], b""))
        });
        espera
            .recv_timeout(Duration::from_secs(2))
            .expect("no llegó a crear la terminal");
        let t = Instant::now();
        cerrar(&pet("POST", &[("id", &activa)], b"")).unwrap();
        let tardo = t.elapsed();
        let nueva = hilo.join().unwrap().unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        cerrar(&pet("POST", &[("id", &nueva)], b"")).unwrap();
        assert!(
            tardo < Duration::from_millis(300),
            "el registro quedó bloqueado durante la creación del PTY: {tardo:?}"
        );
    });
}

#[test]
fn las_aperturas_simultaneas_respetan_el_limite() {
    con_sesiones_aisladas(|| {
        let registro = PRUEBA_SESIONES.with(|r| r.borrow().clone()).unwrap();
        let barrera = Arc::new(std::sync::Barrier::new(MAX_SESIONES + 4));
        let mut hilos = Vec::new();
        for _ in 0..MAX_SESIONES + 4 {
            let (registro, barrera) = (Arc::clone(&registro), Arc::clone(&barrera));
            hilos.push(std::thread::spawn(move || {
                PRUEBA_SESIONES.with(|r| *r.borrow_mut() = Some(registro));
                barrera.wait();
                abrir(&pet("POST", &[], b""))
            }));
        }
        let resultados: Vec<_> = hilos.into_iter().map(|h| h.join().unwrap()).collect();
        let abiertas: Vec<String> = resultados
            .iter()
            .filter_map(|r| {
                r.as_ref()
                    .ok()
                    .map(|v| v["id"].as_str().unwrap().to_string())
            })
            .collect();
        assert_eq!(
            abiertas.len(),
            MAX_SESIONES,
            "no se respetó el límite: {}",
            abiertas.len()
        );
        assert_eq!(
            abiertas
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len(),
            MAX_SESIONES,
            "se repitió una terminal"
        );
        for r in resultados.iter().filter(|r| r.is_err()) {
            assert_eq!(r.as_ref().unwrap_err().codigo(), 429);
        }
        let guardadas = {
            let r = bloquear(&registro);
            r.as_ref().map_or(0, |m| m.len())
        };
        assert_eq!(
            guardadas, MAX_SESIONES,
            "el registro no coincide con las terminales abiertas"
        );
        for id in abiertas {
            cerrar(&pet("POST", &[("id", &id)], b"")).unwrap();
        }
    });
}

#[test]
fn la_shell_empieza_en_la_carpeta_pedida() {
    con_sesiones_aisladas(|| {
        let d = std::fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("solh-term-dir-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ds = d.display().to_string();
        let id = abrir(&pet("POST", &[("dir", &ds)], b"")).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        escribir(&pet("POST", &[("id", &id)], b"pwd; exit\n")).unwrap();
        let (mut texto, mut desde) = (String::new(), 0usize);
        for _ in 0..50 {
            let r = leer(&pet(
                "GET",
                &[("id", &id), ("desde", &desde.to_string())],
                b"",
            ))
            .unwrap();
            texto.push_str(&String::from_utf8_lossy(
                &STANDARD.decode(r["datos"].as_str().unwrap()).unwrap(),
            ));
            desde = r["total"].as_u64().unwrap() as usize;
            if r["fin"] == true {
                break;
            }
        }
        assert!(texto.contains(&ds), "{texto}");
        cerrar(&pet("POST", &[("id", &id)], b"")).unwrap();
        // carpetas que no existen o rutas relativas se rechazan
        assert!(abrir(&pet("POST", &[("dir", "/no/existe/xyz")], b"")).is_err());
        assert!(abrir(&pet("POST", &[("dir", "relativa")], b"")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    });
}

#[test]
fn la_salida_que_llega_seguida_va_en_una_sola_respuesta() {
    con_sesiones_aisladas(|| {
        let id = abrir(&pet("POST", &[], b"")).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        // Sin eco ni prompt, y se espera a que la shell termine de escribir lo del arranque: después solo llega la salida de la orden.
        escribir(&pet(
            "POST",
            &[("id", &id)],
            b"stty -echo; PS1=; PROMPT_COMMAND=\n",
        ))
        .unwrap();
        std::thread::sleep(Duration::from_millis(400));
        // En una máquina cargada el `sleep` de 3 ms puede tardar más que la espera de agrupado: se reintenta. Sin agrupar no pasa ningún intento.
        let mut texto = String::new();
        for _ in 0..5 {
            let desde = {
                let s = sesion(&pet("GET", &[("id", &id)], b"")).unwrap();
                let e = bloquear(&s.estado);
                e.base + e.datos.len()
            };
            // Con el pedido ya esperando, la orden escribe «uno», se demora 3 ms y escribe «dos»: llegan en dos pedazos, y van en una sola respuesta.
            let (id2, d2) = (id.clone(), desde.to_string());
            let registro = PRUEBA_SESIONES.with(|r| r.borrow().clone()); // el registro aislado es por hilo: el lector usa el mismo
            let lector = std::thread::spawn(move || {
                PRUEBA_SESIONES.with(|r| *r.borrow_mut() = registro);
                leer(&pet("GET", &[("id", &id2), ("desde", &d2)], b"")).unwrap()
            });
            std::thread::sleep(Duration::from_millis(100));
            escribir(&pet(
                "POST",
                &[("id", &id)],
                b"printf '\\165\\156\\157'; sleep 0.003; printf '\\144\\157\\163'\n",
            ))
            .unwrap();
            let r = lector.join().unwrap();
            texto =
                String::from_utf8_lossy(&STANDARD.decode(r["datos"].as_str().unwrap()).unwrap())
                    .into_owned();
            if texto.contains("uno") && texto.contains("dos") {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        assert!(
            texto.contains("uno") && texto.contains("dos"),
            "llegó en pedazos: {texto:?}"
        );
        cerrar(&pet("POST", &[("id", &id)], b"")).unwrap();
    });
}

/// Una terminal sin eco ni prompt, ya callada tras el arranque: su id y cuánto escribió.
fn callada() -> (String, usize) {
    let id = abrir(&pet("POST", &[], b"")).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    escribir(&pet(
        "POST",
        &[("id", &id)],
        b"stty -echo; PS1=; PROMPT_COMMAND=\n",
    ))
    .unwrap();
    std::thread::sleep(Duration::from_millis(400));
    let s = sesion(&pet("GET", &[("id", &id)], b"")).unwrap();
    let total = {
        let e = bloquear(&s.estado);
        e.base + e.datos.len()
    };
    (id, total)
}

fn varias(ids: &str) -> Resultado {
    leer_varias(&pet("GET", &[("ids", ids)], b""))
}

fn texto(r: &serde_json::Value) -> String {
    String::from_utf8_lossy(&STANDARD.decode(r["datos"].as_str().unwrap()).unwrap()).into_owned()
}

#[test]
fn leer_varias_responde_solo_las_que_tienen_salida_nueva() {
    con_sesiones_aisladas(|| {
        let ((a, da), (b, db)) = (callada(), callada());
        escribir(&pet("POST", &[("id", &a)], b"echo hola\n")).unwrap();
        let r = varias(&format!("{a}:{da},{b}:{db}")).unwrap();
        assert!(texto(&r[&a]).contains("hola"), "{r}");
        assert!(
            r.get(&b).is_none(),
            "la terminal sin salida nueva no va: {r}"
        );
        assert!(r[&a]["total"].as_u64().unwrap() as usize > da);
        for id in [&a, &b] {
            cerrar(&pet("POST", &[("id", id)], b"")).unwrap();
        }
    });
}

#[test]
fn leer_varias_espera_y_despierta_con_la_salida_de_cualquiera() {
    con_sesiones_aisladas(|| {
        let ((a, da), (b, db)) = (callada(), callada());
        let ids = format!("{a}:{da},{b}:{db}");
        let registro = PRUEBA_SESIONES.with(|r| r.borrow().clone());
        let lector = std::thread::spawn(move || {
            PRUEBA_SESIONES.with(|r| *r.borrow_mut() = registro);
            let t = Instant::now();
            (varias(&ids).unwrap(), t.elapsed())
        });
        std::thread::sleep(Duration::from_millis(300));
        escribir(&pet("POST", &[("id", &b)], b"echo segunda\n")).unwrap();
        let (r, tardo) = lector.join().unwrap();
        assert!(
            tardo >= Duration::from_millis(250),
            "respondió antes de que hubiera salida: {tardo:?}"
        );
        assert!(
            tardo < Duration::from_secs(5),
            "no despertó con la salida: {tardo:?}"
        );
        assert!(
            texto(&r[&b]).contains("segunda") && r.get(&a).is_none(),
            "{r}"
        );
        for id in [&a, &b] {
            cerrar(&pet("POST", &[("id", id)], b"")).unwrap();
        }
    });
}

#[test]
fn leer_varias_demora_la_terminal_con_pausa() {
    con_sesiones_aisladas(|| {
        let (a, da) = callada();
        escribir(&pet("POST", &[("id", &a)], b"echo demorada\n")).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let t = Instant::now();
        let r = varias(&format!("{a}:{da}:300")).unwrap();
        assert!(
            t.elapsed() >= Duration::from_millis(290),
            "no respetó la pausa: {:?}",
            t.elapsed()
        );
        assert!(texto(&r[&a]).contains("demorada"), "{r}");
        cerrar(&pet("POST", &[("id", &a)], b"")).unwrap();
    });
}

#[test]
fn leer_varias_avisa_las_que_ya_no_existen_y_rechaza_pedidos_malos() {
    con_sesiones_aisladas(|| {
        let (a, da) = callada();
        cerrar(&pet("POST", &[("id", &a)], b"")).unwrap();
        let t = Instant::now();
        let r = varias(&format!("{a}:{da}")).unwrap();
        assert_eq!(r[&a]["no_existe"], true);
        assert!(
            t.elapsed() < Duration::from_secs(1),
            "no esperó: ya no existe"
        );
        let muchas = (0..=MAX_SESIONES)
            .map(|i| format!("p{i}:0"))
            .collect::<Vec<_>>()
            .join(",");
        for malo in [
            "",
            ",",
            "p1",
            "p1:x",
            ":0",
            "p1:0:x",
            "p1:0:0:0",
            muchas.as_str(),
        ] {
            assert_eq!(varias(malo).unwrap_err().codigo(), 400, "{malo:?}");
        }
    });
}

#[test]
fn una_shell_responde_y_se_cierra() {
    con_sesiones_aisladas(|| {
        let id = abrir(&pet("POST", &[("filas", "24"), ("cols", "80")], b"")).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string();
        escribir(&pet("POST", &[("id", &id)], b"echo $((6*7)); stty size\n")).unwrap();
        let (mut texto, mut desde) = (String::new(), 0usize);
        for _ in 0..10 {
            let r = leer(&pet(
                "GET",
                &[("id", &id), ("desde", &desde.to_string())],
                b"",
            ))
            .unwrap();
            texto.push_str(&String::from_utf8_lossy(
                &STANDARD.decode(r["datos"].as_str().unwrap()).unwrap(),
            ));
            desde = r["total"].as_u64().unwrap() as usize;
            if texto.contains("24 80") {
                break;
            }
        }
        assert!(texto.contains("42") && texto.contains("24 80"), "{}", texto);
        cambiar_tamano(&pet(
            "POST",
            &[("id", &id), ("filas", "30"), ("cols", "100")],
            b"",
        ))
        .unwrap();
        escribir(&pet("POST", &[("id", &id)], b"exit\n")).unwrap();
        for _ in 0..10 {
            if leer(&pet(
                "GET",
                &[("id", &id), ("desde", &desde.to_string())],
                b"",
            ))
            .unwrap()["fin"]
                == true
            {
                break;
            }
        }
        cerrar(&pet("POST", &[("id", &id)], b"")).unwrap();
        assert_eq!(
            leer(&pet("GET", &[("id", &id)], b"")).unwrap_err().codigo(),
            404
        );
        assert!(abrir(&pet("POST", &[("contenedor", "a;b")], b"")).is_err());
    });
}

#[test]
fn una_pagina_nueva_recupera_las_terminales_que_quedaron_sin_duenio() {
    con_sesiones_aisladas(|| {
        let abierta = manejar(
            &pet(
                "POST",
                &[("pagina", "antes"), ("titulo", "Terminal 1")],
                b"",
            ),
            "abrir",
        )
        .unwrap();
        let id = abierta["id"].as_str().unwrap();
        let recuperar = |pagina: &str| {
            let r = manejar(&pet("POST", &[("pagina", pagina)], b""), "recuperar").unwrap();
            r["terminales"].as_array().unwrap().clone()
        };
        assert!(
            recuperar("antes").is_empty(),
            "todavía tiene quien la muestre"
        );
        let lista = recuperar("despues");
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0]["id"], id);
        assert_eq!(lista[0]["titulo"], "Terminal 1");
        assert_eq!(lista[0]["contenedor"], false);
        assert!(recuperar("despues").is_empty(), "ya la tomó");
        manejar(&pet("POST", &[("id", id)], b""), "cerrar").unwrap();
    });
}
