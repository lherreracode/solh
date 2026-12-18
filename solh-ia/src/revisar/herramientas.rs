//! Las herramientas del agente de revisión (R5 de `docs/revisar.md`): todas de solo lectura y sobre el repo que se revisa.
//!
//! Cada una tiene su esquema JSON (lo que ve el modelo en la plantilla) y sus argumentos se validan antes de hacer nada: un pedido
//! mal armado vuelve como texto de error, para que el modelo lo corrija, y nunca se ejecuta. Las mismas reglas que `recolectar`:
//! las rutas se resuelven y tienen que quedar dentro de la carpeta (nada de `..` ni enlaces que salgan), los binarios y los
//! generados no se leen, git corre con las opciones seguras y lo que escribe el modelo nunca arma un comando. Cada resultado tiene
//! un tope, para no llenar el contexto.
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use super::recolectar::{self, Cambios, Git};

/// Líneas que devuelve `leer_archivo` como mucho por pedido.
const MAX_LINEAS: usize = 150;
/// Coincidencias que devuelve `buscar` como mucho.
const MAX_COINCIDENCIAS: usize = 30;
/// Rutas que devuelve `listar_archivos` como mucho.
const MAX_RUTAS: usize = 200;
/// Caracteres de cualquier resultado.
const MAX_RESULTADO: usize = 6000;

/// El repo que se revisa, visto por las herramientas.
pub struct Repo<'a> {
    raiz: PathBuf,
    dentro: PathBuf,
    /// Los archivos del repo (con seguimiento y sin seguimiento no ignorados), relativos a la raíz.
    archivos: Vec<String>,
    cambios: &'a Cambios,
}

impl<'a> Repo<'a> {
    pub fn abrir(cambios: &'a Cambios) -> Result<Self, String> {
        let git = Git::abrir(&cambios.raiz)?;
        let salida = git.salida(&[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])?;
        let mut archivos: Vec<String> = salida
            .split(|b| *b == 0)
            .filter(|r| !r.is_empty())
            .filter_map(|r| String::from_utf8(r.to_vec()).ok())
            .filter(|r| !recolectar::excluido(r))
            .collect();
        archivos.sort();
        archivos.dedup();
        let raiz = cambios
            .raiz
            .canonicalize()
            .map_err(|e| format!("{}: {e}", cambios.raiz.display()))?;
        Ok(Self {
            dentro: raiz.clone(),
            raiz,
            archivos,
            cambios,
        })
    }

    /// Los archivos del repo (relativos a la raíz).
    pub fn archivos(&self) -> &[String] {
        &self.archivos
    }

    /// Un archivo del repo, con las reglas de lectura de siempre.
    pub fn leer(&self, ruta: &str) -> Result<String, String> {
        recolectar::leer(&self.raiz, &self.dentro, &self.ruta(ruta)?)
    }

    /// El archivo que cambió en `ruta`, si cambió.
    pub fn cambio(&self, ruta: &str) -> Option<&recolectar::Archivo> {
        self.cambios.archivos.iter().find(|a| a.ruta == ruta)
    }

    /// Las herramientas, en el formato de `tools` de las plantillas de chat.
    pub fn esquemas() -> Vec<Value> {
        let f = |nombre: &str, descripcion: &str, propiedades: Value, requeridos: &[&str]| {
            json!({"type": "function", "function": {"name": nombre, "description": descripcion, "parameters": {
                "type": "object", "properties": propiedades, "required": requeridos}}})
        };
        vec![
            f(
                "leer_archivo",
                "Lee un archivo del repositorio, con número de línea. Para archivos largos, pedir un rango.",
                json!({"ruta": {"type": "string", "description": "ruta relativa a la raíz del repositorio"},
                       "desde": {"type": "integer", "description": "primera línea (desde 1)"},
                       "hasta": {"type": "integer", "description": "última línea"}}),
                &["ruta"],
            ),
            f(
                "buscar",
                "Busca un texto literal (no regex) en los archivos del repositorio y devuelve ruta:línea: contenido.",
                json!({"texto": {"type": "string"},
                       "ruta": {"type": "string", "description": "opcional: solo en esta carpeta o archivo"}}),
                &["texto"],
            ),
            f(
                "listar_archivos",
                "Lista los archivos del repositorio, o los de una carpeta.",
                json!({"carpeta": {"type": "string"}}),
                &[],
            ),
            f(
                "ver_diff",
                "Muestra el diff de otro archivo que cambió en esta revisión.",
                json!({"ruta": {"type": "string"}}),
                &["ruta"],
            ),
            f("ver_cambios", "Lista los archivos que cambiaron en esta revisión.", json!({}), &[]),
        ]
    }

    /// Ejecuta una llamada del modelo. El resultado (o el error) es el texto que vuelve como mensaje `tool`.
    pub fn ejecutar(&self, nombre: &str, argumentos: &Value) -> String {
        let r = match nombre {
            "leer_archivo" => self.leer_archivo(argumentos),
            "buscar" => self.buscar(argumentos),
            "listar_archivos" => self.listar(argumentos),
            "ver_diff" => self.ver_diff(argumentos),
            "ver_cambios" => argumentos_de(argumentos, &[]).map(|_| {
                self.cambios
                    .archivos
                    .iter()
                    .map(|a| a.ruta.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            }),
            otra => Err(format!("no existe la herramienta {otra:?}")),
        };
        let texto = match r {
            Ok(t) if t.is_empty() => "(vacío)".to_owned(),
            Ok(t) => t,
            Err(e) => format!("Error: {e}"),
        };
        recortar(&texto, MAX_RESULTADO)
    }

    /// Una ruta del modelo, normalizada (sin `./` ni `/` al principio) y sin `..`. Que exista y no salga se ve al leer.
    fn ruta(&self, r: &str) -> Result<String, String> {
        let r = r.trim().trim_start_matches("./").trim_start_matches('/');
        if r.is_empty() || r.contains('\0') || r.split('/').any(|p| p == "..") {
            return Err(format!("ruta no válida: {r:?}"));
        }
        Ok(r.trim_end_matches('/').to_owned())
    }

    fn leer_archivo(&self, a: &Value) -> Result<String, String> {
        let a = argumentos_de(a, &["ruta", "desde", "hasta"])?;
        let ruta = self.ruta(texto(a, "ruta")?)?;
        let contenido = recolectar::leer(&self.raiz, &self.dentro, &ruta)?;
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
        let prefijo = match a.get("ruta") {
            Some(_) => Some(self.ruta(texto(a, "ruta")?)?),
            None => None,
        };
        let mut s = String::new();
        let mut n = 0;
        for ruta in self
            .archivos
            .iter()
            .filter(|r| dentro_de(r, prefijo.as_deref()))
        {
            // los que no se pueden leer (binarios, enlaces, grandes) se saltean en silencio
            let Ok(contenido) = recolectar::leer(&self.raiz, &self.dentro, ruta) else {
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
                "… y {} más (afinar la búsqueda o limitarla con «ruta»)\n",
                n - MAX_COINCIDENCIAS
            ));
        }
        Ok(s)
    }

    fn listar(&self, a: &Value) -> Result<String, String> {
        let a = argumentos_de(a, &["carpeta"])?;
        let prefijo = match a.get("carpeta") {
            Some(_) => Some(self.ruta(texto(a, "carpeta")?)?),
            None => None,
        };
        let rutas: Vec<&str> = self
            .archivos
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

    fn ver_diff(&self, a: &Value) -> Result<String, String> {
        let a = argumentos_de(a, &["ruta"])?;
        let ruta = self.ruta(texto(a, "ruta")?)?;
        let archivo = self
            .cambios
            .archivos
            .iter()
            .find(|x| x.ruta == ruta)
            .ok_or_else(|| {
                format!("{ruta} no cambió en esta revisión (ver_cambios lista los que sí)")
            })?;
        Ok(if archivo.nuevo {
            format!("{ruta} es nuevo: leer_archivo lo muestra entero.")
        } else {
            archivo.diff.clone()
        })
    }
}

/// `r` está en la carpeta o es el archivo `prefijo` (o no hay prefijo).
fn dentro_de(r: &str, prefijo: Option<&str>) -> bool {
    match prefijo {
        None => true,
        Some(p) => r == p || r.starts_with(&format!("{p}/")),
    }
}

/// Los argumentos como objeto, sin claves desconocidas.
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
        // algunos modelos mandan los números como texto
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
