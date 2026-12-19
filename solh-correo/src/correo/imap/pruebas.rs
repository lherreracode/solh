use super::*;

#[test]
fn una_linea_sin_fin_se_corta_al_llegar_al_tope() {
    let mut f = std::io::Cursor::new(b"corta\r\nlarguisima".to_vec());
    assert_eq!(
        linea_acotada(&mut f, 7).unwrap(),
        Some(b"corta\r\n".to_vec())
    );
    assert_eq!(linea_acotada(&mut f, 4).unwrap(), None);
    assert_eq!(f.position(), 7 + 5, "no se leyó más que el tope y un byte");
}

#[test]
fn una_respuesta_de_muchas_lineas_admitidas_tambien_tiene_tope() {
    let escucha = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let puerto = escucha.local_addr().unwrap().port();
    let servidor = std::thread::spawn(move || {
        let (mut s, _) = escucha.accept().unwrap();
        let _ = s.write_all(b"* OK listo\r\n");
        let mut linea = vec![b'x'; 1_000_000];
        linea.extend_from_slice(b"\r\n");
        // El cliente corta antes de que terminen.
        for _ in 0..80 {
            if s.write_all(&linea).is_err() {
                break;
            }
        }
    });
    let mut c = Conexion::abrir("127.0.0.1", puerto, "ninguno").unwrap();
    let error = c.carpetas().err().unwrap();
    assert!(error.contains("demasiado grande"), "{error}");
    drop(c);
    servidor.join().unwrap();
}

#[test]
fn utf7_ida_y_vuelta() {
    for nombre in [
        "INBOX",
        "Enviados",
        "Año 2026",
        "Carpeta & rara",
        "[Gmail]/Todos",
    ] {
        assert_eq!(utf7_decodificar(&utf7_codificar(nombre)), nombre);
    }
    assert_eq!(utf7_decodificar("Entrada"), "Entrada");
    assert_eq!(utf7_decodificar("A&-B"), "A&B");
}

#[test]
fn trocea_respuestas() {
    assert_eq!(
        tokens("UID 4 FLAGS (\\Seen \\Flagged)"),
        vec!["UID", "4", "FLAGS", "(", "\\Seen", "\\Flagged", ")"]
    );
    assert_eq!(literal_al_final("* 1 FETCH (BODY[HEADER] {12}"), Some(12));
    assert_eq!(literal_al_final("no hay"), None);
}

#[test]
fn lee_cadenas_y_grupos() {
    assert_eq!(
        cadena(" \"INBOX\" resto").map(|c| c.0).as_deref(),
        Some("INBOX")
    );
    assert_eq!(
        cadena(" \"INBOX\" resto").map(|c| c.1.trim()),
        Some("resto")
    );
    assert_eq!(cadena(" NIL").map(|c| c.0).as_deref(), Some(""));
    assert_eq!(
        grupo("(\\HasNoChildren) \"/\" \"x\"")
            .map(|g| g.0)
            .as_deref(),
        Some("\\HasNoChildren")
    );
}

#[test]
fn parsea_fetch_multiple() {
    let piezas = vec![
        Pieza::Texto("* 1 FETCH (UID 10 FLAGS (\\Seen) RFC822.SIZE 900 BODY[HEADER] {4}".into()),
        Pieza::Literal(b"From".to_vec()),
        Pieza::Texto(")".into()),
        Pieza::Texto("* 2 FETCH (UID 11 FLAGS () RFC822.SIZE 800 BODY[HEADER] {3}".into()),
        Pieza::Literal(b"To:".to_vec()),
        Pieza::Texto(")".into()),
    ];
    let r = parsear_fetch(&piezas);
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].uid, 10);
    assert!(r[0].flags.contains("Seen"));
    assert_eq!(r[0].tamano, 900);
    assert_eq!(r[1].cabecera, b"To:");
}
