//! La plantilla de chat de `tokenizer_config.json` (Jinja) para los modelos que no usan la de Qwen2.5 escrita en código
//! ([`crate::chat::qwen2`]). Se ejecuta con el entorno de `transformers`: `trim_blocks`, `lstrip_blocks`, `loopcontrols`, métodos de
//! Python (`.strip()`, `.startswith()`…), `raise_exception`, `strftime_now`, `bos_token`, `eos_token` y su `tojson`
//! (`json.dumps(x, ensure_ascii=False)`).
//!
//! El contenido de los mensajes no puede volverse tokens especiales: si un usuario escribe `<|eot_id|>`, se tokeniza como texto
//! (igual que con la de Qwen2.5). Para saber qué parte del texto que arma la plantilla es contenido, se renderiza dos veces: una
//! con un marcador en lugar de cada contenido, para ver la estructura, y otra con el contenido de verdad. Lo que no es marcador es
//! plantilla, y cada marcador corresponde al contenido tal cual o recortado (`| trim`, que usan Llama 3 y otras). Si la plantilla
//! hace otra cosa con el contenido, se rechaza: mejor un error que un prompt distinto al del modelo.
use minijinja::value::{Kwargs, Value as JValor};
use minijinja::{Environment, ErrorKind};
use serde_json::Value;

use crate::chat::{a_json_con, Mensaje, Pieza, Rol};
use crate::{Error, Resultado};

/// Inicio y fin de cada marcador: caracteres de uso privado, que no aparecen en el texto de las plantillas.
const ABRE: char = '\u{F8F0}';
const CIERRA: char = '\u{F8F1}';

/// Una fecha del calendario, para `strftime_now` (la plantilla de Llama 3 pone la de hoy en el mensaje de sistema).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fecha {
    pub anio: i32,
    pub mes: u32,
    pub dia: u32,
}

impl Fecha {
    /// Hoy (UTC).
    pub fn hoy() -> Self {
        let segundos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        Self::desde_dias((segundos / 86_400) as i64)
    }

    /// Días desde 1970-01-01 al calendario (algoritmo de Howard Hinnant).
    fn desde_dias(z: i64) -> Self {
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let dia = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let mes = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let anio = (yoe + era * 400 + i64::from(mes <= 2)) as i32;
        Self { anio, mes, dia }
    }

    /// `strftime` con lo que usan las plantillas: `%d %m %Y %y %b %B` y `%%`.
    fn formatear(self, formato: &str) -> Result<String, minijinja::Error> {
        const MESES: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let nombre = MESES[(self.mes as usize).clamp(1, 12) - 1];
        let mut s = String::new();
        let mut cs = formato.chars();
        while let Some(c) = cs.next() {
            if c != '%' {
                s.push(c);
                continue;
            }
            match cs.next() {
                Some('d') => s.push_str(&format!("{:02}", self.dia)),
                Some('m') => s.push_str(&format!("{:02}", self.mes)),
                Some('Y') => s.push_str(&self.anio.to_string()),
                Some('y') => s.push_str(&format!("{:02}", self.anio.rem_euclid(100))),
                Some('b') => s.push_str(&nombre[..3]),
                Some('B') => s.push_str(nombre),
                Some('%') => s.push('%'),
                otro => {
                    return Err(minijinja::Error::new(
                        ErrorKind::InvalidOperation,
                        format!(
                            "strftime_now: %{} no está implementado",
                            otro.unwrap_or(' ')
                        ),
                    ))
                }
            }
        }
        Ok(s)
    }
}

/// Lo que la plantilla recibe además de los mensajes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Variables {
    /// La que ve `strftime_now`.
    pub fecha: Fecha,
    /// `enable_thinking` (Qwen3 y otros que «piensan» antes de responder). `None`: no se define, y la plantilla usa lo suyo.
    pub pensar: Option<bool>,
}

impl From<Fecha> for Variables {
    fn from(fecha: Fecha) -> Self {
        Self {
            fecha,
            pensar: None,
        }
    }
}

/// Una plantilla Jinja con los tokens que le pasa `transformers`.
#[derive(Debug, Clone)]
pub struct PlantillaJinja {
    fuente: String,
    bos: Option<String>,
    eos: Option<String>,
}

impl PlantillaJinja {
    pub fn nueva(fuente: String, bos: Option<String>, eos: Option<String>) -> Resultado<Self> {
        let p = Self { fuente, bos, eos };
        // Que compile ya: un error de sintaxis se ve al cargar el modelo, no al primer mensaje.
        p.entorno(Fecha::hoy())?;
        Ok(p)
    }

    pub fn fuente(&self) -> &str {
        &self.fuente
    }

    fn entorno(&self, fecha: Fecha) -> Resultado<Environment<'static>> {
        let mut env = Environment::new();
        let sintaxis = minijinja::syntax::SyntaxConfig::builder()
            .trim_blocks(true)
            .lstrip_blocks(true)
            .build()
            .map_err(|e| Error::NoSoportado(format!("chat_template: {e:#}")))?;
        env.set_syntax(sintaxis);
        env.set_unknown_method_callback(minijinja_contrib::pycompat::unknown_method_callback);
        env.add_function(
            "raise_exception",
            |mensaje: String| -> Result<JValor, minijinja::Error> {
                Err(minijinja::Error::new(ErrorKind::InvalidOperation, mensaje))
            },
        );
        env.add_function("strftime_now", move |formato: String| {
            fecha.formatear(&formato)
        });
        env.add_filter("tojson", tojson);
        env.add_template_owned("chat", self.fuente.clone())
            .map_err(|e| Error::NoSoportado(format!("chat_template: {e:#}")))?;
        Ok(env)
    }

    fn render(
        &self,
        env: &Environment,
        mensajes: &[Value],
        abrir_respuesta: bool,
        pensar: Option<bool>,
    ) -> Resultado<String> {
        let mut contexto = std::collections::BTreeMap::from([
            ("messages", JValor::from(minijinja::value::Serde(mensajes))),
            ("add_generation_prompt", JValor::from(abrir_respuesta)),
            ("bos_token", JValor::from(self.bos.clone())),
            ("eos_token", JValor::from(self.eos.clone())),
        ]);
        if let Some(p) = pensar {
            contexto.insert("enable_thinking", JValor::from(p));
        }
        env.get_template("chat")
            .and_then(|t| t.render(contexto))
            .map_err(|e| Error::NoSoportado(format!("chat_template: {e:#}")))
    }

    /// Las piezas del prompt (plantilla y contenido) de una conversación.
    pub fn piezas(
        &self,
        mensajes: &[Mensaje],
        abrir_respuesta: bool,
        variables: impl Into<Variables>,
    ) -> Resultado<Vec<Pieza>> {
        let Variables { fecha, pensar } = variables.into();
        if mensajes
            .iter()
            .any(|m| !m.llamadas.is_empty() || m.rol == Rol::Herramienta)
        {
            return Err(Error::NoSoportado(
                "herramientas con una plantilla Jinja: por ahora solo con la de Qwen2.5".into(),
            ));
        }
        if mensajes
            .iter()
            .any(|m| m.contenido.contains(ABRE) || m.contenido.contains(CIERRA))
        {
            return Err(Error::NoSoportado(
                "el mensaje tiene caracteres U+F8F0 o U+F8F1".into(),
            ));
        }
        let env = self.entorno(fecha)?;
        let como_json = |contenido: &dyn Fn(usize, &Mensaje) -> String| -> Vec<Value> {
            mensajes
                .iter()
                .enumerate()
                .map(|(k, m)| serde_json::json!({"role": m.rol.nombre(), "content": contenido(k, m)}))
                .collect()
        };
        let esqueleto = self.render(
            &env,
            &como_json(&|k, _| format!("{ABRE}{k}{CIERRA}")),
            abrir_respuesta,
            pensar,
        )?;
        let real = self.render(
            &env,
            &como_json(&|_, m| m.contenido.clone()),
            abrir_respuesta,
            pensar,
        )?;
        separar(&esqueleto, &real, mensajes)
    }
}

/// Un tramo del esqueleto: texto de la plantilla o el marcador del mensaje `k`.
enum Tramo<'a> {
    Texto(&'a str),
    Marcador(usize),
}

fn tramos(esqueleto: &str) -> Resultado<Vec<Tramo<'_>>> {
    let mut v = Vec::new();
    let mut resto = esqueleto;
    while let Some(i) = resto.find(ABRE) {
        v.push(Tramo::Texto(&resto[..i]));
        let tras = &resto[i + ABRE.len_utf8()..];
        let j = tras
            .find(CIERRA)
            .ok_or_else(|| Error::NoSoportado("chat_template: un marcador quedó partido".into()))?;
        let k = tras[..j].parse().map_err(|_| {
            Error::NoSoportado(
                "chat_template: la plantilla cambió el contenido de un mensaje".into(),
            )
        })?;
        v.push(Tramo::Marcador(k));
        resto = &tras[j + CIERRA.len_utf8()..];
    }
    v.push(Tramo::Texto(resto));
    Ok(v)
}

/// Recorre el texto real con la estructura del esqueleto: los textos tienen que estar tal cual, y cada marcador es el contenido
/// de su mensaje, entero o recortado. Si hay más de una opción, la más larga que deja encajar el texto que sigue.
fn separar(esqueleto: &str, real: &str, mensajes: &[Mensaje]) -> Resultado<Vec<Pieza>> {
    let distinto = || {
        Error::NoSoportado(
            "chat_template: la plantilla transforma el contenido de los mensajes".into(),
        )
    };
    let tramos = tramos(esqueleto)?;
    let mut piezas = Vec::new();
    let mut i = 0;
    for (n, tramo) in tramos.iter().enumerate() {
        match tramo {
            Tramo::Texto(t) => {
                if !real[i..].starts_with(t) {
                    return Err(distinto());
                }
                if !t.is_empty() {
                    piezas.push(Pieza::Plantilla((*t).to_owned()));
                }
                i += t.len();
            }
            Tramo::Marcador(k) => {
                let c = mensajes.get(*k).ok_or_else(distinto)?.contenido.as_str();
                let siguiente = match tramos.get(n + 1) {
                    Some(Tramo::Texto(t)) => *t,
                    _ => "",
                };
                let mut opciones = vec![c, c.trim(), c.trim_start(), c.trim_end()];
                opciones.sort_by_key(|o| std::cmp::Reverse(o.len()));
                let elegido = opciones
                    .into_iter()
                    .find(|o| {
                        real[i..].starts_with(o) && real[i + o.len()..].starts_with(siguiente)
                    })
                    .ok_or_else(distinto)?;
                if !elegido.is_empty() {
                    piezas.push(Pieza::Contenido(elegido.to_owned()));
                }
                i += elegido.len();
            }
        }
    }
    if i != real.len() {
        return Err(distinto());
    }
    Ok(piezas)
}

/// El `tojson` de `transformers`: `json.dumps(x, ensure_ascii=False, indent=…, sort_keys=…)`.
fn tojson(v: JValor, kwargs: Kwargs) -> Result<String, minijinja::Error> {
    let sangria: Option<usize> = kwargs.get("indent")?;
    let ordenar: Option<bool> = kwargs.get("sort_keys")?;
    let _: Option<bool> = kwargs.get("ensure_ascii")?;
    kwargs.assert_all_used()?;
    let mut j = serde_json::to_value(&v)
        .map_err(|e| minijinja::Error::new(ErrorKind::InvalidOperation, format!("tojson: {e}")))?;
    if ordenar == Some(true) {
        ordenar_claves(&mut j);
    }
    Ok(a_json_con(&j, sangria))
}

fn ordenar_claves(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.sort_keys();
            o.values_mut().for_each(ordenar_claves);
        }
        Value::Array(a) => a.iter_mut().for_each(ordenar_claves),
        _ => {}
    }
}

