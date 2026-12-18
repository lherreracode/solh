//! `solh-ia datos generar`: de cada ejemplo de la documentación (`ejemplos.jsonl`), el modelo cargado arma una tarea del agente que
//! escribe: un archivo chico, el pedido de una persona y el archivo después del cambio. Solo se guardan las que pasan los chequeos;
//! las demás van a `rechazadas.jsonl` con el motivo, para ajustar el prompt.
//!
//! Chequeos (ninguno ejecuta el código): formato completo; archivo con la extensión del lenguaje; `antes` y `despues` distintos y con
//! sintaxis válida (`php -l`, `node --check`, llaves de CSS); `despues` usa la clave de la página (`str_contains`, `includes`) más que
//! `antes`; el cambio es chico; el pedido nombra el archivo; y se puede hacer con un solo `reemplazar` (`formato::ejemplos`).
//!
//! Se puede cortar y seguir: los ejemplos que ya tienen tarea o rechazo no se vuelven a pedir.
//!
//! Con `--verificable` (solo PHP) el código no lo inventa el modelo: `despues` es el ejemplo del manual, que además se corre y tiene que dar
//! la salida que el manual dice; `antes` es ese mismo código sin las líneas que usan la clave. El modelo solo escribe el nombre del archivo
//! y el pedido. Salen menos tareas, pero con código confiable.
use std::collections::{HashMap, HashSet};
use std::io::{BufRead as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use ia_modelo::{Muestreo, Pedido, Sesion};
use ia_tokenizador::chat::{Mensaje, Rol};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::extraer::Ejemplo;
use super::formato;
use crate::editar::borrador::Cambio;
use crate::editar::chequeos;

const USO: &str = "uso: solh-ia datos generar --modelo DIR [--docs DIR] [--limite N] [--lenguaje php|js|css|html] [--verificable] [--crudo]";
const CONTEXTO: usize = 6144;
const RESPUESTA: usize = 1536;
/// Tareas aceptadas por página de la documentación, y ejemplos que se prueban por página en cada corrida.
const MAX_POR_PAGINA: usize = 2;
const MAX_INTENTOS_PAGINA: usize = 3;
/// Líneas cambiadas (agregadas más quitadas) como mucho.
const MAX_CAMBIADAS: usize = 24;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tarea {
    /// El del ejemplo de origen.
    pub id: String,
    pub fuente: String,
    pub ruta: String,
    pub commit: String,
    pub licencia: String,
    pub lenguaje: String,
    pub clave: String,
    pub archivo: String,
    pub pedido: String,
    pub analisis: String,
    pub resumen: String,
    pub antes: String,
    pub despues: String,
    /// El modelo que la armó.
    pub modelo: String,
}

const SISTEMA: &str = "Armás ejercicios para entrenar a un asistente que modifica proyectos de PHP, HTML, CSS y JavaScript. Te paso \
un ejemplo de la documentación oficial. Inventá un archivo chico y realista de un proyecto web (entre 8 y 40 líneas) al que le falte \
lo que enseña el ejemplo, y el pedido que haría una persona para agregarlo o cambiarlo. Respondé exactamente con este formato, sin \
nada antes ni después:\n\
ARCHIVO: nombre del archivo\n\
PEDIDO: una frase en español rioplatense (con voseo: «agregá», «cambiá», «validá»), como la escribiría un programador, que nombre \
el archivo; no menciones la documentación. Forma: «En <archivo> <verbo> <qué>». Describí el resultado que se quiere con palabras de \
una persona («que avise si el texto incluye la palabra») y NO nombres la función, el método, la propiedad, la etiqueta ni el selector \
que se va a usar para lograrlo.\n\
ANALISIS: una o dos frases: qué hay que cambiar y dónde\n\
RESUMEN: una frase: qué cambiaste\n\
<antes>\n\
el archivo completo antes del cambio\n\
</antes>\n\
<despues>\n\
el archivo completo después del cambio\n\
</despues>\n\
Reglas: <despues> es igual a <antes> salvo las pocas líneas que el pedido necesita (menos de 12); los dos son código válido y \
completo, sin «...» ni comentarios que expliquen el ejercicio; no copies el ejemplo: usá la misma técnica en otro contexto; nombres \
de variables y textos en español; el nombre del archivo tiene que ver con lo que hace y con el tema del proyecto que te indico (nunca index, script, main, app, test, \
ejemplo ni calculadora).";

/// Temas de proyecto web. Cada ejemplo recibe uno según su id (siempre el mismo): así los archivos inventados no repiten el mismo
/// dominio ni el mismo nombre.
const TEMAS: &[&str] = &[
    "formulario de contacto",
    "carrito de compras",
    "agenda de turnos",
    "listado de productos",
    "panel de usuarios",
    "blog de recetas",
    "inscripción a un curso",
    "reserva de canchas",
    "inventario de un kiosco",
    "encuestas de opinión",
    "galería de fotos",
    "buscador de libros",
    "registro de gastos",
    "lista de tareas",
    "cartelera de eventos",
    "ficha de clientes",
    "cotizador de envíos",
    "banco de preguntas",
    "control de asistencia",
    "menú de un restaurante",
    "tablero de noticias",
    "facturación simple",
    "préstamo de herramientas",
    "conversor de unidades",
    "login de un portal",
    "historial de pedidos",
    "calendario de feriados",
    "turnos de una veterinaria",
    "rifa de un club",
    "ranking de jugadores",
];

/// Nombres demasiado genéricos para un archivo de un proyecto inventado (sin la extensión).
const NOMBRES_GENERICOS: &[&str] = &[
    "index",
    "script",
    "main",
    "app",
    "test",
    "ejemplo",
    "demo",
    "calculadora",
    "prueba",
];

fn tema_para(e: &Ejemplo) -> &'static str {
    let n =
        e.id.bytes()
            .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    TEMAS[n % TEMAS.len()]
}

pub struct Opciones {
    modelo: PathBuf,
    docs: PathBuf,
    limite: usize,
    lenguaje: Option<String>,
    crudo: bool,
    /// Tareas con el código del manual de PHP y su salida comprobada (ver la cabecera).
    verificable: bool,
}

pub fn argumentos(args: &[std::ffi::OsString]) -> Result<Opciones, String> {
    let mut it = args.iter();
    let (mut modelo, mut docs, mut limite, mut lenguaje, mut crudo, mut verificable) = (
        None,
        PathBuf::from("docsentre"),
        usize::MAX,
        None,
        false,
        false,
    );
    while let Some(a) = it.next() {
        match a.to_str() {
            Some("--crudo") => crudo = true,
            Some("--verificable") => verificable = true,
            Some(o @ ("--modelo" | "--docs" | "--limite" | "--lenguaje")) => {
                let v = it.next().and_then(|v| v.to_str()).ok_or(USO)?;
                match o {
                    "--modelo" => modelo = Some(PathBuf::from(v)),
                    "--docs" => docs = PathBuf::from(v),
                    "--limite" => limite = v.parse().map_err(|_| "--limite: un número")?,
                    _ if ["php", "js", "css", "html"].contains(&v) => lenguaje = Some(v.to_owned()),
                    _ => return Err(USO.into()),
                }
            }
            _ => return Err(USO.into()),
        }
    }
    Ok(Opciones {
        modelo: modelo.ok_or(USO)?,
        docs,
        limite,
        lenguaje,
        crudo,
        verificable,
    })
}

fn leer_jsonl<T: for<'de> Deserialize<'de>>(ruta: &Path) -> Result<Vec<T>, String> {
    let Ok(f) = std::fs::File::open(ruta) else {
        return Ok(Vec::new());
    };
    std::io::BufReader::new(f)
        .lines()
        .map(|l| {
            let l = l.map_err(|e| e.to_string())?;
            serde_json::from_str(&l).map_err(|e| format!("{}: {e}", ruta.display()))
        })
        .collect()
}

fn agregar(ruta: &Path, v: &serde_json::Value) -> Result<(), String> {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(ruta)
        .map_err(|e| e.to_string())?;
    writeln!(f, "{v}").map_err(|e| e.to_string())
}

pub fn ejecutar(o: &Opciones) -> Result<String, String> {
    if o.verificable {
        return ejecutar_verificable(o);
    }
    let datos = o.docs.join("datos");
    let ejemplos: Vec<Ejemplo> = leer_jsonl(&datos.join("ejemplos.jsonl"))?;
    if ejemplos.is_empty() {
        return Err(format!(
            "no hay ejemplos en {} (¿corriste «datos extraer»?)",
            datos.display()
        ));
    }
    let (tareas, rechazadas) = (datos.join("tareas.jsonl"), datos.join("rechazadas.jsonl"));
    let mut hechos: HashSet<String> = HashSet::new();
    for r in [&tareas, &rechazadas] {
        for v in leer_jsonl::<serde_json::Value>(r)? {
            hechos.insert(v["id"].as_str().unwrap_or("").to_owned());
        }
    }
    if !super::correr::disponible() {
        return Err(
            "hace falta bwrap para correr lo generado en una caja (sudo apt install bubblewrap)"
                .into(),
        );
    }
    let mut aceptadas_por_pagina: HashMap<String, usize> = HashMap::new();
    for t in leer_jsonl::<Tarea>(&tareas)? {
        *aceptadas_por_pagina.entry(t.ruta).or_default() += 1;
    }
    let mut pendientes: Vec<&Ejemplo> = ejemplos
        .iter()
        .filter(|e| {
            !hechos.contains(&e.id)
                && o.lenguaje.as_ref().is_none_or(|l| *l == e.lenguaje)
                && util(e)
        })
        .collect();
    // primero lo de uso diario en la web y con clave (se puede chequear); dentro de cada grupo, por id, que es una huella: mezcla las
    // páginas (en orden de archivo saldrían todas las funciones de apache juntas)
    pendientes.sort_by_key(|e| (prioridad(e), e.clave.is_empty(), e.id.clone()));
    // pocas por página: muchas tareas de la misma página repiten lo mismo
    let mut intentos: HashMap<&str, usize> = HashMap::new();
    pendientes.retain(|e| {
        let n = intentos.entry(e.ruta.as_str()).or_default();
        *n += 1;
        *n <= MAX_INTENTOS_PAGINA
            && aceptadas_por_pagina.get(&e.ruta).copied().unwrap_or(0) < MAX_POR_PAGINA
    });
    pendientes.truncate(o.limite);
    let mut c = crate::motor::cargar(
        o.modelo
            .to_str()
            .ok_or("la carpeta del modelo no es UTF-8")?,
    )?;
    let modelo = o.modelo.to_string_lossy().into_owned();
    let capacidad = CONTEXTO.min(c.contexto_util.max(1));
    let mut sesion =
        Sesion::nueva(&c.modelo, &mut c.motor, capacidad).map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let (mut aceptadas, mut motivos) = (0, std::collections::BTreeMap::<String, usize>::new());
    for (i, e) in pendientes.iter().enumerate() {
        if aceptadas_por_pagina.get(&e.ruta).copied().unwrap_or(0) >= MAX_POR_PAGINA {
            continue;
        }
        let mensajes = [
            Mensaje::nuevo(Rol::Sistema, SISTEMA),
            Mensaje::nuevo(Rol::Usuario, pedido_para(e)),
        ];
        let prompt = c.prompt(&mensajes, Some(false))?;
        let salida = if prompt.len() + RESPUESTA > sesion.capacidad() {
            Err("el ejemplo no entra en el contexto".to_owned())
        } else {
            let p = Pedido {
                prompt: &prompt,
                max_tokens: RESPUESTA,
                parada: &c.parada,
                ids_validos: c.tokenizador.ids(),
                // un poco de variedad entre tareas, repetible por la semilla
                muestreo: Muestreo {
                    temperatura: 0.4,
                    top_p: 0.9,
                    top_k: 40,
                    penalizacion_repeticion: 1.0,
                    semilla: u64::from_str_radix(&e.id, 16).unwrap_or(0),
                },
            };
            let g = sesion
                .generar(&c.modelo, &mut c.motor, &p, &AtomicBool::new(false), |_| {})
                .map_err(|e| e.to_string())?;
            c.tokenizador
                .decodificar(&g.tokens, true)
                .map_err(|e| e.to_string())
        };
        if o.crudo {
            eprintln!(
                "--- {} {} ---\n{}",
                e.id,
                e.tema,
                salida.as_deref().unwrap_or_else(|e| e)
            );
        }
        match salida.and_then(|s| tarea(e, &s, &modelo)) {
            Ok(t) => {
                aceptadas += 1;
                *aceptadas_por_pagina.entry(t.ruta.clone()).or_default() += 1;
                agregar(
                    &tareas,
                    &serde_json::to_value(&t).map_err(|e| e.to_string())?,
                )?;
            }
            Err(motivo) => {
                *motivos
                    .entry(motivo.split(':').next().unwrap_or("").to_owned())
                    .or_default() += 1;
                agregar(&rechazadas, &json!({"id": e.id, "motivo": motivo}))?;
            }
        }
        eprintln!(
            "{}/{}: {} aceptadas ({:.0} s)",
            i + 1,
            pendientes.len(),
            aceptadas,
            t0.elapsed().as_secs_f64()
        );
    }
    let mut s = format!(
        "{aceptadas} de {} aceptadas en {:.0} s → {}\n",
        pendientes.len(),
        t0.elapsed().as_secs_f64(),
        tareas.display()
    );
    for (m, n) in motivos {
        s.push_str(&format!("  rechazadas por «{m}»: {n}\n"));
    }
    Ok(s)
}

// ---------------------------------------------------------------- tareas verificables (`--verificable`)

const SISTEMA_VERIFICABLE: &str = "Armás ejercicios para entrenar a un asistente que modifica proyectos de PHP. Te paso un archivo PHP completo \
(<despues>, el resultado esperado) y el mismo archivo al que le faltan unas líneas (<antes>). Escribí cómo se llamaría ese archivo y el pedido \
que haría una persona para que se agregue lo que falta. Respondé exactamente con este formato, sin nada antes ni después:\n\
ARCHIVO: nombre del archivo, con .php\n\
PEDIDO: una frase en español rioplatense (con voseo: «agregá», «cambiá», «validá»), como la escribiría un programador, que nombre el \
archivo. Forma: «En <archivo> <verbo> <qué>». Describí el resultado que se quiere con palabras de una persona y NO nombres la función, el \
método ni la constante que usan las líneas que faltan.\n\
ANALISIS: una o dos frases: qué hay que agregar y dónde\n\
RESUMEN: una frase: qué agregaste\n\
Reglas: el nombre del archivo tiene que ver con lo que hace el código y con el tema del proyecto que te indico (nunca index, script, main, \
app, test, ejemplo, demo ni calculadora).";

/// Líneas que se le quitan al ejemplo como mucho: con más, el cambio deja de ser chico.
const MAX_QUITADAS: usize = 3;

/// El archivo de `despues` sin las líneas que usan la clave, y esas líneas. `None` si no se quita entre 1 y `MAX_QUITADAS` líneas.
fn sin_clave(despues: &str, clave: &str) -> Option<(String, Vec<String>)> {
    let clave = clave.to_lowercase();
    let (mut resto, mut quitadas) = (String::new(), Vec::new());
    for l in despues.lines() {
        if l.to_lowercase().contains(&clave) {
            quitadas.push(l.trim().to_owned());
        } else {
            resto.push_str(l);
            resto.push('\n');
        }
    }
    (1..=MAX_QUITADAS)
        .contains(&quitadas.len())
        .then_some((resto, quitadas))
}

/// La salida sin diferencias que no importan: saltos de línea de Windows, espacios al final y líneas vacías sobrantes.
fn normalizar_salida(t: &str) -> String {
    t.replace("\r\n", "\n")
        .lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// `(antes, despues, líneas quitadas)` de un ejemplo del manual con salida, o por qué no sirve. `despues` es el código del manual y corre en la
/// caja dando la salida del manual; `antes` es válido y, corrido, da otra cosa (si no, quitar esas líneas no cambiaría nada).
fn preparar_verificable(e: &Ejemplo) -> Result<(String, String, Vec<String>), String> {
    let esperada = e.salida.as_deref().ok_or("preparar: sin salida")?;
    let mut despues = e.codigo.trim_matches('\n').to_owned();
    despues.push('\n');
    let obtenida = super::correr::salida_de("php", "ejemplo.php", &despues)
        .map_err(|m| format!("preparar: el ejemplo no corre: {m}"))?
        .ok_or("preparar: no se corre")?;
    if normalizar_salida(&obtenida) != normalizar_salida(esperada) {
        return Err("preparar: la salida no coincide con la del manual".into());
    }
    let (antes, quitadas) = sin_clave(&despues, &e.clave)
        .ok_or("preparar: no se puede quitar la clave (0 líneas, o más de 3)")?;
    if !(3..=60).contains(&antes.lines().count()) || despues.lines().count() > 60 {
        return Err("preparar: largo fuera de 3 a 60 líneas".into());
    }
    let problemas = chequeos::chequear(&[Cambio {
        ruta: "ejemplo.php".into(),
        antes: None,
        despues: Some(antes.clone()),
    }]);
    if let Some(p) = problemas.first() {
        return Err(format!(
            "preparar: sintaxis de antes: {}",
            p.texto.lines().next().unwrap_or("")
        ));
    }
    // Si sin esas líneas da lo mismo (o igual falla de otra manera, que no cuenta), el pedido no tendría ningún efecto que comprobar.
    if let Ok(Some(s)) = super::correr::salida_de("php", "ejemplo.php", &antes) {
        if normalizar_salida(&s) == normalizar_salida(esperada) {
            return Err("preparar: quitar la clave no cambia el resultado".into());
        }
    }
    Ok((antes, despues, quitadas))
}

fn pedido_verificable(e: &Ejemplo, antes: &str, despues: &str, quitadas: &[String]) -> String {
    format!(
        "Tema del proyecto (para el nombre del archivo): {}.\n<antes>\n{antes}</antes>\n<despues>\n{despues}</despues>\n\
         Lo que le falta a <antes>:\n```php\n{}\n```\n",
        tema_para(e),
        quitadas.join("\n")
    )
}

fn campo_de(salida: &str, nombre: &str) -> Result<String, String> {
    salida
        .lines()
        .find_map(|l| l.trim().strip_prefix(nombre).map(|r| r.trim().to_owned()))
        .filter(|v| !v.is_empty())
        .ok_or_else(|| format!("formato: falta {nombre}"))
}

/// Lo que escribió el modelo para una tarea verificable: el código ya está decidido (`antes` y `despues`); solo se valida el nombre del
/// archivo y el pedido.
fn tarea_verificable(
    e: &Ejemplo,
    salida: &str,
    antes: &str,
    despues: &str,
    modelo: &str,
) -> Result<Tarea, String> {
    let archivo = campo_de(salida, "ARCHIVO:")?.trim_matches('`').to_owned();
    let pedido = campo_de(salida, "PEDIDO:")?;
    let analisis = campo_de(salida, "ANALISIS:").or_else(|_| campo_de(salida, "ANÁLISIS:"))?;
    let resumen = campo_de(salida, "RESUMEN:")?;
    let nombre_ok = regex::Regex::new(r"^[A-Za-z0-9_\-]+(/[A-Za-z0-9_\-]+)*\.php$")
        .map_err(|e| e.to_string())?;
    if !nombre_ok.is_match(&archivo) {
        return Err(format!("archivo: «{archivo}» no es un .php simple"));
    }
    let base = archivo.rsplit('/').next().unwrap_or(&archivo);
    let base = base.strip_suffix(".php").unwrap_or(base).to_lowercase();
    if NOMBRES_GENERICOS.contains(&base.as_str()) {
        return Err(format!("archivo: «{archivo}» es un nombre genérico"));
    }
    if e.clave.chars().count() >= 4 && pedido.to_lowercase().contains(&e.clave.to_lowercase()) {
        return Err(format!("pedido: nombra «{}»", e.clave));
    }
    // el agente pone en el contexto los archivos que nombra el pedido: si no lo nombra, se le agrega adelante
    let nombre = archivo.rsplit('/').next().unwrap_or(&archivo);
    let pedido = if pedido.contains(nombre) {
        pedido
    } else {
        let mut letras = pedido.chars();
        let primera = letras
            .next()
            .map(|c| c.to_lowercase().to_string())
            .unwrap_or_default();
        format!("En {archivo}, {primera}{}", letras.as_str())
    };
    let t = Tarea {
        id: e.id.clone(),
        fuente: e.fuente.clone(),
        ruta: e.ruta.clone(),
        commit: e.commit.clone(),
        licencia: e.licencia.clone(),
        lenguaje: e.lenguaje.clone(),
        clave: e.clave.clone(),
        archivo,
        pedido,
        analisis,
        resumen,
        antes: antes.to_owned(),
        despues: despues.to_owned(),
        modelo: modelo.to_owned(),
    };
    formato::ejemplos(&t).map_err(|m| format!("formato del agente: {m}"))?;
    Ok(t)
}

fn ejecutar_verificable(o: &Opciones) -> Result<String, String> {
    if o.lenguaje.as_deref().is_some_and(|l| l != "php") {
        return Err(
            "--verificable solo sirve para PHP (los ejemplos del manual con salida)".into(),
        );
    }
    let datos = o.docs.join("datos");
    let ejemplos: Vec<Ejemplo> = leer_jsonl(&datos.join("ejemplos.jsonl"))?;
    if ejemplos.is_empty() {
        return Err(format!(
            "no hay ejemplos en {} (¿corriste «datos extraer»?)",
            datos.display()
        ));
    }
    if !super::correr::disponible() {
        return Err(
            "hace falta bwrap para correr los ejemplos en una caja (sudo apt install bubblewrap)"
                .into(),
        );
    }
    // Las tareas van al mismo `tareas.jsonl`; los descartes, aparte: lo que el modo normal rechazó todavía puede servir aquí.
    let tareas = datos.join("tareas.jsonl");
    let rechazadas = datos.join("rechazadas-verificables.jsonl");
    let mut hechos: HashSet<String> = HashSet::new();
    for r in [&tareas, &rechazadas] {
        for v in leer_jsonl::<serde_json::Value>(r)? {
            hechos.insert(v["id"].as_str().unwrap_or("").to_owned());
        }
    }
    let mut aceptadas_por_pagina: HashMap<String, usize> = HashMap::new();
    for t in leer_jsonl::<Tarea>(&tareas)? {
        *aceptadas_por_pagina.entry(t.ruta).or_default() += 1;
    }
    let mut pendientes: Vec<&Ejemplo> = ejemplos
        .iter()
        .filter(|e| {
            e.lenguaje == "php"
                && e.salida.is_some()
                && !e.clave.is_empty()
                && !e.malo
                && !hechos.contains(&e.id)
        })
        .collect();
    pendientes.sort_by_key(|e| (prioridad(e), e.id.clone()));
    let mut c = crate::motor::cargar(
        o.modelo
            .to_str()
            .ok_or("la carpeta del modelo no es UTF-8")?,
    )?;
    let modelo = o.modelo.to_string_lossy().into_owned();
    let capacidad = CONTEXTO.min(c.contexto_util.max(1));
    let mut sesion =
        Sesion::nueva(&c.modelo, &mut c.motor, capacidad).map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let (mut aceptadas, mut pedidas) = (0, 0);
    let mut motivos = std::collections::BTreeMap::<String, usize>::new();
    let mut intentos_pagina: HashMap<&str, usize> = HashMap::new();
    for e in pendientes {
        if pedidas >= o.limite {
            break;
        }
        let n = intentos_pagina.entry(e.ruta.as_str()).or_default();
        if *n >= MAX_INTENTOS_PAGINA
            || aceptadas_por_pagina.get(&e.ruta).copied().unwrap_or(0) >= MAX_POR_PAGINA
        {
            continue;
        }
        *n += 1;
        // Lo que no sirve se descarta sin molestar al modelo (y no cuenta para `--limite`).
        let (antes, despues, quitadas) = match preparar_verificable(e) {
            Ok(x) => x,
            Err(motivo) => {
                *motivos
                    .entry(motivo.split(':').take(2).collect::<Vec<_>>().join(":"))
                    .or_default() += 1;
                agregar(&rechazadas, &json!({"id": e.id, "motivo": motivo}))?;
                continue;
            }
        };
        pedidas += 1;
        let mensajes = [
            Mensaje::nuevo(Rol::Sistema, SISTEMA_VERIFICABLE),
            Mensaje::nuevo(
                Rol::Usuario,
                pedido_verificable(e, &antes, &despues, &quitadas),
            ),
        ];
        let prompt = c.prompt(&mensajes, Some(false))?;
        let salida = if prompt.len() + RESPUESTA > sesion.capacidad() {
            Err("el ejemplo no entra en el contexto".to_owned())
        } else {
            let p = Pedido {
                prompt: &prompt,
                max_tokens: RESPUESTA,
                parada: &c.parada,
                ids_validos: c.tokenizador.ids(),
                muestreo: Muestreo {
                    temperatura: 0.4,
                    top_p: 0.9,
                    top_k: 40,
                    penalizacion_repeticion: 1.0,
                    semilla: u64::from_str_radix(&e.id, 16).unwrap_or(0),
                },
            };
            let g = sesion
                .generar(&c.modelo, &mut c.motor, &p, &AtomicBool::new(false), |_| {})
                .map_err(|e| e.to_string())?;
            c.tokenizador
                .decodificar(&g.tokens, true)
                .map_err(|e| e.to_string())
        };
        if o.crudo {
            eprintln!(
                "--- {} {} ---\n{}",
                e.id,
                e.tema,
                salida.as_deref().unwrap_or_else(|e| e)
            );
        }
        match salida.and_then(|s| tarea_verificable(e, &s, &antes, &despues, &modelo)) {
            Ok(t) => {
                aceptadas += 1;
                *aceptadas_por_pagina.entry(t.ruta.clone()).or_default() += 1;
                agregar(
                    &tareas,
                    &serde_json::to_value(&t).map_err(|e| e.to_string())?,
                )?;
            }
            Err(motivo) => {
                *motivos
                    .entry(motivo.split(':').next().unwrap_or("").to_owned())
                    .or_default() += 1;
                agregar(&rechazadas, &json!({"id": e.id, "motivo": motivo}))?;
            }
        }
        eprintln!(
            "{pedidas}/{}: {aceptadas} aceptadas ({:.0} s)",
            o.limite,
            t0.elapsed().as_secs_f64()
        );
    }
    let mut s = format!(
        "{aceptadas} aceptadas de {pedidas} pedidas al modelo en {:.0} s → {}\n",
        t0.elapsed().as_secs_f64(),
        tareas.display()
    );
    for (m, n) in motivos {
        s.push_str(&format!("  descartadas por «{m}»: {n}\n"));
    }
    Ok(s)
}

/// Las partes del manual de PHP que más se usan en un proyecto web.
const PHP_WEB: &[&str] = &[
    "language/",
    "features/",
    "reference/array/",
    "reference/strings/",
    "reference/json/",
    "reference/filter/",
    "reference/pdo/",
    "reference/pdo_mysql/",
    "reference/mysqli/",
    "reference/datetime/",
    "reference/session/",
    "reference/url/",
    "reference/var/",
    "reference/funchand/",
    "reference/math/",
    "reference/pcre/",
    "reference/mbstring/",
    "reference/ctype/",
    "reference/password/",
    "reference/hash/",
    "reference/network/",
    "reference/filesystem/",
    "reference/classobj/",
    "reference/spl/",
    "reference/errorfunc/",
    "reference/outcontrol/",
    "reference/info/",
];
/// Las interfaces del DOM y de la web que más se usan.
const MDN_API_WEB: &[&str] = &[
    "document/",
    "element/",
    "eventtarget/",
    "window/",
    "fetch_api/",
    "fetch/",
    "htmlelement/",
    "htmlformelement/",
    "htmlinputelement/",
    "htmlselectelement/",
    "node/",
    "storage/",
    "url/",
    "urlsearchparams/",
    "formdata/",
    "response/",
    "request/",
    "console/",
    "event/",
    "domtokenlist/",
    "htmltemplateelement/",
    "headers/",
    "keyboardevent/",
    "mouseevent/",
];

/// Si el ejemplo sirve para una tarea: el CSS, solo de las páginas de CSS (en las de otras cosas, el CSS es decorado y el modelo
/// terminaba metiendo HTML o propiedades de JS en un .css).
fn util(e: &Ejemplo) -> bool {
    e.lenguaje != "css"
        || e.fuente != "mdn-en"
        || e.ruta.contains("/web/css/")
        || e.ruta.contains("/learn_web_development/")
}

/// 0: lo de uso diario en un proyecto web; 1: el resto.
fn prioridad(e: &Ejemplo) -> u8 {
    let web = match e.fuente.as_str() {
        "php-en" => PHP_WEB.iter().any(|p| e.ruta.starts_with(p)),
        _ => match e.ruta.split_once("/web/api/") {
            Some((_, resto)) => MDN_API_WEB.iter().any(|p| resto.starts_with(p)),
            None => true,
        },
    };
    u8::from(!web)
}

/// Líneas del ejemplo que aparecen tal cual en `antes` (sin contar las cortas: `}`, `<?php`).
fn lineas_copiadas(codigo: &str, antes: &str) -> usize {
    let de_antes: HashSet<&str> = antes.lines().map(str::trim).collect();
    codigo
        .lines()
        .map(str::trim)
        .filter(|l| l.len() >= 20 && de_antes.contains(l))
        .count()
}

fn pedido_para(e: &Ejemplo) -> String {
    let ext = extension(&e.lenguaje);
    let mut s = format!("Tema: {}\nContexto: {}\n", e.tema, e.contexto);
    if !e.titulo.is_empty() {
        s.push_str(&format!("Ejemplo: {}\n", e.titulo));
    }
    s.push_str(&format!("```{}\n{}\n```\n", e.lenguaje, e.codigo));
    if let Some(salida) = &e.salida {
        s.push_str(&format!("Salida del ejemplo:\n```\n{salida}\n```\n"));
    }
    s.push_str(&format!(
        "\nEl archivo es .{ext}. Tema del proyecto: {}.",
        tema_para(e)
    ));
    if e.malo {
        s.push_str(" La documentación muestra este código como incorrecto: <antes> tiene ese error y el pedido es corregirlo.");
    } else if !e.clave.is_empty() {
        s.push_str(&format!(
            " <despues> tiene que usar `{}` y <antes> no.",
            e.clave
        ));
    }
    s
}

fn extension(lenguaje: &str) -> &str {
    match lenguaje {
        "js" => "js",
        "css" => "css",
        "html" => "html",
        _ => "php",
    }
}

/// Lee la respuesta del modelo y la chequea.
fn tarea(e: &Ejemplo, salida: &str, modelo: &str) -> Result<Tarea, String> {
    let campo = |nombre: &str| -> Result<String, String> {
        salida
            .lines()
            .find_map(|l| l.trim().strip_prefix(nombre).map(|r| r.trim().to_owned()))
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("formato: falta {nombre}"))
    };
    let bloque = |nombre: &str| -> Result<String, String> {
        let (a, c) = (format!("<{nombre}>"), format!("</{nombre}>"));
        let i = salida
            .find(&a)
            .ok_or_else(|| format!("formato: falta {a}"))?
            + a.len();
        // si termina sin cerrar el último bloque, el bloque llega hasta el final
        let j = match salida[i..].find(&c) {
            Some(j) => i + j,
            None if nombre == "despues" => salida.len(),
            None => return Err(format!("formato: falta {c}")),
        };
        let mut t = salida[i..j].trim_matches('\n').to_owned();
        // a veces lo envuelve en una cerca de código
        if t.starts_with("```") {
            t = t.lines().skip(1).collect::<Vec<_>>().join("\n");
            if let Some(k) = t.rfind("```") {
                t.truncate(k);
            }
            t = t.trim_matches('\n').to_owned();
        }
        Ok(format!("{t}\n"))
    };
    let archivo = campo("ARCHIVO:")?.trim_matches('`').to_owned();
    let pedido = campo("PEDIDO:")?;
    let analisis = campo("ANALISIS:").or_else(|_| campo("ANÁLISIS:"))?;
    let resumen = campo("RESUMEN:")?;
    let (antes, despues) = (bloque("antes")?, bloque("despues")?);
    let ext = extension(&e.lenguaje);
    let nombre_ok = regex::Regex::new(&format!(r"^[A-Za-z0-9_\-]+(/[A-Za-z0-9_\-]+)*\.{ext}$"))
        .map_err(|e| e.to_string())?;
    if !nombre_ok.is_match(&archivo) {
        return Err(format!("archivo: «{archivo}» no es un .{ext} simple"));
    }
    let base = archivo.rsplit('/').next().unwrap_or(&archivo);
    let base = base
        .strip_suffix(&format!(".{ext}"))
        .unwrap_or(base)
        .to_lowercase();
    if NOMBRES_GENERICOS.contains(&base.as_str()) {
        return Err(format!("archivo: «{archivo}» es un nombre genérico"));
    }
    // el pedido describe el resultado, no la función o propiedad que se va a usar (las claves cortas dan falsos positivos)
    if e.clave.chars().count() >= 4
        && !e.malo
        && pedido.to_lowercase().contains(&e.clave.to_lowercase())
    {
        return Err(format!("pedido: nombra «{}»", e.clave));
    }
    if antes == despues {
        return Err("sin cambio: antes y después son iguales".into());
    }
    if antes.contains("...")
        || despues.contains("...")
        || antes.contains('…')
        || despues.contains('…')
    {
        return Err("incompleto: tiene «...»".into());
    }
    if lineas_copiadas(&e.codigo, &antes) >= 2 {
        return Err("copia: antes copia el ejemplo".into());
    }
    if !(3..=60).contains(&antes.lines().count()) {
        return Err(format!("largo: {} líneas", antes.lines().count()));
    }
    // el agente pone en el contexto los archivos que nombra el pedido: si no lo nombra, se le agrega adelante
    let nombre = archivo.rsplit('/').next().unwrap_or(&archivo);
    let pedido = if pedido.contains(nombre) {
        pedido
    } else {
        let mut letras = pedido.chars();
        let primera = letras
            .next()
            .map(|c| c.to_lowercase().to_string())
            .unwrap_or_default();
        format!("En {archivo}, {primera}{}", letras.as_str())
    };
    for (cual, texto) in [("antes", &antes), ("despues", &despues)] {
        let problemas = chequeos::chequear(&[Cambio {
            ruta: archivo.clone(),
            antes: None,
            despues: Some(texto.clone()),
        }]);
        if let Some(p) = problemas.first() {
            return Err(format!(
                "sintaxis: {cual}: {}",
                p.texto.lines().next().unwrap_or("")
            ));
        }
    }
    if !e.clave.is_empty() && !e.malo {
        let veces = |t: &str| t.to_lowercase().matches(&e.clave.to_lowercase()).count();
        if veces(&despues) <= veces(&antes) {
            return Err(format!("clave: después no agrega «{}»", e.clave));
        }
    }
    // se corre (en una caja, sin red): PHP y el JS que no es del navegador
    if let Err(m) = super::correr::correr(&e.lenguaje, &archivo, &despues) {
        return Err(format!("corre: {m}"));
    }
    let diff = crate::editar::diff::unificado(&archivo, Some(&antes), Some(&despues));
    let cambiadas = diff
        .lines()
        .skip(2)
        .filter(|l| l.starts_with('+') || l.starts_with('-'))
        .count();
    if cambiadas > MAX_CAMBIADAS {
        return Err(format!("grande: {cambiadas} líneas cambiadas"));
    }
    let t = Tarea {
        id: e.id.clone(),
        fuente: e.fuente.clone(),
        ruta: e.ruta.clone(),
        commit: e.commit.clone(),
        licencia: e.licencia.clone(),
        lenguaje: e.lenguaje.clone(),
        clave: e.clave.clone(),
        archivo,
        pedido,
        analisis,
        resumen,
        antes,
        despues,
        modelo: modelo.to_owned(),
    };
    formato::ejemplos(&t).map_err(|m| format!("formato del agente: {m}"))?;
    Ok(t)
}

