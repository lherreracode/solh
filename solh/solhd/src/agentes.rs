//! Agentes de IA de línea de comandos (Claude Code, Codex, OpenCode y los que el usuario agregue en `~/.config/solh/agentes.json`) para el panel de
//! agentes del Editor (Ctrl+I). Vienen instalados con la imagen; aquí solo se listan, se detectan y se resuelve qué ejecutar: el agente corre en una terminal
//! propia (ver terminal.rs). Instalar es una orden oficial que el usuario ve y ejecuta él mismo en una terminal: nada se instala solo.
//!
//! También guarda las **herramientas para agentes** (OpenSpec, REA, Gentle AI) que instala la Tienda (`tienda.rs`): la orden y el estado salen de aquí.
//!
//! Antes era un servicio aparte (`agentes/`, la app «Agentes de IA»); la app se quitó y esto quedó dentro de `solhd`.
use crate::error::{Error, Resultado};
use crate::http::Peticion;
use crate::ordenes::{Fallo, Orden, Sistema};
use serde_json::{json, Value};
use solh_base::rutas::carpeta_de_trabajo;
use std::path::Path;
use std::time::Duration;

pub struct Agente {
    pub id: String,
    pub nombre: String,
    pub comando: String,
    pub paquete: Option<String>,
    pub instalar: Option<String>,
    pub propio: bool,
}

/// Versión mínima de Node que exige cada agente incluido (Debian 13 trae Node 20).
fn node_minimo(id: &str) -> Option<u32> {
    (id == "claude").then_some(22)
}

/// El gestor puede devolver éxito aunque haya dejado incompleto el ejecutable.
fn instalar_incluido(paquete: &str, comando: &str) -> Option<String> {
    let orden = if comando == "claude" {
        // El paquete npm de Debian proporciona npm. Claude necesita su dependencia nativa y su postinstall.
        con_path(
            r#"npm install -g --prefix "$HOME/.npm-global" --include=optional --ignore-scripts=false --allow-scripts=@anthropic-ai/claude-code @anthropic-ai/claude-code@latest"#,
        )
    } else if comando == "codex" {
        // El lanzador de Codex carga el binario de la arquitectura como dependencia opcional.
        con_path(
            r#"npm install -g --prefix "$HOME/.npm-global" --include=optional @openai/codex@latest"#,
        )
    } else {
        orden_paquete(paquete, node_minimo(comando))?
    };
    let ejecutable = if matches!(comando, "claude" | "codex") {
        format!(r#""$HOME/.npm-global/bin/{comando}""#)
    } else {
        comando.to_owned()
    };
    // Caché y temporales en el mismo volumen que el prefijo. Se liberan incluso si falla npm.
    let preparar = r#"set -e
mkdir -p "$HOME/.npm-global"
libres=$(df -Pk "$HOME/.npm-global" | awk 'END {print $4}')
inodos=$(df -Pi "$HOME/.npm-global" | awk 'END {print $4}')
if [ "${libres:-0}" -lt 1048576 ] || [ "${inodos:-0}" -lt 1024 ]; then
  echo 'Espacio insuficiente para instalar el agente: se reserva 1 GiB libre y 1024 inodos para la descarga y la extracción.' >&2
  exit 1
fi
temporal=$(mktemp -d "$HOME/.npm-global/.instalacion.XXXXXXXX")
trap 'rm -rf -- "$temporal"' EXIT
export TMPDIR="$temporal" npm_config_cache="$temporal/cache"
"#;
    Some(format!("( {preparar}{orden} && ( {ejecutable} --version || {{ echo 'La instalación quedó incompleta: el ejecutable del agente no funciona.' >&2; exit 1; }} ) )"))
}

fn incluidos() -> Vec<Agente> {
    vec![
        Agente {
            id: "claude".into(),
            nombre: "Claude Code".into(),
            comando: "claude".into(),
            paquete: Some("@anthropic-ai/claude-code".into()),
            instalar: instalar_incluido("@anthropic-ai/claude-code", "claude"),
            propio: false,
        },
        Agente {
            id: "codex".into(),
            nombre: "Codex".into(),
            comando: "codex".into(),
            paquete: Some("@openai/codex".into()),
            instalar: instalar_incluido("@openai/codex", "codex"),
            propio: false,
        },
        Agente {
            id: "opencode".into(),
            nombre: "OpenCode".into(),
            comando: "opencode".into(),
            paquete: Some("opencode-ai".into()),
            instalar: instalar_incluido("opencode-ai", "opencode"),
            propio: false,
        },
    ]
}

/// Nombre de paquete npm válido, con versión o etiqueta opcional (`@ambito/nombre@1.2`, `nombre@latest`).
pub fn paquete_valido(p: &str) -> bool {
    let (ambito, resto) = match p.strip_prefix('@') {
        Some(r) => match r.split_once('/') {
            Some((a, n)) => (Some(a), n),
            None => return false,
        },
        None => (None, p),
    };
    let (nombre, ver) = resto
        .split_once('@')
        .map_or((resto, None), |(n, v)| (n, Some(v)));
    let ok = |s: &str| {
        !s.is_empty()
            && !s.starts_with(['.', '_', '-'])
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-._~".contains(&b))
    };
    p.len() <= 100
        && ambito.is_none_or(ok)
        && ok(nombre)
        && ver.is_none_or(|v| {
            !v.is_empty()
                && v.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
        })
}

/// Orden de instalación global y sin root: pnpm si existe, si no npm. El paquete ya está validado (solo caracteres seguros).
/// Si el agente exige un Node más nuevo que el del sistema, primero se instala ese Node (paquete `node`) en la carpeta del usuario.
/// Es una función de shell con `return`: así, si falla, la terminal sigue viva y muestra el motivo.
/// Node propio de SOLH. En las pruebas apunta a un lugar que no existe: si no, una máquina con SOLH instalado ejecutaría su npm de verdad.
#[cfg(not(test))]
const NODE_BIN: &str = "/opt/solh/node/bin";
#[cfg(test)]
const NODE_BIN: &str = "/nonexistent/solh-node-de-prueba/bin";

pub fn orden_paquete(p: &str, node_min: Option<u32>) -> Option<String> {
    if !paquete_valido(p) {
        return None;
    }
    let nodo = node_min.map(|m| format!(
        "v=$(node -p 'process.versions.node.split(\".\")[0]' 2>/dev/null || echo 0); \
if [ \"$v\" -lt {m} ]; then echo \"Este agente necesita Node {m} o más (hay $v): instalando Node {m} en tu carpeta…\"; solh_i node@{m} || return 1; hash -r; fi; ")).unwrap_or_default();
    Some(format!(
        "export PATH=\"{NODE_BIN}:$HOME/.npm-global/bin:$HOME/.local/share/pnpm:$PATH\"; \
solh_i() {{ \
if command -v pnpm >/dev/null; then export PNPM_HOME=\"$HOME/.local/share/pnpm\"; mkdir -p \"$PNPM_HOME\"; pnpm add -g \"$@\"; \
elif command -v npm >/dev/null; then npm install -g --prefix \"$HOME/.npm-global\" \"$@\"; \
else echo 'Falta npm o pnpm. Instálalo con: sudo apt-get install -y npm'; return 1; fi; }}; \
solh_todo() {{ \
find \"$HOME/.npm-global/lib/node_modules\" -maxdepth 2 -name '.*-??????' -exec rm -rf {{}} + 2>/dev/null; \
{nodo}solh_i {p}; }}; solh_todo"))
}

fn ruta_config() -> Option<std::path::PathBuf> {
    crate::entorno::casa_texto().map(|h| Path::new(&h).join(".config/solh/agentes.json"))
}

pub fn todos() -> Vec<Agente> {
    let mut v = incluidos();
    let propios: Value = ruta_config()
        .and_then(|r| std::fs::read_to_string(r).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    for a in propios["agentes"].as_array().into_iter().flatten() {
        let (id, nombre, comando) = (
            a["id"].as_str().unwrap_or(""),
            a["nombre"].as_str().unwrap_or(""),
            a["comando"].as_str().unwrap_or(""),
        );
        if valido_id(id) && !comando.trim().is_empty() && !v.iter().any(|x| x.id == id) {
            let paquete = a["paquete"]
                .as_str()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(String::from);
            v.push(Agente {
                id: id.into(),
                nombre: nombre.into(),
                comando: comando.trim().into(),
                instalar: paquete.as_deref().and_then(|p| orden_paquete(p, None)),
                paquete,
                propio: true,
            });
        }
    }
    v
}
fn valido_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// La orden para ejecutar el agente en una shell de login, con ~/.local/bin en el PATH (donde instalan Claude y npm -g).
pub fn orden_de(id: &str) -> Option<String> {
    todos().into_iter().find(|a| a.id == id).map(|a| a.comando)
}
pub fn instalador_de(id: &str) -> Option<String> {
    todos()
        .into_iter()
        .find(|a| a.id == id)
        .and_then(|a| a.instalar)
}
/// Herramientas para agentes que se instalan desde la Tienda (`tienda.rs` pide aquí la orden y el estado): id, comando que dejan y paquete npm (si lo es).
const HERRAMIENTAS: [(&str, &str, Option<&str>); 3] = [
    ("openspec", "openspec", Some("@fission-ai/openspec")),
    ("rea", "rea", Some("rea-agents")),
    ("gentle-ai", "gentle-ai", None),
];

pub fn instalador_herramienta(id: &str) -> Option<&'static str> {
    match id {
        "openspec" => Some(
            r#"npm_config_prefix="$HOME/.npm-global" npm install -g @fission-ai/openspec@latest"#,
        ),
        "rea" => Some(r#"npm_config_prefix="$HOME/.npm-global" npm install -g rea-agents@latest"#),
        "gentle-ai" => Some(INSTALAR_GENTLE_AI),
        _ => None,
    }
}

/// Versión de Gentle AI que instala SOLH. Para pasar a otra: cambiar la versión y las dos sumas por las del `checksums.txt` de esa versión
/// (`https://github.com/Gentleman-Programming/gentle-ai/releases/download/vX.Y.Z/checksums.txt`), comprobando antes que el tar siga trayendo `gentle-ai` en la raíz.
const VERSION_GENTLE_AI: &str = "5.1.0";

/// Gentle AI: el binario publicado de una versión fija, comprobado con su sha256, en ~/.local/bin. No se ejecuta su `install.sh`: antes se bajaba de la rama
/// `main` y se pasaba a bash, así que cualquier cambio en ese repositorio corría tal cual en este equipo. Sin Homebrew, sin Go y sin sudo (la Tienda lo corre sin
/// terminal). La copia se hace al lado y se renombra, así un binario anterior nunca queda a medio escribir.
const INSTALAR_GENTLE_AI: &str = r#"( set -euo pipefail
v=5.1.0
case "$(uname -m)" in
  x86_64) a=amd64; suma=a34b845ac4df7f3a120b53d7f3f8a783af3108036232c93ef80708cdd4be73f5 ;;
  aarch64) a=arm64; suma=596fc5bb0846c75fd94eb8e9a10cab5a297dfb3f46ee1c643ed455e09143e122 ;;
  *) echo "Gentle AI no publica un binario para $(uname -m)." >&2; exit 1 ;;
esac
t=$(mktemp -d); trap 'rm -rf -- "$t"' EXIT
curl -fsSL --proto =https --max-time 300 -o "$t/g.tgz" "https://github.com/Gentleman-Programming/gentle-ai/releases/download/v$v/gentle-ai_${v}_linux_$a.tar.gz"
echo "$suma  $t/g.tgz" | sha256sum -c --quiet - || { echo 'La descarga de Gentle AI no coincide con la suma esperada: no se instala.' >&2; exit 1; }
tar -xzf "$t/g.tgz" -C "$t" gentle-ai
mkdir -p "$HOME/.local/bin"
install -m 0755 "$t/gentle-ai" "$HOME/.local/bin/.gentle-ai.nuevo"
mv -f "$HOME/.local/bin/.gentle-ai.nuevo" "$HOME/.local/bin/gentle-ai"
echo "Gentle AI $v instalado en ~/.local/bin/gentle-ai." )"#;

/// La orden que quita una herramienta instalada por SOLH (npm en ~/.npm-global o el binario de Gentle AI en ~/.local/bin).
pub fn desinstalador_herramienta(id: &str) -> Option<String> {
    let (_, comando, paquete) = HERRAMIENTAS.iter().find(|h| h.0 == id)?;
    Some(match paquete {
        Some(p) => format!(r#"npm uninstall -g --ignore-scripts --prefix "$HOME/.npm-global" {p}"#),
        None => format!(r#"rm -f -- "$HOME/.local/bin/{comando}""#),
    })
}

/// Versión instalada: el package.json del paquete npm o, para un binario suelto (Gentle AI), lo que dice `~/.local/bin/<comando> --version`.
fn version_herramienta(
    casa: &Path,
    comando: &str,
    paquete: Option<&str>,
    sis: &Sistema,
) -> Option<String> {
    let Some(paquete) = paquete else {
        let salida = sis
            .ejecutar(
                &Orden::nueva(casa.join(".local/bin").join(comando).display().to_string())
                    .arg("--version")
                    .plazo(Duration::from_secs(4)),
            )
            .ok()?;
        return version_de_salida(&salida);
    };
    let t = std::fs::read_to_string(
        casa.join(".npm-global/lib/node_modules")
            .join(paquete)
            .join("package.json"),
    )
    .ok()?;
    serde_json::from_str::<Value>(&t).ok()?["version"]
        .as_str()
        .map(String::from)
}

/// «gentle-ai 5.0.0» o «v5.0.0» → «5.0.0»: la primera palabra que parece un número de versión.
pub fn version_de_salida(s: &str) -> Option<String> {
    s.split_whitespace()
        .map(|p| p.trim_start_matches('v'))
        .find(|p| p.starts_with(|c: char| c.is_ascii_digit()) && p.contains('.'))
        .map(String::from)
}

/// La última versión publicada de una herramienta (npm o la última versión de GitHub). Necesita internet: solo se llama al buscar actualizaciones.
pub fn ultima_version_herramienta(id: &str, sis: &Sistema) -> Option<String> {
    let (_, _, paquete) = HERRAMIENTAS.iter().find(|h| h.0 == id)?;
    let url = match paquete {
        Some(p) => format!("https://registry.npmjs.org/{p}/latest"),
        // Se instala una versión fija: la «última» es esa, no la de GitHub (si no, se ofrecería una actualización que reinstala la misma).
        None if id == "gentle-ai" => return Some(VERSION_GENTLE_AI.into()),
        None => return None,
    };
    // En `--simular` no hay red: la salida vacía no es JSON y no se ofrece ninguna versión nueva.
    let salida = sis
        .ejecutar(
            &Orden::nueva("curl")
                .args([
                    "-fsSL",
                    "--proto",
                    "=https",
                    "--max-time",
                    "15",
                    "-H",
                    "User-Agent: solh",
                    &url,
                ])
                .plazo(Duration::from_secs(20)),
        )
        .ok()?;
    let v: Value = serde_json::from_str(&salida).ok()?;
    let texto = if paquete.is_some() {
        v["version"].as_str()
    } else {
        v["tag_name"].as_str()
    }?;
    version_de_salida(texto)
}

/// Las herramientas cuya última versión se puede consultar (todas las de agentes.rs).
pub fn ids_herramientas() -> impl Iterator<Item = &'static str> {
    HERRAMIENTAS.iter().map(|h| h.0)
}

/// ¿`nueva` es posterior a `actual`? Compara los números de cada parte («5.10.0» > «5.9.1»); si no se pueden leer, basta con que sean distintas.
pub fn es_mas_nueva(nueva: &str, actual: &str) -> bool {
    let numeros = |v: &str| -> Option<Vec<u64>> {
        v.trim_start_matches('v')
            .split(['-', '+'])
            .next()?
            .split('.')
            .map(|p| p.parse().ok())
            .collect()
    };
    match (numeros(nueva), numeros(actual)) {
        (Some(n), Some(a)) => n > a,
        _ => nueva.trim_start_matches('v') != actual.trim_start_matches('v'),
    }
}

pub fn herramientas(sis: &Sistema) -> Resultado {
    let casa = crate::entorno::casa_texto();
    let lista: Vec<Value> = HERRAMIENTAS
        .iter()
        .map(|(id, comando, paquete)| {
            let instalado = disponible(comando, sis);
            let version = if instalado {
                casa.as_deref()
                    .and_then(|c| version_herramienta(Path::new(c), comando, *paquete, sis))
            } else {
                None
            };
            json!({ "id": id, "instalado": instalado, "version": version })
        })
        .collect();
    Ok(json!({ "herramientas": lista }))
}
/// La orden completa (con el PATH de SOLH) para instalar o quitar una herramienta; `None` si no es una herramienta conocida.
pub fn orden_herramienta(id: &str, quitar: bool) -> Option<String> {
    let linea = if quitar {
        desinstalador_herramienta(id)
    } else {
        instalador_herramienta(id).map(String::from)
    };
    linea.map(|l| con_path(&l))
}

pub fn con_path(linea: &str) -> String {
    format!("export PATH=\"{NODE_BIN}:$HOME/.local/bin:$HOME/.npm-global/bin:$HOME/.local/share/pnpm:$PATH\"; {}", linea)
}

/// ¿Se encuentra el comando con el PATH de SOLH? Claude y Codex además tienen que responder a `--version` (un envoltorio roto no cuenta).
/// En `--simular` cuenta el estado de ejemplo (`simulacion::instalado_de_ejemplo`).
fn disponible(comando: &str, sis: &Sistema) -> bool {
    let primero = comando.split_whitespace().next().unwrap_or("");
    if primero.is_empty() {
        return false;
    }
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|s| s.starts_with('/'))
        .unwrap_or_else(|| "/bin/bash".into());
    let comprobar = match comando {
        "claude" | "codex" => r#"exec "$1" --version"#,
        _ => r#"command -v "$1""#,
    };
    let mut orden = Orden::nueva(shell)
        .args(["-c", &con_path(comprobar), "solh", primero])
        .plazo(Duration::from_secs(4))
        .falla_si_simula(!crate::simulacion::instalado(primero));
    // El estado inyectado no cambia el entorno del proceso: hay que pasarlo al hijo.
    if let Some(casa) = crate::entorno::casa_texto() {
        orden = orden.env("HOME", &casa);
    }
    sis.ejecutar(&orden).is_ok()
}

fn gestores_instalados(casa: &Path, agente: &Agente) -> (bool, bool) {
    if agente.propio {
        return (false, false);
    }
    let npm = agente
        .paquete
        .as_ref()
        .is_some_and(|p| casa.join(".npm-global/lib/node_modules").join(p).is_dir());
    let pnpm = casa
        .join(".local/share/pnpm")
        .join(&agente.comando)
        .symlink_metadata()
        .is_ok();
    (npm, pnpm)
}

fn desinstalar(p: &Peticion, sis: &Sistema) -> Resultado {
    let agente = incluidos()
        .into_iter()
        .find(|a| Some(a.id.as_str()) == p.param("id"))
        .ok_or(Error::Http(400, "Agente desconocido.".into()))?;
    let casa =
        crate::entorno::casa_texto().ok_or(Error::Http(500, "Sin carpeta personal.".into()))?;
    let (npm, pnpm) = gestores_instalados(Path::new(&casa), &agente);
    let paquete = agente.paquete.as_deref().unwrap();
    for (presente, linea) in [
        (
            npm,
            r#"npm uninstall -g --ignore-scripts --prefix "$HOME/.npm-global" "$1""#,
        ),
        (
            pnpm,
            r#"export PNPM_HOME="$HOME/.local/share/pnpm"; pnpm remove -g --ignore-scripts "$1""#,
        ),
    ] {
        if !presente {
            continue;
        }
        let orden = Orden::nueva("/bin/sh")
            .args(["-c", &con_path(linea), "solh", paquete])
            .env("HOME", &casa)
            .plazo(Duration::from_secs(5 * 60));
        match sis.ejecutar(&orden) {
            Ok(_) => {}
            Err(Fallo::NoArranco(e)) => {
                return Err(Error::Http(
                    500,
                    format!("No se pudo iniciar la desinstalación: {e}"),
                ))
            }
            Err(Fallo::Vencio) => {
                return Err(Error::Http(
                    504,
                    format!(
                        "La desinstalación de {} tardó demasiado y se canceló.",
                        agente.nombre
                    ),
                ))
            }
            Err(Fallo::Salio { errores, .. }) => {
                return Err(Error::Http(
                    500,
                    format!(
                        "No se pudo desinstalar {}: {}",
                        agente.nombre,
                        errores.trim()
                    ),
                ))
            }
        }
    }
    Ok(json!({ "ok": true, "simulado": sis.simulado() }))
}

fn lista(sis: &Sistema) -> Resultado {
    let casa = crate::entorno::casa_texto();
    let agentes: Vec<Value> = todos().iter().map(|a| json!({ "id": a.id, "nombre": a.nombre, "comando": a.comando, "propio": a.propio, "instalable": a.instalar.is_some(), "desinstalable": casa.as_ref().is_some_and(|h| gestores_instalados(Path::new(h), a) != (false, false)), "orden_instalar": a.instalar, "paquete": a.paquete, "instalado": disponible(&a.comando, sis) })).collect();
    Ok(json!({ "agentes": agentes }))
}

fn guardar(p: &Peticion) -> Resultado {
    let v: Value = serde_json::from_slice(&p.cuerpo)
        .map_err(|_| Error::Http(400, "Datos no válidos.".to_string()))?;
    let mut out = Vec::new();
    for a in v["agentes"]
        .as_array()
        .ok_or(Error::Http(400, "Falta la lista de agentes.".to_string()))?
    {
        let (id, nombre, comando) = (
            a["id"].as_str().unwrap_or("").trim(),
            a["nombre"].as_str().unwrap_or("").trim(),
            a["comando"].as_str().unwrap_or("").trim(),
        );
        if !valido_id(id) || incluidos().iter().any(|x| x.id == id) {
            return Err(Error::Http(400, format!("El identificador «{}» no es válido (minúsculas, números y guiones) o ya existe.", id)));
        }
        if nombre.is_empty()
            || nombre.chars().count() > 60
            || comando.is_empty()
            || comando.len() > 500
            || comando.chars().any(|c| c.is_control())
        {
            return Err(Error::Http(
                400,
                "Cada agente necesita nombre y comando (sin saltos de línea).".into(),
            ));
        }
        let paquete = a["paquete"].as_str().unwrap_or("").trim();
        if !paquete.is_empty() && !paquete_valido(paquete) {
            return Err(Error::Http(
                400,
                format!("«{}» no es un nombre de paquete npm válido.", paquete),
            ));
        }
        out.push(json!({ "id": id, "nombre": nombre, "comando": comando, "paquete": paquete }));
    }
    let ruta = ruta_config().ok_or(Error::Http(500, "Sin carpeta personal.".to_string()))?;
    let datos = serde_json::to_vec_pretty(&json!({ "agentes": out }))
        .map_err(|_| Error::Http(500, "No se pudo preparar la configuración.".to_string()))?;
    guardar_config(&ruta, &datos, &|| Ok(())).map_err(|e| {
        eprintln!("agentes: no se pudo guardar {}: {e}", ruta.display());
        Error::Http(
            500,
            "No se pudo guardar la configuración de agentes; la anterior sigue intacta."
                .to_string(),
        )
    })?;
    Ok(json!({ "ok": true }))
}

/// Escribe la configuración de forma atómica: el JSON completo va a un temporal de la misma carpeta (permisos 0600, o los del
/// archivo anterior), se sincroniza y recién entonces reemplaza al destino. Un corte o un error antes del reemplazo deja la
/// versión anterior entera. `antes_de_reemplazar` existe para simular ese fallo en las pruebas.
fn guardar_config(
    destino: &Path,
    datos: &[u8],
    antes_de_reemplazar: &dyn Fn() -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let carpeta = destino
        .parent()
        .ok_or_else(|| std::io::Error::other("ruta sin carpeta"))?;
    std::fs::create_dir_all(carpeta)?;
    if std::fs::symlink_metadata(destino).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(std::io::Error::other("el destino es un enlace simbólico"));
    }
    let azar = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let temporal = carpeta.join(format!(
        ".agentes.json.solh-{}-{azar}.tmp",
        std::process::id()
    ));
    let r = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporal)?;
        f.write_all(datos)?;
        f.sync_all()?;
        if let Ok(m) = std::fs::metadata(destino) {
            std::fs::set_permissions(
                &temporal,
                std::fs::Permissions::from_mode(m.permissions().mode() & 0o7777),
            )?;
        }
        antes_de_reemplazar()?;
        std::fs::rename(&temporal, destino)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&temporal);
    } else if let Ok(c) = std::fs::File::open(carpeta) {
        let _ = c.sync_all();
    }
    r
}

pub fn carpeta_valida(ruta: &str) -> Result<std::path::PathBuf, Error> {
    let p = std::fs::canonicalize(ruta)
        .map_err(|_| Error::Http(404, "La carpeta no existe.".to_string()))?;
    if !p.is_dir() || !carpeta_de_trabajo(&p) {
        return Err(Error::Http(
            403,
            "Solo se admiten carpetas de tu carpeta personal o de tus unidades montadas.".into(),
        ));
    }
    Ok(p)
}

/// Qué ejecutar en una terminal: lo consulta Terminal (en solhd) cuando se abre un agente, su instalador o una herramienta. Devuelve la línea ya con el PATH
/// de SOLH y, si se pidió una carpeta, la carpeta validada (de la carpeta personal o de una unidad montada).
pub fn resolver(p: &Peticion) -> Resultado {
    let dir = match p.param("dir").filter(|d| !d.is_empty()) {
        Some(d) => Some(carpeta_valida(d)?.display().to_string()),
        None => None,
    };
    let linea = if let Some(id) = p.param("usar_herramienta") {
        match id {
            "gentle-ai" => "gentle-ai".into(),
            "openspec" if dir.is_some() => {
                "openspec init --tools none --language es --no-animation".into()
            }
            "openspec" => {
                return Err(Error::Http(
                    400,
                    "Abrí una carpeta para inicializar OpenSpec.".into(),
                ))
            }
            _ => return Err(Error::Http(404, "Herramienta desconocida.".into())),
        }
    } else if let Some(id) = p.param("herramienta") {
        let linea = if p.param("quitar") == Some("1") {
            desinstalador_herramienta(id)
        } else {
            instalador_herramienta(id).map(String::from)
        };
        linea.ok_or(Error::Http(
            404,
            "Herramienta de instalación desconocida.".into(),
        ))?
    } else if let Some(a) = p.param("agente").filter(|a| !a.is_empty()) {
        if p.param("instalar") == Some("1") {
            instalador_de(a).ok_or(Error::Http(
                400,
                "Este agente no tiene instalador.".to_string(),
            ))?
        } else {
            orden_de(a).ok_or(Error::Http(404, "Agente desconocido.".to_string()))?
        }
    } else {
        return Err(Error::Http(400, "Falta el agente o la herramienta.".into()));
    };
    Ok(json!({ "linea": con_path(&linea), "dir": dir }))
}

pub fn manejar(p: &Peticion, sub: &str, sis: &Sistema) -> Resultado {
    match (p.metodo.as_str(), sub) {
        ("GET", "lista") => lista(sis),
        ("POST", "guardar") => guardar(p),
        ("POST", "desinstalar") => desinstalar(p, sis),
        ("GET", "resolver") => resolver(p),
        ("GET", "herramientas") => herramientas(sis),
        _ => Err(Error::Http(404, "Ruta de agentes desconocida.".into())),
    }
}

pub(crate) fn rutas(p: &Peticion, sis: &Sistema) -> Option<crate::http::Respuesta> {
    let ruta = p.ruta.strip_prefix("/api/agentes/")?;
    Some(crate::respuesta_valor(manejar(p, ruta, sis)))
}

#[cfg(test)]
mod pruebas;

#[cfg(test)]
mod pruebas_instalador;

#[cfg(test)]
mod pruebas_resolver;
