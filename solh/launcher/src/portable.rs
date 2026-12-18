//! Disposición del paquete distribuible. El disco personal queda fuera de la aplicación firmable de macOS.
use crate::sistema::{con_extension, R};
use std::path::{Path, PathBuf};

pub struct Paquete {
    recursos: PathBuf,
    raiz: PathBuf,
    macos: bool,
}

impl Paquete {
    pub fn detectar(ejecutable: &Path) -> Option<Self> {
        let carpeta = ejecutable.parent()?;
        let macos = carpeta.ends_with("SOLH.app/Contents/MacOS");
        let (recursos, raiz) = if macos {
            let contenido = carpeta.parent()?;
            (
                contenido.join("Resources"),
                contenido.parent()?.parent()?.to_path_buf(),
            )
        } else {
            (carpeta.to_path_buf(), carpeta.to_path_buf())
        };
        recursos.join("solh-portable").is_file().then_some(Self {
            recursos,
            raiz,
            macos,
        })
    }

    pub fn imagen(&self) -> PathBuf {
        self.recursos.join("imagen")
    }
    pub fn datos(&self) -> PathBuf {
        self.raiz.join("datos")
    }
    pub fn firmware(&self) -> PathBuf {
        self.recursos.join("qemu/share")
    }

    pub fn programa(&self, nombre: &str, so: &str) -> R<String> {
        let ruta = self
            .recursos
            .join("qemu/bin")
            .join(con_extension(nombre, so));
        if ruta.is_file() {
            Ok(ruta.display().to_string())
        } else {
            Err(format!(
                "El paquete SOLH está incompleto. Falta {}.",
                ruta.display()
            ))
        }
    }

    /// QEMU interpreta el respaldo relativo desde el directorio del disco personal, bajo datos/ID.
    pub fn respaldo(&self) -> &str {
        if self.macos {
            "../../SOLH.app/Contents/Resources/imagen/base.qcow2"
        } else {
            "../../imagen/base.qcow2"
        }
    }
}
