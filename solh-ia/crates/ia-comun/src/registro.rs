use crate::Error;
use log::{LevelFilter, Log, Metadata, Record};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn ruta(casa: &Path) -> PathBuf {
    casa.join(".local/state/solh-ia/registro.log")
}

pub fn iniciar(casa: &Path) -> Result<(), Error> {
    let ruta = ruta(casa);
    if let Some(padre) = ruta.parent() {
        std::fs::create_dir_all(padre).map_err(|origen| Error::Registro {
            ruta: ruta.clone(),
            origen,
        })?;
    }
    log::set_boxed_logger(Box::new(Escritor { ruta })).map_err(|_| Error::RegistroDuplicado)?;
    log::set_max_level(if cfg!(debug_assertions) {
        LevelFilter::Debug
    } else {
        LevelFilter::Info
    });
    Ok(())
}

struct Escritor {
    ruta: PathBuf,
}

impl Log for Escritor {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let ahora = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let linea = format!("{ahora} {} {}\n", record.level(), record.args());
        if let Ok(mut archivo) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.ruta)
        {
            let _ = archivo.write_all(linea.as_bytes());
        }
    }

    fn flush(&self) {}
}

