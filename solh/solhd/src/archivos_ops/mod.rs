use crate::error::{Error, Resultado};
use crate::ordenes::{Fallo, Fin, Orden, Sistema};
use crate::rutas::escribible;
use crate::{archivos, editor, http};
use serde_json::{json, Value};
use solh_comun::procesos;
use std::collections::BTreeMap;
use std::ffi::{CString, OsStr};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

static SIGUIENTE: AtomicU64 = AtomicU64::new(1);
static PAPELERA: Mutex<()> = Mutex::new(());
static TRABAJOS: LazyLock<Mutex<BTreeMap<u64, Arc<Trabajo>>>> =
    LazyLock::new(|| Mutex::new(BTreeMap::new()));
const LIMITE: u64 = 100_000;

// División P1-4: cada bloque conserva su API pública.
mod conversion;
mod descarga;
mod movimientos;
mod papelera;
mod trabajo;
mod transferencias;
mod unidades;
mod vista;
pub(crate) use conversion::{convertir_mp3, extraer_mp3, publicar_con_nombre_libre};
pub(crate) use descarga::descargar_youtube;
pub(crate) use movimientos::{recuperar, registro};
pub(crate) use papelera::{
    bloqueo_papelera, borrar, carpeta_destino, crear, destino_modificable, gestionar_papelera,
    invalido, io, nombre, origen_lectura, preparar_papelera, renombrar, renombrar_sin_pisar,
};
#[cfg(test)]
pub(crate) use trabajo::operar;
pub(crate) use trabajo::{estado, iniciar, rutas, texto, Temporal, Trabajo};
#[cfg(test)]
pub(crate) use transferencias::copiar;
pub(crate) use transferencias::{
    alternativo, combinar, conflictos, mover_a, publicar, tamano_de, transferir,
};
pub(crate) use unidades::es_bus_usb;
#[cfg(test)]
pub(crate) use unidades::montaje_permitido;
pub(crate) use unidades::unidades;
pub(crate) use vista::{abrir_externo, comprimidos, datos, explorar, propiedades};

#[cfg(test)]
mod pruebas;
