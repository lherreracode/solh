use super::*;
fn pedir(consulta: &[(&str, &str)]) -> Resultado {
    resolver(&Peticion {
        metodo: "GET".into(),
        ruta: "/api/agentes/resolver".into(),
        consulta: consulta
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        cabeceras: vec![],
        cuerpo: vec![],
    })
}
#[test]
fn resolver_solo_abre_herramientas_conocidas() {
    let r = pedir(&[("usar_herramienta", "gentle-ai")]).unwrap();
    assert!(r["linea"].as_str().unwrap().ends_with("; gentle-ai"));
    assert_eq!(
        pedir(&[("usar_herramienta", "gentle-ai; bash")])
            .unwrap_err()
            .codigo(),
        404
    );
    assert_eq!(
        pedir(&[("usar_herramienta", "openspec")])
            .unwrap_err()
            .codigo(),
        400
    );
}
#[test]
fn resolver_devuelve_la_linea_con_path_y_rechaza_lo_desconocido() {
    let r = pedir(&[("agente", "claude")]).unwrap();
    assert!(
        r["linea"].as_str().unwrap().starts_with("export PATH=")
            && r["linea"].as_str().unwrap().ends_with("claude")
    );
    assert!(r["dir"].is_null());
    assert_eq!(pedir(&[("agente", "no-existe")]).unwrap_err().codigo(), 404);
    assert_eq!(pedir(&[("herramienta", "x")]).unwrap_err().codigo(), 404);
    assert_eq!(pedir(&[]).unwrap_err().codigo(), 400);
    assert!(
        pedir(&[("agente", "claude"), ("instalar", "1")]).unwrap()["linea"]
            .as_str()
            .unwrap()
            .contains("@anthropic-ai/claude-code")
    );
    assert_eq!(
        pedir(&[("agente", "claude"), ("dir", "/etc")])
            .unwrap_err()
            .codigo(),
        403,
        "solo carpetas de la carpeta personal"
    );
}
