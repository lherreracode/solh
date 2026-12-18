//! Lo que corre en el proceso ayudante (`solhd --ayudante transferencias ACCION`): conecta y hace la operación.
use super::*;

/// Quita lo que no se puede mostrar o no es un nombre real, ordena (carpetas primero, sin distinguir mayúsculas) y acota.
pub fn preparar_filas(mut filas: Vec<Fila>) -> (Vec<Fila>, bool) {
    filas.retain(|f| {
        !f.nombre.is_empty()
            && f.nombre != "."
            && f.nombre != ".."
            && !f.nombre.contains(['/', '\r', '\n', '\0'])
    });
    let mut ordenadas: Vec<_> = filas
        .into_iter()
        .map(|fila| {
            let clave = (!fila.carpeta, fila.nombre.to_lowercase());
            (clave, fila)
        })
        .collect();
    ordenadas.sort_by(|a, b| a.0.cmp(&b.0));
    let mut filas: Vec<_> = ordenadas.into_iter().map(|(_, fila)| fila).collect();
    let truncada = filas.len() > MAX_FILAS;
    filas.truncate(MAX_FILAS);
    (filas, truncada)
}

pub fn operar(accion: &str, datos: &Value) -> R<Value> {
    let ruta = {
        let r = campo(datos, "ruta", ".")?;
        if r.is_empty() {
            ".".to_string()
        } else {
            r
        }
    };
    let origen = (accion == "subir")
        .then(|| archivo_para_subir(datos))
        .transpose()?;
    let carpeta_origen = (accion == "subir_carpeta")
        .then(|| carpeta_para_subir(datos))
        .transpose()?;
    let mut remoto = conectar(datos)?;
    if accion == "listar" {
        let (directorio, filas) = remoto.listar(&ruta)?;
        let (filas, truncada) = preparar_filas(filas);
        let mut r = json!({ "ruta": directorio, "filas": filas.iter().map(|f| json!({"nombre": f.nombre, "carpeta": f.carpeta, "tamano": f.tamano})).collect::<Vec<_>>(), "truncada": truncada });
        // Un servidor aceptado por known_hosts no pasa por la confirmación: se devuelve su huella para que la interfaz la fije.
        if let Some(h) = remoto.huella() {
            r["huella"] = json!(h);
        }
        return Ok(r);
    }
    let archivo = nombre(datos, "nombre")?;
    let objetivo = unir(&ruta, &archivo);
    if matches!(accion, "leer_texto" | "guardar_texto") {
        return texto::editar(accion, remoto.as_mut(), &objetivo, datos);
    }
    match accion {
        "subir" => {
            let mut origen = origen.ok_or("Falta el archivo local.")?;
            TOTAL.store(origen.metadata()?.len(), Ordering::Relaxed);
            avisar(true);
            // Sin `reemplazar`, un archivo que ya existe en el servidor no se pisa; con él, sí (lo decidió el usuario archivo por archivo).
            if reemplaza(datos)? {
                remoto.reemplazar(&objetivo, &mut Contado(&mut origen))?;
            } else {
                remoto.subir(&objetivo, &mut Contado(&mut origen))?;
            }
            avisar(true);
        }
        "subir_carpeta" => {
            let dir = carpeta_origen.ok_or("Falta la carpeta local.")?;
            // Si en el servidor ya hay algo con ese nombre, solo se sigue cuando el usuario eligió combinar, y solo con una carpeta.
            let combinar = Combinar::de(datos)?;
            let (_, filas) = remoto.listar(&ruta)?;
            let previo = filas.iter().find(|f| f.nombre == archivo);
            match previo {
                Some(f) if !f.carpeta => {
                    return Err(Fallo::Msg(format!("Ya hay un archivo «{archivo}» en el servidor: no se puede combinar con una carpeta.")));
                }
                Some(_) if combinar == Combinar::No => {
                    return Err(Fallo::Msg(format!("Ya existe «{archivo}» en el servidor. Renombralo o elegí otra carpeta de destino.")));
                }
                _ => {}
            }
            TOTAL.store(tamano_arbol(&dir, 0, &mut 0), Ordering::Relaxed);
            avisar(true);
            let mut informe = Informe::combinando(combinar);
            let subida = subir_arbol(
                remoto.as_mut(),
                &dir,
                &objetivo,
                "",
                0,
                previo.is_some(),
                &mut informe,
            );
            tolerar_cancelacion(subida, comprobar_cancelacion().is_err())?;
            return Ok(
                json!({ "ok": true, "archivos": informe.archivos, "carpetas": informe.carpetas, "repetidos": informe.repetidos, "omitidos": informe.omitidos, "errores": informe.errores }),
            );
        }
        "bajar" => {
            let colision = Colision::de(datos)?;
            let local = carpeta_local(datos)?.join(&archivo);
            avisar(true);
            bajar_con_colision(&local, colision, |destino| {
                bajar_archivo(remoto.as_mut(), &objetivo, destino)
            })?;
            avisar(true);
        }
        "bajar_carpeta" => {
            let colision = Colision::de(datos)?;
            let local = carpeta_local(datos)?.join(&archivo);
            avisar(true);
            let mut informe = Informe::default();
            bajar_con_colision(&local, colision, |destino| {
                bajar_arbol(remoto.as_mut(), &objetivo, destino, "", 0, &mut informe)
            })?;
            return Ok(
                json!({ "ok": true, "archivos": informe.archivos, "carpetas": informe.carpetas, "omitidos": informe.omitidos, "errores": informe.errores }),
            );
        }
        "borrar" => {
            // Absolute path: deleting a folder moves the FTP working directory around.
            let objetivo = unir(&remoto.listar(&ruta)?.0, &archivo);
            let carpeta = datos.get("carpeta") == Some(&Value::Bool(true));
            borrar_entrada(remoto.as_mut(), &objetivo, carpeta, 0)?;
        }
        "crear" | "renombrar" => {
            let otro = if accion == "renombrar" {
                unir(&ruta, &nombre(datos, "nuevo")?)
            } else {
                String::new()
            };
            remoto.operar(
                accion,
                &objetivo,
                &otro,
                datos.get("carpeta") == Some(&Value::Bool(true)),
            )?;
        }
        _ => return msg("Operación no admitida."),
    }
    Ok(json!({ "ok": true }))
}

/// A cancelled folder upload is not a failure: its report says what already reached the server.
pub(super) fn tolerar_cancelacion(subida: R<()>, cancelada: bool) -> R<()> {
    if cancelada {
        Ok(())
    } else {
        subida
    }
}

/// Deepest folder tree a remote delete walks.
const MAX_NIVELES_BORRADO: usize = 64;

/// Deletes a remote file, or a folder with everything inside. What is listed as a folder is first deleted as a file: a link to a folder goes
/// away like that, without touching what it points to.
pub(super) fn borrar_entrada(
    remoto: &mut dyn Remoto,
    ruta: &str,
    carpeta: bool,
    niveles: usize,
) -> R<()> {
    if !carpeta {
        return remoto.operar("borrar", ruta, "", false);
    }
    if remoto.operar("borrar", ruta, "", false).is_ok() {
        return Ok(());
    }
    if !remoto.carpeta_real(ruta)? {
        return Err(Fallo::Msg(format!(
            "«{ruta}» es un enlace y el servidor no deja eliminarlo: su contenido no se toca."
        )));
    }
    if niveles >= MAX_NIVELES_BORRADO {
        return msg("La carpeta tiene demasiados niveles para eliminarla.");
    }
    let (_, filas) = remoto.listar(ruta)?;
    for f in preparar_filas_para_borrar(filas) {
        borrar_entrada(remoto, &unir(ruta, &f.nombre), f.carpeta, niveles + 1)?;
    }
    remoto.operar("borrar", ruta, "", true)
}

/// Only real names: never `.`, `..` or something that is a path.
fn preparar_filas_para_borrar(mut filas: Vec<Fila>) -> Vec<Fila> {
    filas.retain(|f| {
        !matches!(f.nombre.as_str(), "" | "." | "..") && !f.nombre.contains(['/', '\r', '\n', '\0'])
    });
    filas
}

/// `solhd --ayudante transferencias ACCION`: petición por la entrada estándar, respuesta JSON por la salida.
pub fn ayudante(args: &[String]) -> i32 {
    let mut entrada = String::new();
    let accion = args.first().map_or("", String::as_str);
    let limite = if accion == "guardar_texto" {
        texto::MAX_PETICION_TEXTO
    } else {
        64 * 1024
    };
    let leida = std::io::stdin()
        .take(limite as u64)
        .read_to_string(&mut entrada);
    let r = (|| -> R<Value> {
        leida?;
        let datos: Value =
            serde_json::from_str(&entrada).map_err(|_| Fallo::Msg("Petición no válida.".into()))?;
        INFORMAR.store(true, Ordering::Relaxed);
        if accion.starts_with("subir") {
            let id = datos.get("progreso").and_then(Value::as_str);
            vigilar_cancelacion(id.filter(|id| id_valido(id)).map(marca_de_cancelacion));
        }
        operar(accion, &datos)
    })();
    println!(
        "{}",
        match r {
            Ok(v) => v,
            Err(Fallo::Huella(h)) => json!({ "huella_servidor": h }),
            Err(Fallo::Msg(m)) =>
                json!({ "error": if m.is_empty() { "La operación no se completó.".to_string() } else { m } }),
        }
    );
    0
}
