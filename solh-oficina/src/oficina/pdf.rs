use super::*;

// ---------------------------------------------------------------- PDF
pub(super) const PLAZO_PDF: Duration = Duration::from_secs(60);

pub(super) fn id_aleatorio() -> std::io::Result<String> {
    let mut b = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

pub(super) fn carpeta_pdf() -> Result<PathBuf, Error> {
    let base = crate::entorno::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| crate::entorno::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .ok_or(Error::Http(500, "No hay carpeta de caché.".to_string()))?;
    let d = base.join("solh").join("oficina-pdf");
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&d)
            .map_err(|e| Error::Http(500, e.to_string()))?;
    }
    // Las vistas previas viejas se borran: no deben acumularse.
    if let Ok(r) = std::fs::read_dir(&d) {
        for e in r.flatten() {
            if e.metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|t| t > Duration::from_secs(3600))
            {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    Ok(d)
}

fn html_de_impresion(html: &str, nonce: &str) -> Result<String, Error> {
    let (inicio, cuerpo) = html
        .split_once("<head>")
        .ok_or_else(|| Error::Http(500, "Al HTML de impresión le falta la cabecera.".into()))?;
    // Los gráficos de Hojas llevan un único módulo interno. Las imágenes del documento se incrustan como datos.
    let cuerpo = cuerpo.replacen(
        "<script type=\"module\">",
        &format!("<script type=\"module\" nonce=\"{nonce}\">"),
        1,
    );
    Ok(format!("{inicio}<head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'nonce-{nonce}'; base-uri 'none'; form-action 'none'\">{cuerpo}"))
}

/// ¿El visor instalado es el de CEF? Se sabe por su carpeta (`SOLH_CEF_DIR` en desarrollo, `/usr/lib/solh-cef` en la imagen).
pub(super) fn visor_cef() -> bool {
    let carpeta = std::env::var_os("SOLH_CEF_DIR")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("/usr/lib/solh-cef"));
    carpeta.join("libcef.so").is_file()
}

/// La orden del exportador. Con el visor de CEF (`cef`) se llama directo: dibuja sin ventana y no necesita pantalla.
/// Con el visor anterior (WebKitGTK, hasta la versión N+1) sigue en una pantalla X virtual privada, porque GTK no imprime sin pantalla.
pub(super) fn orden_exportador(cef: bool, entrada: &Path, salida: &Path) -> Command {
    let mut orden;
    if cef {
        orden = Command::new("/usr/local/bin/solh-visor");
        orden.arg("--imprimir-pdf");
    } else {
        orden = Command::new("xvfb-run");
        orden
            .args([
                "-a",
                "-e",
                "/dev/stderr",
                "/usr/local/bin/solh-visor",
                "--imprimir-pdf",
            ])
            .env("GDK_BACKEND", "x11")
            .env("GSK_RENDERER", "cairo");
    }
    orden.arg(entrada).arg(salida);
    orden
}

/// Imprime con el visor (CEF sin ventana; WebKitGTK en una pantalla virtual privada si todavía es el anterior).
pub(super) fn imprimir_a_pdf(html: &[u8]) -> Result<(Vec<u8>, usize), Error> {
    use solh_complemento::procesos::{en_grupo, esperar, matar};
    use std::os::unix::fs::DirBuilderExt;

    let nonce = id_aleatorio().map_err(|e| Error::Http(500, e.to_string()))?;
    let tmp = std::env::temp_dir().join(format!("solh-pdf-{}-{nonce}", std::process::id()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&tmp)
        .map_err(|e| Error::Http(500, e.to_string()))?;
    struct Limpiar(PathBuf);
    impl Drop for Limpiar {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _limpiar = Limpiar(tmp.clone());
    let (entrada, salida) = (tmp.join("documento.html"), tmp.join("documento.pdf"));
    let html = std::str::from_utf8(html).map_err(|e| Error::Http(500, e.to_string()))?;
    std::fs::write(&entrada, html_de_impresion(html, &nonce)?)
        .map_err(|e| Error::Http(500, e.to_string()))?;
    let mut orden = orden_exportador(visor_cef(), &entrada, &salida);
    orden
        .env("TMPDIR", &tmp)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    let mut hijo = en_grupo(&mut orden)
        .spawn()
        .map_err(|e| Error::Http(503, format!("No se pudo iniciar el exportador de PDF: {e}")))?;
    match esperar(&mut hijo, PLAZO_PDF) {
        Ok(Some(estado)) if estado.success() => {}
        Ok(Some(estado)) => {
            return Err(Error::Http(
                500,
                format!("Falló el exportador de PDF ({estado})."),
            ))
        }
        Ok(None) => {
            matar(&mut hijo);
            return Err(Error::Http(
                504,
                "El PDF tardó demasiado en generarse.".into(),
            ));
        }
        Err(e) => {
            matar(&mut hijo);
            return Err(Error::Http(
                500,
                format!("No se pudo esperar al exportador: {e}"),
            ));
        }
    }
    let pdf = std::fs::read(&salida)
        .map_err(|_| Error::Http(500, "No se pudo generar el PDF.".to_string()))?;
    if !pdf.starts_with(b"%PDF") {
        return Err(Error::Http(500, "No se pudo generar el PDF.".into()));
    }
    let info = Command::new("pdfinfo")
        .arg(&salida)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| Error::Http(500, format!("No se pudo leer el PDF generado: {e}")))?;
    let paginas = info
        .status
        .success()
        .then(|| {
            String::from_utf8_lossy(&info.stdout)
                .lines()
                .find_map(|linea| linea.strip_prefix("Pages:")?.trim().parse::<usize>().ok())
        })
        .flatten()
        .filter(|n| *n > 0)
        .ok_or_else(|| Error::Http(500, "No se pudieron contar las páginas del PDF.".into()))?;
    Ok((pdf, paginas))
}

/// `POST /api/oficina/pdf?ruta=…&version=…[&destino=…]` con `{"ediciones":[…]}`: genera el PDF del documento tal como está en la interfaz.
/// Con `destino` lo guarda como un archivo nuevo (nunca pisa nada); sin él lo deja disponible para la vista previa (`id`).
pub fn pdf(p: &Peticion) -> Resultado {
    let r = ruta_de(p, "ruta")?;
    let es_hoja = super::es_hoja(&r);
    if r.extension().is_some_and(|e| e.eq_ignore_ascii_case("odt")) {
        return Err(Error::Http(415, "El PDF de los documentos ODT todavía no está disponible: guarda una copia desde otra suite o usa un DOCX.".into()));
    }
    if !es_hoja
        && r.extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("docx"))
        && Origen::de_ruta(&r) != Some(Origen::Doc)
    {
        return Err(Error::Http(
            415,
            "Solo los documentos DOCX y DOC y las hojas XLSX, XLS y ODS se exportan a PDF.".into(),
        ));
    }
    let cuerpo: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    let version = p
        .param("version")
        .filter(|v| !v.is_empty())
        .ok_or(Error::Http(
            400,
            "Falta la versión del archivo que se abrió.".to_string(),
        ))?;
    let destino = match p.param("destino").filter(|d| !d.is_empty()) {
        Some(d) => {
            let (padre, nombre) = crate::rutas::destino_escritura(d)?;
            if !nombre.to_lowercase().ends_with(".pdf") {
                return Err(Error::Http(
                    400,
                    "El archivo debe llamarse con la extensión .pdf.".into(),
                ));
            }
            Some(padre.join(nombre))
        }
        None => None,
    };
    let edic =
        serde_json::to_vec(&cuerpo["ediciones"]).map_err(|e| Error::Http(500, e.to_string()))?;
    let html = if es_hoja {
        let r = pedir_sesion(
            &r,
            version,
            &json!({ "op": "html", "ediciones": cuerpo["ediciones"], "opciones": cuerpo["opciones"] }),
        )?;
        r["html"]
            .as_str()
            .ok_or(Error::Http(
                502,
                "Respuesta no válida del procesador de documentos.".into(),
            ))?
            .as_bytes()
            .to_vec()
    } else {
        ejecutar(&["html", &r.display().to_string(), version], Some(&edic))?
    };
    let (pdf, paginas) = imprimir_a_pdf(&html)?;
    match destino {
        Some(d) => {
            guardado::guardar_copia(&d, &pdf).map_err(|m| (400, m))?;
            Ok(json!({ "ok": true, "ruta": d.display().to_string(), "paginas": paginas }))
        }
        None => {
            let id = id_aleatorio().map_err(|e| Error::Http(500, e.to_string()))?;
            std::fs::write(carpeta_pdf()?.join(format!("{id}.pdf")), &pdf)
                .map_err(|e| Error::Http(500, e.to_string()))?;
            Ok(json!({ "ok": true, "id": id, "paginas": paginas }))
        }
    }
}

/// `GET /api/oficina/pdf?id=…`: el PDF de una vista previa (el visor de PDF del navegador no puede enviar cabeceras: el token va por parámetro).
pub fn pdf_ver(p: &Peticion) -> crate::http::Respuesta {
    use crate::http::Respuesta;
    let id = p.param("id").unwrap_or("");
    if !id_vista_valido(id) {
        return Respuesta::error(400, "Identificador no válido.");
    }
    let ruta = match carpeta_pdf() {
        Ok(d) => d.join(format!("{id}.pdf")),
        Err(e) => return Respuesta::error(e.codigo(), e.mensaje()),
    };
    match std::fs::read(&ruta) {
        Ok(b) => {
            let mut r = Respuesta::bytes(200, "application/pdf", b);
            r.extra.push(("Cache-Control", "no-store".to_string()));
            r
        }
        Err(_) => Respuesta::error(404, "La vista previa ya no existe: generala de nuevo."),
    }
}

/// ¿Es un identificador de vista previa válido? Los genera `id_aleatorio`: 32 dígitos hexadecimales.
pub(super) fn id_vista_valido(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `POST /api/oficina/pdf-abrir?id=…`: abre la vista previa de impresión con la aplicación que el sistema asocia a los PDF.
/// Solo se abren archivos de esta carpeta de vistas previas y por un identificador que genera este servicio; la ruta nunca viene del cliente.
pub fn pdf_abrir(p: &Peticion) -> Resultado {
    let id = p.param("id").unwrap_or("");
    if !id_vista_valido(id) {
        return Err(Error::Http(400, "Identificador no válido.".into()));
    }
    let ruta = carpeta_pdf()?.join(format!("{id}.pdf"));
    if !ruta.is_file() {
        return Err(Error::Http(
            404,
            "La vista previa ya no existe: generala de nuevo.".into(),
        ));
    }
    if !hay_sesion_grafica(crate::entorno::var_os) {
        return Err(Error::Http(
            503,
            "No hay una sesión gráfica donde abrir la vista previa.".into(),
        ));
    }
    lanzar_abrir("xdg-open", &ruta)?;
    Ok(json!({ "ok": true }))
}

/// ¿Hay una sesión gráfica donde abrir ventanas? En SOLH es Wayland (`WAYLAND_DISPLAY`); `DISPLAY` (X11 o Xwayland) también vale.
/// Una variable vacía cuenta como ausente.
pub(super) fn hay_sesion_grafica(leer: impl Fn(&str) -> Option<std::ffi::OsString>) -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|k| leer(k).is_some_and(|v| !v.is_empty()))
}

/// Lanza `programa <archivo>` sin shell, sin entrada y sin salida; el archivo va como argumento de proceso. Se cosecha en un hilo para no dejar un zombi (`xdg-open` termina
/// en cuanto entrega el archivo al navegador).
pub(super) fn lanzar_abrir(programa: &str, archivo: &Path) -> Result<(), Error> {
    let mut hijo = Command::new(programa)
        .arg(archivo)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            Error::Http(
                503,
                format!("No se pudo abrir la vista previa ({programa}): {e}"),
            )
        })?;
    std::thread::spawn(move || {
        let _ = hijo.wait();
    });
    Ok(())
}

/// `GET /api/oficina/imagen?ruta=…&parte=word/media/…`: los bytes de una imagen del documento (solo las que el documento usa).
pub fn imagen(p: &Peticion) -> crate::http::Respuesta {
    use crate::http::Respuesta;
    let r = match ruta_de(p, "ruta") {
        Ok(r) => r,
        Err(e) => return Respuesta::error(e.codigo(), e.mensaje()),
    };
    let parte = p.param("parte").unwrap_or("");
    if !parte.starts_with("word/media/") {
        return Respuesta::error(400, "Imagen no válida.");
    }
    match ejecutar(&["imagen", &r.display().to_string(), parte], None) {
        Ok(bytes) => {
            let tipo = match parte.rsplit('.').next().map(str::to_lowercase).as_deref() {
                Some("png") => "image/png",
                Some("gif") => "image/gif",
                _ => "image/jpeg",
            };
            let mut resp = Respuesta::bytes(200, tipo, bytes);
            resp.extra
                .push(("Cache-Control", "private, max-age=60".to_string()));
            resp
        }
        Err(e) => Respuesta::error(e.codigo(), e.mensaje()),
    }
}

/// `POST /api/oficina/vista?ruta=…&version=…` con `{"ediciones":[…]}`: el documento resultante, sin guardar.
pub fn vista(p: &Peticion) -> Resultado {
    let r = ruta_de(p, "ruta")?;
    let hoja = super::es_hoja(&r);
    let cuerpo: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    let version = p
        .param("version")
        .filter(|v| !v.is_empty())
        .ok_or(Error::Http(
            400,
            "Falta la versión del archivo que se abrió.".to_string(),
        ))?;
    let edic =
        serde_json::to_vec(&cuerpo["ediciones"]).map_err(|e| Error::Http(500, e.to_string()))?;
    if hoja {
        return pedir_sesion(
            &r,
            version,
            &json!({ "op": "vista", "ediciones": cuerpo["ediciones"] }),
        );
    }
    correr(&["vista", &r.display().to_string(), version], Some(&edic))
}

/// `POST /api/oficina/filtro?ruta=…&version=…`: qué filas de una hoja pasan un filtro (y, opcionalmente, los valores de una columna).
pub fn filtro(p: &Peticion) -> Resultado {
    let r = ruta_de(p, "ruta")?;
    if !super::es_hoja(&r) {
        return Err(Error::Http(
            415,
            "Eso no es una hoja de cálculo (XLSX, XLS u ODS).".into(),
        ));
    }
    let version = p
        .param("version")
        .filter(|v| !v.is_empty())
        .ok_or(Error::Http(
            400,
            "Falta la versión del archivo que se abrió.".to_string(),
        ))?;
    let cuerpo: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    pedir_sesion(&r, version, &json!({ "op": "filtro", "entrada": cuerpo }))
}

/// `GET /api/oficina/hoja?ruta=…&h=N&desde=F&hasta=F`: las celdas de las filas `desde..hasta` de una hoja (la grilla las pide por tramos).
pub fn hoja(p: &Peticion) -> Resultado {
    let r = ruta_de(p, "ruta")?;
    if !super::es_hoja(&r) {
        return Err(Error::Http(
            415,
            "Eso no es una hoja de cálculo (XLSX, XLS u ODS).".into(),
        ));
    }
    let n = |k: &str| {
        p.param(k)
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or(Error::Http(400, format!("Falta o no es válido «{k}».")))
    };
    let (h, d, f) = (n("h")?, n("desde")?, n("hasta")?);
    // Sin versión en el pedido: se usa la del archivo ahora, así que las filas siempre son las del archivo actual.
    let version = guardado::version(&r).map_err(|m| Error::Http(400, m))?;
    pedir_sesion(
        &r,
        &version,
        &json!({ "op": "filas", "h": h, "desde": d, "hasta": f }),
    )
}

