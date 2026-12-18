//! Historial del navegador: las últimas direcciones visitadas, de la más reciente a la más vieja, en un JSON del perfil. No necesita la sesión de red:
//! se lee para sugerir direcciones aunque no haya pestañas abiertas.
use crate::politica::web;
use std::path::{Path, PathBuf};

/// Direcciones que se guardan, como mucho.
pub(crate) const LIMITE: usize = 100;

pub(crate) struct Historial {
    archivo: PathBuf,
    entradas: Vec<String>,
}

impl Historial {
    /// Lee `archivo`. Si no existe o está dañado, empieza vacío; lo que no sea una dirección web se descarta.
    pub(crate) fn cargar(archivo: &Path) -> Self {
        let entradas = std::fs::read(archivo)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|u| web(u).is_some())
            .take(LIMITE)
            .collect();
        Self {
            archivo: archivo.to_path_buf(),
            entradas,
        }
    }

    pub(crate) fn entradas(&self) -> &[String] {
        &self.entradas
    }

    /// Anota `url` como la más reciente y guarda el archivo (escritura atómica: temporal y `rename`). Solo direcciones web.
    pub(crate) fn anotar(&mut self, url: &str) -> std::io::Result<()> {
        if web(url).is_none() || self.entradas.first().is_some_and(|u| u == url) {
            return Ok(());
        }
        self.entradas.retain(|u| u != url);
        self.entradas.insert(0, url.to_owned());
        self.entradas.truncate(LIMITE);
        let temporal = self.archivo.with_extension("tmp");
        std::fs::write(
            &temporal,
            serde_json::to_vec(&self.entradas).map_err(std::io::Error::other)?,
        )?;
        std::fs::rename(&temporal, &self.archivo)
    }
}

