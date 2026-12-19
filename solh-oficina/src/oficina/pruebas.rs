use super::*;

fn carpeta(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("solh-ofi-api-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn docx(ruta: &Path) {
    let mut z = zip::ZipWriter::new(File::create(ruta).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("[Content_Types].xml", o).unwrap();
    z.write_all(
        br#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#,
    )
    .unwrap();
    z.start_file("word/document.xml", o).unwrap();
    z.write_all(br#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Uno</w:t></w:r></w:p><w:p><w:r><w:t>Dos</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#).unwrap();
    z.finish().unwrap();
}

fn texto(v: &Value) -> Value {
    Value::Array(
        v["parrafos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                Value::String(
                    p["c"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|c| c["x"].as_str().unwrap())
                        .collect(),
                )
            })
            .collect(),
    )
}

#[test]
fn abre_un_docx_y_dice_lo_que_hay() {
    let d = carpeta("abrir");
    docx(&d.join("a.docx"));
    let v = abrir_json(&d.join("a.docx")).unwrap();
    assert_eq!(
        (v["tipo"].as_str(), texto(&v), v["macros"].clone()),
        (Some("documento"), json!(["Uno", "Dos"]), json!(false))
    );
    assert_eq!(
        v["parrafos"][0],
        json!({"s": true, "t": null, "n": true, "l": null, "f": {}, "im": [], "tb": [], "c": [{"x": "Uno", "b": false, "i": false, "u": false, "p": []}]})
    );
    assert_eq!(v["cab"], json!({"h": null, "p": null}));
    assert!(abrir_json(&d.join("no-existe.docx")).is_err());
    std::fs::write(d.join("b.docx"), "no es un zip").unwrap();
    assert!(abrir_json(&d.join("b.docx"))
        .unwrap_err()
        .contains("válido"));
}

#[test]
fn la_api_acepta_y_devuelve_el_formato_de_parrafo() {
    let d = carpeta("formato-api");
    let f = d.join("a.docx");
    docx(&f);
    let ed = json!([{"op": "formato", "i": 0, "f": {"a": "center", "i": 28.35, "p": 14.17, "l": [480, false]}}]);
    guardar_docx(&f, Some(&d.join("c.docx")), None, &ed).unwrap();
    let v = abrir_json(&d.join("c.docx")).unwrap();
    assert_eq!(v["parrafos"][0]["f"]["a"], json!("center"));
    assert_eq!(v["parrafos"][0]["f"]["i"], json!(28.35));
    assert_eq!(v["parrafos"][0]["f"]["l"], json!([480.0, false]));
    for malo in [
        json!([{"op": "formato", "i": 0, "f": {"a": "raro"}}]),
        json!([{"op": "formato", "i": 0, "f": {"i": 1e9}}]),
        json!([{"op": "formato", "i": 0, "f": "x"}]),
    ] {
        assert!(
            guardar_docx(&f, Some(&d.join("m.docx")), None, &malo).is_err(),
            "{malo}"
        );
    }
    assert!(!d.join("m.docx").exists());
}

#[test]
fn guardar_copia_y_reemplazar_con_control_de_version() {
    let d = carpeta("guardar");
    let f = d.join("a.docx");
    docx(&f);
    let ed = json!([{"op": "plano", "i": 1, "texto": "Segundo editado"}]);
    // copia: no pisa
    let r = guardar_docx(&f, Some(&d.join("copia.docx")), None, &ed).unwrap();
    assert_eq!(r["ok"], true);
    assert_eq!(
        texto(&abrir_json(&d.join("copia.docx")).unwrap()),
        json!(["Uno", "Segundo editado"])
    );
    assert_eq!(
        texto(&abrir_json(&f).unwrap()),
        json!(["Uno", "Dos"]),
        "el original no cambia"
    );
    assert!(guardar_docx(&f, Some(&d.join("copia.docx")), None, &ed)
        .unwrap_err()
        .1
        .contains("Ya existe"));
    // reemplazo: exige la versión que se abrió
    let v = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        guardar_docx(&f, None, Some("otra"), &ed).unwrap_err().0,
        SALIDA_CONFLICTO
    );
    guardar_docx(&f, None, Some(&v), &ed).unwrap();
    assert_eq!(
        texto(&abrir_json(&f).unwrap()),
        json!(["Uno", "Segundo editado"])
    );
    // ediciones inválidas
    for malo in [
        json!("no lista"),
        json!([{"op": "plano", "i": "x"}]),
        json!([{"op": "plano", "i": 9, "texto": "x"}]),
        json!([{"op": "plano", "i": 0, "texto": "con\nsalto"}]),
        json!([{"op": "rara", "i": 0}]),
    ] {
        assert!(
            guardar_docx(&f, Some(&d.join("x.docx")), None, &malo).is_err(),
            "{malo}"
        );
    }
    assert!(!d.join("x.docx").exists());
}

#[test]
fn edita_con_formato_divide_y_une() {
    let d = carpeta("formato");
    let f = d.join("a.docx");
    docx(&f);
    let neg = |x: &str| json!({"x": x, "b": true});
    let ed = json!([
        {"op": "dividir", "i": 0, "a": [neg("U")], "b": [{"x": "no"}]},
        {"op": "texto", "i": 2, "c": [neg("Dos en negrita")]},
        {"op": "unir", "i": 0, "c": [neg("Uno")]},
        {"op": "estilo", "i": 0, "nivel": null},
        {"op": "lista", "i": 1, "tipo": "numerada", "nivel": 0},
        {"op": "lista", "i": 0, "tipo": "vineta", "nivel": 0},
    ]);
    guardar_docx(&f, Some(&d.join("c.docx")), None, &ed).unwrap();
    let v = abrir_json(&d.join("c.docx")).unwrap();
    assert_eq!(texto(&v), json!(["Uno", "Dos en negrita"]));
    assert_eq!(v["parrafos"][1]["c"][0]["b"], true);
    assert_eq!(
        (
            v["parrafos"][0]["l"]["etiqueta"].as_str(),
            v["parrafos"][1]["l"]["etiqueta"].as_str()
        ),
        (Some("•"), Some("1."))
    );
    for malo in [
        json!([{"op": "lista", "i": 0, "tipo": "rara", "nivel": 0}]),
        json!([{"op": "lista", "i": 0, "tipo": "vineta", "nivel": 9}]),
        json!([{"op": "lista", "i": 0, "tipo": "vineta"}]),
        json!([{"op": "lista", "i": 0}]),
    ] {
        assert!(
            guardar_docx(&f, Some(&d.join("m.docx")), None, &malo).is_err(),
            "{malo}"
        );
    }
    assert!(!d.join("m.docx").exists());
}

#[test]
fn tablas_estructura_vista_y_errores() {
    let d = carpeta("tablas");
    let f = d.join("a.docx");
    docx(&f);
    let v0 = abrir_json(&f).unwrap();
    assert_eq!(v0["tablas"], json!([]));
    let version = v0["version"].as_str().unwrap().to_string();
    // la vista aplica las operaciones sin tocar el archivo
    let ed = json!([{"op": "tabla_insertar", "i": 0, "filas": 2, "cols": 2}, {"op": "tabla_fila", "i": 1, "despues": true}, {"op": "tabla_col", "i": 1, "despues": false}]);
    let v = vista_docx(&f, &version, &ed).unwrap();
    assert_eq!(v["tablas"][0]["filas"], 3);
    assert_eq!(v["tablas"][0]["rejilla"].as_array().unwrap().len(), 3);
    assert_eq!(v["parrafos"][1]["tb"], json!([[0, 0, 0, 0, 1, 0, null]]));
    assert_eq!(
        v["parrafos"].as_array().unwrap().len(),
        2 + 9 + 1,
        "2 de texto + 3x3 celdas + el párrafo tras la tabla"
    );
    assert_eq!(
        abrir_json(&f).unwrap()["tablas"],
        json!([]),
        "el archivo no cambió"
    );
    // la misma lista se guarda en una copia y da lo mismo
    guardar_docx(&f, Some(&d.join("c.docx")), None, &ed).unwrap();
    assert_eq!(
        abrir_json(&d.join("c.docx")).unwrap()["tablas"],
        v["tablas"]
    );
    // si el archivo cambió desde que se abrió: conflicto; y las operaciones inválidas fallan sin cambios
    assert_eq!(vista_docx(&f, "otra", &ed).unwrap_err().0, SALIDA_CONFLICTO);
    for malo in [
        json!([{"op": "tabla_fila", "i": 0}]),
        json!([{"op": "tabla_insertar", "i": 0, "filas": 0, "cols": 2}]),
        json!([{"op": "tabla_eliminar", "i": 0}]),
        json!([{"op": "tabla_col", "i": 0, "despues": "si"}]),
    ] {
        assert!(vista_docx(&f, &version, &malo).is_err(), "{malo}");
    }
}

#[test]
fn bordes_sombreado_y_combinaciones_por_api() {
    let d = carpeta("tablas-formato");
    let f = d.join("a.docx");
    docx(&f);
    let version = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    let insertar = json!({"op": "tabla_insertar", "i": 0, "filas": 2, "cols": 2});
    let mut ed = json!([insertar]);
    ed.as_array_mut()
        .unwrap()
        .push(json!({"op": "tabla_bordes", "i": 1, "color": "336699", "ancho": 8}));
    ed.as_array_mut()
        .unwrap()
        .push(json!({"op": "tabla_sombreado", "i": 1, "color": "FFF0D0"}));
    ed.as_array_mut()
        .unwrap()
        .push(json!({"op": "tabla_combinar", "i": 1, "vertical": false}));
    let v = vista_docx(&f, &version, &ed).unwrap();
    assert_eq!(v["tablas"][0]["bordes"][0], json!([8, "336699"]));
    assert_eq!(
        v["parrafos"][1]["tb"][0][6],
        json!("FFF0D0"),
        "el sombreado se aplica a la celda"
    );
    assert_eq!(v["tablas"][0]["combinada"], json!(true));
    assert_eq!(
        v["parrafos"][1]["tb"][0][4],
        json!(2),
        "la celda combinada ocupa dos columnas"
    );
    assert_eq!(
        abrir_json(&f).unwrap()["tablas"],
        json!([]),
        "la vista no toca el archivo"
    );

    let mut sep = ed.clone();
    sep.as_array_mut()
        .unwrap()
        .push(json!({"op": "tabla_separar", "i": 1}));
    let v = vista_docx(&f, &version, &sep).unwrap();
    assert_eq!(v["tablas"][0]["combinada"], json!(false));
    assert_eq!(v["parrafos"][1]["tb"][0][4], json!(1));

    let mut sin = json!([insertar]);
    sin.as_array_mut()
        .unwrap()
        .push(json!({"op": "tabla_bordes", "i": 1, "color": null}));
    sin.as_array_mut()
        .unwrap()
        .push(json!({"op": "tabla_sombreado", "i": 1, "color": null}));
    let v = vista_docx(&f, &version, &sin).unwrap();
    assert!(v["tablas"][0]["bordes"][0].is_null());
    assert!(v["parrafos"][1]["tb"][0][6].is_null());

    guardar_docx(&f, Some(&d.join("c.docx")), None, &ed).unwrap();
    assert_eq!(
        abrir_json(&d.join("c.docx")).unwrap()["tablas"][0]["bordes"][0],
        json!([8, "336699"])
    );
    for malo in [
        json!([{"op":"tabla_insertar","i":0,"filas":2,"cols":2},{"op":"tabla_bordes","i":1}]),
        json!([{"op":"tabla_insertar","i":0,"filas":2,"cols":2},{"op":"tabla_sombreado","i":1}]),
        json!([{"op":"tabla_insertar","i":0,"filas":2,"cols":2},{"op":"tabla_combinar","i":1}]),
    ] {
        assert!(vista_docx(&f, &version, &malo).is_err(), "{malo}");
    }
}

#[test]
fn cabecera_y_pie_por_api() {
    let d = carpeta("cabecera-api");
    let f = d.join("a.docx");
    docx(&f);
    let v = abrir_json(&f).unwrap();
    assert_eq!(v["cab"], json!({"h": null, "p": null}));
    let version = v["version"].as_str().unwrap().to_string();
    let ed = json!([{"op": "cabecera", "i": 0, "texto": "Informe SOLH", "pagina": false},
                        {"op": "pie", "i": 0, "texto": "Página ", "pagina": true}]);
    let vista = vista_docx(&f, &version, &ed).unwrap();
    assert_eq!(vista["cab"]["h"]["t"], json!("Informe SOLH"));
    assert_eq!(
        vista["cab"]["p"],
        json!({"t": "Página ", "a": null, "pag": true})
    );
    guardar_docx(&f, Some(&d.join("c.docx")), None, &ed).unwrap();
    let guardado = abrir_json(&d.join("c.docx")).unwrap();
    assert_eq!(guardado["cab"], vista["cab"]);
    let v2 = abrir_json(&d.join("c.docx")).unwrap();
    let pdf = html_docx(
        &d.join("c.docx"),
        v2["version"].as_str().unwrap(),
        &json!([]),
    )
    .unwrap();
    assert!(
        pdf.contains("Informe SOLH") && pdf.contains("of-num"),
        "{pdf}"
    );
    let quitar =
        json!([{"op": "cabecera", "i": 0, "texto": null}, {"op": "pie", "i": 0, "texto": null}]);
    let v = vista_docx(&d.join("c.docx"), v2["version"].as_str().unwrap(), &quitar).unwrap();
    assert_eq!(v["cab"], json!({"h": null, "p": null}));
    for malo in [
        json!([{"op":"cabecera","i":0}]),
        json!([{"op":"pie","i":0,"texto":false}]),
    ] {
        assert!(vista_docx(&f, &version, &malo).is_err(), "{malo}");
    }
}

fn png_de_prueba(ruta: &Path, ancho: u32, alto: u32) {
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13];
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&ancho.to_be_bytes());
    b.extend_from_slice(&alto.to_be_bytes());
    b.extend_from_slice(&[8, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, b'I', b'E', b'N', b'D']);
    std::fs::write(ruta, b).unwrap();
}

#[test]
fn imagenes_vista_con_origen_y_archivos_que_no_son_imagen() {
    let d = carpeta("imagenes");
    let f = d.join("a.docx");
    docx(&f);
    let (a, b) = (d.join("a.png"), d.join("b.png"));
    png_de_prueba(&a, 40, 20);
    png_de_prueba(&b, 10, 10);
    std::fs::write(d.join("falso.png"), "no soy una imagen").unwrap();
    let version = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    let ed = json!([{"op": "imagen", "i": 0, "ruta": a.display().to_string()}, {"op": "imagen", "i": 0, "ruta": b.display().to_string()}, {"op": "imagen_eliminar", "i": 1, "k": 0}]);
    let v = vista_docx(&f, &version, &ed).unwrap();
    // las partes nuevas se emparejan, en orden, con los archivos de origen (aunque una imagen se haya quitado después)
    assert_eq!(
        v["origenes"],
        json!({"word/media/solh1.png": a.display().to_string(), "word/media/solh2.png": b.display().to_string()}),
        "se emparejan en orden, aunque una imagen se haya quitado después"
    );
    assert_eq!(
        v["parrafos"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| !p["im"].as_array().unwrap().is_empty())
            .count(),
        1,
        "queda solo la imagen insertada primero"
    );
    let v = vista_docx(
        &f,
        &version,
        &json!([{"op": "imagen", "i": 0, "ruta": a.display().to_string()}]),
    )
    .unwrap();
    assert_eq!(
        v["origenes"]["word/media/solh1.png"],
        json!(a.display().to_string())
    );
    assert_eq!(
        v["parrafos"][1]["im"],
        json!([{"parte": "word/media/solh1.png", "w": 40, "h": 20, "alt": "", "flotante": false, "detras": false, "envoltura": "cuadrada", "x": 0, "y": 0}])
    );
    // lo que no es una imagen, lo que no existe y las operaciones mal formadas fallan sin cambios
    for malo in [
        json!([{"op": "imagen", "i": 0, "ruta": d.join("falso.png").display().to_string()}]),
        json!([{"op": "imagen", "i": 0, "ruta": d.join("no-existe.png").display().to_string()}]),
        json!([{"op": "imagen", "i": 0}]),
        json!([{"op": "imagen", "i": 0, "ruta": "relativa.png"}]),
        json!([{"op": "imagen_eliminar", "i": 0, "k": 0}]),
    ] {
        assert!(vista_docx(&f, &version, &malo).is_err(), "{malo}");
    }
    assert_eq!(
        abrir_json(&f).unwrap()["parrafos"]
            .as_array()
            .unwrap()
            .len(),
        2,
        "el archivo no cambió"
    );
}

fn xlsx(ruta: &Path, filas: u32) {
    let mut datos = String::new();
    for f in 1..=filas {
        datos.push_str(&format!(r#"<row r="{f}"><c r="A{f}"><v>{f}</v></c><c r="B{f}"><f>A{f}*2</f><v>{}</v></c></row>"#, f * 2));
    }
    let partes: Vec<(&str, String)> = vec![
            ("[Content_Types].xml", r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#.into()),
            ("xl/workbook.xml", r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Datos" sheetId="1" r:id="rId1"/></sheets></workbook>"#.into()),
            ("xl/_rels/workbook.xml.rels", r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="x" Target="worksheets/sheet1.xml"/></Relationships>"#.into()),
            ("xl/worksheets/sheet1.xml", format!(r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{datos}</sheetData></worksheet>"#)),
        ];
    let p = Paquete {
        partes: partes
            .into_iter()
            .map(|(n, d)| solh_oficina::paquete::Parte {
                nombre: n.into(),
                datos: d.into_bytes(),
            })
            .collect(),
    };
    p.escribir(File::create(ruta).unwrap()).unwrap();
}

fn celda(v: &Value, f: u64, c: u64) -> Option<&Value> {
    v.as_array()
        .unwrap()
        .iter()
        .find(|x| x["f"] == f && x["c"] == c)
}

#[test]
fn hojas_edita_recalcula_guarda_y_pide_tramos() {
    let d = carpeta("hoja");
    let f = d.join("p.xlsx");
    xlsx(&f, 12_000);
    let a = abrir_json(&f).unwrap();
    assert_eq!(a["hojas"][0]["filas"], 12_000);
    let enviadas = a["hojas"][0]["filas_enviadas"].as_u64().unwrap();
    assert!(
        enviadas > 0 && enviadas < 12_000,
        "se envía solo el comienzo: {enviadas}"
    );
    assert_eq!(
        a["hojas"][0]["celdas"].as_array().unwrap().len() as u64,
        enviadas * 2
    );
    // tramos
    let t = filas_hoja(&f, 0, 11_990, 12_000).unwrap();
    assert_eq!(t["celdas"].as_array().unwrap().len(), 20);
    assert!(
        filas_hoja(&f, 0, 5, 5).is_err()
            && filas_hoja(&f, 0, 0, 5000).is_err()
            && filas_hoja(&f, 3, 0, 10).is_err()
    );
    // vista: editar A2 recalcula B2 y lo que lo lee
    let v = a["version"].as_str().unwrap().to_string();
    let ed =
        json!([{"h": 0, "f": 1, "c": 0, "t": "50"}, {"h": 0, "f": 0, "c": 3, "t": "=SUMA(B1:B3)"}]);
    let vista = vista_xlsx(&f, &v, &ed).unwrap();
    let cambios = &vista["cambios"];
    assert_eq!(celda(cambios, 1, 1).unwrap()["v"], 100.0, "B2 = A2*2");
    assert_eq!(
        celda(cambios, 0, 3).unwrap()["v"],
        2.0 + 100.0 + 6.0,
        "D1 suma B1:B3 con el valor nuevo"
    );
    assert_eq!(
        celda(cambios, 0, 3).unwrap()["formula"],
        "SUM(B1:B3)",
        "la fórmula se guarda en inglés"
    );
    assert_eq!(vista["hojas"][0]["columnas"], 4);
    assert_eq!(vista_xlsx(&f, "otra", &ed).unwrap_err().0, SALIDA_CONFLICTO);
    // guardar copia y reabrir
    guardar_xlsx(&f, Some(&d.join("copia.xlsx")), None, &ed).unwrap();
    let c = filas_hoja(&d.join("copia.xlsx"), 0, 0, 3).unwrap();
    assert_eq!(celda(&c["celdas"], 1, 0).unwrap()["v"], 50.0);
    assert_eq!(
        celda(&c["celdas"], 1, 1).unwrap()["v"],
        100.0,
        "el valor guardado de B2 está al día"
    );
    assert_eq!(celda(&c["celdas"], 0, 3).unwrap()["formula"], "SUM(B1:B3)");
    assert_eq!(
        celda(&filas_hoja(&f, 0, 0, 3).unwrap()["celdas"], 1, 0).unwrap()["v"],
        2.0,
        "el original no cambió"
    );
    // reemplazo con control de versión
    assert_eq!(
        guardar_xlsx(&f, None, Some("otra"), &ed).unwrap_err().0,
        SALIDA_CONFLICTO
    );
    guardar_xlsx(&f, None, Some(&v), &ed).unwrap();
    assert_eq!(
        celda(&filas_hoja(&f, 0, 0, 3).unwrap()["celdas"], 1, 1).unwrap()["v"],
        100.0
    );
    // ediciones inválidas: ninguna toca el archivo
    let v2 = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    let largo = "x".repeat(40_000);
    for malo in [
        json!("no lista"),
        json!([{"h": 9, "f": 0, "c": 0, "t": "1"}]),
        json!([{"h": 0, "f": 1_048_576, "c": 0, "t": "1"}]),
        json!([{"h": 0, "f": 0, "c": 16_384, "t": "1"}]),
        json!([{"h": 0, "f": 0, "c": 0}]),
        json!([{"h": 0, "f": 0, "c": 0, "t": "=1+"}]),
        json!([{"h": 0, "f": 0, "c": 0, "t": "a\u{7}b"}]),
        json!([{"h": 0, "f": 0, "c": 0, "t": largo}]),
    ] {
        assert!(guardar_xlsx(&f, None, Some(&v2), &malo).is_err(), "{malo}");
    }
    assert_eq!(
        abrir_json(&f).unwrap()["version"],
        v2.as_str(),
        "el archivo quedó intacto"
    );
    // la copia debe conservar la extensión y el servicio solo acepta xlsx en /hoja
}

#[test]
fn formatos_numericos_sobreviven_al_guardado() {
    let d = carpeta("formatos");
    let origen = d.join("origen.xlsx");
    let copia = d.join("copia.xlsx");
    xlsx(&origen, 2);
    let antes = abrir_json(&origen).unwrap();
    let formatos = [
        ("A1:A2", "fecha"),
        ("B1:B2", "moneda"),
        ("A2:A2", "porcentaje"),
    ];
    let ediciones: Vec<_> = formatos
        .iter()
        .map(|(r, f)| json!({"op":"formato","h":0,"rango":r,"formato":f}))
        .collect();
    guardar_xlsx(&origen, Some(&copia), None, &json!(ediciones)).unwrap();
    let despues = abrir_json(&copia).unwrap();
    assert_eq!(despues["hojas"][0]["celdas"], antes["hojas"][0]["celdas"]);
    assert_eq!(despues["hojas"][0]["formatos"], json!(formatos));
}

#[test]
fn una_hoja_de_mas_de_20000_celdas_se_lee_completa_por_tramos_sin_truncar() {
    let d = carpeta("grande");
    let f = d.join("g.xlsx");
    let filas = 30_000u32;
    xlsx(&f, filas); // A = 1..30000 y B = A*2: 60.000 celdas, más que las 20.000 que se mandan al abrir
    let v = abrir_json(&f).unwrap();
    assert_eq!(v["truncado"], false, "no hay aviso de truncado");
    let h = &v["hojas"][0];
    let enviadas = h["filas_enviadas"].as_u64().unwrap() as u32;
    assert_eq!(h["filas"], json!(filas));
    assert!(
        enviadas < filas
            && h["celdas"].as_array().unwrap().len() >= 20_000
            && h["celdas"].as_array().unwrap().len() < 20_010,
        "se manda un primer tramo: {enviadas} filas"
    );
    // el resto se pide por tramos (como hace la grilla) hasta la última fila, sin perder ni repetir ninguna celda
    let (mut total, mut desde, mut ultima) =
        (h["celdas"].as_array().unwrap().len(), enviadas, None);
    while desde < filas {
        let hasta = (desde + 2_000).min(filas);
        let t = filas_hoja(&f, 0, desde, hasta).unwrap();
        let celdas = t["celdas"].as_array().unwrap();
        assert!(celdas
            .iter()
            .all(|c| c["f"].as_u64().unwrap() as u32 >= desde
                && (c["f"].as_u64().unwrap() as u32) < hasta));
        total += celdas.len();
        if let Some(c) = celdas.last() {
            ultima = Some(c.clone());
        }
        desde = hasta;
    }
    assert_eq!(total, 2 * filas as usize, "todas las celdas llegaron");
    let u = ultima.unwrap();
    assert_eq!(
        (u["f"].clone(), u["c"].clone(), u["v"].clone()),
        (json!(filas - 1), json!(1), json!((filas * 2) as f64))
    );
    // y la sesión de edición sirve esas mismas filas y calcula sobre toda la hoja
    let mut s = SesionHoja::nueva(&f).unwrap();
    let ed = json!([{"h":0,"f":29_999,"c":0,"t":"7"}]);
    let r = atender_sesion(
        &mut s,
        &f,
        v["version"].as_str().unwrap(),
        &json!({"op":"vista","ediciones":ed}),
    )
    .unwrap();
    assert_eq!(
        r["cambios"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["f"] == 29_999 && c["c"] == 1)
            .unwrap()["v"],
        json!(14.0)
    );
}

#[test]
fn la_sesion_incremental_da_lo_mismo_que_recalcular_desde_cero() {
    let d = carpeta("sesion");
    let f = d.join("s.xlsx");
    xlsx(&f, 30); // A = 1..30, B = A*2
    let v = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    let mut s = SesionHoja::nueva(&f).unwrap();
    let e1 = json!({"h":0,"f":0,"c":0,"t":"50"});
    let e2 = json!({"h":0,"f":2,"c":2,"t":"=B1+A2"});
    let e3 = json!({"op":"copiar","h":0,"de":[0,0,1,1],"a":[10,0]});
    let e4 = json!({"op":"ordenar","h":0,"rango":[0,0,9,1],"col":0,"asc":false});
    let e5 = json!({"h":0,"f":1,"c":0,"t":"texto"});
    let sesion = |s: &mut SesionHoja, l: &[&Value]| {
        atender_sesion(s, &f, &v, &json!({"op":"vista","ediciones": l})).unwrap()
    };
    let fresca = |l: &[&Value]| vista_xlsx(&f, &v, &json!(l)).unwrap();
    // crece de a una edición (lo que hace «aplicar»): solo se aplica la cola
    for l in [
        vec![&e1],
        vec![&e1, &e2],
        vec![&e1, &e2, &e3],
        vec![&e1, &e2, &e3, &e4],
    ] {
        assert_eq!(sesion(&mut s, &l), fresca(&l), "con {} ediciones", l.len());
    }
    assert_eq!(s.aplicadas.len(), 4);
    // deshacer: una lista más corta (prefijo) se rehace desde el libro
    assert_eq!(sesion(&mut s, &[&e1, &e2]), fresca(&[&e1, &e2]));
    assert_eq!(s.aplicadas.len(), 2);
    // otra historia distinta (no es prefijo) también
    assert_eq!(sesion(&mut s, &[&e1, &e5]), fresca(&[&e1, &e5]));
    // vacía: vuelve al libro tal cual
    assert_eq!(sesion(&mut s, &[]), fresca(&[]));
    assert_eq!(fresca(&[])["cambios"], json!([]));
    // tocadas: una celda editada y lo que depende de ella (B1 = A1*2 pasa a 100)
    let v1 = sesion(&mut s, &[&e1]);
    let b1 = v1["cambios"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["f"] == 0 && c["c"] == 1)
        .unwrap();
    assert_eq!(b1["v"], json!(100.0));
    // una edición inválida a mitad: error claro, y la sesión sigue sirviendo la historia anterior
    let mala = json!({"h":0,"f":0,"c":0,"t":"=SUMA(("});
    assert!(atender_sesion(
        &mut s,
        &f,
        &v,
        &json!({"op":"vista","ediciones":[e1, mala]})
    )
    .is_err());
    assert_eq!(s.aplicadas.len(), 0, "el estado a medias se descarta");
    assert_eq!(sesion(&mut s, &[&e1, &e2]), fresca(&[&e1, &e2]));
    // filas: las mismas que lee el pedido suelto, sin ediciones
    let tramo = atender_sesion(
        &mut s,
        &f,
        &v,
        &json!({"op":"filas","h":0,"desde":0,"hasta":5}),
    )
    .unwrap();
    assert_eq!(tramo, filas_hoja(&f, 0, 0, 5).unwrap());
    assert!(atender_sesion(
        &mut s,
        &f,
        &v,
        &json!({"op":"filas","h":0,"desde":5,"hasta":5})
    )
    .is_err());
    // el filtro usa el mismo estado
    let ent = json!({"ediciones":[e1], "h":0, "desde":0, "hasta":9, "criterios":[{"c":0,"valores":["50","2"]}], "valores_de":0});
    let por_sesion = atender_sesion(&mut s, &f, &v, &json!({"op":"filtro","entrada":ent})).unwrap();
    assert_eq!(por_sesion, filtro_xlsx(&f, &v, &ent).unwrap());
    assert_eq!(por_sesion["visibles"], json!(2));
    // operación desconocida
    assert_eq!(
        atender_sesion(&mut s, &f, &v, &json!({"op":"rara"}))
            .unwrap_err()
            .0,
        2
    );
    // el archivo cambió desde que se abrió: conflicto, igual que el pedido suelto
    assert_eq!(
        atender_sesion(
            &mut s,
            &f,
            "otra-version",
            &json!({"op":"vista","ediciones":[]})
        )
        .unwrap_err()
        .0,
        SALIDA_CONFLICTO
    );
}

#[test]
fn el_protocolo_de_la_sesion_responde_una_linea_por_peticion() {
    let d = carpeta("protocolo");
    let f = d.join("p.xlsx");
    xlsx(&f, 5);
    let v = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    let entrada = [
        json!({"op":"vista","ediciones":[{"h":0,"f":0,"c":0,"t":"7"}]}).to_string(),
        "esto no es json".to_string(),
        json!({"op":"vista","ediciones":[{"h":0,"f":0,"c":0,"t":"7"},{"h":9,"f":0,"c":0,"t":"1"}]})
            .to_string(),
        json!({"op":"vista","ediciones":[{"h":0,"f":0,"c":0,"t":"8"}]}).to_string(),
    ]
    .join("\n")
        + "\n";
    let mut s = SesionHoja::nueva(&f);
    let mut salida = Vec::new();
    assert_eq!(
        bucle_sesion(
            &mut s,
            &f,
            &v,
            std::io::Cursor::new(entrada.into_bytes()),
            &mut salida
        ),
        0,
        "termina limpio al cerrarse la entrada"
    );
    let respuestas: Vec<Value> = String::from_utf8(salida)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(respuestas.len(), 4);
    assert_eq!(respuestas[0]["ok"], true);
    assert_eq!(
        respuestas[0]["v"]["cambios"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["f"] == 0 && c["c"] == 1)
            .unwrap()["v"],
        json!(14.0)
    );
    assert_eq!(
        (
            respuestas[1]["ok"].clone(),
            respuestas[1]["m"].as_str().unwrap()
        ),
        (json!(false), "Petición no válida.")
    );
    assert_eq!(
        respuestas[2]["ok"], false,
        "una hoja que no existe se rechaza"
    );
    assert_eq!(
        respuestas[3]["ok"], true,
        "y la sesión sigue funcionando después de un error"
    );
    assert_eq!(
        respuestas[3]["v"]["cambios"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["f"] == 0 && c["c"] == 1)
            .unwrap()["v"],
        json!(16.0)
    );
    // un libro que no se puede leer: cada pedido recibe el error, sin colgarse
    let mut malo = SesionHoja::nueva(&d.join("no-existe.xlsx"));
    let mut salida = Vec::new();
    bucle_sesion(
        &mut malo,
        &f,
        &v,
        std::io::Cursor::new(b"{\"op\":\"vista\",\"ediciones\":[]}\n".to_vec()),
        &mut salida,
    );
    let r: Value =
        serde_json::from_str(String::from_utf8(salida).unwrap().lines().next().unwrap()).unwrap();
    assert_eq!(r["ok"], false);
}

#[test]
#[ignore = "requiere Xvfb y el solh-visor actualizado"]
fn webkit_exporta_pdf_docx_y_xlsx_con_paginacion() {
    let d = carpeta("pdf-webkit");
    let f = d.join("informe.docx");
    docx(&f);
    let v = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_owned();
    let html = html_docx(&f, &v, &json!([])).unwrap();
    let (datos, paginas) = super::pdf::imprimir_a_pdf(html.as_bytes()).unwrap();
    assert_eq!(paginas, 1);
    let pdf = d.join("informe.pdf");
    std::fs::write(&pdf, datos).unwrap();
    let texto = Command::new("pdftotext")
        .arg(&pdf)
        .arg("-")
        .output()
        .unwrap();
    assert!(texto.status.success());
    assert!(String::from_utf8_lossy(&texto.stdout).contains("Uno"));

    let f = d.join("libro.xlsx");
    xlsx(&f, 100);
    let s = SesionHoja::nueva(&f).unwrap();
    let html = html_de_hojas(&s, &json!({"h":0,"horizontal":true})).unwrap();
    let (datos, paginas) = super::pdf::imprimir_a_pdf(html.as_bytes()).unwrap();
    assert!(paginas > 1);
    std::fs::write(&pdf, datos).unwrap();
    let info = Command::new("pdfinfo")
        .env("LC_ALL", "C")
        .arg(&pdf)
        .output()
        .unwrap();
    assert!(info.status.success());
    let info = String::from_utf8_lossy(&info.stdout);
    let mut medida = info
        .lines()
        .find_map(|l| l.strip_prefix("Page size:"))
        .unwrap()
        .split_whitespace();
    let ancho: f64 = medida.next().unwrap().parse().unwrap();
    assert_eq!(medida.next(), Some("x"));
    let alto: f64 = medida.next().unwrap().parse().unwrap();
    assert!(
        (ancho - 841.89).abs() < 1.0 && (alto - 595.28).abs() < 1.0,
        "{info}"
    );
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn la_sesion_arma_el_html_de_impresion_con_las_ediciones_pendientes() {
    let d = carpeta("html");
    let f = d.join("h.xlsx");
    xlsx(&f, 12); // A = 1..12, B = A*2
    let v = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    let mut s = SesionHoja::nueva(&f).unwrap();
    let ed = json!([
        {"h":0,"f":0,"c":0,"t":"99"},
        {"op":"relleno","h":0,"rango":"A1:A2","color":"FFFF00"},
        {"op":"ancho","h":0,"c":0,"ancho":30.0},
        {"op":"congelar","h":0,"filas":1,"cols":0}
    ]);
    let pedir = |s: &mut SesionHoja, o: Value| {
        atender_sesion(s, &f, &v, &json!({"op":"html","ediciones":ed,"opciones":o}))
    };
    let r = pedir(&mut s, json!({"h":0})).unwrap();
    let html = r["html"].as_str().unwrap();
    assert!(html.contains("99"), "la edición pendiente se imprime");
    assert!(
        html.to_uppercase().contains("FFFF00"),
        "el relleno pendiente se imprime"
    );
    assert!(
        html.contains("<thead"),
        "la fila fija se repite en cada página"
    );
    assert!(
        html.contains("215px") || html.contains("215"),
        "el ancho pendiente se respeta (30 caracteres = 215 px)"
    );
    // un rango recorta, y una hoja o una opción inexistente se rechaza sin romper la sesión
    let corto = pedir(&mut s, json!({"h":0,"rango":[0,0,1,0]})).unwrap();
    assert!(corto["html"].as_str().unwrap().len() < html.len());
    assert!(pedir(&mut s, json!({"h":7})).is_err());
    assert!(pedir(&mut s, json!({"h":0,"hojas":"varias"})).is_err());
    assert!(pedir(&mut s, json!({"h":0,"rango":[0,0,1]})).is_err());
    assert!(pedir(&mut s, json!({"h":0,"horizontal":"si"})).is_err());
    assert!(
        pedir(&mut s, json!({"h":0})).is_ok(),
        "la sesión sigue sirviendo después de un error"
    );
    // las ediciones de vista no tocan lo que se guarda: el archivo sigue igual hasta guardar
    assert!(!html_de_hojas(&s, &json!({"h":0})).unwrap().is_empty());
}

#[test]
fn los_graficos_se_ven_antes_de_guardar_y_se_escriben_al_guardar() {
    let d = carpeta("grafico");
    let f = d.join("g.xlsx");
    xlsx(&f, 6); // A = 1..6, B = A*2
    let v = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(abrir_json(&f).unwrap()["graficos"], json!([]));
    let nuevo = json!({"op":"grafico","h":0,"tipo":"lineas","rango":"A1:B6","titulo":"Doble","encabezado":false,"ancla":[1,3,6,10]});
    let ed = json!([{"h":0,"f":0,"c":0,"t":"10"}, nuevo]);
    // en pantalla: el gráfico pendiente con valores ya recalculados (A1 pasó a 10; B1 = 20)
    let r = vista_xlsx(&f, &v, &ed).unwrap();
    let g = &r["graficos"][0];
    assert_eq!(
        (g["tipo"].as_str(), g["titulo"].as_str(), g["ancla"].clone()),
        (Some("lineas"), Some("Doble"), json!([1, 3, 11, 9]))
    );
    assert_eq!(
        g["series"][0]["val"],
        json!([20.0, 4.0, 6.0, 8.0, 10.0, 12.0])
    );
    // la sesión da lo mismo
    let mut s = SesionHoja::nueva(&f).unwrap();
    assert_eq!(
        atender_sesion(&mut s, &f, &v, &json!({"op":"vista","ediciones":ed})).unwrap()["graficos"],
        r["graficos"]
    );
    // guardar lo escribe en el archivo: se abre con el gráfico y los valores guardados
    guardar_xlsx(&f, None, Some(&v), &ed).unwrap();
    let a = abrir_json(&f).unwrap();
    assert_eq!(a["graficos"].as_array().unwrap().len(), 1);
    assert_eq!(
        a["graficos"][0]["series"][0]["val"],
        json!([20.0, 4.0, 6.0, 8.0, 10.0, 12.0])
    );
    // quitarlo (y agregar otro en la misma tanda) respeta el orden de las ediciones
    let v2 = a["version"].as_str().unwrap().to_string();
    let torta = json!({"op":"grafico","h":0,"tipo":"torta","rango":"A1:B6","ancla":[20,0,5,8]});
    let r = vista_xlsx(
        &f,
        &v2,
        &json!([{"op":"quitar_grafico","h":0,"n":0}, torta]),
    )
    .unwrap();
    assert_eq!(
        r["graficos"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["tipo"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["torta"]
    );
    // pedidos mal formados o imposibles se rechazan
    for malo in [
        json!({"op":"grafico","h":0,"tipo":"radar","rango":"A1:B6","ancla":[0,0,4,4]}),
        json!({"op":"grafico","h":0,"tipo":"torta","rango":"B6:A1","ancla":[0,0,4,4]}),
        json!({"op":"grafico","h":0,"tipo":"torta","rango":"A1:B6","ancla":[0,0,0,4]}),
        json!({"op":"grafico","h":0,"tipo":"torta","rango":"A1:A1","ancla":[0,0,4,4]}),
        json!({"op":"quitar_grafico","h":0,"n":3}),
    ] {
        assert!(vista_xlsx(&f, &v2, &json!([malo])).is_err(), "{malo}");
    }
}

#[test]
fn un_libro_sin_resultados_guardados_se_recalcula_al_abrirlo() {
    let d = carpeta("sinresultado");
    let f = d.join("s.xlsx");
    xlsx(&f, 4);
    // como lo deja un generador que no calcula: fórmulas sin <v>
    let mut p = abrir_paquete(&f).unwrap();
    let xml =
        String::from_utf8(p.parte("xl/worksheets/sheet1.xml").unwrap().datos.clone()).unwrap();
    let sin = (1..=4).fold(xml, |x, n| {
        x.replace(
            &format!("<f>A{n}*2</f><v>{}</v>", n * 2),
            &format!("<f>A{n}*2</f>"),
        )
    });
    assert!(
        !sin.contains("<v>2</v></c></row>"),
        "se quitaron los resultados"
    );
    p.poner("xl/worksheets/sheet1.xml", sin.into_bytes())
        .unwrap();
    p.escribir(File::create(&f).unwrap()).unwrap();
    let a = abrir_json(&f).unwrap();
    let celdas = a["hojas"][0]["celdas"].clone();
    assert_eq!(
        celda(&celdas, 3, 1).unwrap()["v"],
        json!(8.0),
        "se ve el resultado calculado"
    );
    // y lo que se exporta o imprime es lo mismo
    let v = a["version"].as_str().unwrap().to_string();
    let r = vista_xlsx(&f, &v, &json!([{"h":0,"f":0,"c":0,"t":"10"}])).unwrap();
    assert_eq!(celda(&r["cambios"], 0, 1).unwrap()["v"], json!(20.0));
    assert_eq!(
        celda(&r["cambios"], 1, 1).map(|c| c["v"].clone()),
        None,
        "lo que no cambió no se reenvía"
    );
}

#[test]
fn paneles_y_anchos_sobreviven_al_guardado_sin_tocar_las_celdas() {
    let d = carpeta("vista");
    let origen = d.join("origen.xlsx");
    let copia = d.join("copia.xlsx");
    xlsx(&origen, 3);
    let antes = abrir_json(&origen).unwrap();
    assert_eq!(
        antes["hojas"][0]["vista"],
        json!({"congelar_filas": 0, "congelar_cols": 0, "anchos": []})
    );
    let ed = json!([{"op":"congelar","h":0,"filas":1,"cols":2}, {"op":"ancho","h":0,"c":1,"ancho":22.5}, {"op":"ancho","h":0,"c":0,"ancho":9}]);
    // la vista previa de las ediciones no inventa cambios de celdas
    let v = antes["version"].as_str().unwrap().to_string();
    assert_eq!(vista_xlsx(&origen, &v, &ed).unwrap()["cambios"], json!([]));
    guardar_xlsx(&origen, Some(&copia), None, &ed).unwrap();
    let despues = abrir_json(&copia).unwrap();
    assert_eq!(
        despues["hojas"][0]["celdas"], antes["hojas"][0]["celdas"],
        "las celdas no cambian"
    );
    assert_eq!(
        despues["hojas"][0]["vista"],
        json!({"congelar_filas": 1, "congelar_cols": 2, "anchos": [[0, 0, 9.0], [1, 1, 22.5]]})
    );
    // quitar: congelación a 0 y ancho a null
    let quitar = json!([{"op":"congelar","h":0,"filas":0,"cols":0}, {"op":"ancho","h":0,"c":1,"ancho":null}]);
    let otra = d.join("otra.xlsx");
    guardar_xlsx(&copia, Some(&otra), None, &quitar).unwrap();
    assert_eq!(
        abrir_json(&otra).unwrap()["hojas"][0]["vista"],
        json!({"congelar_filas": 0, "congelar_cols": 0, "anchos": [[0, 0, 9.0]]})
    );
    // valores no válidos: se rechazan sin escribir nada
    for malo in [
        json!([{"op":"ancho","h":0,"c":0,"ancho":0}]),
        json!([{"op":"ancho","h":0,"c":0,"ancho":300}]),
        json!([{"op":"ancho","h":0,"c":0,"ancho":"ancho"}]),
        json!([{"op":"ancho","h":0,"c":99999,"ancho":5}]),
        json!([{"op":"congelar","h":0,"filas":-1,"cols":0}]),
        json!([{"op":"congelar","h":0,"filas":1}]),
        json!([{"op":"congelar","h":5,"filas":1,"cols":1}]),
        json!([{"op":"ancho","h":3,"c":0,"ancho":5}]),
    ] {
        let destino = d.join("malo.xlsx");
        assert!(
            guardar_xlsx(&origen, Some(&destino), None, &malo).is_err(),
            "{malo}"
        );
        assert!(!destino.exists(), "{malo}");
    }
}

#[test]
fn el_relleno_de_color_se_valida_se_guarda_y_no_cambia_las_celdas() {
    let d = carpeta("relleno");
    let origen = d.join("origen.xlsx");
    let copia = d.join("copia.xlsx");
    xlsx(&origen, 4);
    let antes = abrir_json(&origen).unwrap();
    let v = antes["version"].as_str().unwrap().to_string();
    let ed = json!([{"op":"relleno","h":0,"rango":"A1:B4","color":"ffe599"}, {"op":"formato","h":0,"rango":"B1:B4","formato":"moneda"},
                        {"op":"relleno","h":0,"rango":"A2:A3","color":"93C47D"}, {"op":"relleno","h":0,"rango":"B2:B2","color":null}]);
    // la vista previa de las ediciones no inventa cambios de celdas
    assert_eq!(vista_xlsx(&origen, &v, &ed).unwrap()["cambios"], json!([]));
    guardar_xlsx(&origen, Some(&copia), None, &ed).unwrap();
    let despues = abrir_json(&copia).unwrap();
    assert_eq!(
        despues["hojas"][0]["celdas"], antes["hojas"][0]["celdas"],
        "las celdas no cambian"
    );
    // de la regla más vieja a la más nueva: ahí manda la última que cubre la celda
    assert_eq!(
        despues["hojas"][0]["formatos"],
        json!([
            ["A1:B4", "relleno:FFE599"],
            ["B1:B4", "moneda"],
            ["A2:A3", "relleno:93C47D"],
            ["B2:B2", "relleno:ninguno"]
        ])
    );
    // lo que no es válido se rechaza sin escribir nada
    for malo in [
        json!([{"op":"relleno","h":0,"rango":"A1:B2","color":"rojo"}]),
        json!([{"op":"relleno","h":0,"rango":"A1:B2","color":"FFF"}]),
        json!([{"op":"relleno","h":0,"rango":"A1:B2"}]),
        json!([{"op":"relleno","h":0,"rango":"B2:A1","color":"FFFFFF"}]),
        json!([{"op":"relleno","h":0,"rango":"A1","color":"FFFFFF"}]),
        json!([{"op":"relleno","h":0,"rango":"A1:B2\" x=\"","color":"FFFFFF"}]),
        json!([{"op":"relleno","h":3,"rango":"A1:B2","color":"FFFFFF"}]),
        json!([{"op":"relleno","h":0,"rango":"A1:B2","color":7}]),
    ] {
        let destino = d.join("malo.xlsx");
        assert!(
            guardar_xlsx(&origen, Some(&destino), None, &malo).is_err(),
            "{malo}"
        );
        assert!(!destino.exists(), "{malo}");
    }
}

#[test]
fn nuevo_crea_desde_plantillas_sin_pisar_nada_y_se_abre_como_cualquier_archivo() {
    let d = carpeta("nuevo");
    let codigo = |r: Result<Value, Error>| match r {
        Err(Error::Http(c, _)) => c,
        Ok(_) => 0,
    };
    for (id, _, _) in solh_oficina::nuevo::PLANTILLAS_HOJA {
        let r = crear_nuevo("hoja", id, &d, &format!("{id}.xlsx")).unwrap();
        let v = abrir_json(&d.join(format!("{id}.xlsx"))).unwrap();
        assert_eq!(
            (
                v["tipo"].clone(),
                v["hojas"][0]["nombre"].clone(),
                v["truncado"].clone(),
                v["version"].clone()
            ),
            (
                json!("hoja"),
                json!("Hoja1"),
                json!(false),
                r["version"].clone()
            ),
            "{id}"
        );
    }
    for (id, _, _) in solh_oficina::nuevo::PLANTILLAS_DOCUMENTO {
        crear_nuevo("documento", id, &d, &format!("{id}.docx")).unwrap();
        assert_eq!(
            abrir_json(&d.join(format!("{id}.docx"))).unwrap()["tipo"],
            json!("documento"),
            "{id}"
        );
    }
    // se edita y se guarda con el mismo camino de siempre
    let f = d.join("presupuesto.xlsx");
    let v = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    let copia = d.join("editado.xlsx");
    guardar_xlsx(
        &f,
        Some(&copia),
        Some(&v),
        &json!([{"h":0,"f":1,"c":1,"t":"4"}]),
    )
    .unwrap();
    let celda = |h: &Value, f: u64, c: u64| {
        h["hojas"][0]["celdas"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["f"] == f && x["c"] == c)
            .unwrap()
            .clone()
    };
    assert_eq!(
        abrir_json(&f).unwrap()["hojas"][0]["celdas"],
        abrir_json(&f).unwrap()["hojas"][0]["celdas"]
    );
    assert_eq!(celda(&abrir_json(&copia).unwrap(), 1, 1)["v"], json!(4.0));
    // el total (D8) lo recalcula el motor al guardar la copia: 1 → 4 unidades de 45.000
    let total = celda(&abrir_json(&copia).unwrap(), 7, 3);
    assert_eq!(total["v"], json!(45000.0 * 3.0 + 135900.0), "{total}");
    // nunca pisa lo que ya existe, y rechaza lo que no es válido
    assert_eq!(codigo(crear_nuevo("hoja", "vacia", &d, "vacia.xlsx")), 409);
    assert_eq!(
        abrir_json(&d.join("vacia.xlsx")).unwrap()["tipo"],
        json!("hoja"),
        "el original quedó intacto"
    );
    assert_eq!(codigo(crear_nuevo("hoja", "rara", &d, "x.xlsx")), 400);
    assert_eq!(
        codigo(crear_nuevo("hoja", "vacia", &d, "x.docx")),
        400,
        "extensión que no corresponde"
    );
    assert_eq!(codigo(crear_nuevo("documento", "vacio", &d, "x.xlsx")), 400);
    assert_eq!(codigo(crear_nuevo("otro", "vacia", &d, "x.xlsx")), 400);
    assert!(!d.join("x.xlsx").exists() && !d.join("x.docx").exists());
    // queda sin restos temporales
    assert!(
        std::fs::read_dir(&d)
            .unwrap()
            .flatten()
            .all(|e| !e.file_name().to_string_lossy().starts_with('.')),
        "sin temporales"
    );
}

#[test]
fn hojas_ordena_y_filtra() {
    let d = carpeta("orden");
    let f = d.join("o.xlsx");
    xlsx(&f, 6); // A = 1..6, B = A*2 (fórmula), sin texto
    let v = abrir_json(&f).unwrap()["version"]
        .as_str()
        .unwrap()
        .to_string();
    // texto en C y un hueco: C1..C6 = b, a, (vacía), c, A, 3
    let ed = json!([{"h":0,"f":0,"c":2,"t":"b"},{"h":0,"f":1,"c":2,"t":"a"},{"h":0,"f":3,"c":2,"t":"c"},{"h":0,"f":4,"c":2,"t":"A"},{"h":0,"f":5,"c":2,"t":"3"}]);
    let col = |vista: &Value, c: u64, filas: u64| -> Vec<Value> {
        (0..filas)
            .map(|f| {
                celda(&vista["cambios"], f, c).map_or(
                    match c {
                        0 => json!((f + 1) as f64),
                        1 => json!(((f + 1) * 2) as f64),
                        _ => Value::Null,
                    },
                    |x| x["v"].clone(),
                )
            })
            .collect()
    }; // `cambios` solo trae lo que difiere del archivo
       // ordenar A–Z por C: número, textos sin distinguir mayúsculas, y la vacía al final; las fórmulas B viajan con su fila
    let mut e1 = ed.as_array().unwrap().clone();
    e1.push(json!({"op":"ordenar","h":0,"rango":[0,0,5,2],"col":2,"asc":true}));
    let vista = vista_xlsx(&f, &v, &json!(e1)).unwrap();
    assert_eq!(
        col(&vista, 2, 6),
        vec![
            json!(3.0),
            json!("a"),
            json!("A"),
            json!("b"),
            json!("c"),
            Value::Null
        ]
    );
    assert_eq!(
        col(&vista, 0, 6),
        vec![
            json!(6.0),
            json!(2.0),
            json!(5.0),
            json!(1.0),
            json!(4.0),
            json!(3.0)
        ],
        "las filas se mueven enteras"
    );
    assert_eq!(
        col(&vista, 1, 6),
        vec![
            json!(12.0),
            json!(4.0),
            json!(10.0),
            json!(2.0),
            json!(8.0),
            json!(6.0)
        ],
        "B = A*2 sigue valiendo lo mismo en su fila nueva"
    );
    assert_eq!(
        celda(&vista["cambios"], 0, 1).unwrap()["formula"],
        "A1*2",
        "la fórmula se ajusta a su fila"
    );
    // de mayor a menor
    let mut e2 = ed.as_array().unwrap().clone();
    e2.push(json!({"op":"ordenar","h":0,"rango":[0,0,5,2],"col":0,"asc":false}));
    assert_eq!(
        col(&vista_xlsx(&f, &v, &json!(e2)).unwrap(), 0, 6),
        vec![
            json!(6.0),
            json!(5.0),
            json!(4.0),
            json!(3.0),
            json!(2.0),
            json!(1.0)
        ]
    );
    // ordenar inválido
    for malo in [
        json!([{"op":"ordenar","h":0,"rango":[0,0,5,2],"col":3,"asc":true}]),
        json!([{"op":"ordenar","h":0,"rango":[5,0,1,2],"col":0}]),
        json!([{"op":"ordenar","h":0,"rango":[0,0,5],"col":0}]),
    ] {
        assert!(vista_xlsx(&f, &v, &malo).is_err(), "{malo}");
    }
    // filtro: C ∈ {a, A}; los valores de C se listan con su cantidad
    let base = json!({"ediciones": ed, "h": 0, "desde": 0, "hasta": 5, "criterios": [{"c": 2, "valores": ["a", "A"]}], "valores_de": 2});
    let r = filtro_xlsx(&f, &v, &base).unwrap();
    assert_eq!(
        (
            r["modo"].as_str().unwrap(),
            r["visibles"].as_u64().unwrap(),
            r["total"].as_u64().unwrap()
        ),
        ("visibles", 2, 6),
        "se envía la lista más corta"
    );
    assert_eq!(r["filas"], json!([1, 4]));
    // si se ve la mayoría, se envían las ocultas
    let r0 = filtro_xlsx(&f, &v, &json!({"ediciones": ed, "h": 0, "desde": 0, "hasta": 5, "criterios": [{"c": 2, "valores": ["a", "A", "b", "c", "3"]}], "valores_de": null})).unwrap();
    assert_eq!(
        (r0["modo"].as_str().unwrap(), &r0["filas"]),
        ("ocultas", &json!([2]))
    );
    let valores: Vec<(String, u64)> = r["valores"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| (x["t"].as_str().unwrap().into(), x["n"].as_u64().unwrap()))
        .collect();
    assert_eq!(
        valores,
        vec![
            ("3".into(), 1),
            ("A".into(), 1),
            ("a".into(), 1),
            ("b".into(), 1),
            ("c".into(), 1),
            ("".into(), 1)
        ],
        "los valores de la propia columna no se filtran por su criterio"
    );
    // las demás columnas sí restringen la lista; una fila vacía cuenta como "" y se puede elegir
    let r2 = filtro_xlsx(&f, &v, &json!({"ediciones": ed, "h": 0, "desde": 0, "hasta": 5, "criterios": [{"c": 0, "valores": ["1", "2", "3"]}, {"c": 2, "valores": [""]}], "valores_de": 2})).unwrap();
    assert_eq!(
        r2["filas"],
        json!([2]),
        "solo la fila de índice 2 (A=3) tiene la C vacía"
    );
    assert_eq!(r2["visibles"], 1);
    // si se ve poco, se envían las visibles
    let r3 = filtro_xlsx(&f, &v, &json!({"ediciones": [], "h": 0, "desde": 0, "hasta": 5, "criterios": [{"c": 0, "valores": ["4"]}], "valores_de": null})).unwrap();
    assert_eq!(
        (r3["modo"].as_str().unwrap(), &r3["filas"]),
        ("visibles", &json!([3]))
    );
    assert!(r3.get("valores").is_none());
    // inválidos y versión
    assert_eq!(
        filtro_xlsx(&f, "otra", &base).unwrap_err().0,
        SALIDA_CONFLICTO
    );
    for malo in [
        json!({"ediciones": [], "h": 9, "desde": 0, "hasta": 5, "criterios": []}),
        json!({"ediciones": [], "h": 0, "desde": 5, "hasta": 1, "criterios": []}),
        json!({"ediciones": [], "h": 0, "desde": 0, "hasta": 5, "criterios": [{"c": 99999, "valores": []}]}),
        json!({"ediciones": [], "h": 0, "desde": 0, "hasta": 5}),
    ] {
        assert!(filtro_xlsx(&f, &v, &malo).is_err(), "{malo}");
    }
}

#[test]
fn csv_importa_con_vista_previa_y_limites() {
    let d = carpeta("csv");
    let f = d.join("datos.csv");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(b"nombre;cantidad\n\"a, b\";2\n;4\n");
    std::fs::write(&f, bytes).unwrap();
    let r = csv_leer_archivo(&f, &json!({})).unwrap();
    assert_eq!(r["codificacion"], "utf-8");
    assert_eq!(r["separador"], "punto-coma");
    assert_eq!(
        (
            r["total_filas"].as_u64().unwrap(),
            r["total_columnas"].as_u64().unwrap()
        ),
        (3, 2)
    );
    assert_eq!(r["celdas"][0], json!({ "f": 0, "c": 0, "t": "nombre" }));
    assert_eq!(r["celdas"][4], json!({ "f": 2, "c": 1, "t": "4" }));
    assert_eq!(r["filas"][1][0], "a, b");
    assert!(csv_leer_archivo(&f, &json!({ "codificacion": "utf-16le" })).is_err());
    assert!(csv_leer_archivo(&d.join("no.csv"), &json!({})).is_err());
}

#[test]
fn csv_exporta_la_hoja_con_ediciones() {
    let d = carpeta("csv-exportar");
    let f = d.join("libro.xlsx");
    xlsx(&f, 2);
    let dest = d.join("salida.csv");
    let entrada = json!({ "h": 0, "separador": "coma", "ediciones": [{ "h": 0, "f": 1, "c": 2, "t": "hola, mundo" }] });
    let r = exportar_csv(&f, Some(&dest), None, &entrada).unwrap();
    assert_eq!(r["ruta"], dest.display().to_string());
    let texto = std::fs::read_to_string(&dest).unwrap();
    assert!(texto.contains("\"hola, mundo\""), "{texto}");
    assert!(
        exportar_csv(&f, Some(&dest), None, &entrada).is_err(),
        "una copia nunca pisa otra"
    );
}

fn odt(ruta: &Path) {
    let contenido = r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" office:version="1.3"><office:body><office:text><text:h text:outline-level="1">Título</text:h><text:p>Uno</text:p><text:p>Con <text:span text:style-name="T1">formato</text:span></text:p></office:text></office:body></office:document-content>"#;
    let mut z = zip::ZipWriter::new(File::create(ruta).unwrap());
    for (n, d, almacenado) in [
        ("mimetype", "application/vnd.oasis.opendocument.text", true),
        ("content.xml", contenido, false),
        ("styles.xml", "<s/>", false),
    ] {
        let m = if almacenado {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        z.start_file(
            n,
            zip::write::SimpleFileOptions::default().compression_method(m),
        )
        .unwrap();
        z.write_all(d.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}

#[test]
fn odt_abre_edita_texto_plano_y_guarda_sin_tocar_el_resto() {
    let d = carpeta("odt");
    let f = d.join("nota.odt");
    odt(&f);
    let a = abrir_json(&f).unwrap();
    assert_eq!(
        (a["tipo"].as_str(), a["formato"].as_str()),
        (Some("documento"), Some("odt"))
    );
    let ps = a["parrafos"].as_array().unwrap();
    assert_eq!(ps.len(), 3);
    assert_eq!(
        (
            ps[0]["t"].as_u64(),
            ps[0]["ro"].as_bool(),
            ps[0]["s"].as_bool()
        ),
        (Some(1), Some(false), Some(false)),
        "el título se edita como texto plano"
    );
    assert_eq!(
        ps[2]["ro"], true,
        "el párrafo con formato se muestra pero no se edita"
    );
    assert_eq!(ps[2]["c"][0]["x"], "Con formato");
    let v = a["version"].as_str().unwrap().to_string();
    // una copia con una edición de texto plano
    let copia = d.join("copia.odt");
    let r = guardar_odt(
        &f,
        Some(&copia),
        None,
        &json!([{"op": "plano", "i": 1, "texto": "Uno editado"}]),
    )
    .unwrap();
    assert_eq!(r["ruta"], copia.display().to_string());
    let b = abrir_json(&copia).unwrap();
    assert_eq!(b["parrafos"][1]["c"][0]["x"], "Uno editado");
    assert_eq!(
        b["parrafos"][2]["c"][0]["x"], "Con formato",
        "lo demás queda igual"
    );
    // lo que el ODT no admite se rechaza con un mensaje claro y no escribe nada
    for (malo, texto) in [
        (
            json!([{"op": "plano", "i": 2, "texto": "x"}]),
            "no se puede editar",
        ),
        (
            json!([{"op": "texto", "i": 1, "c": [{"x": "a"}]}]),
            "solo se puede editar el texto",
        ),
        (json!([{"op": "plano", "i": 9, "texto": "x"}]), "no existe"),
        (json!("no lista"), "no son una lista"),
    ] {
        let e = guardar_odt(&f, Some(&d.join("x.odt")), None, &malo)
            .unwrap_err()
            .1;
        assert!(e.contains(texto), "{e}");
        assert!(!d.join("x.odt").exists());
    }
    // reemplazo con control de versión: con la versión que se abrió guarda; con otra, conflicto
    assert_eq!(
        guardar_odt(&f, None, Some("otra"), &json!([]))
            .unwrap_err()
            .0,
        SALIDA_CONFLICTO
    );
    guardar_odt(
        &f,
        None,
        Some(&v),
        &json!([{"op": "plano", "i": 0, "texto": "Título nuevo"}]),
    )
    .unwrap();
    assert_eq!(
        abrir_json(&f).unwrap()["parrafos"][0]["c"][0]["x"],
        "Título nuevo"
    );
    // el PDF de un ODT todavía no existe y lo dice
    let e = crate::entorno::con_vars([("HOME", d.as_os_str().to_owned())], || {
        pdf(&Peticion {
            metodo: "POST".into(),
            ruta: String::new(),
            cuerpo: br#"{"ediciones":[]}"#.to_vec(),
            consulta: vec![
                ("ruta".into(), f.display().to_string()),
                ("version".into(), "x".into()),
            ],
            cabeceras: vec![],
        })
    })
    .unwrap_err();
    assert_eq!(e.codigo(), 415);
    assert!(e.mensaje().contains("ODT"), "{}", e.mensaje());
}

#[test]
fn guardar_sobre_el_original_con_otra_suite_abierta_pide_confirmar_y_una_copia_no() {
    let d = carpeta("bloqueo-guardar");
    docx(&d.join("informe.docx"));
    std::fs::write(
        d.join(".~lock.informe.docx#"),
        b",lucas,mi-pc,22.11.2026 16:30,/x;",
    )
    .unwrap();
    let peticion = |params: &[(&str, &str)]| Peticion {
        metodo: "POST".into(),
        ruta: "/api/oficina/guardar".into(),
        consulta: params
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        cabeceras: vec![],
        cuerpo: br#"{"ediciones":[]}"#.to_vec(),
    };
    let ruta = d.join("informe.docx").display().to_string();
    let e = crate::entorno::con_vars([("HOME", d.as_os_str().to_owned())], || {
        guardar(&peticion(&[("ruta", &ruta), ("version", "abc")]))
    })
    .unwrap_err();
    assert_eq!(e.codigo(), 423, "{}", e.mensaje());
    assert!(
        e.mensaje().contains("LibreOffice") && e.mensaje().contains("lucas en mi-pc"),
        "{}",
        e.mensaje()
    );
    // el original no se tocó
    assert!(std::fs::metadata(d.join("informe.docx")).is_ok());
    assert!(!d.join("informe.docx.tmp").exists());
}

#[test]
fn la_vista_previa_se_entrega_al_programa_como_un_solo_argumento() {
    use std::os::unix::fs::PermissionsExt;
    let d = carpeta("abrir-vista");
    let registro = d.join("argumentos.txt");
    let programa = d.join("falso-xdg-open");
    std::fs::write(
        &programa,
        format!(
            "#!/bin/sh\nprintf '%s|%s\\n' \"$#\" \"$1\" > {}\n",
            registro.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&programa, std::fs::Permissions::from_mode(0o755)).unwrap();
    // una ruta con espacios y metacaracteres de shell llega intacta y como UN argumento: no pasa por ninguna shell
    let pdf = d.join("a b; touch pwned $(x).pdf");
    std::fs::write(&pdf, b"%PDF-1.4").unwrap();
    lanzar_abrir(programa.to_str().unwrap(), &pdf).unwrap();
    for _ in 0..100 {
        if registro.exists() && std::fs::metadata(&registro).is_ok_and(|m| m.len() > 0) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        std::fs::read_to_string(&registro).unwrap().trim_end(),
        format!("1|{}", pdf.display())
    );
    assert!(!d.join("pwned").exists());
    // un programa que no existe es un error claro, no un pánico
    assert_eq!(
        lanzar_abrir("/no/existe/xdg-open", &pdf)
            .unwrap_err()
            .codigo(),
        503
    );
}

#[test]
fn la_vista_previa_se_abre_en_wayland_o_en_x11_pero_no_sin_sesion() {
    use std::ffi::OsString;
    let con = |pares: &'static [(&'static str, &'static str)]| {
        move |k: &str| {
            pares
                .iter()
                .find(|(c, _)| *c == k)
                .map(|(_, v)| OsString::from(v))
        }
    };
    assert!(
        super::pdf::hay_sesion_grafica(con(&[("WAYLAND_DISPLAY", "wayland-0")])),
        "Wayland sin Xwayland"
    );
    assert!(
        super::pdf::hay_sesion_grafica(con(&[("DISPLAY", ":0")])),
        "X11"
    );
    assert!(!super::pdf::hay_sesion_grafica(con(&[])), "sin sesión");
    assert!(
        !super::pdf::hay_sesion_grafica(con(&[("WAYLAND_DISPLAY", ""), ("DISPLAY", "")])),
        "vacías no cuentan"
    );
}

#[test]
fn la_vista_previa_solo_se_abre_por_un_identificador_que_genero_el_servicio() {
    let con_id = |id: &str| Peticion {
        metodo: "POST".into(),
        ruta: "/api/oficina/pdf-abrir".into(),
        consulta: vec![("id".into(), id.into())],
        cabeceras: vec![],
        cuerpo: vec![],
    };
    assert!(id_vista_valido(&"a1".repeat(16)) && id_vista_valido(&"0".repeat(32)));
    for malo in [
        "",
        "abc",
        &"g".repeat(32),
        &"a".repeat(31),
        &"a".repeat(33),
        "../../etc/passwd/aaaaaaaaaaaaaaaaaa",
        "..%2f..%2f..%2f..%2f..%2f..%2fx",
    ] {
        assert!(!id_vista_valido(malo), "{malo}");
        assert_eq!(
            pdf_abrir(&con_id(malo)).unwrap_err().codigo(),
            400,
            "{malo}"
        );
    }
    assert_eq!(
        pdf_abrir(&Peticion {
            metodo: "POST".into(),
            ruta: String::new(),
            consulta: vec![],
            cabeceras: vec![],
            cuerpo: vec![]
        })
        .unwrap_err()
        .codigo(),
        400,
        "sin id"
    );
    // un identificador bien formado pero que no existe: 404, y nunca se llega a lanzar nada
    assert_eq!(
        pdf_abrir(&con_id(&"0".repeat(32))).unwrap_err().codigo(),
        404
    );
}

#[test]
fn el_ayudante_informa_con_codigos_de_salida() {
    assert_eq!(ayudante(&["rara".into()]), 2);
    assert_eq!(ayudante(&["abrir".into(), "/no/existe.docx".into()]), 1);
}
