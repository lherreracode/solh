//! Armado de la orden de QEMU, verificación de la imagen, soporte de Windows y del modo desarrollo, y el flujo principal.
use crate::config::{self, Cfg};
use crate::opciones::{self, Opciones};
use crate::sistema::{con_extension, escapar_coma, Sistema, R};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn e(x: impl std::fmt::Display) -> String {
    x.to_string()
}

// División P1-4: cada bloque conserva su API pública.
mod args;
mod desarrollo;
mod flujo;
mod imagen;
mod instancias;
mod plataformas;
#[cfg(test)]
pub(crate) use args::audio_preferido;
pub(crate) use args::{aceleracion, comando, resolver_audio};
pub(crate) use desarrollo::{args_desarrollo, args_home_anfitrion, publicar_runtime};
#[cfg(test)]
use flujo::principal;
pub(crate) use flujo::principal_con_paquete;
#[cfg(test)]
pub(crate) use flujo::usar_gl;
pub(crate) use imagen::verificar;
#[cfg(test)]
pub(crate) use instancias::reservar_instancia;
pub(crate) use instancias::{
    es_instancia, gestionar_instancias, id_instancia, limpiar_para_arranque, raiz_proyecto,
    Candado, Temporal,
};
pub(crate) use plataformas::{preparar_qemu_windows, programa, qemu_en_windows};
