//! XLS, ODS y DOC: se abren importados, de solo lectura, y se guardan solo como copia en XLSX o DOCX.
use super::*;
use solh_oficina::importar::muestras;

fn carpeta(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("solh-ofi-importar-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn textos(v: &Value) -> Vec<String> {
    v["parrafos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            p["c"]
                .as_array()
                .unwrap()
                .iter()
                .map(|c| c["x"].as_str().unwrap())
                .collect()
        })
        .collect()
}

#[test]
fn un_xls_y_un_ods_se_abren_como_hojas_de_solo_lectura() {
    let d = carpeta("hojas");
    for (nombre, bytes, origen, celda) in [
        ("v.xls", muestras::xls(), "XLS", "Mate & bombilla"),
        ("g.ODS", muestras::ods(), "ODS", "Monto"),
    ] {
        let f = d.join(nombre);
        std::fs::write(&f, bytes).unwrap();
        let v = abrir_json(&f).unwrap();
        assert_eq!(
            (
                v["tipo"].as_str(),
                v["solo_lectura"].as_bool(),
                v["importado"].as_str()
            ),
            (Some("hoja"), Some(true), Some(origen)),
            "{nombre}"
        );
        assert!(
            v["hojas"][0]["celdas"].to_string().contains(celda),
            "{nombre}"
        );
    }
    // un XLSX sigue igual: no es importado
    let x = d.join("n.xlsx");
    std::fs::write(&x, solh_oficina::nuevo::nuevo_xlsx("vacia").unwrap()).unwrap();
    assert_eq!(abrir_json(&x).unwrap()["importado"], Value::Null);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn un_doc_se_abre_como_documento_importado() {
    let d = carpeta("doc");
    let f = d.join("carta.doc");
    std::fs::write(&f, muestras::doc(&[("Hola\rChau\r", true)])).unwrap();
    let v = abrir_json(&f).unwrap();
    assert_eq!(
        (v["tipo"].as_str(), v["importado"].as_str()),
        (Some("documento"), Some("DOC"))
    );
    assert_eq!(textos(&v), ["Hola", "Chau"]);
    std::fs::write(d.join("roto.doc"), "no es un doc").unwrap();
    assert!(abrir_json(&d.join("roto.doc")).unwrap_err().contains("DOC"));
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn lo_importado_solo_se_guarda_como_copia_en_el_formato_nuevo() {
    let d = carpeta("guardar");
    // hoja
    let f = d.join("v.xls");
    std::fs::write(&f, muestras::xls()).unwrap();
    let original = std::fs::read(&f).unwrap();
    let version = guardado::version(&f).unwrap();
    let ed = json!([{"h": 0, "f": 0, "c": 1, "t": "7"}]);
    let e = guardar_xlsx(&f, None, Some(&version), &ed).unwrap_err();
    assert!(e.1.contains("copia") && e.1.contains("XLSX"), "{e:?}");
    let e = guardar_xlsx(&f, Some(&d.join("v (copia).xls")), None, &ed).unwrap_err();
    assert!(e.1.contains(".xlsx"), "{e:?}");
    assert!(!d.join("v (copia).xls").exists());
    let copia = d.join("v (copia).xlsx");
    guardar_xlsx(&f, Some(&copia), None, &ed).unwrap();
    assert_eq!(
        std::fs::read(&f).unwrap(),
        original,
        "el original no se toca"
    );
    let v = abrir_json(&copia).unwrap();
    // ya no es importada (su solo lectura depende de la carpeta: las pruebas escriben en /tmp, fuera de la carpeta personal)
    assert_eq!(v["importado"], Value::Null);
    assert!(v["hojas"][0]["celdas"]
        .to_string()
        .contains("Mate & bombilla"));
    assert!(
        v["hojas"][0]["celdas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["f"] == 0 && c["c"] == 1 && c["v"] == 7.0),
        "{}",
        v["hojas"][0]["celdas"]
    );
    // documento
    let f = d.join("carta.doc");
    std::fs::write(&f, muestras::doc(&[("Hola\rChau\r", true)])).unwrap();
    let version = guardado::version(&f).unwrap();
    let ed = json!([{"op": "plano", "i": 1, "texto": "Hasta luego"}]);
    assert!(guardar_docx(&f, None, Some(&version), &ed)
        .unwrap_err()
        .1
        .contains("DOCX"));
    assert!(guardar_docx(&f, Some(&d.join("carta2.doc")), None, &ed)
        .unwrap_err()
        .1
        .contains(".docx"));
    guardar_docx(&f, Some(&d.join("carta2.docx")), None, &ed).unwrap();
    assert_eq!(
        textos(&abrir_json(&d.join("carta2.docx")).unwrap()),
        ["Hola", "Hasta luego"]
    );
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn el_tipo_de_un_archivo_importado_es_el_de_destino() {
    for (r, hoja, admitida) in [
        ("a.xlsx", true, true),
        ("a.xls", true, true),
        ("a.ODS", true, true),
        ("a.docx", false, true),
        ("a.doc", false, true),
        ("a.odt", false, true),
        ("a.txt", false, false),
        ("a", false, false),
    ] {
        assert_eq!(
            (es_hoja(Path::new(r)), extension_admitida(Path::new(r))),
            (hoja, admitida),
            "{r}"
        );
    }
}
