use super::*;

/// `SOLH_VISTA=/ruta/salida.png cargo test vista_previa -- --ignored`: guarda la pantalla de acceso (1920x1080, con 6 puntos) para verla.
#[test]
fn las_teclas_del_campo_de_contrasena() {
    assert_eq!(accion_de(0xff0d, None), Accion::Validar, "Enter");
    assert_eq!(
        accion_de(0xff8d, None),
        Accion::Validar,
        "Enter del teclado numérico"
    );
    assert_eq!(accion_de(0xff08, None), Accion::Borrar, "Retroceso");
    assert_eq!(accion_de(0xff1b, None), Accion::Limpiar, "Esc");
    assert_eq!(accion_de(0x61, Some('a')), Accion::Escribir('a'));
    assert_eq!(accion_de(0xf1, Some('ñ')), Accion::Escribir('ñ'));
    assert_eq!(
        accion_de(0xffe1, None),
        Accion::Nada,
        "Shift solo no escribe"
    );
    assert_eq!(accion_de(0xff09, None), Accion::Nada, "Tab");
}

#[test]
fn en_wayland_el_campo_se_compone_dentro_del_cuadro_de_la_salida_principal() {
    let (w, h) = (640usize, 400usize);
    let base = vec![10u8; w * h * 4];
    let principal = SalidaDibujada {
        ancho: w,
        alto: h,
        principal: true,
        base: base.clone(),
    };
    let secundaria = SalidaDibujada {
        ancho: w,
        alto: h,
        principal: false,
        base: base.clone(),
    };
    let con_clave = cuadro_wayland(&principal, 3, false, true);
    assert_eq!(con_clave.len(), w * h * 4);
    assert_ne!(con_clave, base, "el campo cambia la zona de la principal");
    // Fuera del campo no se toca nada, y lo que se tocó está dentro de su rectángulo.
    let (rx, ry, rw, rh) = rect_campo(w, h);
    for y in 0..h {
        for x in 0..w {
            let dentro = x >= rx && x < rx + rw && y >= ry && y < ry + rh;
            if !dentro {
                assert_eq!(
                    &con_clave[(y * w + x) * 4..][..4],
                    &base[(y * w + x) * 4..][..4],
                    "({x},{y})"
                );
            }
        }
    }
    assert_eq!(
        cuadro_wayland(&secundaria, 3, true, true),
        base,
        "las otras salidas solo llevan el fondo"
    );
    // El error y el cursor cambian el dibujo.
    assert_ne!(
        cuadro_wayland(&principal, 0, true, false),
        cuadro_wayland(&principal, 0, false, false)
    );
    assert_ne!(
        cuadro_wayland(&principal, 0, false, true),
        cuadro_wayland(&principal, 0, false, false)
    );
}

#[test]
fn el_servicio_pam_es_el_de_solh_y_si_falta_login() {
    let d = std::env::temp_dir().join(format!("solh-pam-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    assert_eq!(servicio_pam_en(&d), "login");
    std::fs::write(d.join("i3lock"), "").unwrap();
    assert_eq!(
        servicio_pam_en(&d),
        "login",
        "el servicio de i3lock ya no se usa"
    );
    std::fs::write(d.join("solh"), "").unwrap();
    assert_eq!(servicio_pam_en(&d), "solh");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
#[ignore]
fn guarda_la_pantalla_en_png() {
    let Some(salida) = std::env::var_os("SOLH_VISTA") else {
        return;
    };
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../profiles/kiosk/acceso");
    let (w, h) = (1920, 1080);
    let (fondo, avatar) = (
        decodificar(&raiz.join("fondo.png")).unwrap(),
        decodificar_rgba(&ruta_avatar(&raiz)).unwrap(),
    );
    let mut px = base(&fondo, &avatar, w, h);
    let (rx, ry, rw, rh) = rect_campo(w, h);
    let puntos = std::env::var("SOLH_PUNTOS")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(0);
    let region = pintar_campo(&px, w, h, puntos, false, true);
    for y in 0..rh {
        px[((ry + y) * w + rx) * 4..((ry + y) * w + rx + rw) * 4]
            .copy_from_slice(&region[y * rw * 4..(y + 1) * rw * 4]);
    }
    let rgb: Vec<u8> = px
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[2], p[1], p[0]])
        .collect();
    let mut enc = png::Encoder::new(
        std::io::BufWriter::new(std::fs::File::create(salida).unwrap()),
        w as u32,
        h as u32,
    );
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&rgb).unwrap();
}
