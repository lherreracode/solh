//! Un movimiento entre discos aparta el original en una carpeta oculta hasta publicar la copia. Si el servicio muere en el medio, el original
//! quedaría escondido: cada apartado se anota en `~/.local/state/solh/movimientos` y al arrancar se devuelve a su sitio.
use super::*;
use std::os::unix::ffi::OsStringExt;

pub(crate) fn registro() -> Option<PathBuf> {
    let base = crate::entorno::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| crate::entorno::casa().map(|c| c.join(".local/state")))?;
    Some(base.join("solh/movimientos"))
}

/// Anota que `apartado` es `origen`. Devuelve la nota, que se borra al terminar. Si no se puede escribir (disco lleno), el movimiento sigue
/// igual: mover archivos a otro disco es justamente la forma de hacer lugar.
pub(super) fn anotar(registro: &Path, apartado: &Path, origen: &Path) -> Option<PathBuf> {
    let id = SIGUIENTE.fetch_add(1, Ordering::Relaxed);
    let nota = registro.join(format!("{}-{id}", std::process::id()));
    let mut datos = apartado.as_os_str().as_bytes().to_vec();
    datos.push(0); // una ruta nunca contiene NUL
    datos.extend_from_slice(origen.as_os_str().as_bytes());
    fs::create_dir_all(registro)
        .and_then(|()| fs::write(&nota, datos))
        .ok()?;
    Some(nota)
}

/// ¿La nota es de otro `solhd` que sigue en marcha? Entonces su movimiento no está interrumpido.
fn en_curso(nota: &Path) -> bool {
    let pid = nota
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.split('-').next())
        .and_then(|n| n.parse::<u32>().ok());
    pid.is_some_and(|p| {
        p != std::process::id()
            && fs::read_to_string(format!("/proc/{p}/comm")).is_ok_and(|c| c.trim() == "solhd")
    })
}

/// Devuelve a su sitio los originales de movimientos interrumpidos. No pisa nada: si el nombre ya está ocupado, o el disco no está montado,
/// el original y su nota se quedan donde están para otro arranque.
pub(crate) fn recuperar(registro: &Path) {
    let Ok(notas) = fs::read_dir(registro) else {
        return;
    };
    for nota in notas.flatten().map(|e| e.path()) {
        if en_curso(&nota) {
            continue;
        }
        let Ok(mut datos) = fs::read(&nota) else {
            continue;
        };
        let Some(corte) = datos.iter().position(|b| *b == 0) else {
            let _ = fs::remove_file(&nota);
            continue;
        };
        let origen = PathBuf::from(std::ffi::OsString::from_vec(datos.split_off(corte + 1)));
        datos.pop();
        let apartado = PathBuf::from(std::ffi::OsString::from_vec(datos));
        let Some(carpeta) = apartado.parent() else {
            continue;
        };
        if fs::symlink_metadata(&apartado).is_err() {
            // Sin la carpeta madre puede ser un disco sin montar: se conserva la nota.
            if carpeta.parent().is_some_and(Path::exists) && !carpeta.exists() {
                let _ = fs::remove_file(&nota);
            }
            continue;
        }
        match renombrar_sin_pisar(&apartado, &origen) {
            Ok(()) => {
                eprintln!(
                    "solhd: recuperado un movimiento interrumpido: {}",
                    origen.display()
                );
                let _ = fs::remove_dir(carpeta);
                let _ = fs::remove_file(&nota);
            }
            Err(e) => eprintln!(
                "solhd: un movimiento interrumpido dejó el original en {}: {e}",
                apartado.display()
            ),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_original_apartado_vuelve_a_su_sitio_sin_pisar_nada() {
        let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
        let registro = area.0.join("registro");
        let apartar = |nombre: &str| {
            let origen = area.0.join(nombre);
            let carpeta = area.0.join(format!("apartado-{nombre}"));
            fs::create_dir(&carpeta).unwrap();
            fs::write(carpeta.join(nombre), "original").unwrap();
            anotar(&registro, &carpeta.join(nombre), &origen).unwrap();
            (origen, carpeta)
        };
        let (libre, carpeta_libre) = apartar("libre");
        let (ocupado, carpeta_ocupada) = apartar("ocupado");
        fs::write(&ocupado, "otro").unwrap();

        recuperar(&registro);

        assert_eq!(fs::read_to_string(&libre).unwrap(), "original");
        assert!(!carpeta_libre.exists());
        assert_eq!(fs::read_to_string(&ocupado).unwrap(), "otro");
        assert!(carpeta_ocupada.join("ocupado").exists());
        assert_eq!(fs::read_dir(&registro).unwrap().count(), 1);
    }
}
