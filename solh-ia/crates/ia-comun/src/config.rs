use crate::Error;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    Automatico,
    Nvk,
    Nvidia,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub backend_preferido: Backend,
    pub minutos_sin_modelo: u64,
    pub api_local: bool,
    pub puerto_api_local: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            backend_preferido: Backend::Automatico,
            minutos_sin_modelo: 10,
            api_local: false,
            puerto_api_local: 7879,
        }
    }
}

impl Config {
    pub fn ruta(casa: &Path) -> PathBuf {
        casa.join(".config/solh-ia/config.toml")
    }

    pub fn cargar(casa: &Path) -> Result<Self, Error> {
        let ruta = Self::ruta(casa);
        let texto = match std::fs::read_to_string(&ruta) {
            Ok(texto) => texto,
            Err(origen) if origen.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default())
            }
            Err(origen) => return Err(Error::Leer { ruta, origen }),
        };
        let config: Self = toml::from_str(&texto).map_err(|origen| Error::Analizar {
            ruta: ruta.clone(),
            origen,
        })?;
        config.validar()?;
        Ok(config)
    }

    pub fn validar(&self) -> Result<(), Error> {
        if !(1..=240).contains(&self.minutos_sin_modelo) {
            return Err(Error::Validacion(
                "minutos_sin_modelo debe estar entre 1 y 240.".into(),
            ));
        }
        if self.puerto_api_local < 1024 || self.puerto_api_local == 7878 {
            return Err(Error::Validacion(
                "puerto_api_local debe ser mayor que 1023 y distinto de 7878.".into(),
            ));
        }
        Ok(())
    }
}

