//! Lee los hallazgos que escribió el modelo y arma el informe en Markdown (R1 de `docs/revisar.md`).
//!
//! El formato pedido es una línea por hallazgo: `- [gravedad] archivo:línea — problema. Sugerencia: …`. El modelo no siempre lo
//! respeta: lo que no cierra va a «Otros comentarios» del archivo, y un hallazgo que cita otro archivo o una línea que no existe se
//! descarta (y se cuenta), porque señalaría algo que el modelo no vio.
use std::fmt::Write as _;

use super::pedazos::Pedazo;
use super::recolectar::Omitido;

/// Frases de los ejemplos del prompt (`SISTEMA` en `revisar.rs`). Un modelo chico a veces los copia aunque no tengan nada que ver
/// con el código: si el problema las repite, el hallazgo se descarta; si solo la sugerencia las repite, se quita la sugerencia.
pub const ECOS_DEL_EJEMPLO: &[&str] = &[
    "filas[i + 1]",
    "última vuelta del for",
    "len(filas)",
    "respuesta del servidor",
    "src/tabla.py",
    "src/red.rs",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gravedad {
    Error,
    Riesgo,
    Estilo,
}

impl Gravedad {
    fn leer(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "error" | "bug" => Some(Self::Error),
            "riesgo" | "risk" | "seguridad" | "security" | "warning" | "advertencia" => {
                Some(Self::Riesgo)
            }
            "estilo" | "style" | "nit" | "sugerencia" => Some(Self::Estilo),
            _ => None,
        }
    }

    pub(crate) fn nombre(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Riesgo => "riesgo",
            Self::Estilo => "estilo",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hallazgo {
    pub gravedad: Gravedad,
    pub ruta: String,
    pub linea: Option<usize>,
    pub texto: String,
}

/// Lo que salió de un pedazo, ya leído.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Leido {
    pub hallazgos: Vec<Hallazgo>,
    pub otros: Vec<String>,
    pub descartados: usize,
    /// Hallazgos cuya línea se corrigió porque el código que citan está en otra.
    pub corregidos: usize,
    /// Hallazgos iguales a uno anterior (misma línea y texto), que no se cuentan.
    pub repetidos: usize,
    /// Agente (R5): hallazgos que la verificación descartó.
    pub refutados: usize,
    /// Agente (R5): llamadas a herramientas.
    pub llamadas: usize,
}

fn sin_hallazgos(l: &str) -> bool {
    let l = l.trim().trim_end_matches('.').to_lowercase();
    l == "sin hallazgos" || l == "no findings" || l == "ninguno"
}

/// Separa "archivo:línea" (o "archivo:a-b", o solo "archivo") del resto, cortando en el primer guion largo o en " - ".
fn ubicacion(resto: &str) -> Option<(&str, &str)> {
    for sep in [" — ", " – ", " - ", ": "] {
        if let Some(i) = resto.find(sep) {
            return Some((resto[..i].trim(), resto[i + sep.len()..].trim()));
        }
    }
    None
}

/// "ruta", "ruta:12", "ruta:12-15" o "ruta:12:5" (con columna): la línea es el primer número después de la ruta.
fn ruta_y_linea(lugar: &str) -> (&str, Option<usize>) {
    for (i, c) in lugar.char_indices() {
        if c != ':' {
            continue;
        }
        let resto = &lugar[i + 1..];
        let digitos: String = resto.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digitos.parse::<usize>() {
            return (&lugar[..i], Some(n));
        }
    }
    (lugar, None)
}

/// Si el hallazgo cita código entre backticks (de 4 caracteres o más) y ese código no está en la línea citada pero sí en otra, la
/// línea más cercana que lo tiene. Los modelos chicos aciertan el problema y erran el número de línea.
fn corregir(texto: &str, linea: Option<usize>, contenido: &str) -> Option<usize> {
    let n = linea?;
    let lineas: Vec<&str> = contenido.lines().collect();
    let citas = texto
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|c| c.trim().len() >= 4);
    for cita in citas {
        let cita = cita.trim();
        if lineas.get(n - 1).is_some_and(|l| l.contains(cita)) {
            return Some(n);
        }
        let cerca = (0..lineas.len())
            .filter(|&i| lineas[i].contains(cita))
            .min_by_key(|&i| (i + 1).abs_diff(n));
        if let Some(i) = cerca {
            return Some(i + 1);
        }
    }
    None
}

pub fn leer(salida: &str, p: &Pedazo) -> Leido {
    let mut r = Leido::default();
    for l in salida.lines() {
        let t = l.trim();
        if t.is_empty() || sin_hallazgos(t) || t.starts_with("```") {
            continue;
        }
        let item = t
            .strip_prefix("- ")
            .or_else(|| t.strip_prefix("* "))
            .unwrap_or(t);
        let leido = item.strip_prefix('[').and_then(|x| {
            let (g, resto) = x.split_once(']')?;
            let gravedad = Gravedad::leer(g)?;
            let (lugar, texto) = ubicacion(resto.trim())?;
            Some((gravedad, lugar.trim_matches('`'), texto))
        });
        let Some((gravedad, lugar, texto)) = leido else {
            r.otros.push(t.to_owned());
            continue;
        };
        let (ruta, linea) = ruta_y_linea(lugar);
        // el modelo a veces acorta la ruta: alcanza con que sea un final de la ruta del pedazo
        let misma = ruta == p.ruta || p.ruta.ends_with(&format!("/{ruta}"));
        let linea_valida = match (linea, p.lineas) {
            (Some(n), max) if max > 0 => n >= 1 && n <= max,
            (Some(n), _) => n >= 1,
            (None, _) => true,
        };
        let es_eco = |t: &str| ECOS_DEL_EJEMPLO.iter().any(|e| t.contains(e));
        let (problema, sugerencia) = match texto.find("Sugerencia:") {
            Some(i) => (texto[..i].trim(), &texto[i..]),
            None => (texto, ""),
        };
        let texto = if es_eco(sugerencia) { problema } else { texto };
        if !misma || !linea_valida || texto.is_empty() || es_eco(problema) {
            r.descartados += 1;
            continue;
        }
        let linea = match (linea, corregir(texto, linea, &p.contenido)) {
            (Some(n), Some(m)) if m != n => {
                r.corregidos += 1;
                Some(m)
            }
            _ => linea,
        };
        let h = Hallazgo {
            gravedad,
            ruta: p.ruta.clone(),
            linea,
            texto: texto.to_owned(),
        };
        // un modelo chico a veces repite la misma línea varias veces
        if r.hallazgos
            .iter()
            .any(|x| x.linea == h.linea && x.texto == h.texto)
        {
            r.repetidos += 1;
            continue;
        }
        r.hallazgos.push(h);
    }
    r
}

pub struct Encabezado<'a> {
    pub carpeta: &'a str,
    pub commit: Option<&'a str>,
    pub comparacion: &'a str,
    pub modelo: &'a str,
    pub segundos: f64,
    pub tokens_generados: usize,
}

/// Los hallazgos de todos los pedazos, por gravedad, archivo y línea, sin repetidos.
pub fn ordenados(resultados: &[(Pedazo, Leido)]) -> Vec<&Hallazgo> {
    let mut hallazgos: Vec<&Hallazgo> = resultados.iter().flat_map(|(_, l)| &l.hallazgos).collect();
    hallazgos.sort_by(|a, b| (a.gravedad, &a.ruta, a.linea).cmp(&(b.gravedad, &b.ruta, b.linea)));
    hallazgos.dedup_by(|a, b| a.ruta == b.ruta && a.linea == b.linea && a.texto == b.texto);
    hallazgos
}

pub fn markdown(e: &Encabezado, resultados: &[(Pedazo, Leido)], omitidos: &[Omitido]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Revisión de {}\n", e.carpeta);
    let _ = writeln!(s, "- Commit: {}", e.commit.unwrap_or("(sin commits)"));
    let _ = writeln!(s, "- Qué se comparó: {}", e.comparacion);
    let _ = writeln!(s, "- Modelo: {}", e.modelo);
    let _ = writeln!(
        s,
        "- Tiempo: {:.1} s, {} pedazos, {} tokens generados",
        e.segundos,
        resultados.len(),
        e.tokens_generados
    );
    let hallazgos = ordenados(resultados);
    let descartados: usize = resultados.iter().map(|(_, l)| l.descartados).sum();
    let corregidos: usize = resultados.iter().map(|(_, l)| l.corregidos).sum();
    let cuenta = |g| hallazgos.iter().filter(|h| h.gravedad == g).count();
    let _ = writeln!(
        s,
        "- Hallazgos: errores {}, riesgos {}, estilo {}{}\n",
        cuenta(Gravedad::Error),
        cuenta(Gravedad::Riesgo),
        cuenta(Gravedad::Estilo),
        if descartados > 0 {
            format!(" ({descartados} descartados: citaban otro archivo, una línea que no existe o copiaban el ejemplo del prompt)")
        } else {
            String::new()
        }
    );
    if corregidos > 0 {
        let _ = writeln!(
            s,
            "- Líneas corregidas: {corregidos} (el código citado estaba en otra línea)\n"
        );
    }
    let llamadas: usize = resultados.iter().map(|(_, l)| l.llamadas).sum();
    let refutados: usize = resultados.iter().map(|(_, l)| l.refutados).sum();
    if llamadas > 0 || refutados > 0 {
        let _ = writeln!(
            s,
            "- Agente: {llamadas} llamadas a herramientas; {refutados} hallazgos descartados al comprobarlos en el código\n"
        );
    }
    let _ = writeln!(
        s,
        "> Revisión automática con un modelo local: cada hallazgo hay que comprobarlo en el código.\n"
    );
    let _ = writeln!(s, "## Hallazgos\n");
    if hallazgos.is_empty() {
        let _ = writeln!(s, "Sin hallazgos.\n");
    }
    for h in &hallazgos {
        let lugar = match h.linea {
            Some(n) => format!("{}:{n}", h.ruta),
            None => h.ruta.clone(),
        };
        let _ = writeln!(s, "- **{}** `{lugar}` — {}", h.gravedad.nombre(), h.texto);
    }
    let otros: Vec<(&str, &String)> = resultados
        .iter()
        .flat_map(|(p, l)| l.otros.iter().map(move |o| (p.ruta.as_str(), o)))
        .collect();
    if !otros.is_empty() {
        let _ = writeln!(s, "\n## Otros comentarios\n");
        let mut ultima = "";
        for (ruta, o) in otros {
            if ruta != ultima {
                let _ = writeln!(s, "\n### `{ruta}`\n");
                ultima = ruta;
            }
            let _ = writeln!(s, "{o}");
        }
    }
    if !omitidos.is_empty() {
        let _ = writeln!(s, "\n## No revisado\n");
        for o in omitidos {
            let _ = writeln!(s, "- `{}`: {}", o.ruta, o.motivo);
        }
    }
    s
}

