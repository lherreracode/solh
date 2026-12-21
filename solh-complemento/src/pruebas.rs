use super::error::Error;
use super::http::{Peticion, Respuesta};
use super::*;

fn peticion() -> Peticion {
    Peticion {
        metodo: "GET".into(),
        ruta: "/api/x".into(),
        consulta: vec![("a".into(), "1".into()), ("a".into(), "2".into())],
        cabeceras: vec![("Accept".into(), "application/json".into())],
        cuerpo: Vec::new(),
    }
}

#[test]
fn param_devuelve_el_primer_valor_y_none_si_falta() {
    let p = peticion();
    assert_eq!(p.param("a"), Some("1"));
    assert_eq!(p.param("b"), None);
}

#[test]
fn cabecera_busca_por_nombre_exacto() {
    let p = peticion();
    assert_eq!(p.cabecera("Accept"), Some("application/json"));
    assert_eq!(p.cabecera("Otra"), None);
}

#[test]
fn error_con_mensaje_escapado_es_json_valido() {
    let r = Respuesta::error(400, "dijo \"hola\"\nfin");
    assert_eq!(r.estado, 400);
    let v: serde_json::Value = serde_json::from_str(&r.cuerpo).unwrap();
    assert_eq!(v["error"], "dijo \"hola\"\nfin");
}

#[test]
fn respuesta_valor_distingue_exito_y_error() {
    let ok = respuesta_valor(Ok(serde_json::json!({"ok": true})));
    assert_eq!(ok.estado, 200);
    assert_eq!(ok.cuerpo, r#"{"ok":true}"#);
    let e = respuesta_valor(Err(Error::de(404, "no existe")));
    assert_eq!(e.estado, 404);
    assert!(e.cuerpo.contains("no existe"));
}

#[test]
fn respuesta_binaria_no_lleva_cuerpo_de_texto() {
    let r = Respuesta::bytes(200, "application/pdf", vec![1, 2, 3]);
    assert!(r.cuerpo.is_empty());
    assert_eq!(r.binario, Some(("application/pdf", vec![1, 2, 3])));
}

#[test]
fn solo_el_post_de_apagar_apaga_el_servicio() {
    assert!(crate::servicio::es_apagar(
        r#"{"metodo":"POST","ruta":"/api/bd/apagar"}"#
    ));
    for no in [
        r#"{"metodo":"GET","ruta":"/api/bd/apagar"}"#,
        r#"{"metodo":"POST","ruta":"/api/bd/x/apagar"}"#,
        r#"{"metodo":"POST","ruta":"/api/apagar"}"#,
        "roto",
    ] {
        assert!(!crate::servicio::es_apagar(no), "{no}");
    }
}
