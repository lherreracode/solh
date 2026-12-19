use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

const M: Mensajes<'static> = Mensajes {
    danado: "dañado",
    cifrar: "no se pudo cifrar",
    descifrar: "no se pudo descifrar",
    texto: "texto inválido",
};

/// Carpeta temporal propia de cada prueba; se borra al salir del ámbito.
struct Carpeta(PathBuf);
impl Carpeta {
    fn nueva() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let ruta = std::env::temp_dir().join(format!(
            "solh-base-prueba-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&ruta).unwrap();
        Carpeta(ruta)
    }
}
impl Drop for Carpeta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn cifrar_y_descifrar_devuelve_el_texto_original() {
    let k = [7u8; 32];
    let cifrado = cifrar(&k, b"correo", "contraseña-ñ", &M).unwrap();
    assert_ne!(cifrado, "contraseña-ñ");
    assert_eq!(
        descifrar(&k, b"correo", &cifrado, &M).unwrap(),
        "contraseña-ñ"
    );
}

#[test]
fn el_texto_vacio_se_guarda_vacio() {
    let k = [1u8; 32];
    assert_eq!(cifrar(&k, b"x", "", &M).unwrap(), "");
    assert_eq!(descifrar(&k, b"x", "", &M).unwrap(), "");
}

#[test]
fn dos_cifrados_del_mismo_texto_no_coinciden() {
    let k = [2u8; 32];
    assert_ne!(
        cifrar(&k, b"a", "igual", &M).unwrap(),
        cifrar(&k, b"a", "igual", &M).unwrap()
    );
}

#[test]
fn una_clave_ajena_no_descifra() {
    let cifrado = cifrar(&[3u8; 32], b"a", "secreto", &M).unwrap();
    assert_eq!(
        descifrar(&[4u8; 32], b"a", &cifrado, &M),
        Err(M.descifrar.to_string())
    );
}

#[test]
fn otro_dominio_no_puede_reutilizar_el_texto_cifrado() {
    let k = [5u8; 32];
    let cifrado = cifrar(&k, b"correo", "secreto", &M).unwrap();
    assert_eq!(
        descifrar(&k, b"bd", &cifrado, &M),
        Err(M.descifrar.to_string())
    );
}

#[test]
fn un_texto_alterado_o_corto_se_rechaza() {
    let k = [6u8; 32];
    assert_eq!(
        descifrar(&k, b"a", "no es base64 !!", &M),
        Err(M.danado.to_string())
    );
    assert_eq!(descifrar(&k, b"a", "AAAA", &M), Err(M.danado.to_string()));
    let mut bytes = STANDARD
        .decode(cifrar(&k, b"a", "secreto", &M).unwrap())
        .unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    assert_eq!(
        descifrar(&k, b"a", &STANDARD.encode(bytes), &M),
        Err(M.descifrar.to_string())
    );
}

#[test]
fn la_clave_maestra_se_crea_privada_y_no_se_reemplaza() {
    let d = Carpeta::nueva();
    let ruta = d.0.join("claves").join("maestra");
    let k1 = clave_maestra(&ruta, "dañada").unwrap();
    assert_eq!(fs::metadata(&ruta).unwrap().mode() & 0o777, 0o600);
    assert_eq!(
        fs::metadata(ruta.parent().unwrap()).unwrap().mode() & 0o777,
        0o700
    );
    assert_eq!(clave_maestra(&ruta, "dañada").unwrap(), k1);
}

#[test]
fn una_clave_maestra_danada_es_un_error_y_no_se_pisa() {
    let d = Carpeta::nueva();
    let ruta = d.0.join("maestra");
    fs::write(&ruta, b"corta").unwrap();
    assert_eq!(clave_maestra(&ruta, "dañada"), Err("dañada".to_string()));
    assert_eq!(fs::read(&ruta).unwrap(), b"corta");
}

#[test]
fn escribir_privado_deja_0600_y_ningun_temporal() {
    let d = Carpeta::nueva();
    let ruta = d.0.join("sub").join("conf.json");
    escribir_privado(&ruta, b"{}").unwrap();
    assert_eq!(fs::read(&ruta).unwrap(), b"{}");
    assert_eq!(fs::metadata(&ruta).unwrap().mode() & 0o777, 0o600);
    assert!(!ruta.with_extension("tmp").exists());
}
