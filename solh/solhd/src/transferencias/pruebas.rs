use super::api::*;
use super::ayudante::*;
use super::*;
use std::path::Path;

fn simuladas() -> Sistema {
    std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::ZERO))
}

#[test]
fn las_operaciones_remotas_validan_tambien_en_modo_simulado() {
    let mut datos = json!({
        "protocolo": "sftp", "servidor": "ejemplo.invalid",
        "usuario": "usuario", "ruta": "/documentos", "nombre": "proyecto"
    });
    let probar =
        |accion, datos: &Value| operar_api(accion, datos.to_string().as_bytes(), &simuladas());
    assert!(probar("crear", &datos).is_err());
    datos["huella"] = json!("SHA256:ejemplo");
    assert_eq!(probar("crear", &datos).unwrap()["ok"], true);
    datos["nuevo"] = json!("../otro");
    assert!(probar("renombrar", &datos).is_err());
    datos["nuevo"] = json!("otro proyecto");
    assert_eq!(probar("renombrar", &datos).unwrap()["ok"], true);
    assert!(probar("borrar", &datos).is_err());
    datos["carpeta"] = json!(true);
    assert_eq!(probar("borrar", &datos).unwrap()["ok"], true);
}

#[test]
fn rutas_remotas_estilo_posix() {
    assert_eq!(unir("/a/b", "c"), "/a/b/c");
    assert_eq!(unir("/a/b/", "c"), "/a/b/c");
    assert_eq!(unir(".", "c"), "./c");
    assert_eq!(unir("", "c"), "c");
    assert_eq!(
        (dirname("/a/b/c"), dirname("/c"), dirname("c")),
        ("/a/b".to_string(), "/".to_string(), String::new())
    );
    assert_eq!(basename("/a/b/c.txt"), "c.txt");
    let t = temporal_remoto("/srv/datos/archivo.txt");
    assert!(
        t.starts_with("/srv/datos/.solh-") && t.len() == "/srv/datos/.solh-".len() + 32,
        "{t}"
    );
    assert_ne!(t, temporal_remoto("/srv/datos/archivo.txt"));
}

#[test]
fn valida_campos_y_nombres() {
    let d = json!({"a": "ok", "b": "mal\nsalto", "c": 3});
    assert_eq!(campo(&d, "a", "").ok(), Some("ok".into()));
    assert_eq!(campo(&d, "z", "x").ok(), Some("x".into()));
    assert!(campo(&d, "b", "").is_err() && campo(&d, "c", "").is_err());
    for malo in ["", ".", "..", "a/b"] {
        assert!(
            nombre(&json!({"nombre": malo}), "nombre").is_err(),
            "{malo:?}"
        );
    }
    assert_eq!(
        nombre(&json!({"nombre": "foto.png"}), "nombre").ok(),
        Some("foto.png".into())
    );
}

#[test]
fn mlsd_se_lee_con_nombres_con_espacios_y_sin_cdir() {
    assert_eq!(
        leer_mlsd("type=file;size=1234;modify=20260101000000; mi archivo.txt"),
        Some(Fila {
            nombre: "mi archivo.txt".into(),
            carpeta: false,
            tamano: Some(1234)
        })
    );
    assert_eq!(
        leer_mlsd("Type=DIR;Modify=2026; Carpeta"),
        Some(Fila {
            nombre: "Carpeta".into(),
            carpeta: true,
            tamano: Some(0)
        })
    );
    assert_eq!(leer_mlsd("type=cdir;modify=1; ."), None);
    assert_eq!(leer_mlsd("type=pdir;modify=1; .."), None);
    assert_eq!(leer_mlsd("sin-formato"), None);
}

#[test]
fn las_filas_se_ordenan_filtran_y_acotan() {
    let f = |n: &str, c: bool| Fila {
        nombre: n.into(),
        carpeta: c,
        tamano: None,
    };
    let (v, t) = preparar_filas(vec![
        f("b.txt", false),
        f("Zeta", true),
        f("a.txt", false),
        f("alfa", true),
        f(".", true),
        f("..", true),
        f("x/y", false),
        f("", false),
        f("mal\nnombre", false),
    ]);
    assert_eq!(
        v.iter().map(|x| x.nombre.as_str()).collect::<Vec<_>>(),
        ["alfa", "Zeta", "a.txt", "b.txt"]
    );
    assert!(!t);
    let muchas: Vec<Fila> = (0..MAX_FILAS + 5)
        .map(|i| f(&format!("f{i:05}"), false))
        .collect();
    let (v, t) = preparar_filas(muchas);
    assert_eq!((v.len(), t), (MAX_FILAS, true));
}

#[test]
fn la_carpeta_local_debe_estar_en_la_personal() {
    let casa = std::env::temp_dir().join(format!("solh-tr-casa-{}", std::process::id()));
    let _ = fs::remove_dir_all(&casa);
    fs::create_dir_all(casa.join("Descargas")).unwrap();
    let casa = fs::canonicalize(&casa).unwrap();
    crate::entorno::con_casa(&casa, || {
        assert_eq!(
            carpeta_local(&json!({"local": casa.join("Descargas")})).ok(),
            Some(casa.join("Descargas"))
        );
        assert!(carpeta_local(&json!({"local": "/etc"})).is_err());
        assert!(carpeta_local(&json!({"local": casa.join("no-existe")})).is_err());
        fs::write(casa.join("archivo"), "x").unwrap();
        assert!(carpeta_local(&json!({"local": casa.join("archivo")})).is_err());
        assert!(carpeta_local(&json!({"local": casa.join("Descargas/../..")})).is_err());
        fs::write(casa.join("Descargas/archivo.txt"), b"contenido").unwrap();
        std::os::unix::fs::symlink(casa.join("Descargas"), casa.join("enlace")).unwrap();
        std::os::unix::fs::symlink("archivo.txt", casa.join("Descargas/enlace")).unwrap();
        let subida = |local: PathBuf, nombre: &str| {
            let datos = json!({"protocolo": "ftp", "servidor": "ejemplo.invalid", "local": local, "nombre": nombre});
            operar_api("subir", datos.to_string().as_bytes(), &simuladas())
        };
        assert_eq!(
            subida(casa.join("Descargas"), "archivo.txt").unwrap()["ok"],
            true
        );
        // reemplazar: opcional y booleano
        let con_reemplazo = |valor: Value| {
            let datos = json!({"protocolo": "ftp", "servidor": "ejemplo.invalid", "local": casa.join("Descargas"), "nombre": "archivo.txt", "reemplazar": valor});
            operar_api("subir", datos.to_string().as_bytes(), &simuladas())
        };
        assert_eq!(con_reemplazo(json!(true)).unwrap()["ok"], true);
        assert_eq!(con_reemplazo(json!(false)).unwrap()["ok"], true);
        assert!(con_reemplazo(json!("si")).is_err());
        assert!(con_reemplazo(json!(1)).is_err());
        assert!(subida(casa.join("enlace"), "archivo.txt").is_err());
        assert!(subida(casa.join("Descargas"), "enlace").is_err());
        assert!(subida(casa.clone(), "Descargas").is_err());
        assert!(subida(casa.join(".."), "archivo.txt").is_err());
    });
}

/// Servidor de mentira en memoria: guarda las carpetas creadas y los archivos subidos.
#[derive(Default)]
struct Falso {
    carpetas: Vec<String>,
    archivos: Vec<(String, Vec<u8>)>,
    falla: Option<String>,
    /// Folders that are really links.
    enlaces: Vec<String>,
    /// The server refuses to delete the links.
    enlaces_protegidos: bool,
}
impl Remoto for Falso {
    fn carpeta_real(&mut self, ruta: &str) -> R<bool> {
        Ok(!self.enlaces.iter().any(|e| e == ruta))
    }
    fn listar(&mut self, ruta: &str) -> R<(String, Vec<Fila>)> {
        let todo = self
            .carpetas
            .iter()
            .map(|c| (c.as_str(), true))
            .chain(self.archivos.iter().map(|(r, _)| (r.as_str(), false)));
        let filas = todo
            .filter(|(r, _)| dirname(r) == ruta)
            .map(|(r, carpeta)| Fila {
                nombre: basename(r).into(),
                carpeta,
                tamano: None,
            })
            .collect();
        Ok((ruta.into(), filas))
    }
    fn reemplazar(&mut self, ruta: &str, origen: &mut dyn Read) -> R<()> {
        let (_, bytes) = self
            .archivos
            .iter_mut()
            .find(|(r, _)| r == ruta)
            .ok_or("No existe.")?;
        let mut nuevos = Vec::new();
        origen.read_to_end(&mut nuevos)?;
        *bytes = nuevos;
        Ok(())
    }
    fn bajar(&mut self, ruta: &str, destino: &mut dyn Write) -> R<()> {
        let (_, bytes) = self
            .archivos
            .iter()
            .find(|(r, _)| r == ruta)
            .ok_or("No existe.")?;
        destino.write_all(bytes)?;
        Ok(())
    }
    fn subir(&mut self, ruta: &str, origen: &mut dyn Read) -> R<()> {
        if self.falla.as_deref() == Some(ruta) {
            return msg("sin espacio");
        }
        let mut v = Vec::new();
        origen.read_to_end(&mut v)?;
        self.archivos.push((ruta.into(), v));
        Ok(())
    }
    fn operar(&mut self, accion: &str, ruta: &str, _: &str, carpeta: bool) -> R<()> {
        if self.enlaces_protegidos && !carpeta && self.enlaces.iter().any(|e| e == ruta) {
            return msg("denegado");
        }
        if accion == "borrar" {
            if carpeta {
                if !self.listar(ruta)?.1.is_empty() {
                    return msg("no está vacía");
                }
                self.carpetas.retain(|c| c != ruta);
            } else {
                // A link to a folder is listed as a folder but is deleted like a file.
                let antes = self.archivos.len() + self.enlaces.len();
                self.archivos.retain(|(r, _)| r != ruta);
                if let Some(i) = self.enlaces.iter().position(|c| c == ruta) {
                    self.enlaces.remove(i);
                    self.carpetas.retain(|c| c != ruta);
                }
                if antes == self.archivos.len() + self.enlaces.len() {
                    return msg("no es un archivo");
                }
            }
            return Ok(());
        }
        assert_eq!(accion, "crear");
        if self.carpetas.iter().any(|c| c == ruta) {
            return msg("ya existe");
        }
        self.carpetas.push(ruta.into());
        Ok(())
    }
}

#[test]
fn el_avance_del_ayudante_se_anota_y_se_consulta() {
    let id = "prueba-avance-123";
    for l in [
        "ruido de una biblioteca",
        "progreso 10 100",
        "progreso x 1",
        "progreso 40 100",
    ] {
        anotar_avance(l, Some(id));
    }
    assert_eq!(
        progreso(id).ok(),
        Some(json!({ "enviados": 40, "total": 100 }))
    );
    AVANCES.lock().unwrap().retain(|a| a.id != id);
    assert_eq!(
        progreso(id).ok(),
        Some(json!({ "enviados": null, "total": null }))
    );
    assert!(progreso("corto").is_err() && progreso("con/barra/no-vale").is_err());
    // Un identificador mal formado se rechaza también en modo simulado.
    let datos = json!({ "protocolo": "ftp", "servidor": "ejemplo.com", "usuario": "u", "ruta": "/", "nombre": "a.zip", "local": "/home/x", "progreso": "../mal" });
    assert!(operar_api("subir", datos.to_string().as_bytes(), &simuladas()).is_err());
}

#[test]
fn subir_carpeta_recorre_todo_y_saltea_enlaces() {
    let base = std::env::temp_dir().join(format!("solh-tr-arbol-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("proyecto/src/vacia")).unwrap();
    fs::write(base.join("proyecto/leeme.txt"), b"hola").unwrap();
    fs::write(base.join("proyecto/src/main.rs"), b"fn main() {}").unwrap();
    fs::write(base.join("afuera.txt"), b"secreto").unwrap();
    std::os::unix::fs::symlink(base.join("afuera.txt"), base.join("proyecto/enlace.txt")).unwrap();
    std::os::unix::fs::symlink(&base, base.join("proyecto/src/enlace-carpeta")).unwrap();
    let dir = File::open(base.join("proyecto")).unwrap();
    let mut r = Falso {
        falla: Some("/srv/proyecto/src/main.rs".into()),
        ..Default::default()
    };
    let mut informe = Informe::default();
    assert!(subir_arbol(&mut r, &dir, "/srv/proyecto", "", 0, false, &mut informe).is_ok());
    assert_eq!(
        r.carpetas,
        [
            "/srv/proyecto",
            "/srv/proyecto/src",
            "/srv/proyecto/src/vacia"
        ]
    );
    assert_eq!(
        r.archivos,
        [("/srv/proyecto/leeme.txt".to_string(), b"hola".to_vec())]
    );
    assert_eq!((informe.archivos, informe.carpetas), (1, 3));
    assert_eq!(
        informe.omitidos,
        ["enlace.txt (enlace)", "src/enlace-carpeta (enlace)"]
    );
    assert_eq!(informe.errores, ["src/main.rs: sin espacio"]);
    // si la carpeta raíz no se puede crear en el servidor, no se sube nada
    let mut r = Falso {
        carpetas: vec!["/srv/proyecto".into()],
        ..Default::default()
    };
    assert!(subir_arbol(
        &mut r,
        &dir,
        "/srv/proyecto",
        "",
        0,
        false,
        &mut Informe::default()
    )
    .is_err());
    assert!(r.archivos.is_empty());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn bajar_carpeta_recorre_todo_sin_pisar_ni_salirse() {
    let base = std::env::temp_dir().join(format!("solh-tr-bajada-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let mut r = Falso {
        carpetas: vec!["/srv/p/src".into(), "/srv/p/..".into()],
        archivos: vec![
            ("/srv/p/leeme.txt".into(), b"hola".to_vec()),
            ("/srv/p/src/main.rs".into(), b"fn main() {}".to_vec()),
        ],
        ..Default::default()
    };
    let destino = base.join("p");
    let mut informe = Informe::default();
    assert!(bajar_arbol(&mut r, "/srv/p", &destino, "", 0, &mut informe).is_ok());
    assert_eq!(fs::read(destino.join("leeme.txt")).unwrap(), b"hola");
    assert_eq!(
        fs::read(destino.join("src/main.rs")).unwrap(),
        b"fn main() {}"
    );
    assert_eq!((informe.archivos, informe.carpetas), (2, 2), "{informe:?}");
    assert!(informe.errores.is_empty(), "{informe:?}");
    assert_eq!(
        fs::read_dir(&base).unwrap().count(),
        1,
        "nada fuera del destino ni temporales"
    );
    // Ni la carpeta ni un archivo que ya están se pisan.
    fs::write(destino.join("leeme.txt"), b"mio").unwrap();
    assert!(bajar_arbol(&mut r, "/srv/p", &destino, "", 0, &mut Informe::default()).is_err());
    assert!(bajar_archivo(&mut r, "/srv/p/leeme.txt", &destino.join("leeme.txt")).is_err());
    assert_eq!(fs::read(destino.join("leeme.txt")).unwrap(), b"mio");
    // Una descarga que falla no deja el archivo a medias.
    assert!(bajar_archivo(&mut r, "/srv/p/no-existe", &base.join("x")).is_err());
    assert_eq!(fs::read_dir(&base).unwrap().count(), 1);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn bajar_solo_a_la_carpeta_personal() {
    let casa = std::env::temp_dir().join(format!("solh-tr-casa3-{}", std::process::id()));
    let _ = fs::remove_dir_all(&casa);
    fs::create_dir_all(&casa).unwrap();
    let casa = fs::canonicalize(&casa).unwrap();
    crate::entorno::con_casa(&casa, || {
        let bajada = |accion: &str, local: &str, nombre: &str| {
            let datos = json!({"protocolo": "ftp", "servidor": "ejemplo.invalid", "ruta": "/", "local": local, "nombre": nombre, "progreso": "prueba-bajada-1"});
            operar_api(accion, datos.to_string().as_bytes(), &simuladas())
        };
        for accion in ["bajar", "bajar_carpeta"] {
            assert_eq!(
                bajada(accion, casa.to_str().unwrap(), "a").unwrap()["ok"],
                true
            );
            assert!(bajada(accion, "/etc", "a").is_err());
            assert!(bajada(accion, casa.to_str().unwrap(), "..").is_err());
        }
    });
    let _ = fs::remove_dir_all(&casa);
}

#[test]
fn subir_carpeta_valida_el_origen() {
    let casa = std::env::temp_dir().join(format!("solh-tr-casa2-{}", std::process::id()));
    let _ = fs::remove_dir_all(&casa);
    fs::create_dir_all(casa.join("Proyecto")).unwrap();
    fs::write(casa.join("archivo.txt"), "x").unwrap();
    std::os::unix::fs::symlink(casa.join("Proyecto"), casa.join("enlace")).unwrap();
    let casa = fs::canonicalize(&casa).unwrap();
    crate::entorno::con_casa(&casa, || {
        let subida = |nombre: &str| {
            let datos = json!({"protocolo": "ftp", "servidor": "ejemplo.invalid", "local": casa, "nombre": nombre});
            operar_api("subir_carpeta", datos.to_string().as_bytes(), &simuladas())
        };
        assert_eq!(subida("Proyecto").unwrap()["ok"], true);
        assert!(
            subida("archivo.txt").is_err(),
            "un archivo no es una carpeta"
        );
        assert!(subida("enlace").is_err(), "no se sigue un enlace");
        assert!(subida("..").is_err());
    });
}

#[test]
fn peticiones_invalidas_dan_errores_claros_sin_conectar() {
    for (d, esperado) in [
        (
            json!({"protocolo": "ftp", "servidor": ""}),
            "servidor válido",
        ),
        (
            json!({"protocolo": "ftp", "servidor": "a b"}),
            "servidor válido",
        ),
        (
            json!({"protocolo": "ftp", "servidor": "h", "puerto": 70000}),
            "puerto",
        ),
        (
            json!({"protocolo": "ftp", "servidor": "h", "puerto": "21"}),
            "puerto",
        ),
        (json!({"protocolo": "gopher", "servidor": "h"}), "Protocolo"),
        (
            json!({"protocolo": "sftp", "servidor": "h", "usuario": ""}),
            "usuario",
        ),
    ] {
        match conectar(&d) {
            Err(Fallo::Msg(m)) => assert!(m.contains(esperado), "{d}: {m}"),
            Err(Fallo::Huella(_)) => panic!("{d}"),
            Ok(_) => panic!("{d}: no debería conectar"),
        }
    }
}

#[test]
fn editar_texto_remoto_conserva_formato_y_detecta_conflictos() {
    let ruta = "/archivo.txt";
    let mut remoto = Falso {
        archivos: vec![(ruta.into(), b"\xef\xbb\xbfprimera\r\n".to_vec())],
        ..Default::default()
    };
    let leido = texto::editar("leer_texto", &mut remoto, ruta, &json!({}))
        .ok()
        .unwrap();
    assert_eq!(leido["contenido"], "primera\n");
    assert_eq!(leido["fin_linea"], "CRLF");
    assert_eq!(leido["bom"], true);
    let datos = json!({ "texto": "segunda\n", "fin_linea": leido["fin_linea"], "bom": leido["bom"], "version": leido["version"] });
    let guardado = texto::editar("guardar_texto", &mut remoto, ruta, &datos)
        .ok()
        .unwrap();
    assert_eq!(guardado["ok"], true);
    assert_eq!(remoto.archivos[0].1, b"\xef\xbb\xbfsegunda\r\n");
    let conflicto = texto::editar("guardar_texto", &mut remoto, ruta, &datos)
        .ok()
        .unwrap();
    assert_eq!(
        conflicto,
        json!({ "conflicto": true, "version_actual": guardado["version"] })
    );
}

#[test]
fn guardar_texto_remoto_admite_mas_que_el_json_de_control() {
    let mut datos = json!({ "protocolo": "ftp", "servidor": "ejemplo.com", "ruta": "/", "nombre": "a.txt", "texto": "a".repeat(4097) });
    assert!(operar_api("guardar_texto", datos.to_string().as_bytes(), &simuladas()).is_ok());
    datos["texto"] = json!("a".repeat(2 * 1024 * 1024 + 1));
    assert!(operar_api("guardar_texto", datos.to_string().as_bytes(), &simuladas()).is_err());
}

/// Carpeta de prueba recién creada, propia de cada test.
fn carpeta_de_prueba(nombre: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("solh-tr-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Lo que "baja" el servidor en estas pruebas: un archivo con `contenido`, o una carpeta con `nuevo.txt` y `comun.txt`.
fn bajada_de_prueba(contenido: &'static str, carpeta: bool) -> impl FnOnce(&Path) -> R<()> {
    move |destino: &Path| {
        if carpeta {
            fs::create_dir(destino)?;
            fs::write(destino.join("nuevo.txt"), contenido)?;
            fs::write(destino.join("comun.txt"), contenido)?;
        } else {
            fs::write(destino, contenido)?;
        }
        Ok(())
    }
}

#[test]
fn bajar_sin_colision_no_pisa_lo_que_ya_existe() {
    let dir = carpeta_de_prueba("colision-fallar");
    fs::write(dir.join("a.txt"), "viejo").unwrap();
    assert!(bajar_con_colision(
        &dir.join("a.txt"),
        Colision::Fallar,
        bajar_archivo_si_no_existe
    )
    .is_err());
    assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "viejo");
    let _ = fs::remove_dir_all(&dir);
}

/// Como `bajar_archivo`: falla si el destino ya existe.
fn bajar_archivo_si_no_existe(destino: &Path) -> R<()> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destino)?
        .write_all(b"nuevo")?;
    Ok(())
}

#[test]
fn bajar_conservando_ambos_usa_un_nombre_libre() {
    let dir = carpeta_de_prueba("colision-conservar");
    fs::write(dir.join("a.txt"), "viejo").unwrap();
    bajar_con_colision(
        &dir.join("a.txt"),
        Colision::Conservar,
        bajada_de_prueba("nuevo", false),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "viejo");
    assert_eq!(fs::read_to_string(dir.join("a (2).txt")).unwrap(), "nuevo");
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        2,
        "no queda la carpeta temporal"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bajar_reemplazando_pisa_archivos_y_combina_carpetas() {
    let dir = carpeta_de_prueba("colision-reemplazar");
    fs::write(dir.join("a.txt"), "viejo").unwrap();
    bajar_con_colision(
        &dir.join("a.txt"),
        Colision::Reemplazar,
        bajada_de_prueba("nuevo", false),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "nuevo");

    fs::create_dir(dir.join("coperativa")).unwrap();
    fs::write(dir.join("coperativa/comun.txt"), "viejo").unwrap();
    fs::write(dir.join("coperativa/solo-local.txt"), "local").unwrap();
    bajar_con_colision(
        &dir.join("coperativa"),
        Colision::Reemplazar,
        bajada_de_prueba("nuevo", true),
    )
    .unwrap();
    assert_eq!(
        fs::read_to_string(dir.join("coperativa/comun.txt")).unwrap(),
        "nuevo"
    );
    assert_eq!(
        fs::read_to_string(dir.join("coperativa/nuevo.txt")).unwrap(),
        "nuevo"
    );
    assert_eq!(
        fs::read_to_string(dir.join("coperativa/solo-local.txt")).unwrap(),
        "local",
        "lo que solo está en la carpeta local se queda"
    );
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        2,
        "no queda la carpeta temporal"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn una_bajada_fallida_no_toca_lo_que_ya_estaba() {
    let dir = carpeta_de_prueba("colision-fallida");
    fs::write(dir.join("a.txt"), "viejo").unwrap();
    let r = bajar_con_colision(&dir.join("a.txt"), Colision::Reemplazar, |_| {
        msg("se cortó la conexión")
    });
    assert!(r.is_err());
    assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "viejo");
    assert_eq!(
        fs::read_dir(&dir).unwrap().count(),
        1,
        "no queda la carpeta temporal"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn la_colision_de_una_bajada_se_valida() {
    assert_eq!(Colision::de(&json!({})).unwrap(), Colision::Fallar);
    assert_eq!(
        Colision::de(&json!({"colision": "conservar"})).unwrap(),
        Colision::Conservar
    );
    assert_eq!(
        Colision::de(&json!({"colision": "reemplazar"})).unwrap(),
        Colision::Reemplazar
    );
    assert!(Colision::de(&json!({"colision": "borrar"})).is_err());
    let casa = carpeta_de_prueba("colision-api");
    let casa = fs::canonicalize(&casa).unwrap();
    crate::entorno::con_casa(&casa, || {
        let bajada = |colision: Value| {
            let datos = json!({"protocolo": "ftp", "servidor": "ejemplo.invalid", "ruta": "/", "local": casa, "nombre": "a", "colision": colision});
            operar_api("bajar_carpeta", datos.to_string().as_bytes(), &simuladas())
        };
        assert_eq!(bajada(json!("reemplazar")).unwrap()["ok"], true);
        assert!(bajada(json!("borrar")).is_err());
    });
    let _ = fs::remove_dir_all(&casa);
}

#[test]
fn los_fallos_de_transferencia_se_mapean_a_la_api() {
    let e: crate::error::Error = Fallo::Msg("sin conexión".into()).into();
    assert_eq!((e.codigo(), e.mensaje()), (400, "sin conexión"));
    let e: crate::error::Error = Fallo::Huella("abc".into()).into();
    assert_eq!((e.codigo(), e.mensaje()), (400, "Huella SFTP no válida."));
}

#[test]
fn subir_carpeta_combina_con_la_que_ya_existe() {
    let base = std::env::temp_dir().join(format!("solh-tr-combinar-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("proyecto/src")).unwrap();
    fs::write(base.join("proyecto/leeme.txt"), b"nuevo").unwrap();
    fs::write(base.join("proyecto/otro.txt"), b"otro").unwrap();
    fs::write(base.join("proyecto/src/main.rs"), b"fn main() {}").unwrap();
    fs::write(base.join("proyecto/choca"), b"archivo").unwrap();
    let dir = File::open(base.join("proyecto")).unwrap();
    // en el servidor ya están la carpeta, leeme.txt y src/; «choca» es una carpeta allá
    let servidor = || Falso {
        carpetas: vec![
            "/srv/proyecto".into(),
            "/srv/proyecto/src".into(),
            "/srv/proyecto/choca".into(),
        ],
        archivos: vec![("/srv/proyecto/leeme.txt".into(), b"viejo".to_vec())],
        ..Default::default()
    };
    let contenido = |r: &Falso, ruta: &str| {
        r.archivos
            .iter()
            .find(|(x, _)| x == ruta)
            .map(|(_, b)| b.clone())
    };

    // reemplazar: pisa leeme.txt, sube lo nuevo y no vuelve a crear las carpetas que ya estaban
    let mut r = servidor();
    let mut informe = Informe::combinando(Combinar::Reemplazar);
    assert!(subir_arbol(&mut r, &dir, "/srv/proyecto", "", 0, true, &mut informe).is_ok());
    assert_eq!(
        contenido(&r, "/srv/proyecto/leeme.txt"),
        Some(b"nuevo".to_vec())
    );
    assert_eq!(
        contenido(&r, "/srv/proyecto/otro.txt"),
        Some(b"otro".to_vec())
    );
    assert_eq!(
        contenido(&r, "/srv/proyecto/src/main.rs"),
        Some(b"fn main() {}".to_vec())
    );
    assert_eq!(r.carpetas.len(), 3, "no se crean de nuevo");
    assert_eq!(
        (informe.archivos, informe.carpetas, informe.repetidos),
        (3, 0, 0)
    );
    assert_eq!(
        informe.errores,
        ["choca: ya hay una carpeta con ese nombre en el servidor"]
    );

    // omitir: deja leeme.txt como estaba y sube solo lo nuevo
    let mut r = servidor();
    let mut informe = Informe::combinando(Combinar::Omitir);
    assert!(subir_arbol(&mut r, &dir, "/srv/proyecto", "", 0, true, &mut informe).is_ok());
    assert_eq!(
        contenido(&r, "/srv/proyecto/leeme.txt"),
        Some(b"viejo".to_vec())
    );
    assert_eq!(
        contenido(&r, "/srv/proyecto/otro.txt"),
        Some(b"otro".to_vec())
    );
    assert_eq!((informe.archivos, informe.repetidos), (2, 1));

    // el valor que llega de la interfaz
    assert_eq!(Combinar::de(&json!({})).unwrap(), Combinar::No);
    assert_eq!(
        Combinar::de(&json!({"combinar": "reemplazar"})).unwrap(),
        Combinar::Reemplazar
    );
    assert_eq!(
        Combinar::de(&json!({"combinar": "omitir"})).unwrap(),
        Combinar::Omitir
    );
    assert!(Combinar::de(&json!({"combinar": "borrar"})).is_err());
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn una_subida_cancelada_deja_de_leer_y_no_se_publica() {
    let carpeta = carpeta_de_prueba("cancelar");
    let (origen, marca) = (carpeta.join("a.txt"), carpeta.join("marca"));
    std::fs::write(&origen, "datos").unwrap();
    vigilar_cancelacion(Some(marca.clone()));
    assert!(comprobar_cancelacion().is_ok());
    std::fs::write(&marca, "").unwrap();
    let mut leido = Vec::new();
    Contado(&mut File::open(&origen).unwrap())
        .read_to_end(&mut leido)
        .unwrap();
    assert!(leido.is_empty());
    assert!(comprobar_cancelacion().is_err());
    vigilar_cancelacion(None);
    std::fs::remove_dir_all(carpeta).unwrap();
}

#[test]
fn borrar_una_carpeta_elimina_su_contenido_sin_seguir_enlaces() {
    let mut remoto = Falso {
        carpetas: vec![
            "/srv/p".into(),
            "/srv/p/sub".into(),
            "/srv/p/enlace".into(),
            "/srv/q".into(),
        ],
        archivos: vec![
            ("/srv/p/a.txt".into(), vec![]),
            ("/srv/p/sub/b.txt".into(), vec![]),
            ("/srv/p/enlace/ajeno.txt".into(), vec![]),
            ("/srv/q/c.txt".into(), vec![]),
        ],
        enlaces: vec!["/srv/p/enlace".into()],
        ..Falso::default()
    };
    borrar_entrada(&mut remoto, "/srv/p", true, 0).unwrap();
    assert_eq!(remoto.carpetas, vec!["/srv/q".to_owned()]);
    let quedan: Vec<&str> = remoto.archivos.iter().map(|(r, _)| r.as_str()).collect();
    assert_eq!(quedan, vec!["/srv/p/enlace/ajeno.txt", "/srv/q/c.txt"]);
}

#[test]
fn borrar_no_entra_en_un_enlace_que_el_servidor_no_deja_eliminar() {
    let mut remoto = Falso {
        carpetas: vec!["/srv/p".into(), "/srv/p/enlace".into()],
        archivos: vec![("/srv/p/enlace/ajeno.txt".into(), vec![])],
        enlaces: vec!["/srv/p/enlace".into()],
        enlaces_protegidos: true,
        ..Falso::default()
    };
    assert!(borrar_entrada(&mut remoto, "/srv/p", true, 0).is_err());
    assert_eq!(remoto.archivos.len(), 1, "lo enlazado no se toca");
    assert_eq!(remoto.carpetas.len(), 2);
}

#[test]
fn un_list_distingue_carpetas_de_enlaces() {
    let lineas: Vec<String> = [
        "drwxr-xr-x    2 ftp      ftp          4096 Jan 01 10:00 mi carpeta",
        "lrwxrwxrwx    1 ftp      ftp            13 Jan 01 10:00 enlace -> /data/project",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(carpeta_en_list(&lineas, "mi carpeta"), Some(true));
    assert_eq!(carpeta_en_list(&lineas, "enlace"), Some(false));
    assert_eq!(carpeta_en_list(&lineas, "otra"), None);
}

#[test]
fn una_subida_cancelada_conserva_lo_que_ya_llego() {
    assert!(tolerar_cancelacion(msg("Subida cancelada."), true).is_ok());
    assert!(tolerar_cancelacion(msg("falló"), false).is_err());
}
