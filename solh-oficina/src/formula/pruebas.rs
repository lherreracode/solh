use super::*;
use std::collections::HashMap;

type Celdas = HashMap<(u32, u32), Valor>;
struct Hojas(Vec<(String, Celdas)>);
impl Origen for Hojas {
    fn valor(&self, h: usize, f: u32, c: u32) -> Valor {
        self.0
            .get(h)
            .and_then(|x| x.1.get(&(f, c)))
            .cloned()
            .unwrap_or(Valor::Vacio)
    }
    fn indice_hoja(&self, n: &str) -> Option<usize> {
        self.0.iter().position(|(x, _)| x.eq_ignore_ascii_case(n))
    }
}

fn libro() -> Hojas {
    let n = |v: f64| Valor::Num(v);
    let t = |s: &str| Valor::Texto(s.into());
    // A1:A4 = 10, 20, 30, "x";  B1:B4 = 1,2,3,4;  tabla de precios D1:E3 ordenada por código
    let h1: HashMap<_, _> = [
        ((0, 0), n(10.0)),
        ((1, 0), n(20.0)),
        ((2, 0), n(30.0)),
        ((3, 0), t("x")),
        ((0, 1), n(1.0)),
        ((1, 1), n(2.0)),
        ((2, 1), n(3.0)),
        ((3, 1), n(4.0)),
        ((0, 3), n(100.0)),
        ((0, 4), t("cien")),
        ((1, 3), n(200.0)),
        ((1, 4), t("doscientos")),
        ((2, 3), n(300.0)),
        ((2, 4), t("trescientos")),
        ((5, 0), Valor::Error("#DIV/0!".into())),
        ((6, 0), t("Manzana")),
        ((7, 0), t("manzana roja")),
        ((8, 0), t("pera")),
    ]
    .into_iter()
    .collect();
    let h2: HashMap<_, _> = [((0, 0), n(7.0))].into_iter().collect();
    Hojas(vec![("Hoja1".into(), h1), ("Mi hoja".into(), h2)])
}

fn ev(f: &str) -> Valor {
    Evaluador {
        origen: &libro(),
        hoja: 0,
    }
    .evaluar(&analizar(f).unwrap_or_else(|e| panic!("{f}: {e}")))
}
fn n(x: f64) -> Valor {
    Valor::Num(x)
}

#[test]
fn aritmetica_con_la_precedencia_de_excel() {
    assert_eq!(ev("1+2*3"), n(7.0));
    assert_eq!(ev("(1+2)*3"), n(9.0));
    assert_eq!(ev("-2^2"), n(4.0), "el signo liga más que ^");
    assert_eq!(ev("2^3^2"), n(64.0), "^ se asocia por la izquierda");
    assert_eq!(ev("10-3-2"), n(5.0));
    assert_eq!(ev("8/4/2"), n(1.0));
    assert_eq!(ev("50%"), n(0.5));
    assert_eq!(ev("200*10%"), n(20.0));
    assert_eq!(ev("1.5+.5"), n(2.0));
    assert_eq!(ev("1E3"), n(1000.0));
    assert_eq!(ev("=1+1"), n(2.0), "con «=» inicial");
    assert_eq!(ev("A1+B1"), n(11.0));
    assert_eq!(ev("$A$1*2"), n(20.0));
    assert_eq!(ev("'Mi hoja'!A1+Hoja1!A2"), n(27.0));
}

#[test]
fn comparar_texto_no_distingue_mayusculas_y_respeta_unicode() {
    assert_eq!(comparar_texto("Manzana", "manzana"), Ordering::Equal);
    assert_eq!(comparar_texto("Éxito", "éXITO"), Ordering::Equal);
    assert_eq!(comparar_texto("a", "B"), Ordering::Less);
    assert_eq!(comparar_texto("İ", "i\u{307}"), Ordering::Equal);
}

#[test]
fn tipos_comparaciones_y_errores() {
    assert_eq!(ev("\"a\"&\"b\"&1"), Valor::Texto("ab1".into()));
    assert_eq!(
        ev("\"di \"\"hola\"\"\""),
        Valor::Texto("di \"hola\"".into())
    );
    assert_eq!(ev("1<2"), Valor::Bool(true));
    assert_eq!(
        ev("\"A\"=\"a\""),
        Valor::Bool(true),
        "el texto no distingue mayúsculas"
    );
    assert_eq!(ev("1<>1"), Valor::Bool(false));
    assert_eq!(ev("\"a\">5"), Valor::Bool(true), "texto > número");
    assert_eq!(ev("\"5\"+1"), n(6.0), "texto numérico se convierte");
    assert_eq!(ev("TRUE+1"), n(2.0));
    assert_eq!(ev("Z99+1"), n(1.0), "celda vacía = 0");
    assert_eq!(ev("1/0"), Valor::Error("#DIV/0!".into()));
    assert_eq!(
        ev("A4+1"),
        Valor::Error("#VALUE!".into()),
        "«x» no es un número"
    );
    assert_eq!(
        ev("A6+1"),
        Valor::Error("#DIV/0!".into()),
        "el error se propaga"
    );
    assert_eq!(ev("NoExiste!A1"), Valor::Error("#REF!".into()));
    assert_eq!(ev("FUNCIONINEXISTENTE(1)"), Valor::Error("#NAME?".into()));
    assert_eq!(ev("(-8)^0.5"), Valor::Error("#NUM!".into()));
}

#[test]
fn funciones_de_agregado_y_condicionales() {
    assert_eq!(ev("SUM(A1:A3)"), n(60.0));
    assert_eq!(ev("SUM(A1:A4)"), n(60.0), "el texto de un rango no suma");
    assert_eq!(ev("SUM(A1:A3,B1:B2,5)"), n(68.0));
    assert_eq!(
        ev("SUM(\"x\")"),
        Valor::Error("#VALUE!".into()),
        "un texto directo sí falla"
    );
    assert_eq!(ev("SUM(A1:A6)"), Valor::Error("#DIV/0!".into()));
    assert_eq!(ev("AVERAGE(A1:A3)"), n(20.0));
    assert_eq!(ev("AVERAGE(Z1:Z3)"), Valor::Error("#DIV/0!".into()));
    assert_eq!((ev("MIN(A1:A3,5)"), ev("MAX(A1:A3,5)")), (n(5.0), n(30.0)));
    assert_eq!(
        (ev("COUNT(A1:A4)"), ev("COUNTA(A1:A4)"), ev("COUNTA(A1:B4)")),
        (n(3.0), n(4.0), n(8.0))
    );
    assert_eq!(
        ev("IF(A1>5,\"alto\",\"bajo\")"),
        Valor::Texto("alto".into())
    );
    assert_eq!(ev("IF(A1>50,1)"), Valor::Bool(false));
    assert_eq!(ev("IF(1,IF(0,1,2),3)"), n(2.0));
    assert_eq!(ev("IFERROR(1/0,\"n/a\")"), Valor::Texto("n/a".into()));
    assert_eq!(ev("IFERROR(5,0)"), n(5.0));
    assert_eq!(
        (ev("AND(1,A1>5)"), ev("OR(0,A1>50)"), ev("NOT(0)")),
        (Valor::Bool(true), Valor::Bool(false), Valor::Bool(true))
    );
    assert_eq!(ev("SUMIF(A1:A3,\">15\")"), n(50.0));
    assert_eq!(
        ev("SUMIF(B1:B4,\">=2\",A1:A4)"),
        n(50.0),
        "filas 2 a 4 de A: 20 + 30 + «x» (el texto no suma)"
    );
    assert_eq!(ev("COUNTIF(A7:A9,\"manzana*\")"), n(2.0));
    assert_eq!(ev("COUNTIF(A1:A3,20)"), n(1.0));
    assert_eq!(ev("COUNTIF(A1:A3,\"<>20\")"), n(2.0));
}

#[test]
fn busqueda_texto_y_redondeo() {
    assert_eq!(
        ev("VLOOKUP(200,D1:E3,2,FALSE)"),
        Valor::Texto("doscientos".into())
    );
    assert_eq!(
        ev("VLOOKUP(250,D1:E3,2)"),
        Valor::Texto("doscientos".into()),
        "aproximada: la última fila que no supera"
    );
    assert_eq!(ev("VLOOKUP(50,D1:E3,2)"), Valor::Error("#N/A".into()));
    assert_eq!(
        ev("VLOOKUP(250,D1:E3,2,FALSE)"),
        Valor::Error("#N/A".into())
    );
    assert_eq!(
        ev("VLOOKUP(100,D1:E3,3,FALSE)"),
        Valor::Error("#REF!".into())
    );
    assert_eq!(ev("VLOOKUP(300,D1:E3,1,0)"), n(300.0));
    assert_eq!(ev("ROUND(2.567,2)"), n(2.57));
    assert_eq!(ev("ROUND(1234,-2)"), n(1200.0));
    assert_eq!(
        (
            ev("LEN(\"hola\")"),
            ev("UPPER(\"hola\")"),
            ev("TRIM(\"  a   b \")")
        ),
        (
            n(4.0),
            Valor::Texto("HOLA".into()),
            Valor::Texto("a b".into())
        )
    );
    assert_eq!(
        (
            ev("LEFT(\"abcdef\",2)"),
            ev("RIGHT(\"abcdef\",3)"),
            ev("LEFT(\"ab\")")
        ),
        (
            Valor::Texto("ab".into()),
            Valor::Texto("def".into()),
            Valor::Texto("a".into())
        )
    );
    assert_eq!(
        ev("CONCATENATE(\"a\",A1,\"-\")"),
        Valor::Texto("a10-".into())
    );
    assert_eq!(ev("ABS(-3)+SQRT(16)"), n(7.0));
}

#[test]
fn nombres_en_espanol_y_forma_estandar_del_archivo() {
    // se aceptan nombres en español, con «;» como separador; se guarda en inglés y con «,»
    assert_eq!(analizar("=SUMA(A1:A3;1)").unwrap().texto(), "SUM(A1:A3,1)");
    assert_eq!(
        analizar("SI(A1>5;\"si\";\"no\")").unwrap().texto(),
        "IF(A1>5,\"si\",\"no\")"
    );
    assert_eq!(
        analizar("BUSCARV(A1;D1:E3;2;FALSO)").unwrap().texto(),
        "VLOOKUP(A1,D1:E3,2,FALSE)"
    );
    assert_eq!(ev("SUMA(A1:A3)"), n(60.0));
    assert_eq!(ev("PROMEDIO(A1:A3)"), n(20.0));
    assert_eq!(ev("SI.ERROR(1/0;7)"), n(7.0));
    // la impresión conserva el sentido: paréntesis solo donde hacen falta, referencias absolutas y hojas
    for f in [
        "1+2*3",
        "(1+2)*3",
        "-(1+2)",
        "2^3^2",
        "2^(3^2)",
        "10-(3-2)",
        "1-2-3",
        "(A1+B1)%",
        "$A$1+B$2+$C3",
        "'Mi hoja'!A1+Hoja1!A2",
        "\"a\"&(1+2)",
        "A1<>B1",
        "SUM(A1:B2,\"x\"\"y\")",
        "IF(A1>1,,2)",
    ] {
        let e = analizar(f).unwrap();
        let otra = analizar(&e.texto()).unwrap();
        assert_eq!(otra, e, "{f} → {}", e.texto());
    }
    assert_eq!(
        analizar("(1+2)").unwrap().texto(),
        "1+2",
        "los paréntesis de más se van"
    );
    assert_eq!(analizar("1E3+0.5").unwrap().texto(), "1000+0.5");
}

#[test]
fn errores_de_sintaxis_con_mensajes() {
    for (f, parte) in [
        ("1+", "incompleta"),
        ("(1+2", "paréntesis"),
        ("1 2", "Sobra"),
        ("\"abc", "comillas"),
        ("SUM(1;", "incompleta"),
        ("A1:", "otra celda"),
        ("@", "Carácter"),
        ("", "vacía"),
        ("ABC", "#NAME?"),
        ("A0", "#NAME?"),
    ] {
        let e = analizar(f).unwrap_err();
        assert!(e.contains(parte), "{f:?} → {e}");
    }
}

#[test]
fn dependencias_y_numeros() {
    let mut d = Vec::new();
    analizar("SUM(A1:B2)+C3*'Mi hoja'!D4")
        .unwrap()
        .dependencias(&mut d);
    assert_eq!(
        d,
        [
            (None, 0, 0, 1, 1),
            (None, 2, 2, 2, 2),
            (Some("Mi hoja".into()), 3, 3, 3, 3)
        ]
    );
    assert_eq!(
        (
            num_a_texto(0.1 + 0.2),
            num_a_texto(1.0 / 3.0),
            num_a_texto(100.0),
            num_a_texto(-2.5),
            num_a_texto(1e20),
            num_a_texto(1234.5678)
        ),
        (
            "0.3".into(),
            "0.333333333333333".into(),
            "100".into(),
            "-2.5".into(),
            "1e20".into(),
            "1234.5678".into()
        )
    );
    assert_eq!(letras_de(0), "A");
    assert_eq!(letras_de(25), "Z");
    assert_eq!(letras_de(26), "AA");
    assert_eq!(letras_de(701), "ZZ");
    assert_eq!(letras_de(702), "AAA");
}

#[test]
fn index_match_subtotal_y_criterios_multiples() {
    assert_eq!(ev("INDEX(D1:E3,2,2)"), Valor::Texto("doscientos".into()));
    assert_eq!(
        ev("INDEX(A1:A3,2)"),
        n(20.0),
        "un vector con un solo índice"
    );
    assert_eq!(ev("INDEX(D1:F1,1,3)"), Valor::Vacio);
    assert_eq!(
        (
            ev("INDEX(A1:A3,4)"),
            ev("INDEX(A1:A3,0)"),
            ev("INDEX(D1:E3,1,3)")
        ),
        (
            Valor::Error("#REF!".into()),
            Valor::Error("#VALUE!".into()),
            Valor::Error("#REF!".into())
        )
    );
    assert_eq!(ev("MATCH(200,D1:D3,0)"), n(2.0));
    assert_eq!(ev("MATCH(250,D1:D3,1)"), n(2.0), "la última que no supera");
    assert_eq!(ev("MATCH(250,D1:D3)"), n(2.0), "el tipo por omisión es 1");
    assert_eq!(ev("MATCH(999,D1:D3,0)"), Valor::Error("#N/A".into()));
    assert_eq!(
        ev("MATCH(\"MANZANA*\",A7:A9,0)"),
        n(1.0),
        "comodín y sin distinguir mayúsculas"
    );
    assert_eq!(ev("MATCH(\"pera\",A7:A9,0)"), n(3.0));
    assert_eq!(
        ev("INDEX(E1:E3,MATCH(300,D1:D3,0))"),
        Valor::Texto("trescientos".into())
    );
    assert_eq!(
        ev("IFERROR(INDEX(E1:E3,MATCH(5,D1:D3,0)),\"-\")"),
        Valor::Texto("-".into())
    );
    assert_eq!(ev("SUBTOTAL(9,A1:A3)"), n(60.0));
    assert_eq!(
        (
            ev("SUBTOTAL(1,A1:A3)"),
            ev("SUBTOTAL(2,A1:A4)"),
            ev("SUBTOTAL(3,A1:A4)"),
            ev("SUBTOTAL(4,A1:A3)"),
            ev("SUBTOTAL(5,A1:A3)"),
            ev("SUBTOTAL(109,A1:A3)")
        ),
        (n(20.0), n(3.0), n(4.0), n(30.0), n(10.0), n(60.0))
    );
    assert_eq!(ev("SUBTOTAL(7,A1:A3)"), n(10.0));
    assert_eq!(ev("SUBTOTAL(99,A1:A3)"), Valor::Error("#VALUE!".into()));
    assert_eq!(ev("COUNTIFS(A1:A3,\">5\",B1:B3,\"<3\")"), n(2.0));
    assert_eq!(ev("SUMIFS(A1:A3,B1:B3,\">=2\",A1:A3,\"<30\")"), n(20.0));
    assert_eq!(ev("AVERAGEIFS(A1:A3,B1:B3,\">1\")"), n(25.0));
    assert_eq!(ev("AVERAGEIF(B1:B3,\">1\",A1:A3)"), n(25.0));
    assert_eq!(ev("COUNTIFS(A1:A3,\">100\")"), n(0.0));
    assert_eq!(
        ev("COUNTIFS(A1:A3,\">5\",B1:B2,\"<3\")"),
        Valor::Error("#VALUE!".into()),
        "rangos de distinto tamaño"
    );
}

#[test]
fn fechas_y_funciones_de_uso_comun() {
    // números de serie conocidos de Excel
    assert_eq!(
        (
            ev("DATE(1970,1,1)"),
            ev("DATE(2000,1,1)"),
            ev("DATE(2024,1,1)"),
            ev("DATE(2026,11,19)")
        ),
        (n(25569.0), n(36526.0), n(45292.0), n(46345.0))
    );
    assert_eq!(
        (ev("YEAR(46345)"), ev("MONTH(46345)"), ev("DAY(46345)")),
        (n(2026.0), n(11.0), n(19.0))
    );
    assert_eq!(
        ev("DATE(2026,14,1)"),
        ev("DATE(2027,2,1)"),
        "el mes se normaliza"
    );
    assert_eq!(
        ev("DATE(2026,3,0)"),
        ev("DATE(2026,2,28)"),
        "día 0 = último del mes anterior"
    );
    assert_eq!(
        (
            ev("EOMONTH(DATE(2024,1,31),1)"),
            ev("EOMONTH(DATE(2026,11,19),0)"),
            ev("EOMONTH(DATE(2026,12,5),-12)")
        ),
        (
            ev("DATE(2024,2,29)"),
            ev("DATE(2026,11,30)"),
            ev("DATE(2025,12,31)")
        )
    );
    assert_eq!(
        (
            ev("EDATE(DATE(2024,1,31),1)"),
            ev("EDATE(DATE(2026,1,15),3)")
        ),
        (ev("DATE(2024,2,29)"), ev("DATE(2026,4,15)")),
        "EDATE recorta al último día del mes"
    );
    assert_eq!(ev("DAYS(DATE(2026,12,25),DATE(2026,11,19))"), n(36.0));
    assert_eq!(ev("YEAR(TODAY())"), ev("YEAR(NOW())"));
    assert!(matches!(ev("TODAY()"), Valor::Num(x) if x > 46000.0 && x.fract() == 0.0));
    assert_eq!(
        (
            ev("INT(-2.5)"),
            ev("INT(2.9)"),
            ev("MOD(7,3)"),
            ev("MOD(-7,3)"),
            ev("MOD(7,-3)")
        ),
        (n(-3.0), n(2.0), n(1.0), n(2.0), n(-2.0))
    );
    assert_eq!(
        (
            ev("ROUNDUP(2.311,2)"),
            ev("ROUNDDOWN(2.399,2)"),
            ev("ROUNDUP(-2.311,2)"),
            ev("ROUNDUP(2.3,1)"),
            ev("ROUNDDOWN(1234,-2)")
        ),
        (n(2.32), n(2.39), n(-2.32), n(2.3), n(1200.0))
    );
    assert_eq!(
        (
            ev("PRODUCT(A1:A2,2)"),
            ev("COUNTBLANK(A1:C3)"),
            ev("ISBLANK(Z1)"),
            ev("ISNUMBER(A1)"),
            ev("ISTEXT(A4)"),
            ev("ISERROR(1/0)")
        ),
        (
            n(400.0),
            n(3.0),
            Valor::Bool(true),
            Valor::Bool(true),
            Valor::Bool(true),
            Valor::Bool(true)
        )
    );
    assert_eq!(
        (
            ev("VALUE(\"3,5\")"),
            ev("CHOOSE(2,\"a\",\"b\",\"c\")"),
            ev("CHOOSE(5,1,2)")
        ),
        (
            n(3.5),
            Valor::Texto("b".into()),
            Valor::Error("#VALUE!".into())
        )
    );
    // nombres con prefijo de Excel y en español
    assert_eq!(ev("_xlfn.DAYS(DATE(2026,12,25),DATE(2026,11,19))"), n(36.0));
    assert_eq!(
        analizar("DAYS(A1,B1)").unwrap().texto(),
        "_xlfn.DAYS(A1,B1)",
        "al guardar, las funciones nuevas llevan su prefijo"
    );
    assert_eq!(ev("INDICE(D1:E3;2;2)"), Valor::Texto("doscientos".into()));
    assert_eq!(
        analizar("=SUMAR.SI.CONJUNTO(A1:A3;B1:B3;\">1\")")
            .unwrap()
            .texto(),
        "SUMIFS(A1:A3,B1:B3,\">1\")"
    );
    assert_eq!(
        analizar("=FIN.MES(HOY();0)").unwrap().texto(),
        "EOMONTH(TODAY(),0)"
    );
}

#[test]
fn desplazar_mueve_lo_relativo_y_deja_lo_absoluto() {
    let e = analizar("A1+$B$2+C$3+$D4+SUM(A1:B2)+Hoja2!A1").unwrap();
    assert_eq!(
        e.desplazar(2, 1).texto(),
        "B3+$B$2+D$3+$D6+SUM(B3:C4)+Hoja2!B3"
    );
    assert_eq!(e.desplazar(0, 0), e);
    assert_eq!(
        analizar("A1*2").unwrap().desplazar(-1, 0).texto(),
        "#REF!*2",
        "sale de la hoja"
    );
    assert_eq!(analizar("XFD1").unwrap().desplazar(0, 1).texto(), "#REF!");
    assert_eq!(
        analizar("\"A1\"&B1").unwrap().desplazar(5, 0).texto(),
        "\"A1\"&B6",
        "el texto no se toca"
    );
}

#[test]
fn la_formula_se_muestra_en_espanol_y_se_entiende_de_vuelta() {
    for (en, es) in NOMBRES_ES {
        assert_eq!(canonica(es), *en, "{es}");
    }
    let e = analizar("=SI(A1>2;SUMA(B1:B3;1);FALSO)").unwrap();
    assert_eq!(e.texto(), "IF(A1>2,SUM(B1:B3,1),FALSE)");
    assert_eq!(e.texto_es(), "SI(A1>2;SUMA(B1:B3;1);FALSO)");
    assert_eq!(analizar(&e.texto_es()).unwrap().texto(), e.texto());
    assert_eq!(
        analizar("=DAYS(A1,B1)+MAX(1,2)").unwrap().texto_es(),
        "DIAS(A1;B1)+MAX(1;2)"
    );
}
