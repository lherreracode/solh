use super::*;

/// El equipo de ejemplo, pero sin ser el USB en vivo.
struct SinUsb;
impl crate::lecturas::Lecturas for SinUsb {
    fn hardware(&self) -> crate::lecturas::Hardware {
        crate::lecturas::LecturasSimuladas.hardware()
    }
    fn usb_en_vivo(&self) -> bool {
        false
    }
    fn indices_apt(&self) -> bool {
        true
    }
    fn es_bloque(&self, r: &Path) -> bool {
        crate::lecturas::LecturasSimuladas.es_bloque(r)
    }
    fn sysfs_de_bloque(&self, n: &str) -> Option<PathBuf> {
        crate::lecturas::LecturasSimuladas.sysfs_de_bloque(n)
    }
}

fn reales() -> crate::ordenes::Sistema {
    std::sync::Arc::new(crate::ordenes::Reales)
}

fn tarea() -> Trabajo {
    Trabajo {
        cancelar: AtomicBool::new(false),
        progreso: AtomicU64::new(0),
        total: AtomicU64::new(0),
        entradas: AtomicU64::new(0),
        actual: Mutex::new(String::new()),
        resultado: Mutex::new(None),
    }
}

#[test]
fn version_de_yt_dlp() {
    use super::descarga::version_de;
    assert_eq!(version_de("2026.10.26\n"), Some((2026, 10, 26)));
    assert_eq!(version_de("2025.11.12.1"), Some((2025, 11, 12)));
    assert!(version_de("2025.04.30").unwrap() < (2025, 11, 12));
    assert_eq!(version_de("nada"), None);
    assert_eq!(version_de("2025.11"), None);
}

#[test]
fn borrar_desde_tamanos_respeta_la_casa_y_los_enlaces() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let carpeta = area.0.join("carpeta");
        fs::create_dir(&carpeta).unwrap();
        let conservar = area.0.join("conservar");
        fs::write(&conservar, "original").unwrap();
        std::os::unix::fs::symlink(&conservar, carpeta.join("enlace")).unwrap();
        let r = operar(
            &json!({"accion":"borrar", "rutas":[carpeta]}),
            &tarea(),
            &reales(),
        )
        .unwrap();
        assert_eq!(r["hechos"], 1);
        assert!(!carpeta.exists() && conservar.exists());
        assert!(operar(
            &json!({"accion":"borrar", "rutas":[area.0]}),
            &tarea(),
            &reales()
        )
        .is_err());
    });
}

// Las pruebas que cambian variables de entorno (programas falsos) no corren a la vez.
static ENTORNO: Mutex<()> = Mutex::new(());

#[test]
fn convertir_a_mp3_usa_la_herramienta_sin_pisar_ni_dejar_restos() {
    use std::os::unix::fs::PermissionsExt;
    let _entorno = ENTORNO.lock().unwrap_or_else(|e| e.into_inner());
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    // Una «herramienta» falsa que escribe la salida en su directorio actual, como gst-launch con `location=salida.mp3`.
    let falsa = area.0.join("falsa-gst");
    fs::write(
        &falsa,
        "#!/bin/sh\ntest -L entrada || exit 3\nprintf 'ID3falso' > salida.mp3\n",
    )
    .unwrap();
    fs::set_permissions(&falsa, fs::Permissions::from_mode(0o755)).unwrap();
    let rota = area.0.join("rota-gst");
    fs::write(
        &rota,
        "#!/bin/sh\necho 'ERROR: no hay decodificador' >&2\nexit 1\n",
    )
    .unwrap();
    fs::set_permissions(&rota, fs::Permissions::from_mode(0o755)).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let video = area.0.join("Mi clip.mp4");
        fs::write(&video, "video").unwrap();
        let texto = area.0.join("nota.txt");
        fs::write(&texto, "hola").unwrap();
        let pedir = |ruta: &Path| {
            operar(
                &json!({"accion": "convertir-mp3", "rutas": [ruta]}),
                &tarea(),
                &reales(),
            )
        };
        std::env::set_var("SOLH_PRUEBA_GST", &falsa);
        let r = pedir(&video).unwrap();
        assert_eq!(
            (r["hechos"].clone(), r["salida"].clone()),
            (json!(1), json!("Mi clip.mp3"))
        );
        assert_eq!(
            fs::read_to_string(area.0.join("Mi clip.mp3")).unwrap(),
            "ID3falso"
        );
        assert!(video.exists(), "el vídeo no se toca");
        // Una segunda conversión no pisa la primera.
        pedir(&video).unwrap();
        assert!(area.0.join("Mi clip (2).mp3").exists());
        // Solo vídeos, y solo uno por vez.
        assert!(pedir(&texto).is_err());
        assert!(operar(
            &json!({"accion": "convertir-mp3", "rutas": [video, texto]}),
            &tarea(),
            &reales()
        )
        .is_err());
        // Si la herramienta falla: error con el motivo, sin salida y sin carpetas temporales.
        std::env::set_var("SOLH_PRUEBA_GST", &rota);
        let e = pedir(&video).unwrap_err();
        assert!(
            e.mensaje().contains("no hay decodificador"),
            "{}",
            e.mensaje()
        );
        // Sin la herramienta instalada: se dice cuál paquete falta.
        std::env::set_var("SOLH_PRUEBA_GST", area.0.join("no-existe"));
        let e = pedir(&video).unwrap_err();
        assert!(
            e.mensaje().contains("gstreamer1.0-tools"),
            "{}",
            e.mensaje()
        );
        std::env::remove_var("SOLH_PRUEBA_GST");
        let restos: Vec<_> = fs::read_dir(&area.0)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with(".solh-archivos-"))
            .collect();
        assert!(restos.is_empty(), "{restos:?}");
        let mp3s = fs::read_dir(&area.0)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().ends_with(".mp3"))
            .count();
        assert_eq!(mp3s, 2);
    });
}

#[test]
fn el_id_de_youtube_solo_sale_de_direcciones_de_video() {
    for (url, id) in [
        ("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "dQw4w9WgXcQ"),
        (
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PL1&t=30s",
            "dQw4w9WgXcQ",
        ),
        (
            "https://m.youtube.com/watch?feature=share&v=dQw4w9WgXcQ",
            "dQw4w9WgXcQ",
        ),
        ("https://youtu.be/dQw4w9WgXcQ?si=x", "dQw4w9WgXcQ"),
        ("https://www.youtube.com/shorts/dQw4w9WgXcQ", "dQw4w9WgXcQ"),
    ] {
        assert_eq!(descarga::id_de_video(url).as_deref(), Some(id), "{url}");
    }
    for mal in [
        "",
        "https://www.youtube.com/",
        "https://www.youtube.com/feed/subscriptions",
        "https://www.youtube.com/watch?v=corto",
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ%20--exec%20x",
        "https://www.youtube.com/watch?v=dQw4w9WgXc;",
        "http://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://youtube.com.malo.com/watch?v=dQw4w9WgXcQ",
        "https://evil.com/watch?v=dQw4w9WgXcQ",
        "https://u:p@www.youtube.com/watch?v=dQw4w9WgXcQ",
        "file:///etc/passwd",
        "-o /etc/x",
        "--exec",
    ] {
        assert!(descarga::id_de_video(mal).is_none(), "{mal:?}");
    }
}

#[test]
fn descargar_de_youtube_arma_el_video_o_el_mp3_sin_pisar_ni_dejar_restos() {
    use std::os::unix::fs::PermissionsExt;
    let _entorno = ENTORNO.lock().unwrap_or_else(|e| e.into_inner());
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    let hacer = |nombre: &str, cuerpo: &str| {
        let p = area.0.join(nombre);
        fs::write(&p, format!("#!/bin/sh\n{cuerpo}\n")).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        p
    };
    // yt-dlp falso: el formato que se le pide decide qué escribe (el último argumento es la dirección ya armada).
    let ytdlp = hacer(
        "falso-ytdlp",
        r#"for ultimo; do :; done
case "$ultimo" in https://www.youtube.com/watch?v=dQw4w9WgXcQ) ;; *) echo "ERROR: dirección inesperada $ultimo" >&2; exit 4;; esac
case "$*" in *ba*m4a*) printf audio > "Mi tema [dQw4w9WgXcQ].m4a";; *) printf video > "Mi tema [dQw4w9WgXcQ].mp4";; esac"#,
    );
    let gst = hacer("falso-gst", "printf 'ID3falso' > salida.mp3");
    let roto = hacer("roto-ytdlp", "echo 'ERROR: Video unavailable' >&2; exit 1");
    // YouTube responde «The page needs to be reloaded» la primera vez y anda a la segunda; y siempre se le pide también el cliente android.
    let cuenta = area.0.join("intentos");
    let recarga = hacer(
        "recarga-ytdlp",
        &format!(
            r#"[ "$1" = --version ] && exit 1
echo x >> '{}'
case "$*" in *"--extractor-args youtube:player_client=default,android"*) ;; *) echo "ERROR: faltan los clientes" >&2; exit 5;; esac
[ "$(wc -l < '{}')" -ge 2 ] || {{ echo 'ERROR: [youtube] x: The page needs to be reloaded.' >&2; exit 1; }}
printf video > "Otro [dQw4w9WgXcQ].mp4""#,
            cuenta.display(),
            cuenta.display()
        ),
    );
    // Un yt-dlp nuevo (con motor de JavaScript): se le pasa Node; uno viejo no recibe la opción (la rechazaría).
    let nuevo = hacer(
        "nuevo-ytdlp",
        r#"[ "$1" = --version ] && { echo 2026.10.26; exit 0; }
case "$*" in *"--js-runtimes node"*) printf video > "Nuevo [dQw4w9WgXcQ].mp4";; *) echo "ERROR: falta el motor de JavaScript" >&2; exit 6;; esac"#,
    );
    let viejo = hacer(
        "viejo-ytdlp",
        r#"[ "$1" = --version ] && { echo 2025.04.30; exit 0; }
case "$*" in *"--js-runtimes"*) echo "yt-dlp: error: no such option: --js-runtimes" >&2; exit 2;; *) printf video > "Viejo [dQw4w9WgXcQ].mp4";; esac"#,
    );
    let siempre_recarga = hacer(
        "siempre-recarga-ytdlp",
        "echo 'ERROR: [youtube] x: The page needs to be reloaded.' >&2; exit 1",
    );
    crate::entorno::con_casa(&area.0, || {
        fs::create_dir(area.0.join("Vídeos")).unwrap();
        let pedir = |modo: &str| {
            operar(
                &json!({"accion": "descargar-youtube", "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=x", "modo": modo}),
                &tarea(),
                &reales(),
            )
        };
        std::env::set_var("SOLH_PRUEBA_YTDLP", &ytdlp);
        std::env::set_var("SOLH_PRUEBA_GST", &gst);
        let r = pedir("video").unwrap();
        assert_eq!(r["salida"], "Mi tema [dQw4w9WgXcQ].mp4");
        assert_eq!(
            fs::read_to_string(area.0.join("Vídeos/Mi tema [dQw4w9WgXcQ].mp4")).unwrap(),
            "video"
        );
        // Una segunda descarga no pisa la primera.
        assert_eq!(
            pedir("video").unwrap()["salida"],
            "Mi tema [dQw4w9WgXcQ] (2).mp4"
        );
        // Audio: se baja el audio y se convierte a mp3 con la tubería de GStreamer.
        let r = pedir("audio").unwrap();
        assert_eq!(r["salida"], "Mi tema [dQw4w9WgXcQ].mp3");
        assert_eq!(
            fs::read_to_string(area.0.join("Vídeos/Mi tema [dQw4w9WgXcQ].mp3")).unwrap(),
            "ID3falso"
        );
        // Direcciones y modos no válidos se rechazan sin ejecutar nada.
        for datos in [
            json!({"accion": "descargar-youtube", "url": "https://ejemplo.com/watch?v=dQw4w9WgXcQ"}),
            json!({"accion": "descargar-youtube", "url": "https://youtu.be/dQw4w9WgXcQ", "modo": "x"}),
        ] {
            assert!(operar(&datos, &tarea(), &reales()).is_err());
        }
        // Falla yt-dlp: se muestra el motivo.
        std::env::set_var("SOLH_PRUEBA_YTDLP", &roto);
        let e = pedir("video").unwrap_err();
        assert!(e.mensaje().contains("Video unavailable"), "{}", e.mensaje());
        // «Recargar la página» se reintenta: a la segunda anda; si nunca anda, se rinde tras tres intentos y dice por qué.
        std::env::set_var("SOLH_PRUEBA_YTDLP", &recarga);
        assert_eq!(pedir("video").unwrap()["salida"], "Otro [dQw4w9WgXcQ].mp4");
        assert_eq!(fs::read_to_string(&cuenta).unwrap().lines().count(), 2);
        std::env::set_var("SOLH_PRUEBA_YTDLP", &siempre_recarga);
        assert!(pedir("video")
            .unwrap_err()
            .mensaje()
            .contains("needs to be reloaded"));
        std::env::set_var("SOLH_PRUEBA_YTDLP", &nuevo);
        assert_eq!(pedir("video").unwrap()["salida"], "Nuevo [dQw4w9WgXcQ].mp4");
        std::env::set_var("SOLH_PRUEBA_YTDLP", &viejo);
        assert_eq!(pedir("video").unwrap()["salida"], "Viejo [dQw4w9WgXcQ].mp4");
        // Sin yt-dlp instalado: se dice cuál paquete falta.
        std::env::set_var("SOLH_PRUEBA_YTDLP", area.0.join("no-existe"));
        assert!(pedir("video").unwrap_err().mensaje().contains("yt-dlp"));
        std::env::remove_var("SOLH_PRUEBA_YTDLP");
        std::env::remove_var("SOLH_PRUEBA_GST");
        let restos: Vec<_> = fs::read_dir(area.0.join("Vídeos"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with(".solh-archivos-"))
            .collect();
        assert!(restos.is_empty(), "{restos:?}");
    });
}

#[test]
fn solo_el_bus_usb_se_monta_en_modo_usb() {
    let usb = Path::new("/sys/devices/pci0000:00/0000:00:14.0/usb2/2-1/2-1:1.0/host6/target6:0:0/6:0:0:0/block/sda/sda1");
    let sata = Path::new(
        "/sys/devices/pci0000:00/0000:00:17.0/ata1/host0/target0:0:0/0:0:0:0/block/sda/sda1",
    );
    let nvme =
        Path::new("/sys/devices/pci0000:00/0000:00:1d.0/0000:3d:00.0/nvme/nvme0/nvme0n1/nvme0n1p1");
    assert!(es_bus_usb(usb) && !es_bus_usb(sata) && !es_bus_usb(nvme));
    assert!(
        !es_bus_usb(Path::new("/sys/devices/pci/usbfoo/x"))
            && !es_bus_usb(Path::new("/sys/devices/pci/usb/x")),
        "solo usb seguido de dígitos"
    );
    let (fuera, vivo): (crate::lecturas::Equipo, crate::lecturas::Equipo) = (
        std::sync::Arc::new(SinUsb),
        std::sync::Arc::new(crate::lecturas::LecturasSimuladas),
    );
    assert!(
        montaje_permitido(Path::new("/dev/sda1"), &fuera).is_ok(),
        "fuera del modo USB no se restringe nada"
    );
    assert_eq!(
        montaje_permitido(Path::new("/dev/sda1"), &vivo)
            .unwrap_err()
            .codigo(),
        403,
        "en el USB en vivo, el disco interno no"
    );
    assert!(
        montaje_permitido(Path::new("/dev/sdb1"), &vivo).is_ok(),
        "el pendrive sí"
    );
    assert_eq!(
        montaje_permitido(Path::new("/dev/no-existe-xyz"), &vivo)
            .unwrap_err()
            .codigo(),
        403,
        "si no se puede comprobar, se rechaza"
    );
}

#[test]
fn transferencias_y_papelera_preservan_datos() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let origen = area.0.join("origen");
        let destino = area.0.join("destino");
        fs::create_dir_all(destino.join("origen")).unwrap();
        fs::create_dir(&origen).unwrap();
        let archivo = origen.join("uno.txt");
        fs::write(&archivo, "nuevo").unwrap();
        fs::write(destino.join("origen/uno.txt"), "viejo").unwrap();
        fs::write(destino.join("origen/conservar.txt"), "otro").unwrap();

        let copia = operar(
            &json!({"accion":"copiar", "rutas":[origen], "destino":destino}),
            &tarea(),
            &reales(),
        )
        .unwrap();
        assert_eq!(copia["hechos"], 0);
        assert_eq!(
            fs::read_to_string(destino.join("origen/uno.txt")).unwrap(),
            "viejo"
        );

        let copia = operar(
            &json!({"accion":"copiar", "rutas":[origen], "destino":destino, "reemplazar":true}),
            &tarea(),
            &reales(),
        )
        .unwrap();
        assert_eq!(copia["hechos"], 1);
        assert_eq!(
            fs::read_to_string(destino.join("origen/uno.txt")).unwrap(),
            "nuevo"
        );
        assert_eq!(
            fs::read_to_string(destino.join("origen/conservar.txt")).unwrap(),
            "otro"
        );

        let mueve = operar(
            &json!({"accion":"mover", "rutas":[archivo], "destino":destino}),
            &tarea(),
            &reales(),
        )
        .unwrap();
        assert_eq!(mueve["hechos"], 1);
        let original = destino.join("uno.txt");
        assert!(!archivo.exists());
        editor::papelera(original.to_str().unwrap()).unwrap();
        assert!(!original.exists());
        fs::write(&original, "existente").unwrap();
        let papelera = archivos::base_papelera(&area.0).join("files/uno.txt");
        let restaurado = operar(
            &json!({"accion":"restaurar", "rutas":[papelera], "conservar":true}),
            &tarea(),
            &reales(),
        )
        .unwrap();
        assert_eq!(restaurado["hechos"], 1);
        assert_eq!(fs::read_to_string(original).unwrap(), "existente");
        assert_eq!(
            fs::read_to_string(destino.join("uno (2).txt")).unwrap(),
            "nuevo"
        );
    });
}

#[test]
fn copiar_y_medir_no_tienen_tope_de_elementos_pero_se_cancelan() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let origen = area.0.join("origen");
        let destino = area.0.join("destino");
        fs::create_dir_all(origen.join("a/b/c")).unwrap();
        fs::create_dir_all(&destino).unwrap();
        fs::write(origen.join("uno.txt"), "123").unwrap();
        fs::write(origen.join("a/b/c/dos.txt"), "4567").unwrap();
        // Una operación que ya pasó el límite de elementos (antes: «Se alcanzó el límite de elementos.») sigue copiando.
        let t = tarea();
        t.entradas.store(LIMITE, Ordering::Relaxed);
        assert_eq!(
            tamano_de(std::slice::from_ref(&origen), &destino, &t, false).unwrap(),
            7
        );
        copiar(&origen, &destino.join("copia"), &t, 0).unwrap();
        assert_eq!(
            fs::read_to_string(destino.join("copia/a/b/c/dos.txt")).unwrap(),
            "4567"
        );
        assert_eq!(
            t.entradas.load(Ordering::Relaxed),
            LIMITE + 6,
            "cuenta las 6 entradas copiadas: la raíz, a, b, c y los dos archivos"
        );
        // Cancelada, ni mide ni copia.
        let cancelada = tarea();
        cancelada.cancelar.store(true, Ordering::Relaxed);
        assert_eq!(
            tamano_de(std::slice::from_ref(&origen), &destino, &cancelada, false)
                .unwrap_err()
                .codigo(),
            409
        );
        assert_eq!(
            copiar(&origen, &destino.join("otra"), &cancelada, 0)
                .unwrap_err()
                .codigo(),
            409
        );
        assert!(!destino.join("otra").exists());
        // Mover dentro del mismo disco no mide nada (es un rename).
        assert_eq!(
            tamano_de(std::slice::from_ref(&origen), &destino, &tarea(), true).unwrap(),
            0
        );
    });
}

/// De punta a punta con una carpeta de verdad grande: 120 000 archivos (antes, «Se alcanzó el límite de elementos.»). Lenta: crea y copia los archivos.
#[test]
#[ignore = "crea 240 000 archivos en el temporal"]
fn copia_una_carpeta_de_mas_de_cien_mil_archivos() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let origen = area.0.join("grande");
        let destino = area.0.join("destino");
        fs::create_dir_all(&destino).unwrap();
        for c in 0..120 {
            let carpeta = origen.join(format!("c{c:03}"));
            fs::create_dir_all(&carpeta).unwrap();
            for a in 0..1000 {
                fs::write(carpeta.join(format!("{a}.txt")), "x").unwrap();
            }
        }
        let inicio = std::time::Instant::now();
        let t = tarea();
        let r = operar(
            &json!({"accion":"copiar", "rutas":[origen], "destino":destino}),
            &t,
            &reales(),
        )
        .unwrap();
        println!(
            "copiados {} elementos ({} bytes) en {:?}",
            t.entradas.load(Ordering::Relaxed),
            t.progreso.load(Ordering::Relaxed),
            inicio.elapsed()
        );
        assert_eq!(r["hechos"], 1);
        assert_eq!(t.progreso.load(Ordering::Relaxed), 120_000);
        assert!(destino.join("grande/c119/999.txt").is_file());
    });
}

#[test]
fn el_espacio_previo_cuenta_el_arbol_y_no_cambia_la_copia() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let origen = area.0.join("origen");
        let destino = area.0.join("destino");
        fs::create_dir_all(origen.join("sub")).unwrap();
        fs::create_dir_all(&destino).unwrap();
        fs::write(origen.join("a.txt"), "12345").unwrap();
        fs::write(origen.join("sub/b.txt"), "1234567890").unwrap();
        assert_eq!(
            tamano_de(std::slice::from_ref(&origen), &destino, &tarea(), false).unwrap(),
            15
        );
        let copia = operar(
            &json!({"accion":"copiar", "rutas":[origen], "destino":destino}),
            &tarea(),
            &reales(),
        )
        .unwrap();
        assert_eq!(copia["hechos"], 1);
        assert_eq!(
            fs::read_to_string(destino.join("origen/sub/b.txt")).unwrap(),
            "1234567890"
        );
    });
}

#[test]
fn descomprimir_aqui_exige_un_archivo_de_la_carpeta_visible() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let dentro = area.0.join("dentro");
        let fuera = area.0.join("fuera");
        fs::create_dir_all(&dentro).unwrap();
        fs::create_dir_all(&fuera).unwrap();
        fs::write(fuera.join("a.zip"), "x").unwrap();
        // No pide nombre: solo la carpeta visible y un archivo que esté en ella.
        let datos = json!({
            "accion": "extraer-aqui",
            "destino": dentro.to_str().unwrap(),
            "rutas": [fuera.join("a.zip").to_str().unwrap()],
        });
        let error = vista::comprimidos(&datos, &tarea()).unwrap_err();
        assert!(
            error.mensaje().contains("carpeta donde se descomprime"),
            "{error:?}"
        );

        // El mismo archivo dentro de la carpeta sí pasa la validación (y no pide nombre).
        fs::write(dentro.join("a.zip"), "x").unwrap();
        let datos = json!({
            "accion": "extraer-aqui",
            "destino": dentro.to_str().unwrap(),
            "rutas": [dentro.join("a.zip").to_str().unwrap()],
        });
        let error = vista::comprimidos(&datos, &tarea()).unwrap_err();
        assert!(
            !error.mensaje().contains("carpeta donde se descomprime"),
            "{error:?}"
        );
    });
}

#[test]
fn una_copia_cancelada_no_publica_el_destino() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    let origen = area.0.join("origen");
    let destino = area.0.join("destino");
    fs::write(&origen, "contenido").unwrap();
    let trabajo = tarea();
    trabajo.cancelar.store(true, Ordering::Relaxed);
    assert!(copiar(&origen, &destino, &trabajo, 0).is_err());
    assert!(!destino.exists());
}

#[test]
fn en_simulado_las_unidades_se_montan_con_las_mismas_reglas() {
    let s = std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::ZERO));
    let sis: crate::ordenes::Sistema = s.clone();
    let vivo: crate::lecturas::Equipo = std::sync::Arc::new(crate::lecturas::LecturasSimuladas);
    let pedir = |metodo: &str, consulta: &[(&str, &str)]| {
        let p = http::Peticion {
            metodo: metodo.into(),
            ruta: "/api/archivos/unidades".into(),
            consulta: consulta
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            cabeceras: vec![],
            cuerpo: vec![],
        };
        unidades(&p, &sis, &vivo)
    };
    let pendrive = |v: &Value| {
        v["blockdevices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["path"] == "/dev/sdb1")
            .unwrap()["mountpoint"]
            .clone()
    };
    assert_eq!(pendrive(&pedir("GET", &[]).unwrap()), Value::Null);
    // En el USB en vivo el disco interno no se monta; algo que no es un dispositivo, tampoco.
    assert_eq!(
        pedir("POST", &[("accion", "mount"), ("ruta", "/dev/sda1")])
            .unwrap_err()
            .codigo(),
        403
    );
    assert_eq!(
        pedir("POST", &[("accion", "mount"), ("ruta", "/dev/zzz9")])
            .unwrap_err()
            .codigo(),
        400
    );
    assert_eq!(
        pedir("POST", &[("accion", "formatear"), ("ruta", "/dev/sdb1")])
            .unwrap_err()
            .codigo(),
        400
    );
    assert_eq!(
        pendrive(&pedir("POST", &[("accion", "mount"), ("ruta", "/dev/sdb1")]).unwrap()),
        "/media/solh/PENDRIVE"
    );
    assert_eq!(
        pendrive(&pedir("POST", &[("accion", "unmount"), ("ruta", "/dev/sdb1")]).unwrap()),
        Value::Null
    );
    let montajes: Vec<String> = s
        .anotadas()
        .iter()
        .map(|o| o.linea())
        .filter(|l| l.starts_with("udisksctl"))
        .collect();
    assert_eq!(
        montajes,
        [
            "udisksctl mount -b /dev/sdb1 --no-user-interaction",
            "udisksctl unmount -b /dev/sdb1 --no-user-interaction"
        ]
    );
    // Un error de udisksctl llega con su mensaje.
    s.preparar(Err(crate::ordenes::Fallo::Salio {
        codigo: Some(1),
        errores: "Error mounting /dev/sdb1: wrong fs type".into(),
    }));
    let e = pedir("POST", &[("accion", "mount"), ("ruta", "/dev/sdb1")]).unwrap_err();
    assert_eq!(
        (e.codigo(), e.mensaje()),
        (403, "Error mounting /dev/sdb1: wrong fs type")
    );
    // La lista de una ventana puede estar atrasada: montar lo que ya está montado, o desmontar lo que ya no lo está, no es un error y devuelve la lista.
    s.preparar(Err(crate::ordenes::Fallo::Salio {
        codigo: Some(1),
        errores: "Error mounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.AlreadyMounted: Device /dev/sdb1 is already mounted at `/media/solh/PENDRIVE'.".into(),
    }));
    assert!(pedir("POST", &[("accion", "mount"), ("ruta", "/dev/sdb1")]).is_ok());
    s.preparar(Err(crate::ordenes::Fallo::Salio {
        codigo: Some(1),
        errores: "Error unmounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.NotMounted: Device `/dev/sdb1' is not mounted".into(),
    }));
    assert!(pedir("POST", &[("accion", "unmount"), ("ruta", "/dev/sdb1")]).is_ok());
    // Solo el error que corresponde a la acción se perdona: un «ya montada» al desmontar sigue siendo un error.
    s.preparar(Err(crate::ordenes::Fallo::Salio {
        codigo: Some(1),
        errores: "Error unmounting /dev/sdb1: GDBus.Error:org.freedesktop.UDisks2.Error.AlreadyMounted: x".into(),
    }));
    assert_eq!(
        pedir("POST", &[("accion", "unmount"), ("ruta", "/dev/sdb1")])
            .unwrap_err()
            .codigo(),
        403
    );
}

#[test]
fn en_simulado_convertir_deja_un_mp3_de_ejemplo_y_abrir_externo_informa_el_fallo() {
    let _entorno = ENTORNO.lock().unwrap_or_else(|e| e.into_inner()); // otras pruebas cambian SOLH_PRUEBA_GST
    let s = std::sync::Arc::new(crate::ordenes::Simuladas::nuevas(Duration::ZERO));
    let sis: crate::ordenes::Sistema = s.clone();
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let video = area.0.join("clip.mp4");
        fs::write(&video, "video").unwrap();
        let r = operar(
            &json!({"accion": "convertir-mp3", "rutas": [video]}),
            &tarea(),
            &sis,
        )
        .unwrap();
        assert_eq!(r["salida"], "clip.mp3");
        assert!(fs::read(area.0.join("clip.mp3"))
            .unwrap()
            .starts_with(b"ID3"));
        assert!(s.anotadas().iter().any(|o| o.programa == "gst-launch-1.0"
            && o.args.contains(&"location=salida.mp3".to_string())));
        // Cancelada antes de empezar: no deja nada.
        let t = tarea();
        t.cancelar.store(true, Ordering::Relaxed);
        assert_eq!(
            operar(
                &json!({"accion": "convertir-mp3", "rutas": [video]}),
                &t,
                &sis
            )
            .unwrap_err()
            .codigo(),
            409
        );
        assert!(!area.0.join("clip (2).mp3").exists());
        // xdg-open que termina con error enseguida: no hay programa asociado.
        let foto = area.0.join("foto.png");
        fs::write(&foto, "png").unwrap();
        s.preparar(Err(crate::ordenes::Fallo::Salio {
            codigo: Some(3),
            errores: String::new(),
        }));
        assert_eq!(
            abrir_externo(foto.to_str().unwrap(), &sis)
                .unwrap_err()
                .codigo(),
            400
        );
        assert_eq!(
            abrir_externo(foto.to_str().unwrap(), &sis).unwrap()["simulado"],
            true
        );
        // Audio y vídeo se pueden abrir con el programa del sistema.
        for nombre in ["clip.mp4", "clip.m4v", "tema.m4a", "tema.aac", "clip.mkv"] {
            let medio = area.0.join(nombre);
            fs::write(&medio, "medio").unwrap();
            assert!(
                abrir_externo(medio.to_str().unwrap(), &sis).is_ok(),
                "{nombre}"
            );
        }
    });
}

#[test]
fn los_tamanos_recorren_todo_aunque_se_pase_el_tope_de_elementos() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    for carpeta in (0..600).map(|i| i.to_string()) {
        let carpeta = carpeta.as_str();
        fs::create_dir_all(area.0.join(carpeta)).unwrap();
        fs::write(area.0.join(carpeta).join("x"), "12345").unwrap();
    }
    let t = tarea();
    t.entradas.store(LIMITE, Ordering::Relaxed);
    let r = vista::explorar(&json!({"accion": "tamanos", "ruta": area.0}), &t).unwrap();
    assert_eq!(r["parcial"], false);
    assert_eq!(r["filas"].as_array().unwrap().len(), 600);
}

#[test]
fn restaurar_desde_la_papelera_cuando_el_lugar_original_esta_libre() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let original = area.0.join("nota.txt");
        fs::write(&original, "contenido").unwrap();
        editor::papelera(original.to_str().unwrap()).unwrap();
        let papelera = archivos::base_papelera(&area.0).join("files/nota.txt");
        let r = operar(
            &json!({"accion":"restaurar", "rutas":[papelera], "conservar":true}),
            &tarea(),
            &reales(),
        )
        .unwrap();
        assert_eq!(r["hechos"], 1, "{r}");
        assert_eq!(fs::read_to_string(&original).unwrap(), "contenido");
        assert!(!papelera.exists());
    });
}

#[test]
fn descomprimir_aqui_conserva_lo_que_ya_existe() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    let salida = area.0.join("salida");
    let carpeta = area.0.join("carpeta");
    fs::create_dir_all(salida.join("sub")).unwrap();
    fs::create_dir_all(salida.join("mezcla")).unwrap();
    fs::create_dir_all(carpeta.join("sub")).unwrap();
    fs::write(carpeta.join("a.txt"), "mio").unwrap();
    fs::write(carpeta.join("sub/b.txt"), "mio").unwrap();
    fs::write(carpeta.join("mezcla"), "mio").unwrap();
    fs::write(salida.join("a.txt"), "del zip").unwrap();
    fs::write(salida.join("sub/b.txt"), "del zip").unwrap();
    fs::write(salida.join("sub/c.txt"), "del zip").unwrap();
    fs::write(salida.join("mezcla/d.txt"), "del zip").unwrap();

    vista::volcar(&salida, &carpeta, &tarea(), 0).unwrap();

    let leer = |r: &str| fs::read_to_string(carpeta.join(r)).unwrap();
    for propio in ["a.txt", "sub/b.txt", "mezcla"] {
        assert_eq!(leer(propio), "mio", "{propio}");
    }
    for nuevo in [
        "a (2).txt",
        "sub/b (2).txt",
        "sub/c.txt",
        "mezcla (2)/d.txt",
    ] {
        assert_eq!(leer(nuevo), "del zip", "{nuevo}");
    }
}

#[test]
fn omitir_deja_lo_repetido_sin_dar_error() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    crate::entorno::con_casa(&area.0, || {
        let origen = area.0.join("origen");
        let destino = area.0.join("destino");
        fs::create_dir_all(&origen).unwrap();
        fs::create_dir_all(&destino).unwrap();
        fs::write(origen.join("repetido.txt"), "nuevo").unwrap();
        fs::write(origen.join("otro.txt"), "nuevo").unwrap();
        fs::write(destino.join("repetido.txt"), "mio").unwrap();
        for accion in ["copiar", "mover"] {
            let _ = fs::remove_file(destino.join("otro.txt"));
            let r = operar(
                &json!({"accion":accion, "rutas":[origen.join("repetido.txt"), origen.join("otro.txt")],
                        "destino":destino, "conservar":false, "reemplazar":false}),
                &tarea(),
                &reales(),
            )
            .unwrap();
            assert_eq!(r["errores"], json!([]), "{accion}");
            assert_eq!(r["hechos"], 1, "{accion}");
            assert_eq!(
                fs::read_to_string(destino.join("repetido.txt")).unwrap(),
                "mio"
            );
            assert_eq!(
                fs::read_to_string(origen.join("repetido.txt")).unwrap(),
                "nuevo"
            );
        }
    });
}

#[test]
fn combinar_reemplaza_archivos_y_conserva_lo_demas() {
    let area = Temporal::nuevo(&std::env::temp_dir()).unwrap();
    let (origen, destino) = (area.0.join("origen"), area.0.join("destino"));
    fs::create_dir_all(origen.join("sub")).unwrap();
    fs::create_dir_all(destino.join("sub")).unwrap();
    fs::write(origen.join("sub/a"), "nuevo").unwrap();
    fs::write(destino.join("sub/a"), "viejo").unwrap();
    fs::write(destino.join("sub/b"), "queda").unwrap();
    combinar(&origen, &destino, &tarea(), 0).unwrap();
    assert_eq!(fs::read_to_string(destino.join("sub/a")).unwrap(), "nuevo");
    assert_eq!(fs::read_to_string(destino.join("sub/b")).unwrap(), "queda");
    // Un archivo no reemplaza a una carpeta.
    let archivo = area.0.join("archivo");
    fs::write(&archivo, "x").unwrap();
    assert!(combinar(&archivo, &destino, &tarea(), 0).is_err());
    assert!(archivo.exists() && destino.join("sub/b").exists());
}
