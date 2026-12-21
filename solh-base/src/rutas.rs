//! Dónde puede escribir y trabajar SOLH en nombre del usuario. Es una sola regla para `solhd` y los complementos.
use std::fs;
use std::path::{Path, PathBuf};

/// La carpeta que Equipos enlazados comparte (`~/Compartido` es un enlace a ella, por eso cuenta como parte de la carpeta personal). Se la permite
/// por su ruta exacta, y nada más de `/srv/solh-compartido` (ni la carpeta misma, que no se puede borrar ni renombrar desde Archivos: eso exige
/// poder escribir en su padre).
pub const CARPETA_COMPARTIDA: &str = "/srv/solh-compartido/Compartido";

/// Para modificar archivos: la carpeta personal (con `~/Compartido`) y las unidades montadas a nombre del usuario. Recibe una ruta canónica.
pub fn escribible(ruta: &Path) -> bool {
    ruta.starts_with(CARPETA_COMPARTIDA) || carpeta_de_trabajo(ruta)
}

/// Para agentes, git y Docker: la carpeta personal y las unidades montadas a nombre del usuario. Recibe una ruta canónica.
pub fn carpeta_de_trabajo(ruta: &Path) -> bool {
    // La carpeta personal se compara canonizada, como la ruta: puede estar detrás de un enlace.
    let en_casa = crate::entorno::casa()
        .and_then(|c| fs::canonicalize(c).ok())
        .is_some_and(|c| ruta.starts_with(c));
    if en_casa {
        return true;
    }
    let Ok(usuario) = std::env::var("USER") else {
        return false;
    };
    if usuario.is_empty() || usuario == "." || usuario == ".." || usuario.contains(['/', '\0']) {
        return false;
    }
    fs::read_to_string("/proc/self/mountinfo")
        .is_ok_and(|montajes| en_unidad(ruta, &usuario, &montajes))
}

/// ¿Está dentro de algo montado bajo `/media/<usuario>` o `/run/media/<usuario>`? El punto donde se montan las unidades no cuenta.
fn en_unidad(ruta: &Path, usuario: &str, montajes: &str) -> bool {
    let puntos = [
        Path::new("/media").join(usuario),
        Path::new("/run/media").join(usuario),
    ];
    montajes
        .lines()
        .filter_map(punto_de_montaje)
        .any(|montaje| {
            let montaje = PathBuf::from(montaje);
            puntos
                .iter()
                .any(|padre| montaje != *padre && montaje.starts_with(padre))
                && ruta.starts_with(montaje)
        })
}

/// Devuelve el quinto campo de una línea de mountinfo con los escapes del kernel resueltos.
pub fn punto_de_montaje(linea: &str) -> Option<String> {
    let campo = linea.split_whitespace().nth(4)?;
    Some(
        campo
            .replace("\\040", " ")
            .replace("\\011", "\t")
            .replace("\\012", "\n")
            .replace("\\134", "\\"),
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_las_unidades_montadas_del_usuario() {
        let montajes = "1 1 8:1 / /media/ana/MI\\040USB rw - vfat a rw\n\
                        2 1 8:2 / /media/beto/disco rw - vfat b rw\n\
                        3 1 8:3 / /media/ana rw - tmpfs c rw\n\
                        4 1 8:4 / /mnt/ana/datos rw - ext4 d rw\n";
        let entra = |r: &str| en_unidad(Path::new(r), "ana", montajes);
        assert!(entra("/media/ana/MI USB/a"));
        assert!(!entra("/media/beto/disco/a"), "unidad de otro usuario");
        assert!(!entra("/media/ana"), "el punto de las unidades");
        assert!(!entra("/media/ana/sin-montar/a"));
        assert!(!entra("/mnt/ana/datos/a"));
        assert!(!entra("/etc/passwd"));
    }

    #[test]
    fn la_carpeta_personal_detras_de_un_enlace_cuenta_y_la_compartida_solo_para_escribir() {
        let base = std::env::temp_dir().join(format!("solh-base-casa-{}", std::process::id()));
        let real = base.join("var-home");
        fs::create_dir_all(real.join("proyecto")).unwrap();
        std::os::unix::fs::symlink(&real, base.join("home")).unwrap();
        let proyecto = fs::canonicalize(real.join("proyecto")).unwrap();
        let dentro = crate::entorno::con_casa(&base.join("home"), || carpeta_de_trabajo(&proyecto));
        let _ = fs::remove_dir_all(&base);
        assert!(dentro);
        assert!(!carpeta_de_trabajo(Path::new("/etc")) && !escribible(Path::new("/etc")));
        let compartida = Path::new(CARPETA_COMPARTIDA).join("a");
        assert!(escribible(&compartida) && !carpeta_de_trabajo(&compartida));
    }
}
