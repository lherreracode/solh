//! Documentos (DOCX) y hojas (XLSX) del escritorio. Los archivos de terceros se procesan en un proceso aparte con memoria y tiempo
//! limitados (`solhd --ayudante oficina …`, como la compresión): si un archivo es hostil, muere el ayudante y no el servicio.
//! El motor está en el crate `solh-oficina`; aquí solo están la API local y el ayudante.
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use serde_json::{json, Value};
use solh_oficina::importar::Origen;
use solh_oficina::{
    cabecera::InfoCab,
    calculo::Calculadora,
    csv as csvmod,
    documento::{Corrida, Documento, Formato, Op},
    escribir_hoja, guardado,
    hoja::{Celda, Hoja, Libro, Valor},
    imagen::{Anclaje, CambioImagen, Envoltura, ImagenNueva, MAX_IMAGEN},
    lista::TipoLista,
    paquete::{Paquete, Tipo},
    tabla::OpTabla,
};
use std::fs::File;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type R<T> = Result<T, String>;

const MAX_ARCHIVO: u64 = 256 * 1024 * 1024;
const MAX_PARRAFOS: usize = 50_000;
/// Celdas por hoja que se envían a la interfaz (la grilla pedirá el resto por tramos más adelante).
const MAX_CELDAS_ENVIADAS: usize = 20_000;
/// Celdas que puede importar un CSV en un solo lote (el tope de ediciones de la API).
const MAX_CELDAS_CSV: usize = 50_000;
const PLAZO: Duration = Duration::from_secs(20);
/// Código de salida del ayudante cuando el archivo cambió desde que se abrió.
const SALIDA_CONFLICTO: i32 = 3;

mod hojas;
use hojas::*;
mod docx;
use docx::*;
mod sesion_ayudante;
pub use sesion_ayudante::ayudante;
#[cfg(test)]
use sesion_ayudante::*;
mod sesiones;
pub(crate) use sesiones::ocupado;
use sesiones::*;
mod pdf;
use pdf::*;

// ---------------------------------------------------------------- ayudante
/// ¿Se abre en Hojas? XLSX, y los XLS y ODS que se importan como XLSX.
pub(crate) fn es_hoja(r: &Path) -> bool {
    r.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
        || Origen::de_ruta(r).is_some_and(Origen::es_hoja)
}
/// Lo que abre la oficina: DOCX, ODT y XLSX, y los XLS, ODS y DOC que importa.
pub(crate) fn extension_admitida(r: &Path) -> bool {
    r.extension().is_some_and(|e| {
        ["docx", "xlsx", "odt"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    }) || Origen::de_ruta(r).is_some()
}

fn abrir_paquete(ruta: &Path) -> R<Paquete> {
    let meta = std::fs::metadata(ruta).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("Elige un archivo regular.".into());
    }
    if meta.len() > MAX_ARCHIVO {
        return Err("El archivo es demasiado grande.".into());
    }
    // XLS, ODS y DOC se importan en memoria: el resto del motor ve un XLSX o un DOCX, y el original nunca se reescribe (`escribir_resultado`).
    if let Some(origen) = Origen::de_ruta(ruta) {
        return solh_oficina::importar::importar(
            origen,
            std::fs::read(ruta).map_err(|e| e.to_string())?,
        );
    }
    Paquete::leer(File::open(ruta).map_err(|e| e.to_string())?)
}

fn valor_json(v: &Valor) -> (&'static str, Value) {
    match v {
        Valor::Vacio => ("v", Value::Null),
        Valor::Num(n) => ("n", json!(n)),
        Valor::Texto(t) => ("s", json!(t)),
        Valor::Bool(b) => ("b", json!(b)),
        Valor::Error(e) => ("e", json!(e)),
    }
}

/// ¿El libro cuenta las fechas desde 1904 (Excel para Mac antiguo)?
fn fecha1904_de(p: &Paquete) -> R<bool> {
    let wb = p.parte("xl/workbook.xml").ok_or("Falta el libro.")?;
    let xml = solh_oficina::paquete::xml_seguro(&wb.datos)?;
    let doc = roxmltree::Document::parse(xml).map_err(|e| e.to_string())?;
    Ok(doc.root_element().children().any(|n| {
        n.is_element()
            && n.tag_name().name() == "workbookPr"
            && matches!(n.attribute("date1904"), Some("true" | "1"))
    }))
}

/// Contenido para la interfaz: párrafos de un DOCX o celdas de un XLSX, más lo que el usuario debe saber del archivo.
/// El ODT tal como lo ve la interfaz: sus párrafos (los que tienen formato u objetos dentro, `ro`, se muestran pero no se editan) y nada más: sin listas, tablas ni
/// encabezados editables todavía. Los párrafos se editan como texto plano (`s: false`), así que la interfaz no ofrece formato, división ni unión.
fn json_odt(o: &solh_oficina::odt::Odt, version: &str) -> Value {
    let parrafos: Vec<Value> = o.parrafos().iter().map(|p| json!({
        "s": false, "ro": !p.editable, "t": p.nivel, "n": false, "l": null, "f": {}, "im": [], "tb": [],
        "c": [{ "x": p.texto, "b": false, "i": false, "u": false, "p": [] }],
    })).collect();
    json!({ "tipo": "documento", "formato": "odt", "version": version, "parrafos": parrafos, "niveles": [], "listas": [], "tablas": [],
        "cab": { "h": null, "p": null }, "truncado": false, "macros": o.macros(), "externos": o.externos() })
}

/// Aplica a un ODT las ediciones de texto plano (`{"op":"plano","i":N,"texto":"…"}`); cualquier otra operación se rechaza con un mensaje claro.
fn aplicar_ediciones_odt(o: &mut solh_oficina::odt::Odt, ediciones: &Value) -> R<()> {
    for e in ediciones
        .as_array()
        .ok_or("Las ediciones no son una lista.")?
    {
        match edicion(e)? {
            Edicion::Plano(i, t) => o.poner_texto(i, &t)?,
            Edicion::Op(_) => {
                return Err(
                    "En un ODT solo se puede editar el texto de los párrafos sin formato interno."
                        .into(),
                )
            }
        }
    }
    Ok(())
}

pub fn guardar_odt(
    ruta: &Path,
    destino: Option<&Path>,
    version: Option<&str>,
    ediciones: &Value,
) -> Result<Value, (i32, String)> {
    let falla = |m: String| (1, m);
    let mut o =
        solh_oficina::odt::Odt::abrir(abrir_paquete(ruta).map_err(falla)?).map_err(falla)?;
    aplicar_ediciones_odt(&mut o, ediciones).map_err(falla)?;
    escribir_resultado(ruta, destino, version, &o.a_bytes().map_err(falla)?)
}

pub fn abrir_json(ruta: &Path) -> R<Value> {
    let p = abrir_paquete(ruta)?;
    if solh_oficina::odt::es_texto(&p) {
        let version = guardado::version(ruta)?;
        return Ok(json_odt(&solh_oficina::odt::Odt::abrir(p)?, &version));
    }
    let (macros, externos, version) = (
        p.tiene_macros(),
        p.recursos_externos().len(),
        guardado::version(ruta)?,
    );
    let importado = Origen::de_ruta(ruta).map(Origen::nombre);
    match p.tipo() {
        Some(Tipo::Docx) => {
            let mut v = json_documento(&Documento::abrir(p)?, &version, macros, externos);
            v["importado"] = json!(importado);
            Ok(v)
        }
        Some(Tipo::Xlsx) => {
            let libro = abrir_libro(&p)?;
            let fecha1904 = fecha1904_de(&p)?;
            // Formatos condicionales del archivo, evaluados con los valores del libro (se omiten en libros enormes).
            let calc = (!libro.truncado
                && libro.hojas.iter().map(|h| h.celdas.len()).sum::<usize>() <= 300_000)
                .then(|| nueva_calc(&libro));
            let hojas: Vec<Value> = libro.hojas.iter().enumerate().map(|(i,h)| -> R<Value> {
                let (filas, columnas) = h.dimensiones();
                let (celdas, enviadas) = celdas_iniciales(h);
                let v = solh_oficina::vista_hoja::leer(&p,i)?;
                Ok(json!({ "formatos": solh_oficina::formato_numero::leer(&p,i)?, "vista": { "congelar_filas": v.congelar_filas, "congelar_cols": v.congelar_cols, "anchos": v.anchos }, "formato_celdas": solh_oficina::estilos_hoja::leer(&p,i).unwrap_or(Value::Null), "condicionales": calc.as_ref().and_then(|c| solh_oficina::condicionales_hoja::leer(&p, i, c, h.dimensiones()).ok()).unwrap_or(Value::Null), "nombre": h.nombre, "filas": filas, "columnas": columnas, "celdas": celdas, "filas_enviadas": enviadas }))
            }).collect::<R<_>>()?;
            let solo_lectura = libro.truncado
                || importado.is_some()
                || !ruta.parent().is_some_and(crate::rutas::escribible)
                || std::fs::OpenOptions::new().write(true).open(ruta).is_err();
            let graficos =
                graficos_json(&graficos_base(&p, libro.hojas.len())?, &json!([]), &libro)?;
            Ok(
                json!({ "tipo": "hoja", "fecha1904": fecha1904, "version": version, "graficos": graficos, "hojas": hojas, "truncado": libro.truncado, "macros": macros, "externos": externos, "solo_lectura": solo_lectura, "importado": importado }),
            )
        }
        None => Err(
            "No es un documento (DOCX, ODT, DOC) ni una hoja de cálculo (XLSX, XLS, ODS).".into(),
        ),
    }
}

// ---------------------------------------------------------------- API
/// Ejecuta el ayudante `oficina` y devuelve lo que escribió en la salida estándar.
fn ejecutar(args: &[&str], entrada: Option<&[u8]>) -> Result<Vec<u8>, Error> {
    let mut hijo = crate::comprimidos::ayudante_comando_para("oficina")
        .map_err(|e| Error::Http(503, e.to_string()))?
        .args(args)
        .stdin(if entrada.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            Error::Http(
                503,
                format!("No se pudo iniciar el procesador de documentos: {e}"),
            )
        })?;
    if let (Some(datos), Some(mut s)) = (entrada, hijo.stdin.take()) {
        let _ = s.write_all(datos);
    }
    let leer = |canal: Option<Box<dyn Read + Send>>| {
        canal.map(|c| {
            std::thread::spawn(move || {
                let mut b = Vec::new();
                let _ = c.take(64 * 1024 * 1024).read_to_end(&mut b);
                b
            })
        })
    };
    let (o, e) = (
        leer(hijo.stdout.take().map(|x| Box::new(x) as _)),
        leer(hijo.stderr.take().map(|x| Box::new(x) as _)),
    );
    // Se espera con un pidfd (sin sondeo): la respuesta sale en cuanto termina el ayudante, no al próximo tic.
    let estado = match solh_complemento::procesos::esperar(&mut hijo, PLAZO) {
        Ok(Some(s)) => s,
        _ => {
            let _ = hijo.kill();
            let _ = hijo.wait();
            return Err(Error::Http(
                504,
                "El documento tardó demasiado en procesarse.".into(),
            ));
        }
    };
    let salida = o.and_then(|h| h.join().ok()).unwrap_or_default();
    let error = String::from_utf8_lossy(&e.and_then(|h| h.join().ok()).unwrap_or_default())
        .trim()
        .chars()
        .take(850)
        .collect::<String>();
    if !estado.success() {
        let codigo = match estado.code() {
            Some(SALIDA_CONFLICTO) => 409,
            Some(_) => 400,
            None => 413,
        }; // sin código = matado (p. ej. por el límite de memoria)
        return Err(Error::Http(
            codigo,
            if error.is_empty() {
                "El documento es demasiado grande o no se pudo procesar.".into()
            } else {
                error
            },
        ));
    }
    Ok(salida)
}

fn correr(args: &[&str], entrada: Option<&[u8]>) -> Resultado {
    serde_json::from_slice(&ejecutar(args, entrada)?).map_err(|_| {
        Error::Http(
            502,
            "Respuesta no válida del procesador de documentos.".to_string(),
        )
    })
}

// ---------------------------------------------------------------- rutas
fn ruta_de(p: &Peticion, nombre: &str) -> Result<PathBuf, Error> {
    let r = crate::archivos::normalizar(p.param(nombre).unwrap_or(""))?;
    if !extension_admitida(&r) {
        return Err(Error::Http(
            415,
            "Solo se abren documentos DOCX, ODT y DOC y hojas XLSX, XLS y ODS.".into(),
        ));
    }
    Ok(r)
}

/// `GET /api/oficina/plantillas?tipo=hoja|documento`: las plantillas de «Nuevo».
pub fn plantillas(p: &Peticion) -> Resultado {
    let lista: &[(&str, &str, &str)] = match p.param("tipo") {
        Some("hoja") => &solh_oficina::nuevo::PLANTILLAS_HOJA,
        Some("documento") => &solh_oficina::nuevo::PLANTILLAS_DOCUMENTO,
        _ => {
            return Err(Error::Http(
                400,
                "El tipo debe ser «hoja» o «documento».".into(),
            ))
        }
    };
    Ok(
        json!({ "plantillas": lista.iter().map(|(id, nombre, descripcion)| json!({ "id": id, "nombre": nombre, "descripcion": descripcion })).collect::<Vec<_>>() }),
    )
}

/// Crea un archivo nuevo desde una plantilla en `destino` (carpeta existente y escribible; nunca pisa un archivo que ya existe).
fn crear_nuevo(tipo: &str, plantilla: &str, padre: &Path, nombre: &str) -> Result<Value, Error> {
    let (ext, bytes) = match tipo {
        "hoja" => ("xlsx", solh_oficina::nuevo::nuevo_xlsx(plantilla)),
        "documento" => ("docx", solh_oficina::nuevo::nuevo_docx(plantilla)),
        _ => {
            return Err(Error::Http(
                400,
                "El tipo debe ser «hoja» o «documento».".into(),
            ))
        }
    };
    if !nombre.to_lowercase().ends_with(&format!(".{ext}")) {
        return Err(Error::Http(
            400,
            format!("El archivo nuevo debe llamarse con la extensión .{ext}."),
        ));
    }
    let bytes = bytes.map_err(|m| Error::Http(400, m))?;
    let destino = padre.join(nombre);
    guardado::guardar_copia(&destino, &bytes)
        .map_err(|m| Error::Http(if m.starts_with("Ya existe") { 409 } else { 500 }, m))?;
    Ok(
        json!({ "ok": true, "ruta": destino.display().to_string(), "version": guardado::version(&destino).unwrap_or_default() }),
    )
}

/// `POST /api/oficina/nuevo?tipo=hoja|documento&plantilla=ID&destino=RUTA`.
pub fn nuevo(p: &Peticion) -> Resultado {
    let (padre, nombre) = crate::rutas::destino_escritura(p.param("destino").unwrap_or(""))?;
    crear_nuevo(
        p.param("tipo").unwrap_or(""),
        p.param("plantilla").unwrap_or(""),
        &padre,
        &nombre,
    )
}

/// Igual que `ruta_de`, pero para el archivo de texto que se importa.
fn ruta_csv_de(p: &Peticion, nombre: &str) -> Result<PathBuf, Error> {
    let r = crate::archivos::normalizar(p.param(nombre).unwrap_or(""))?;
    let ext = r
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext != "csv" && ext != "tsv" {
        return Err(Error::Http(
            415,
            "Solo se importan archivos CSV o TSV.".into(),
        ));
    }
    Ok(r)
}

/// CSV de un archivo de terceros: se decodifica y se separa en el ayudante, con los mismos límites que el resto de `oficina`.
fn csv_leer_archivo(ruta: &Path, entrada: &Value) -> R<Value> {
    let meta = std::fs::metadata(ruta).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("Elige un archivo regular.".into());
    }
    if meta.len() > MAX_ARCHIVO {
        return Err("El archivo es demasiado grande.".into());
    }
    let (codigo, texto) = csvmod::decodificar(&std::fs::read(ruta).map_err(|e| e.to_string())?)?;
    let elegida = entrada["codificacion"].as_str().unwrap_or("auto");
    if elegida != "auto" && elegida != codigo.nombre() {
        return Err("La codificación elegida no coincide con el archivo.".into());
    }
    let sep = match entrada["separador"].as_str().unwrap_or("auto") {
        "auto" | "" => csvmod::detectar_separador(&texto),
        nombre => csvmod::separador(nombre)?,
    };
    let filas = csvmod::analizar(&texto, sep)?;
    let (total_filas, total_columnas) =
        (filas.len(), filas.iter().map(Vec::len).max().unwrap_or(0));
    let vista: Vec<&Vec<String>> = filas.iter().take(csvmod::MAX_VISTA).collect();
    let (mut celdas, mut truncado) = (Vec::new(), false);
    'filas: for (f, fila) in filas.iter().enumerate() {
        for (c, t) in fila.iter().enumerate() {
            if t.is_empty() {
                continue;
            }
            if celdas.len() >= MAX_CELDAS_CSV {
                truncado = true;
                break 'filas;
            }
            celdas.push(json!({ "f": f, "c": c, "t": t }));
        }
    }
    Ok(
        json!({ "codificacion": codigo.nombre(), "separador": csvmod::nombre_separador(sep), "filas": vista, "celdas": celdas,
        "total_filas": total_filas, "total_columnas": total_columnas, "truncado": truncado }),
    )
}

/// Exporta la hoja activa (con las ediciones pendientes) a CSV, sin tocar el XLSX de origen.
fn exportar_csv(
    ruta: &Path,
    destino: Option<&Path>,
    version: Option<&str>,
    entrada: &Value,
) -> Result<Value, (i32, String)> {
    let falla = |m: String| (1, m);
    if destino.is_none() {
        verificar_version(ruta, version.unwrap_or(""))?;
    }
    let sep = csvmod::separador(entrada["separador"].as_str().unwrap_or("coma")).map_err(falla)?;
    let libro = abrir_libro(&abrir_paquete(ruta).map_err(falla)?).map_err(falla)?;
    let h = entrada["h"]
        .as_u64()
        .filter(|n| *n < libro.hojas.len() as u64)
        .ok_or_else(|| (1, "No existe esa hoja.".to_string()))? as usize;
    let c = aplicar_hoja(&libro, &entrada["ediciones"]).map_err(falla)?;
    let hoja = &c.libro.hojas[h];
    let (max_f, max_c) = hoja.celdas.keys().fold((0usize, 0usize), |(f, c), (x, y)| {
        (f.max(*x as usize), c.max(*y as usize))
    });
    if (max_f + 1).saturating_mul(max_c + 1) > csvmod::MAX_CELDAS {
        return Err((
            1,
            "La hoja es demasiado grande para exportarla a CSV.".into(),
        ));
    }
    let mut filas = vec![vec![String::new(); max_c + 1]; max_f + 1];
    for ((f, col), x) in &hoja.celdas {
        filas[*f as usize][*col as usize] = csvmod::texto_de(&x.valor);
    }
    let texto = csvmod::serializar(&filas, sep).map_err(falla)?;
    escribir_resultado(ruta, destino, version, texto.as_bytes())
}

pub fn abrir(p: &Peticion) -> Resultado {
    let r = ruta_de(p, "ruta")?;
    let mut v = correr(&["abrir", &r.display().to_string()], None)?;
    // ¿Otro programa (LibreOffice, Word…) lo tiene abierto? Es un aviso: la interfaz lo muestra al abrir y vuelve a preguntar antes de guardar encima.
    if let (Some(b), Some(o)) = (solh_oficina::bloqueo::detectar(&r), v.as_object_mut()) {
        o.insert(
            "bloqueo".into(),
            json!({ "programa": b.programa, "detalle": b.detalle }),
        );
    }
    Ok(v)
}

/// `POST /api/oficina/csv?ruta=…` con `{"separador":"auto","codificacion":"auto"}`.
pub fn csv(p: &Peticion) -> Resultado {
    let r = ruta_csv_de(p, "ruta")?;
    let cuerpo = if p.cuerpo.is_empty() {
        b"{}".to_vec()
    } else {
        p.cuerpo.clone()
    };
    let _: Value = serde_json::from_slice(&cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    correr(&["csv-leer", &r.display().to_string()], Some(&cuerpo))
}

/// `POST /api/oficina/csv-exportar?ruta=…[&destino=…][&version=…]` con `{"ediciones":[],"h":0,"separador":"coma"}`.
pub fn csv_exportar(p: &Peticion) -> Resultado {
    let r = ruta_de(p, "ruta")?;
    let ext = r
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext != "xlsx" {
        return Err(Error::Http(
            415,
            "Solo se exporta CSV desde un libro XLSX.".into(),
        ));
    }
    let cuerpo: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    if !r.parent().is_some_and(crate::rutas::escribible) {
        return Err(Error::Http(403, crate::rutas::SIN_PERMISO.into()));
    }
    let destino = match p.param("destino").filter(|d| !d.is_empty()) {
        Some(d) => {
            let (padre, nombre) = crate::rutas::destino_escritura(d)?;
            let bajo = nombre.to_lowercase();
            if !bajo.ends_with(".csv") && !bajo.ends_with(".tsv") {
                return Err(Error::Http(
                    400,
                    "La copia debe llamarse con la extensión .csv o .tsv.".into(),
                ));
            }
            Some(padre.join(nombre))
        }
        None => None,
    };
    let version = p.param("version").unwrap_or("-");
    if destino.is_none() && version == "-" {
        return Err(Error::Http(
            400,
            "Falta la versión del archivo que se abrió.".into(),
        ));
    }
    let datos = serde_json::to_vec(&cuerpo).map_err(|e| Error::Http(500, e.to_string()))?;
    correr(
        &[
            "csv-exportar",
            &r.display().to_string(),
            &destino
                .as_ref()
                .map_or("-".into(), |d| d.display().to_string()),
            version,
        ],
        Some(&datos),
    )
}

/// `POST /api/oficina/guardar?ruta=…[&destino=…][&version=…]` con `{"ediciones":[{"parrafo":N,"texto":"…"}]}`.
pub fn guardar(p: &Peticion) -> Resultado {
    let r = ruta_de(p, "ruta")?;
    let ext = r
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let cuerpo: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".to_string()))?;
    if !r.parent().is_some_and(crate::rutas::escribible) {
        return Err(Error::Http(403, crate::rutas::SIN_PERMISO.into()));
    }
    let destino = match p.param("destino").filter(|d| !d.is_empty()) {
        Some(d) => {
            let (padre, nombre) = crate::rutas::destino_escritura(d)?;
            if !nombre.to_lowercase().ends_with(&format!(".{ext}")) {
                return Err(Error::Http(
                    400,
                    format!("La copia debe llamarse con la extensión .{ext}."),
                ));
            }
            Some(padre.join(nombre))
        }
        None => None,
    };
    let version = p.param("version").unwrap_or("-");
    if destino.is_none() && version == "-" {
        return Err(Error::Http(
            400,
            "Falta la versión del archivo que se abrió.".into(),
        ));
    }
    // Guardar sobre el original mientras otro programa lo tiene abierto podría pisar los cambios de ese programa: 423 hasta que el usuario lo confirme
    // (`ignorar_bloqueo=1`). Una copia nueva no pisa nada y no se frena.
    if destino.is_none() && p.param("ignorar_bloqueo") != Some("1") {
        if let Some(b) = solh_oficina::bloqueo::detectar(&r) {
            return Err(Error::Http(
                423,
                b.mensaje(
                    &r.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                ),
            ));
        }
    }
    let edic =
        serde_json::to_vec(&cuerpo["ediciones"]).map_err(|e| Error::Http(500, e.to_string()))?;
    correr(
        &[
            "guardar",
            &r.display().to_string(),
            &destino
                .as_ref()
                .map_or("-".into(), |d| d.display().to_string()),
            version,
        ],
        Some(&edic),
    )
}

// ---------------------------------------------------------------- entrada
pub(crate) fn rutas(p: &Peticion) -> Option<crate::http::Respuesta> {
    match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/oficina/abrir") => Some(crate::respuesta_valor(abrir(p))),
        ("GET", "/api/oficina/imagen") => Some(imagen(p)),
        ("GET", "/api/oficina/pdf") => Some(pdf_ver(p)),
        ("POST", "/api/oficina/pdf") => Some(crate::respuesta_valor(pdf(p))),
        ("POST", "/api/oficina/pdf-abrir") => Some(crate::respuesta_valor(pdf_abrir(p))),
        ("GET", "/api/oficina/plantillas") => Some(crate::respuesta_valor(plantillas(p))),
        ("POST", "/api/oficina/nuevo") => Some(crate::respuesta_valor(nuevo(p))),
        ("POST", "/api/oficina/guardar") => Some(crate::respuesta_valor(guardar(p))),
        ("POST", "/api/oficina/vista") => Some(crate::respuesta_valor(vista(p))),
        ("POST", "/api/oficina/filtro") => Some(crate::respuesta_valor(filtro(p))),
        ("GET", "/api/oficina/hoja") => Some(crate::respuesta_valor(hoja(p))),
        ("POST", "/api/oficina/csv") => Some(crate::respuesta_valor(csv(p))),
        ("POST", "/api/oficina/csv-exportar") => Some(crate::respuesta_valor(csv_exportar(p))),
        _ => None,
    }
}

#[cfg(test)]
mod pruebas;

#[cfg(test)]
mod pruebas_importar;
