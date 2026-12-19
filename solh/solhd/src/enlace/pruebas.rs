use super::*;
use crate::ordenes::Simuladas;
use std::sync::Arc;

/// Las pruebas que tocan el estado compartido (token a la vista, turno) van de a una.
static ESTADO_PRUEBAS: Mutex<()> = Mutex::new(());
fn de_a_una() -> std::sync::MutexGuard<'static, ()> {
    ESTADO_PRUEBAS.lock().unwrap_or_else(|e| e.into_inner())
}

const LOCAL: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 1);

fn huella(n: u8) -> String {
    vec![format!("{n:02x}"); 32].join(":")
}

/// Una carpeta personal con un certificado de Lan Mouse de prueba (el contenido no importa: solo se calcula su huella).
fn casa(nombre: &str) -> PathBuf {
    let casa = std::env::temp_dir().join(format!("solh-enlace-{nombre}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&casa);
    std::fs::create_dir_all(casa.join(".config/lan-mouse")).unwrap();
    std::fs::write(casa.join(".config/lan-mouse/lan-mouse.pem"), "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n-----BEGIN CERTIFICATE-----\nAQID\nBAU=\n-----END CERTIFICATE-----\n").unwrap();
    casa
}

#[test]
fn toma_la_direccion_y_la_red_de_la_salida_de_ip() {
    let salida = "1: lo    inet 127.0.0.1/8 scope host lo\\       valid_lft forever\n\
                  3: eth1    inet 203.0.113.5/24 brd 203.0.113.255 scope global eth1\\       valid_lft forever\n\
                  4: wlan0    inet 10.20.30.40/20 brd 10.20.31.255 scope global dynamic wlan0\\       valid_lft 3600sec\n";
    assert_eq!(
        direccion_local(salida),
        Some(("10.20.30.40".parse().unwrap(), 20)),
        "la primera privada, no la pública ni la de loopback"
    );
    assert_eq!(
        direccion_local("3: eth1    inet 203.0.113.5/24 scope global eth1\n"),
        None
    );
    assert_eq!(direccion_local(""), None);
    assert_eq!(red_de("10.20.30.40".parse().unwrap(), 20), "10.20.16.0/20");
    assert_eq!(
        red_de("192.168.1.50".parse().unwrap(), 24),
        "192.168.1.0/24"
    );
}

#[test]
fn la_huella_propia_sale_del_certificado_no_de_la_clave() {
    let casa = casa("huella");
    crate::entorno::con_casa(&casa, || {
        assert_eq!(
            huella_propia(),
            Some(protocolo::huella_de(&[1, 2, 3, 4, 5]))
        );
    });
    let _ = std::fs::remove_dir_all(&casa);
}

#[test]
fn los_dos_equipos_se_reconocen_por_la_red_solo_con_el_mismo_token() {
    let token = Token::nuevo("10.0.0.1".parse().unwrap());
    let a = Ficha {
        nombre: "casa".into(),
        huella: huella(0xa),
        clave: protocolo::clave_nueva(),
        llave_host: String::new(),
    };
    let b = Ficha {
        nombre: "oficina".into(),
        huella: huella(0xb),
        clave: protocolo::clave_nueva(),
        llave_host: String::new(),
    };
    let oyente = TcpListener::bind("127.0.0.1:0").unwrap();
    let direccion = oyente.local_addr().unwrap();
    let (t, fa) = (token.clone(), a.clone());
    let lado_a = std::thread::spawn(move || {
        // A con otro token: no responde y corta (al salir del bloque se cierra la conexión).
        let malo = {
            let (mut c, _) = oyente.accept().unwrap();
            atender(
                &mut c,
                &Token::nuevo("10.0.0.1".parse().unwrap()),
                &fa,
                LOCAL,
                Instant::now() + PLAZO_RED,
            )
        };
        let (mut c2, _) = oyente.accept().unwrap();
        (
            malo,
            atender(&mut c2, &t, &fa, LOCAL, Instant::now() + PLAZO_RED),
        )
    });
    // Primero A espera con otro token: B no recibe una respuesta firmada.
    let mut intruso = TcpStream::connect(direccion).unwrap();
    intruso.set_read_timeout(Some(PLAZO_RED)).unwrap();
    assert!(saludar(&mut intruso, &token, &b, Lado::Derecha, LOCAL).is_err());
    drop(intruso);
    let mut c = TcpStream::connect(direccion).unwrap();
    assert_eq!(saludar(&mut c, &token, &b, Lado::Derecha, LOCAL), Ok(a));
    let (malo, bueno) = lado_a.join().unwrap();
    assert_eq!(malo, None, "un saludo con otro token no se acepta");
    assert_eq!(bueno, Some((b, Lado::Derecha)));
}

#[test]
fn generar_unir_y_olvidar_con_el_sistema_simulado() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = casa("ciclo");
    crate::entorno::con_casa(&casa, || {
        // Sin contraseña no llega nada a sudo.
        assert_eq!(generar(b"{}", &sis).unwrap_err().codigo(), 400);
        assert_eq!(
            unir(
                br#"{"ip":"10.0.0.1","codigo":"12345","lado":"derecha"}"#,
                &sis
            )
            .unwrap_err()
            .codigo(),
            400
        );
        assert!(simuladas.anotadas().is_empty());

        // A: abre la unión solo para la red que salió de `ip` y devuelve un código de 5 cifras.
        let r = generar(br#"{"clave":"admin"}"#, &sis).unwrap();
        let codigo = r["codigo"].as_str().unwrap().to_string();
        assert!(protocolo::codigo_valido(&codigo), "{codigo}");
        assert!(
            r.get("token").is_none(),
            "el secreto del token no sale por la API"
        );
        let o = simuladas.anotadas().pop().unwrap();
        assert_eq!(
            o.linea(),
            "sudo -k -S -p  /usr/local/sbin/solh-admin enlace esperar 192.168.1.0/24"
        );
        assert_eq!(o.entrada.as_deref(), Some(&b"admin\n"[..]));
        assert_eq!(resumen(&sis)["esperando"]["codigo"], codigo.as_str());
        assert!(resumen(&sis)["esperando"].get("token").is_none());
        cancelar(&sis).unwrap();
        assert_eq!(
            simuladas.anotadas().pop().unwrap().linea(),
            "sudo -n /usr/local/sbin/solh-admin enlace cancelar"
        );
        assert!(resumen(&sis)["esperando"].is_null());

        // B: contraseña incorrecta → 403 y no se guarda nada.
        let cuerpo = format!(
            r#"{{"ip":"192.168.1.50","codigo":"{codigo}","lado":"derecha","clave":"admin"}}"#
        );
        simuladas.preparar(Err(Fallo::Salio {
            codigo: Some(1),
            errores: "sudo: 1 incorrect password attempt\n".into(),
        }));
        assert_eq!(unir(cuerpo.as_bytes(), &sis).unwrap_err().codigo(), 403);
        assert_eq!(equipo_enlazado(), None);
        // Una IP pública, un código que no es de 5 cifras o sin IP: 400 sin tocar nada.
        for malo in [
            r#"{"ip":"8.8.8.8","codigo":"12345","lado":"derecha","clave":"admin"}"#,
            r#"{"ip":"192.168.1.50","codigo":"1234","lado":"derecha","clave":"admin"}"#,
            r#"{"ip":"192.168.1.50","codigo":"12a45","lado":"derecha","clave":"admin"}"#,
            r#"{"codigo":"12345","lado":"derecha","clave":"admin"}"#,
        ] {
            assert_eq!(
                unir(malo.as_bytes(), &sis).unwrap_err().codigo(),
                400,
                "{malo}"
            );
        }
        assert_eq!(
            unir(cuerpo.replace("derecha", "centro").as_bytes(), &sis)
                .unwrap_err()
                .codigo(),
            400
        );

        // B: bien. Abre el puerto para la IP del token y guarda al otro en 0600.
        let r = unir(cuerpo.as_bytes(), &sis).unwrap();
        assert_eq!(r["equipo"]["ip"], "192.168.1.50");
        assert_eq!(
            simuladas.anotadas().pop().unwrap().linea(),
            "sudo -k -S -p  /usr/local/sbin/solh-admin enlace unir 192.168.1.50"
        );
        let e = equipo_enlazado().unwrap();
        assert_eq!(
            (e.ip.to_string().as_str(), e.lado),
            ("192.168.1.50", Lado::Derecha)
        );
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(casa.join(".config/solh/equipos.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
        // Ya enlazado: no se genera ni se usa otro token hasta desenlazar.
        assert_eq!(
            generar(br#"{"clave":"admin"}"#, &sis).unwrap_err().codigo(),
            409
        );
        assert_eq!(unir(cuerpo.as_bytes(), &sis).unwrap_err().codigo(), 409);

        olvidar(&sis).unwrap();
        assert_eq!(
            simuladas.anotadas().pop().unwrap().linea(),
            "sudo -n /usr/local/sbin/solh-admin enlace olvidar"
        );
        assert_eq!(equipo_enlazado(), None);
        assert!(resumen(&sis)["equipo"].is_null());
    });
    let _ = std::fs::remove_dir_all(&casa);
}

#[test]
fn sin_certificado_de_lan_mouse_no_se_une() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = std::env::temp_dir().join(format!("solh-enlace-sin-cert-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&casa);
    std::fs::create_dir_all(&casa).unwrap();
    crate::entorno::con_casa(&casa, || {
        assert_eq!(
            generar(br#"{"clave":"admin"}"#, &sis).unwrap_err().codigo(),
            409
        );
        assert!(
            simuladas.anotadas().is_empty(),
            "sin certificado no se abre ningún puerto"
        );
    });
    let _ = std::fs::remove_dir_all(&casa);
}

/// Una conexión que manda de a un byte y nunca termina la línea.
struct Lenta;
impl Read for Lenta {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        std::thread::sleep(Duration::from_millis(20));
        buf[0] = b'a';
        Ok(1)
    }
}
impl Write for Lenta {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn atender_corta_un_saludo_lento_al_llegar_al_limite_total() {
    let ficha = Ficha {
        nombre: "casa".into(),
        huella: huella(0xa),
        clave: protocolo::clave_nueva(),
        llave_host: String::new(),
    };
    let inicio = Instant::now();
    assert_eq!(
        atender(
            &mut Lenta,
            &Token::nuevo("10.0.0.1".parse().unwrap()),
            &ficha,
            LOCAL,
            inicio + Duration::from_millis(300)
        ),
        None
    );
    assert!(
        inicio.elapsed() < Duration::from_secs(2),
        "tardó {:?}",
        inicio.elapsed()
    );
}

#[test]
fn unir_si_no_puede_guardar_cierra_el_puerto() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = casa("no-guarda");
    // `~/.config/solh` es un archivo: no se puede crear `equipos.json`.
    std::fs::write(casa.join(".config/solh"), "").unwrap();
    crate::entorno::con_casa(&casa, || {
        let cuerpo =
            br#"{"ip":"192.168.1.50","codigo":"04817","lado":"izquierda","clave":"admin"}"#;
        assert_eq!(unir(cuerpo, &sis).unwrap_err().codigo(), 500);
        let lineas: Vec<String> = simuladas.anotadas().iter().map(|o| o.linea()).collect();
        assert_eq!(
            lineas,
            [
                "sudo -k -S -p  /usr/local/sbin/solh-admin enlace unir 192.168.1.50",
                "sudo -n /usr/local/sbin/solh-admin enlace olvidar"
            ]
        );
    });
    let _ = std::fs::remove_dir_all(&casa);
}

/// Deja una espera vigente como la que deja `generar` y devuelve su turno.
fn esperando() -> u64 {
    let mut est = estado();
    est.turno += 1;
    est.espera = Some(Espera {
        codigo: Arc::new(Codigo::nuevo()),
        vence: Instant::now() + VIGENCIA,
    });
    est.turno
}

#[test]
fn una_union_cancelada_en_el_medio_no_abre_ni_guarda_nada() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = casa("cancelada");
    crate::entorno::con_casa(&casa, || {
        let turno = esperando();
        olvidar(&sis).unwrap(); // el usuario desenlaza mientras B se está uniendo
        let antes = simuladas.anotadas().len();
        let b = Equipo {
            ficha: Ficha {
                nombre: "oficina".into(),
                huella: huella(0xb),
                clave: protocolo::clave_nueva(),
                llave_host: String::new(),
            },
            ip: "192.168.1.60".parse().unwrap(),
            lado: Lado::Izquierda,
            clave_propia: protocolo::clave_nueva(),
            ofrece: false,
            usa: false,
            mouse: true,
        };
        cerrar_union(&sis, turno, &b);
        assert_eq!(simuladas.anotadas().len(), antes, "no se confirma nada");
        assert_eq!(equipo_enlazado(), None);
    });
    let _ = std::fs::remove_dir_all(&casa);
}

#[test]
fn si_a_no_puede_guardar_cierra_el_puerto_y_avisa() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = casa("a-no-guarda");
    std::fs::write(casa.join(".config/solh"), "").unwrap();
    crate::entorno::con_casa(&casa, || {
        let turno = esperando();
        let b = Equipo {
            ficha: Ficha {
                nombre: "oficina".into(),
                huella: huella(0xb),
                clave: protocolo::clave_nueva(),
                llave_host: String::new(),
            },
            ip: "192.168.1.60".parse().unwrap(),
            lado: Lado::Izquierda,
            clave_propia: protocolo::clave_nueva(),
            ofrece: false,
            usa: false,
            mouse: true,
        };
        cerrar_union(&sis, turno, &b);
        let lineas: Vec<String> = simuladas.anotadas().iter().map(|o| o.linea()).collect();
        assert_eq!(
            lineas,
            [
                "sudo -n /usr/local/sbin/solh-admin enlace confirmar 192.168.1.60",
                "sudo -n /usr/local/sbin/solh-admin enlace olvidar"
            ]
        );
        let r = resumen(&sis);
        assert!(
            r["esperando"].is_null() && r["aviso"].as_str().is_some_and(|a| !a.is_empty()),
            "{r}"
        );
        // Si `confirmar` falla, se cierran la unión y el puerto de mouse.
        let turno = esperando();
        simuladas.preparar(Err(Fallo::Salio {
            codigo: Some(1),
            errores: "No hay una unión pendiente o el token venció.\n".into(),
        }));
        cerrar_union(&sis, turno, &b);
        assert_eq!(
            simuladas.anotadas().pop().unwrap().linea(),
            "sudo -n /usr/local/sbin/solh-admin enlace olvidar"
        );
    });
    let _ = std::fs::remove_dir_all(&casa);
}

const LLAVE: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8g";

fn enlazado(clave_propia: &str) -> Equipo {
    Equipo {
        ficha: Ficha {
            nombre: "oficina".into(),
            huella: huella(0xb),
            clave: "B".repeat(40),
            llave_host: LLAVE.into(),
        },
        ip: "192.168.1.60".parse().unwrap(),
        lado: Lado::Izquierda,
        clave_propia: clave_propia.into(),
        ofrece: false,
        usa: false,
        mouse: true,
    }
}

#[test]
fn ofrecer_la_carpeta_pasa_la_clave_por_la_entrada_y_nunca_por_la_api() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = casa("carpeta");
    crate::entorno::con_casa(&casa, || {
        let propia = "A".repeat(40);
        guardar(&enlazado(&propia)).unwrap();
        assert_eq!(
            equipo_enlazado(),
            Some(enlazado(&propia)),
            "las dos claves se guardan y se vuelven a leer"
        );
        let r = carpeta(br#"{"ofrecer": true, "clave": "admin"}"#, &sis).unwrap();
        let orden = simuladas.anotadas().pop().unwrap();
        assert!(
            orden
                .linea()
                .ends_with("/usr/local/sbin/solh-admin enlace carpeta 192.168.1.60"),
            "{}",
            orden.linea()
        );
        assert_eq!(
            orden.entrada.as_deref(),
            Some(format!("admin\n{propia}\n").as_bytes()),
            "la clave va por la entrada, después de la contraseña"
        );
        assert!(!orden.linea().contains(&propia), "nunca como argumento");
        assert!(equipo_enlazado().unwrap().ofrece);
        assert_eq!(r["equipo"]["ofrece"], true);
        assert_eq!(r["equipo"]["carpeta_disponible"], true);
        assert_eq!(
            r["equipo"]["carpeta_del_otro"], true,
            "con la clave y la llave de host del otro"
        );
        for texto in [r.to_string(), resumen(&sis).to_string()] {
            assert!(
                !texto.contains(&propia) && !texto.contains(&"B".repeat(40)),
                "la API no muestra las claves: {texto}"
            );
        }
        carpeta(br#"{"ofrecer": false}"#, &sis).unwrap();
        assert_eq!(
            simuladas.anotadas().pop().unwrap().linea(),
            "sudo -n /usr/local/sbin/solh-admin enlace carpeta-cerrar"
        );
        assert!(!equipo_enlazado().unwrap().ofrece);
    });
    let _ = std::fs::remove_dir_all(&casa);
}

#[test]
fn sin_contrasena_o_con_un_enlace_viejo_no_se_ofrece_la_carpeta() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = casa("carpeta-vieja");
    crate::entorno::con_casa(&casa, || {
        assert!(
            matches!(
                carpeta(br#"{"ofrecer": true, "clave": "admin"}"#, &sis),
                Err(Error::Http(409, _))
            ),
            "sin equipo enlazado"
        );
        guardar(&enlazado(&"A".repeat(40))).unwrap();
        assert!(
            matches!(
                carpeta(br#"{"ofrecer": true}"#, &sis),
                Err(Error::Http(400, _))
            ),
            "ofrecer pide la contraseña"
        );
        // Un enlace guardado antes de la carpeta compartida: sin claves.
        let viejo = r#"{"nombre": "oficina", "huella": "HUELLA", "ip": "192.168.1.60", "lado": "izquierda"}"#.replace("HUELLA", &huella(0xb));
        std::fs::write(casa.join(".config/solh/equipos.json"), viejo).unwrap();
        let e = equipo_enlazado().expect("sigue enlazado");
        assert!(
            e.clave_propia.is_empty()
                && e.ficha.clave.is_empty()
                && e.ficha.llave_host.is_empty()
                && !e.ofrece
        );
        assert!(matches!(
            carpeta(br#"{"ofrecer": true, "clave": "admin"}"#, &sis),
            Err(Error::Http(409, _))
        ));
        assert!(simuladas.anotadas().is_empty(), "no se llamó a solh-admin");
    });
    let _ = std::fs::remove_dir_all(&casa);
}

#[test]
fn usar_la_carpeta_del_otro_se_guarda_y_no_toca_el_sistema() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = casa("usar");
    crate::entorno::con_casa(&casa, || {
        assert!(
            matches!(usar(br#"{"usar": true}"#, &sis), Err(Error::Http(409, _))),
            "sin equipo enlazado"
        );
        assert!(matches!(
            usar(br#"{"usar": 1}"#, &sis),
            Err(Error::Http(400, _))
        ));
        guardar(&enlazado(&"A".repeat(40))).unwrap();
        assert!(!equipo_enlazado().unwrap().usa, "apagado por omisión");
        let r = usar(br#"{"usar": true}"#, &sis).unwrap();
        assert_eq!(r["equipo"]["usa"], true);
        assert!(equipo_enlazado().unwrap().usa);
        let texto = std::fs::read_to_string(casa.join(".config/solh/equipos.json")).unwrap();
        assert_eq!(serde_json::from_str::<Value>(&texto).unwrap()["usa"], true);
        assert_eq!(resumen(&sis)["equipo"]["usa"], true);
        let r = usar(br#"{"usar": false}"#, &sis).unwrap();
        assert_eq!(r["equipo"]["usa"], false);
        assert!(!equipo_enlazado().unwrap().usa);
        assert!(
            simuladas.anotadas().is_empty(),
            "no se llama a solh-admin ni a nada más"
        );
    });
    let _ = std::fs::remove_dir_all(&casa);
}

#[test]
fn sin_la_llave_del_otro_no_se_usa_su_carpeta() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = casa("usar-sin-llave");
    crate::entorno::con_casa(&casa, || {
        let mut e = enlazado(&"A".repeat(40));
        e.ficha.llave_host = String::new();
        guardar(&e).unwrap();
        assert!(matches!(
            usar(br#"{"usar": true}"#, &sis),
            Err(Error::Http(409, _))
        ));
        assert!(!equipo_enlazado().unwrap().usa);
        let mut e = enlazado(&"A".repeat(40));
        e.ficha.clave = String::new();
        guardar(&e).unwrap();
        assert!(matches!(
            usar(br#"{"usar": true}"#, &sis),
            Err(Error::Http(409, _))
        ));
        // Dejar de usar siempre se puede.
        assert!(usar(br#"{"usar": false}"#, &sis).is_ok());
        assert!(simuladas.anotadas().is_empty());
    });
    let _ = std::fs::remove_dir_all(&casa);
}

#[test]
fn el_mouse_se_apaga_sin_contrasena_y_se_enciende_con_ella() {
    let _una = de_a_una();
    let simuladas = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let sis: Sistema = simuladas.clone();
    let casa = casa("mouse");
    crate::entorno::con_casa(&casa, || {
        assert!(
            matches!(
                mouse(br#"{"activar": false}"#, &sis),
                Err(Error::Http(409, _))
            ),
            "sin equipo enlazado"
        );
        guardar(&enlazado(&"A".repeat(40))).unwrap();
        assert!(equipo_enlazado().unwrap().mouse);
        let r = mouse(br#"{"activar": false}"#, &sis).unwrap();
        assert_eq!(
            simuladas.anotadas().pop().unwrap().linea(),
            "sudo -n /usr/local/sbin/solh-admin enlace mouse-cerrar"
        );
        assert_eq!(r["equipo"]["mouse"], false);
        assert!(!equipo_enlazado().unwrap().mouse, "queda guardado");
        assert!(
            matches!(
                mouse(br#"{"activar": true}"#, &sis),
                Err(Error::Http(400, _))
            ),
            "encender pide la contraseña"
        );
        mouse(br#"{"activar": true, "clave": "admin"}"#, &sis).unwrap();
        let orden = simuladas.anotadas().pop().unwrap();
        assert!(
            orden
                .linea()
                .ends_with("/usr/local/sbin/solh-admin enlace mouse 192.168.1.60"),
            "{}",
            orden.linea()
        );
        assert_eq!(orden.entrada.as_deref(), Some(&b"admin\n"[..]));
        assert!(equipo_enlazado().unwrap().mouse);
        assert!(matches!(mouse(br#"{}"#, &sis), Err(Error::Http(400, _))));
        // Un enlace anterior al interruptor no trae el campo: cuenta como encendido.
        let viejo = r#"{"nombre": "oficina", "huella": "HUELLA", "ip": "192.168.1.60", "lado": "izquierda"}"#.replace("HUELLA", &huella(0xb));
        std::fs::write(casa.join(".config/solh/equipos.json"), viejo).unwrap();
        assert!(equipo_enlazado().unwrap().mouse);
    });
    let _ = std::fs::remove_dir_all(&casa);
}

fn ficha(nombre: &str, n: u8) -> Ficha {
    Ficha {
        nombre: nombre.into(),
        huella: huella(n),
        clave: protocolo::clave_nueva(),
        llave_host: String::new(),
    }
}

fn codigo_fijo(valor: &str) -> Codigo {
    Codigo {
        valor: valor.into(),
        estado: Mutex::new(EstadoCodigo::default()),
    }
}

#[test]
fn el_codigo_prueba_de_a_uno_y_se_cierra_a_los_tres_errores() {
    let c = codigo_fijo("12345");
    assert!(matches!(c.probar("00000"), Prueba::Mal(2)));
    assert!(matches!(c.probar("12346"), Prueba::Mal(1)));
    assert!(!c.agotado());
    assert!(matches!(c.probar("99999"), Prueba::Mal(0)));
    assert!(c.agotado());
    // Ya cerrado: ni el código bueno sirve.
    assert!(matches!(c.probar("12345"), Prueba::Agotado));
    // El bueno a tiempo pasa y no gasta errores; es de un solo uso: mientras su saludo sigue en curso, ni el mismo código se acepta otra vez.
    let c = codigo_fijo("12345");
    assert!(matches!(c.probar("00000"), Prueba::Mal(2)));
    assert!(matches!(c.probar("12345"), Prueba::Bien));
    assert!(matches!(c.probar("12345"), Prueba::Agotado));
    assert!(!c.agotado());
}

#[test]
fn con_un_saludo_en_curso_la_espera_no_se_cierra_y_si_se_cae_cuenta_un_error() {
    let c = codigo_fijo("12345");
    assert!(matches!(c.probar("12345"), Prueba::Bien));
    // Mientras ese saludo sigue, tres errores de otros no cierran la espera ni lo pisan.
    {
        let mut e = c.estado();
        e.fallos = protocolo::MAX_FALLOS;
    }
    assert!(!c.agotado(), "hay un saludo en curso");
    // Se cae: el código se libera, pero ese intento cuenta y la espera ya no tiene intentos.
    c.fallo_el_saludo();
    assert!(c.agotado());
    assert!(matches!(c.probar("12345"), Prueba::Agotado));
    // Con intentos de sobra, caerse deja el código otra vez disponible.
    let c = codigo_fijo("12345");
    assert!(matches!(c.probar("12345"), Prueba::Bien));
    c.fallo_el_saludo();
    assert!(!c.agotado() && matches!(c.probar("12345"), Prueba::Bien));
}

#[test]
fn con_el_codigo_bueno_se_entrega_el_secreto_y_los_equipos_se_reconocen() {
    let token = Token::nuevo("10.0.0.1".parse().unwrap());
    let (a, b) = (ficha("casa", 0xa), ficha("oficina", 0xb));
    let codigo = Arc::new(Codigo::nuevo());
    let oyente = TcpListener::bind("127.0.0.1:0").unwrap();
    let direccion = oyente.local_addr().unwrap();
    let (t, fa, ca) = (token.clone(), a.clone(), codigo.clone());
    let lado_a = std::thread::spawn(move || {
        let (mut c, _) = oyente.accept().unwrap();
        atender_con_codigo(&mut c, &t, &ca, &fa, LOCAL, Instant::now() + PLAZO_RED)
    });
    let mut c = TcpStream::connect(direccion).unwrap();
    c.set_read_timeout(Some(PLAZO_RED)).unwrap();
    assert_eq!(
        saludar_con_codigo(&mut c, token.ip, &codigo.valor, &b, Lado::Derecha, LOCAL),
        Ok(a)
    );
    assert_eq!(lado_a.join().unwrap(), Some((b, Lado::Derecha)));
    assert!(!codigo.agotado());
}

#[test]
fn un_codigo_malo_avisa_cuantos_intentos_quedan_y_al_tercero_no_entrega_nada() {
    let token = Token::nuevo("10.0.0.1".parse().unwrap());
    let (a, b) = (ficha("casa", 0xa), ficha("oficina", 0xb));
    let codigo = Arc::new(codigo_fijo("12345"));
    let oyente = TcpListener::bind("127.0.0.1:0").unwrap();
    let direccion = oyente.local_addr().unwrap();
    let (t, fa, ca) = (token.clone(), a.clone(), codigo.clone());
    let lado_a = std::thread::spawn(move || {
        (0..4)
            .map(|_| {
                let (mut c, _) = oyente.accept().unwrap();
                atender_con_codigo(&mut c, &t, &ca, &fa, LOCAL, Instant::now() + PLAZO_RED)
            })
            .collect::<Vec<_>>()
    });
    let probar = |intento: &str| {
        let mut c = TcpStream::connect(direccion).unwrap();
        c.set_read_timeout(Some(PLAZO_RED)).unwrap();
        saludar_con_codigo(&mut c, token.ip, intento, &b, Lado::Derecha, LOCAL)
    };
    assert!(probar("00000")
        .unwrap_err()
        .contains("Te quedan 2 intentos"));
    assert!(probar("00001").unwrap_err().contains("Te queda 1 intento"));
    assert!(probar("00002").unwrap_err().contains("cerró la espera"));
    // Con la espera cerrada, ni el código bueno entrega el secreto.
    assert!(probar("12345").unwrap_err().contains("cerró la espera"));
    assert!(lado_a.join().unwrap().iter().all(Option::is_none));
    assert!(codigo.agotado());
}

#[test]
fn buscar_lee_el_anuncio_y_corta_sin_gastar_intentos() {
    let token = Token::nuevo("10.0.0.1".parse().unwrap());
    let a = ficha("casa", 0xa);
    let codigo = Arc::new(Codigo::nuevo());
    let oyente = TcpListener::bind("127.0.0.1:0").unwrap();
    let direccion = oyente.local_addr().unwrap();
    let (t, ca) = (token.clone(), codigo.clone());
    let lado_a = std::thread::spawn(move || {
        let (mut c, _) = oyente.accept().unwrap();
        atender_con_codigo(&mut c, &t, &ca, &a, LOCAL, Instant::now() + PLAZO_RED)
    });
    assert_eq!(preguntar(direccion), Some("casa".to_string()));
    assert_eq!(lado_a.join().unwrap(), None);
    assert!(!codigo.agotado(), "buscar no gasta intentos");
    assert!(matches!(codigo.probar(&codigo.valor), Prueba::Bien));
    // Donde no hay nadie, no hay respuesta.
    let libre = TcpListener::bind("127.0.0.1:0").unwrap();
    let cerrado = libre.local_addr().unwrap();
    drop(libre);
    assert_eq!(preguntar(cerrado), None);
}

#[test]
fn la_busqueda_recorre_la_red_sin_la_propia_y_recorta_las_redes_enormes() {
    let c24 = candidatas("192.168.1.50".parse().unwrap(), 24);
    assert_eq!(c24.len(), 253);
    assert_eq!(c24.first(), Some(&"192.168.1.1".parse().unwrap()));
    assert_eq!(c24.last(), Some(&"192.168.1.254".parse().unwrap()));
    assert!(!c24.contains(&"192.168.1.50".parse().unwrap()));
    // Una red enorme se recorta al bloque /22 de la propia IP.
    let c16 = candidatas("10.1.2.3".parse().unwrap(), 16);
    assert_eq!(c16.len(), 1021);
    assert_eq!(c16.first(), Some(&"10.1.0.1".parse().unwrap()));
    assert_eq!(c16.last(), Some(&"10.1.3.254".parse().unwrap()));
}

#[test]
fn buscar_simulado_no_toca_la_red() {
    let sis: Sistema = Arc::new(Simuladas::nuevas(Duration::ZERO));
    let r = buscar(&sis).unwrap();
    assert_eq!(r["equipos"][0]["ip"], "192.168.1.60");
}
