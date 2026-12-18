//! solh-repo: arma los paquetes `.deb` de SOLH y mantiene su repositorio apt firmado.
//!
//! Es independiente de SOLH: sirve para cualquier proyecto que traiga un `paquete.json` (ver `solh-discos/`). Todo el trabajo pesado lo hacen las
//! herramientas del sistema (`dpkg-deb`, `apt-ftparchive`, `gzip`, `xz`, `gpg`); aquí se arma el paquete, se valida lo que se declara y se
//! ordena el repositorio:
//!
//!   solh-repo clave-crear                crea la clave que firma el repositorio (una sola vez; guardá una copia: sin ella no se pueden publicar actualizaciones)
//!   solh-repo construir [PROYECTO] [--paquete ARCHIVO]       compila (si el paquete lleva un programa de Rust) y arma el .deb dentro del repositorio
//!   solh-repo indice                     regenera los índices (Packages, Release) y los firma (InRelease, Release.gpg); deja solh.gpg para los clientes
//!   solh-repo limpiar [--conservar N]    borra del pool las versiones viejas: deja las N más nuevas de cada paquete (3 por omisión)
//!   solh-repo verificar                  comprueba firmas, tamaños y sumas del repositorio como lo haría apt
//!
//! El repositorio (por omisión la carpeta `dist/` junto a los proyectos, o `SOLH_REPO_DIR`) es una carpeta de archivos estáticos que se sube tal cual a
//! `https://solh.miraquehay.com/`. La clave vive en `gnupg/` dentro de este proyecto (o en `SOLH_REPO_GNUPG`; `.gitignore` la deja fuera de git); nunca se sube.
use serde_json::Value;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type R<T> = Result<T, String>;
fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

const SUITE: &str = "trixie";
const COMPONENTE: &str = "main";
const ARQUITECTURAS: [&str; 2] = ["amd64", "arm64"];

mod paquete;
use paquete::*;
mod sistema;
use sistema::*;
mod construccion;
use construccion::*;
mod indice;
use indice::*;

// ---------------------------------------------------------------- línea de comandos

fn opcion(args: &[String], nombre: &str) -> Option<String> {
    args.iter()
        .position(|a| a == nombre)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let repo = opcion(&args, "--repo")
        .map(PathBuf::from)
        .unwrap_or_else(dir_repo);
    let resultado: R<()> = match args.first().map(String::as_str) {
        Some("clave-crear") => clave_crear(&dir_gnupg(), "rsa4096").map(|h| {
            println!("Clave creada en {}\nHuella: {h}\nGuardá una copia de esa carpeta en un lugar seguro: sin la clave no se pueden firmar actualizaciones.", dir_gnupg().display());
        }),
        Some("construir") => {
            let proyecto = args.get(1).filter(|a| !a.starts_with("--")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            let config = opcion(&args, "--paquete").unwrap_or_else(|| "paquete.json".into());
            construir(&proyecto, &repo, &config).map(|d| println!("Paquete listo: {}\nAhora: solh-repo indice", d.display()))
        }
        Some("limpiar") => {
            let n = opcion(&args, "--conservar").map_or(Ok(3), |v| v.parse::<usize>().map_err(|_| format!("--conservar necesita un número (recibí «{v}»)")));
            n.and_then(|n| podar(&repo, n)).map(|b| {
                if b.is_empty() { println!("Nada que limpiar: no hay versiones de más."); }
                for f in &b { println!("Borrado: {}", f.strip_prefix(&repo).unwrap_or(f).display()); }
            })
        }
        Some("indice") => indice(&repo, &dir_gnupg(), std::env::var("SOLH_REPO_CLAVE").ok().as_deref()).map(|()| println!("Índices firmados en {}\nSubí esa carpeta a https://solh.miraquehay.com/", repo.display())),
        Some("verificar") => verificar(&repo).map(|i| i.iter().for_each(|l| println!("✔ {l}"))),
        _ => Err("Uso: solh-repo clave-crear | construir [PROYECTO] [--paquete ARCHIVO] | limpiar [--conservar N] | indice | verificar   (opción: --repo CARPETA)".into()),
    };
    if let Err(m) = resultado {
        eprintln!("solh-repo: {m}");
        std::process::exit(1);
    }
}

/// Una carpeta temporal propia de esta llamada: el número de proceso no alcanza cuando dos llamadas corren a la vez en el mismo proceso
/// (las pruebas van en paralelo y una borraba la carpeta de la otra a mitad de la verificación).
fn carpeta_temporal(nombre: &str) -> std::path::PathBuf {
    static SIGUIENTE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SIGUIENTE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!("solh-repo-{nombre}-{}-{n}", std::process::id()))
}

