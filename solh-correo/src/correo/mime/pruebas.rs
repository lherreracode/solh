use super::*;

#[test]
fn cabeceras_desplegadas_y_minusculas() {
    let c = Cabeceras::parse(b"From: Uno <a@b>\r\nSubject: Hola\r\n mundo\r\n\r\ncuerpo");
    assert_eq!(c.get("from"), Some("Uno <a@b>"));
    assert_eq!(c.get("subject"), Some("Hola mundo"));
}

#[test]
fn palabras_codificadas() {
    assert_eq!(
        cabecera("=?UTF-8?B?Q2Fmw6kgY29uIGxlY2hl?="),
        "Café con leche"
    );
    assert_eq!(cabecera("=?ISO-8859-1?Q?Ma=F1ana?="), "Mañana");
    assert_eq!(cabecera("=?UTF-8?Q?Hola?= =?UTF-8?Q?mundo?="), "Holamundo");
    assert_eq!(
        cabecera("Texto =?UTF-8?B?cGxhbm8=?= final"),
        "Texto plano final"
    );
}

#[test]
fn quoted_printable_y_base64() {
    assert_eq!(decodificar_qp(b"Ma=F1ana =\r\nsigue"), b"Ma\xf1ana sigue");
    assert_eq!(
        texto(&decodificar_qp(b"Ma=F1ana =\r\nsigue"), "iso-8859-1"),
        "Mañana sigue"
    );
    assert_eq!(
        decodificar_transferencia(b"SG9sYQ==\r\n", "base64").as_ref(),
        b"Hola"
    );
}

#[test]
fn multipart_con_adjunto() {
    let crudo = b"From: a@b\r\nSubject: Prueba\r\nContent-Type: multipart/mixed; boundary=\"xyz\"\r\n\r\npreambulo\r\n--xyz\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHola\r\n--xyz\r\nContent-Type: application/pdf; name=\"informe.pdf\"\r\nContent-Disposition: attachment; filename=\"informe.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERg==\r\n--xyz--\r\n";
    let c = contenido(crudo);
    assert_eq!(c.texto.as_deref(), Some("Hola"));
    assert_eq!(c.adjuntos.len(), 1);
    assert_eq!(c.adjuntos[0].nombre, "informe.pdf");
    assert_eq!(c.adjuntos[0].datos, b"%PDF");
}

#[test]
fn multipart_anidado() {
    let crudo = b"Content-Type: multipart/mixed; boundary=a\r\n\r\n--a\r\nContent-Type: multipart/alternative; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nplano\r\n--b\r\nContent-Type: text/html\r\n\r\n<p>rico</p>\r\n--b--\r\n--a--\r\n";
    let c = contenido(crudo);
    assert_eq!(c.texto.as_deref(), Some("plano"));
    assert_eq!(c.html.as_deref(), Some("<p>rico</p>"));
}

#[test]
fn lectura_muestra_el_mismo_cuerpo_sin_extraer_adjuntos() {
    let mixto = concat!(
            "--m\r\nContent-Type: text/plain; name=nota.txt\r\n\r\nadjunto",
            "\r\n--m\r\nContent-Type: multipart/alternative; boundary=a\r\n\r\n",
            "--a\r\nContent-Type: text/plain; charset=iso-8859-1\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nMa=F1ana",
            "\r\n--a\r\nContent-Type: text/html\r\n\r\n<p>Hola<img src='cid:foto'></p>\r\n--a--",
            "\r\n--m\r\nContent-Type: image/png\r\nContent-ID: <foto>\r\nContent-Disposition: inline; filename=foto.png\r\n",
            "Content-Transfer-Encoding: base64\r\n\r\nYWJj\r\n--m--\r\n");
    let crudo = format!("Content-Type: multipart/related; boundary=m\r\nContent-Transfer-Encoding: base64\r\n\r\n{}", STANDARD.encode(mixto));
    let completo = contenido(crudo.as_bytes());
    let lectura = contenido_lectura(crudo.as_bytes());
    assert_eq!(completo.adjuntos.len(), 2);
    assert!(lectura.adjuntos.is_empty());
    assert_eq!(lectura.texto.as_deref(), Some("Mañana"));
    assert_eq!(lectura.texto, completo.texto);
    assert_eq!(lectura.html, completo.html);
}

#[test]
fn lectura_conserva_el_limite_de_adjuntos_antes_del_texto() {
    let partes = "--x\r\nContent-Type: text/plain; name=a.txt\r\n\r\na\r\n".repeat(100);
    let crudo = format!("Content-Type: multipart/mixed; boundary=x\r\n\r\n{partes}--x\r\nContent-Type: text/plain\r\n\r\nfin\r\n--x--");
    assert_eq!(contenido_lectura(crudo.as_bytes()).texto, None);
    assert_eq!(contenido(crudo.as_bytes()).texto, None);
}

#[test]
fn fechas() {
    assert_eq!(fecha("Thu, 1 Jan 1970 00:00:00 +0000"), 0);
    assert_eq!(fecha("Thu, 1 Jan 1970 00:00:00 +0100"), -3_600_000);
    assert_eq!(fecha("19 Nov 2026 12:00:00 GMT"), 1_795_089_600_000);
}

#[test]
fn direcciones() {
    assert_eq!(direccion("Nombre <a@b.com>"), "a@b.com");
    assert_eq!(direccion("a@b.com"), "a@b.com");
    assert_eq!(direccion("sin correo"), "");
}

#[test]
fn texto_sin_html() {
    assert_eq!(
        sin_html("<p>Hola <b>mundo</b></p><p>Otra</p>"),
        "Hola mundo\nOtra"
    );
}

#[test]
fn salida_redondea() {
    let s = Salida {
        de_nombre: "Uno".into(),
        de_email: "uno@example.com".into(),
        para: vec!["dos@example.com".into()],
        cc: vec![],
        asunto: "Prueba con ñ".into(),
        texto: "Hola = mundo\n".into(),
        html: None,
        adjuntos: vec![("a.txt".into(), "text/plain".into(), b"datos".to_vec())],
        en_respuesta_a: Some("<x@y>".into()),
        referencias: None,
    };
    let m = String::from_utf8(construir(&s)).unwrap();
    assert!(m.contains("Subject: =?UTF-8?B?"));
    assert!(m.contains("In-Reply-To: <x@y>"));
    assert!(m.contains("filename=\"a.txt\""));
    assert!(m.contains("Content-Transfer-Encoding: quoted-printable"));
}
