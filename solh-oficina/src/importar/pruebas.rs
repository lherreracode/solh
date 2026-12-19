use super::muestras::*;
use super::*;
use crate::documento::Documento;
use crate::hoja::{referencia, Libro, Valor};
use crate::paquete::Tipo;

fn libro(origen: Origen, bytes: Vec<u8>) -> (Paquete, Libro) {
    let p = importar(origen, bytes).unwrap();
    assert_eq!(p.tipo(), Some(Tipo::Xlsx));
    let l = Libro::abrir(&p).unwrap();
    (p, l)
}

fn valor(l: &Libro, hoja: usize, r: &str) -> Valor {
    let (f, c) = referencia(r).unwrap();
    l.hojas[hoja]
        .celda(f, c)
        .map(|c| c.valor.clone())
        .unwrap_or(Valor::Vacio)
}

// ---------------------------------------------------------------- pruebas

#[test]
fn el_origen_sale_de_la_extension() {
    for (r, o) in [
        ("/a/b.xls", Some(Origen::Xls)),
        ("/a/B.XLS", Some(Origen::Xls)),
        ("c.ods", Some(Origen::Ods)),
        ("d.Doc", Some(Origen::Doc)),
        ("e.xlsx", None),
        ("f.docx", None),
        ("g", None),
    ] {
        assert_eq!(Origen::de_ruta(std::path::Path::new(r)), o, "{r}");
    }
    assert_eq!(
        (
            Origen::Xls.extension_destino(),
            Origen::Ods.extension_destino(),
            Origen::Doc.extension_destino()
        ),
        ("xlsx", "xlsx", "docx")
    );
    assert!(Origen::Xls.es_hoja() && Origen::Ods.es_hoja() && !Origen::Doc.es_hoja());
}

#[test]
fn un_xls_se_importa_con_sus_valores_y_sus_fechas() {
    let (p, l) = libro(Origen::Xls, xls());
    assert_eq!((l.hojas.len(), l.hojas[0].nombre.as_str()), (1, "Ventas"));
    assert_eq!(valor(&l, 0, "A1"), Valor::Texto("Producto".into()));
    assert_eq!(valor(&l, 0, "A2"), Valor::Texto("Mate & bombilla".into()));
    assert_eq!(valor(&l, 0, "B2"), Valor::Num(1250.5));
    assert_eq!(valor(&l, 0, "C2"), Valor::Bool(true));
    assert_eq!(valor(&l, 0, "C3"), Valor::Error("#DIV/0!".into()));
    assert_eq!(valor(&l, 0, "A3"), Valor::Num(45366.0));
    // la fecha se ve como fecha
    assert_eq!(
        crate::formato_numero::leer(&p, 0).unwrap(),
        vec![("A3:A3".to_string(), "fecha".to_string())]
    );
}

#[test]
fn un_ods_se_importa_con_todas_sus_hojas() {
    let (p, l) = libro(Origen::Ods, ods());
    let nombres: Vec<&str> = l.hojas.iter().map(|h| h.nombre.as_str()).collect();
    assert_eq!(
        nombres,
        ["Gastos", "a_b_c"],
        "los caracteres que XLSX no admite en un nombre se reemplazan"
    );
    assert_eq!(valor(&l, 0, "B1"), Valor::Texto("Monto".into()));
    assert_eq!(valor(&l, 0, "B2"), Valor::Num(99.5));
    assert_eq!(
        valor(&l, 0, "A2"),
        Valor::Num(45366.0),
        "15/03/2024 como número de serie"
    );
    assert_eq!(
        crate::formato_numero::leer(&p, 0).unwrap(),
        vec![("A2:A2".to_string(), "fecha".to_string())]
    );
    assert_eq!(valor(&l, 1, "A1"), Valor::Bool(true));
}

#[test]
fn las_fechas_iso_se_convierten_a_numero_de_serie() {
    assert_eq!(serie_iso("1900-03-01"), Some(61.0));
    assert_eq!(serie_iso("2024-03-15"), Some(45366.0));
    assert_eq!(serie_iso("2024-03-15T18:00:00"), Some(45366.75));
    for malo in [
        "",
        "2024",
        "2024-13-01",
        "2024-02-30",
        "hoy",
        "2024-03-15T25:00:00",
    ] {
        assert_eq!(serie_iso(malo), None, "{malo:?}");
    }
}

#[test]
fn los_nombres_de_hoja_quedan_validos_y_sin_repetir() {
    let n = nombres_de_hoja(&[
        "Hoja".into(),
        "hoja".into(),
        "".into(),
        "[x]*?".into(),
        "1234567890123456789012345678901234".into(),
    ]);
    assert_eq!(
        n,
        [
            "Hoja",
            "hoja (2)",
            "Hoja3",
            "_x___",
            "1234567890123456789012345678901"
        ]
    );
}

#[test]
fn un_doc_se_importa_con_sus_parrafos() {
    let bytes = doc(&[
        ("Título\r“Precio”: 10 €\r", true),
        ("Ñandú y café\tcon tab\r", false),
    ]);
    let p = importar(Origen::Doc, bytes).unwrap();
    assert_eq!(p.tipo(), Some(Tipo::Docx));
    assert_eq!(
        Documento::abrir(p).unwrap().parrafos(),
        ["Título", "“Precio”: 10 €", "Ñandú y café\tcon tab"]
    );
}

#[test]
fn los_campos_tablas_y_controles_de_un_doc_se_limpian() {
    // campo HYPERLINK: se queda el resultado, no la instrucción; celdas de tabla (0x07) y saltos (0x0B, 0x0C) separan párrafos
    let t = "Ver \u{13} HYPERLINK \"http://x\" \u{14}la web\u{15}.\rA\u{7}B\u{7}\u{7}línea\u{b}otra\u{c}fin\u{1}\u{1f}\u{1e}x\r";
    assert_eq!(
        parrafos_de(t),
        ["Ver la web.", "A", "B", "", "línea", "otra", "fin-x"]
    );
    // un campo dentro de otro
    assert_eq!(
        parrafos_de("a\u{13}X\u{13}Y\u{14}y\u{15}\u{14}r\u{15}b\r"),
        ["arb"]
    );
}

#[test]
fn lo_que_no_se_puede_importar_se_rechaza_con_un_mensaje_claro() {
    let cifrado = importar(Origen::Doc, doc_con(&[("x\r", true)], 0x0100, 0xA5EC, 0)).unwrap_err();
    assert!(cifrado.contains("contraseña"), "{cifrado}");
    let viejo = importar(Origen::Doc, doc_con(&[("x\r", true)], 0, 0xA5DC, 0)).unwrap_err();
    assert!(
        viejo.contains("Word 6") || viejo.contains("anterior"),
        "{viejo}"
    );
    for o in [Origen::Xls, Origen::Ods, Origen::Doc] {
        let e = importar(o, b"esto no es un archivo de oficina".to_vec()).unwrap_err();
        assert!(e.contains("no es") || e.contains("dañado"), "{o:?}: {e}");
    }
    // un DOC cuya tabla de tramos apunta fuera del archivo no entra en pánico
    let e = importar(
        Origen::Doc,
        doc_con(&[("hola\r", false)], 0, 0xA5EC, 1 << 20),
    )
    .unwrap_err();
    assert!(e.contains("dañado"), "{e}");
}
