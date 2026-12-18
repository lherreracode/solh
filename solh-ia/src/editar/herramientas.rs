//! Las herramientas del agente que escribe (E2 de `docs/editar.md`): leer, buscar y listar sobre el borrador (el modelo ve sus
//! propios cambios) y las tres que escriben, que solo tocan el borrador. Los argumentos se validan antes de hacer nada y un
//! pedido mal armado vuelve como texto de error para que el modelo lo corrija.
use std::path::Path;

use serde_json::{json, Map, Value};

use super::borrador::{Borrador, Cambio};
use crate::revisar::recolectar;

const MAX_LINEAS: usize = 150;
const MAX_COINCIDENCIAS: usize = 30;
const MAX_RUTAS: usize = 200;
const MAX_RESULTADO: usize = 6000;
/// Archivos que se listan del proyecto como mucho.
const MAX_ARCHIVOS: usize = 5000;
/// Carpetas que no se recorren.
const SALTEAR: &[&str] = &[
    ".git",
    "node_modules",
    "vendor",
    "target",
    "dist",
    "build",
    ".cache",
];

pub(crate) const NOMBRES: [&str; 6] = [
    "leer_archivo",
    "buscar",
    "listar_archivos",
    "reemplazar",
    "crear_archivo",
    "borrar_archivo",
];

pub struct Herramientas {
    borrador: Borrador,
    /// Los archivos del proyecto al empezar (más los que crea el borrador).
    archivos: Vec<String>,
    dentro: std::path::PathBuf,
}

impl Herramientas {
    pub fn abrir(carpeta: &Path) -> Result<Self, String> {
        let borrador = Borrador::nuevo(carpeta)?;
        let dentro = carpeta
            .canonicalize()
            .map_err(|e| format!("{}: {e}", carpeta.display()))?;
        let mut archivos = Vec::new();
        recorrer(&dentro, &dentro, &mut archivos);
        archivos.sort();
        Ok(Self {
            borrador,
            archivos,
            dentro,
        })
    }

    /// Los archivos del proyecto (sin los del borrador que todavía no existen).
    pub fn archivos(&self) -> &[String] {
        &self.archivos
    }

    pub fn leer(&self, ruta: &str) -> Result<String, String> {
        self.borrador.leer(ruta)
    }

    pub fn cambios(&self) -> Vec<Cambio> {
        self.borrador.cambios()
    }

    /// Los archivos actuales: los del proyecto menos los borrados más los creados.
    fn vigentes(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .archivos
            .iter()
            .filter(|r| self.borrador.leer(r).is_ok())
            .cloned()
            .collect();
        for c in self.borrador.cambios() {
            if c.antes.is_none() && c.despues.is_some() && !v.contains(&c.ruta) {
                v.push(c.ruta);
            }
        }
        v.sort();
        v
    }

    /// La herramienta cambia el borrador (y no solo lee).
    pub fn escribe(nombre: &str) -> bool {
        matches!(nombre, "reemplazar" | "crear_archivo" | "borrar_archivo")
    }

    pub fn esquemas() -> Vec<Value> {
        let f = |nombre: &str, descripcion: &str, propiedades: Value, requeridos: &[&str]| {
            json!({"type": "function", "function": {"name": nombre, "description": descripcion, "parameters": {
                "type": "object", "properties": propiedades, "required": requeridos}}})
        };
        vec![
            f(
                "leer_archivo",
                "Lee un archivo del proyecto, con número de línea. Para archivos largos, pedir un rango.",
                json!({"ruta": {"type": "string", "description": "ruta relativa a la carpeta del proyecto"},
                       "desde": {"type": "integer"}, "hasta": {"type": "integer"}}),
                &["ruta"],
            ),
            f(
                "buscar",
                "Busca un texto literal (no regex) en los archivos del proyecto y devuelve ruta:línea: contenido.",
                json!({"texto": {"type": "string"},
                       "ruta": {"type": "string", "description": "opcional: solo en esta carpeta o archivo"}}),
                &["texto"],
            ),
            f(
                "listar_archivos",
                "Lista los archivos del proyecto, o los de una carpeta.",
                json!({"carpeta": {"type": "string"}}),
                &[],
            ),
            f(
                "reemplazar",
                "Cambia un archivo existente: reemplaza el texto «buscar», que tiene que aparecer una sola vez y copiarse exacto (con \
                 sus espacios), por «poner». Para cambiar varios lugares, llamarla varias veces.",
                json!({"ruta": {"type": "string"}, "buscar": {"type": "string"}, "poner": {"type": "string"}}),
                &["ruta", "buscar", "poner"],
            ),
            f(
                "crear_archivo",
                "Crea un archivo nuevo con su contenido completo. Si ya existe, usar reemplazar.",
                json!({"ruta": {"type": "string"}, "contenido": {"type": "string"}}),
                &["ruta", "contenido"],
            ),
            f(
                "borrar_archivo",
                "Borra un archivo del proyecto.",
                json!({"ruta": {"type": "string"}}),
                &["ruta"],
            ),
        ]
    }

    pub fn ejecutar(&mut self, nombre: &str, argumentos: &Value) -> String {
        let r = match nombre {
            "leer_archivo" => self.leer_archivo(argumentos),
            "buscar" => self.buscar(argumentos),
            "listar_archivos" => self.listar(argumentos),
            "reemplazar" => argumentos_de(argumentos, &["ruta", "buscar", "poner"]).and_then(|a| {
                let (ruta, buscar, poner) =
                    (ruta_de(a, "ruta")?, texto(a, "buscar")?, texto(a, "poner")?);
                self.borrador.reemplazar(&ruta, buscar, poner)
            }),
            "crear_archivo" => argumentos_de(argumentos, &["ruta", "contenido"]).and_then(|a| {
                let (ruta, contenido) = (ruta_de(a, "ruta")?, texto(a, "contenido")?);
                self.borrador.crear(&ruta, contenido)
            }),
            "borrar_archivo" => argumentos_de(argumentos, &["ruta"])
                .and_then(|a| self.borrador.borrar(&ruta_de(a, "ruta")?)),
            otra => Err(format!("no existe la herramienta {otra:?}")),
        };
        let t = match r {
            Ok(t) if t.is_empty() => "(vacío)".to_owned(),
            Ok(t) => t,
            Err(e) => format!("Error: {e}"),
        };
        recortar(&t, MAX_RESULTADO)
    }

    fn leer_archivo(&self, a: &Value) -> Result<String, String> {
        let a = argumentos_de(a, &["ruta", "desde", "hasta"])?;
        let ruta = ruta_de(a, "ruta")?;
        let contenido = self.borrador.leer(&ruta)?;
        let lineas: Vec<&str> = contenido.lines().collect();
        let total = lineas.len();
        let desde = entero(a, "desde")?.unwrap_or(1).max(1);
        let hasta = entero(a, "hasta")?
            .unwrap_or(total)
            .min(total)
            .min(desde + MAX_LINEAS - 1);
        if desde > total.max(1) {
            return Err(format!("{ruta} tiene {total} líneas"));
        }
        let mut s = format!("{ruta} (líneas {desde}-{hasta} de {total}):\n");
        for (i, l) in lineas.iter().enumerate().take(hasta).skip(desde - 1) {
            s.push_str(&format!("{:>5}  {l}\n", i + 1));
        }
        if hasta < total {
            s.push_str(&format!(
                "… (siguen hasta la línea {total}: pedir otro rango)\n"
            ));
        }
        Ok(s)
    }

    fn buscar(&self, a: &Value) -> Result<String, String> {
        let a = argumentos_de(a, &["texto", "ruta"])?;
        let buscado = texto(a, "texto")?;
        if buscado.trim().len() < 2 {
            return Err("el texto tiene que tener al menos 2 caracteres".into());
        }
        let prefijo = a.get("ruta").map(|_| ruta_de(a, "ruta")).transpose()?;
        let (mut s, mut n) = (String::new(), 0);
        for ruta in self
            .vigentes()
            .iter()
            .filter(|r| dentro_de(r, prefijo.as_deref()))
        {
            let Ok(contenido) = self.borrador.leer(ruta) else {
                continue;
            };
            for (i, l) in contenido.lines().enumerate() {
                if l.contains(buscado) {
                    n += 1;
                    if n <= MAX_COINCIDENCIAS {
                        s.push_str(&format!("{ruta}:{}: {}\n", i + 1, recortar(l.trim(), 200)));
                    }
                }
            }
        }
        if n == 0 {
            return Ok(format!("Sin coincidencias para {buscado:?}."));
        }
        if n > MAX_COINCIDENCIAS {
            s.push_str(&format!(
                "… y {} más (afinar la búsqueda)\n",
                n - MAX_COINCIDENCIAS
            ));
        }
        Ok(s)
    }

    fn listar(&self, a: &Value) -> Result<String, String> {
        let a = argumentos_de(a, &["carpeta"])?;
        let prefijo = a
            .get("carpeta")
            .map(|_| ruta_de(a, "carpeta"))
            .transpose()?;
        let v = self.vigentes();
        let rutas: Vec<&str> = v
            .iter()
            .filter(|r| dentro_de(r, prefijo.as_deref()))
            .map(String::as_str)
            .collect();
        let mut s = rutas
            .iter()
            .take(MAX_RUTAS)
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        if rutas.len() > MAX_RUTAS {
            s.push_str(&format!(
                "\n… y {} más (pedir una carpeta)",
                rutas.len() - MAX_RUTAS
            ));
        }
        Ok(s)
    }

    #[allow(dead_code)]
    pub fn carpeta(&self) -> &Path {
        &self.dentro
    }
}

/// Recorre `dir` sin entrar a las carpetas de `SALTEAR` ni a las ocultas, sin seguir enlaces.
fn recorrer(raiz: &Path, dir: &Path, salida: &mut Vec<String>) {
    let Ok(entradas) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entradas.flatten() {
        if salida.len() >= MAX_ARCHIVOS {
            return;
        }
        let Ok(tipo) = e.file_type() else { continue };
        let nombre = e.file_name().to_string_lossy().into_owned();
        if tipo.is_dir() {
            if !SALTEAR.contains(&nombre.as_str()) && !nombre.starts_with('.') {
                recorrer(raiz, &e.path(), salida);
            }
        } else if tipo.is_file() {
            if let Ok(rel) = e.path().strip_prefix(raiz) {
                let rel = rel.to_string_lossy().replace('\\', "/");
                if !recolectar::excluido(&rel) && recolectar::leer(raiz, raiz, &rel).is_ok() {
                    salida.push(rel);
                }
            }
        }
    }
}

fn dentro_de(r: &str, prefijo: Option<&str>) -> bool {
    match prefijo {
        None => true,
        Some(p) => r == p || r.starts_with(&format!("{p}/")),
    }
}

/// La ruta del modelo sin `./` ni `/` al principio ni `/` al final (que sea válida lo decide el borrador).
fn ruta_de(a: &Map<String, Value>, campo: &str) -> Result<String, String> {
    let r = texto(a, campo)?.trim();
    let r = r.trim_start_matches("./").trim_start_matches('/');
    Ok(r.trim_end_matches('/').to_owned())
}

fn argumentos_de<'v>(a: &'v Value, permitidas: &[&str]) -> Result<&'v Map<String, Value>, String> {
    static VACIO: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();
    let obj = match a {
        Value::Object(o) => o,
        Value::Null => VACIO.get_or_init(Map::new),
        _ => return Err("los argumentos tienen que ser un objeto JSON".into()),
    };
    if let Some(k) = obj.keys().find(|k| !permitidas.contains(&k.as_str())) {
        return Err(format!(
            "argumento desconocido {k:?} (se aceptan: {})",
            permitidas.join(", ")
        ));
    }
    Ok(obj)
}

fn texto<'v>(a: &'v Map<String, Value>, campo: &str) -> Result<&'v str, String> {
    a.get(campo)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("falta «{campo}» (texto)"))
}

fn entero(a: &Map<String, Value>, campo: &str) -> Result<Option<usize>, String> {
    match a.get(campo) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("«{campo}» tiene que ser un número")),
        Some(v) => v
            .as_u64()
            .map(|n| Some(n as usize))
            .ok_or_else(|| format!("«{campo}» tiene que ser un número")),
    }
}

fn recortar(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}… (recortado)", &s[..i]),
        None => s.to_owned(),
    }
}

