use super::*;

// ---------------------------------------------------------------- trabajos

/// Opciones de `Block.Format` de udisks2, ya resueltas (así se prueba sin D-Bus).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opciones {
    pub etiqueta: String,
    pub borrar: bool,
    pub clave: Option<String>,
    pub tomar_propiedad: bool,
}

pub fn opciones_de(plan: &Plan) -> Opciones {
    Opciones {
        etiqueta: plan.etiqueta.clone(),
        borrar: plan.borrado,
        clave: plan.clave.clone(),
        // en ext4 la carpeta raíz queda para el usuario (en FAT, exFAT y NTFS los permisos los da el montaje)
        tomar_propiedad: plan.fs == Fs::Ext4,
    }
}

/// Un dispositivo abierto solo para leer: lo único que la recuperación puede hacer con él. No hay forma de escribirlo desde aquí.
pub trait Origen: std::io::Read + Send {
    /// Bytes que tiene el dispositivo.
    fn tamano(&mut self) -> std::io::Result<u64>;
}

impl Origen for std::fs::File {
    fn tamano(&mut self) -> std::io::Result<u64> {
        use std::io::{Seek, SeekFrom};
        let n = self.seek(SeekFrom::End(0))?;
        self.seek(SeekFrom::Start(0))?;
        Ok(n)
    }
}

/// Lo que se le pide a udisks2. En las pruebas lo reemplaza un doble que anota las llamadas.
pub trait Udisks: Send + Sync {
    /// Desmonta lo que tenga montado ese dispositivo (`/dev/sda1`).
    fn desmontar(&self, dispositivo: &str) -> Result<(), String>;
    /// Quita una partición de la tabla (`Partition.Delete`).
    fn eliminar_particion(&self, ruta: &str) -> Result<(), String>;
    /// Pone a nombre del usuario todos los archivos del sistema de archivos (`Filesystem.TakeOwnership`, recursivo).
    fn tomar_posesion(&self, ruta: &str) -> Result<(), String>;
    /// `Block.Format(tipo, opciones)` sobre el dispositivo (un disco entero o una partición).
    fn formatear(&self, ruta: &str, tipo: &str, opciones: &Opciones) -> Result<(), String>;
    /// Crea la partición que ocupa todo el disco y la formatea (`PartitionTable.CreatePartitionAndFormat`).
    fn particionar_y_formatear(
        &self,
        ruta_disco: &str,
        tipo: &str,
        opciones: &Opciones,
    ) -> Result<(), String>;
    /// Operación y avance (0 a 1) del trabajo de udisks2 que toca ese dispositivo, si lo hay.
    fn avance(&self, nombre: &str) -> Option<(String, f64)>;
    /// Qué sistemas de archivos se pueden crear y si hay cifrado: `{"fat32": bool, …, "cifrado": bool}`. Por omisión mira el sistema.
    fn herramientas(&self) -> Value {
        detectar_herramientas()
    }
    /// Abre el disco entero para escribirle una imagen (`Block.OpenDevice`, de uso exclusivo: falla si algo sigue montado).
    fn abrir_dispositivo(&self, _ruta: &str) -> Result<Box<dyn Destino>, String> {
        Err("No disponible.".into())
    }
    /// Abre el disco entero solo para leerlo (`Block.OpenDevice("r")`, de uso exclusivo: falla si algo sigue montado). Nunca devuelve un descriptor de escritura.
    fn abrir_origen(&self, _ruta: &str) -> Result<Box<dyn Origen>, String> {
        Err("No disponible.".into())
    }
    /// Pide al sistema que vuelva a leer el disco (la tabla de particiones nueva de la imagen).
    fn releer(&self, _ruta: &str) {}
    /// Abre el disco entero para revisar su superficie (`"r"`) o reescribir sectores ilegibles (`"rw"`), de uso exclusivo.
    fn abrir_superficie(
        &self,
        _ruta: &str,
        _escribir: bool,
    ) -> Result<Box<dyn superficie::Superficie>, String> {
        Err("No disponible.".into())
    }
    /// Lo que informa SMART del disco (udisks2 `Drive.Ata`); ver `superficie::con_smart`.
    fn smart(&self, _ruta: &str) -> Result<Value, String> {
        Err("No disponible.".into())
    }
    /// Monta una ISO de solo lectura en un dispositivo de bucle.
    fn montar_iso(&self, _iso: &std::path::Path) -> Result<IsoMontada, String> {
        Err("No disponible.".into())
    }
    /// Desmonta la ISO y libera su dispositivo de bucle.
    fn soltar_iso(&self, _iso: &IsoMontada) {}
    /// Monta un sistema de archivos y devuelve dónde quedó.
    fn montar(&self, _dispositivo: &str) -> Result<std::path::PathBuf, String> {
        Err("No disponible.".into())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fase {
    Preparando,
    Borrando,
    Formateando,
    Grabando,
    Verificando,
    Copiando,
    Terminado,
    Fallido,
}

#[derive(Clone, Debug)]
pub struct EstadoTrabajo {
    pub fase: Fase,
    pub mensaje: String,
    pub progreso: Option<f64>,
    pub nombre: String,
    pub inicio: Instant,
}

impl EstadoTrabajo {
    pub(super) fn json(&self, id: &str) -> Value {
        json!({ "id": id, "fase": match self.fase { Fase::Preparando => "preparando", Fase::Borrando => "borrando", Fase::Formateando => "formateando", Fase::Grabando => "grabando", Fase::Verificando => "verificando", Fase::Copiando => "copiando", Fase::Terminado => "terminado", Fase::Fallido => "fallido" },
            "mensaje": self.mensaje, "progreso": self.progreso, "dispositivo": self.nombre, "segundos": self.inicio.elapsed().as_secs(),
            "activo": !matches!(self.fase, Fase::Terminado | Fase::Fallido) })
    }
}

/// Borra de la memoria la clave de cifrado en cuanto ya no hace falta.
pub(super) fn olvidar(plan: &mut Plan) {
    if let Some(c) = plan.clave.take() {
        let mut b = c.into_bytes();
        b.fill(0);
        std::hint::black_box(&b);
    }
}

/// Hace el formateo paso a paso, informando en `estado`. La clave nunca aparece en los mensajes.
pub fn ejecutar_plan(
    plan: &Plan,
    u: &dyn Udisks,
    estado: &dyn Fn(Fase, &str),
) -> Result<(), String> {
    estado(Fase::Preparando, "Soltando las unidades montadas…");
    for d in &plan.montados {
        u.desmontar(d)
            .map_err(|e| format!("No se pudo desmontar {d}: {e}"))?;
    }
    let opciones = opciones_de(plan);
    let fase = if plan.borrado {
        Fase::Borrando
    } else {
        Fase::Formateando
    };
    let texto = if plan.borrado {
        "Borrando todo el contenido y formateando…"
    } else {
        "Formateando…"
    };
    match (plan.es_disco, plan.tabla) {
        (true, Some(tabla)) => {
            estado(Fase::Preparando, "Creando la tabla de particiones…");
            // el borrado total va primero, con la tabla (que lo deja todo en blanco)
            let tabla_opciones = Opciones {
                borrar: plan.borrado,
                ..Default::default()
            };
            u.formatear(&plan.ruta, tabla.tipo_udisks(), &tabla_opciones)
                .map_err(|e| format!("No se pudo crear la tabla de particiones: {e}"))?;
            estado(Fase::Formateando, "Creando la partición y formateando…");
            u.particionar_y_formatear(
                &plan.ruta,
                plan.fs.tipo_udisks(),
                &Opciones {
                    borrar: false,
                    ..opciones
                },
            )
            .map_err(|e| format!("No se pudo formatear: {e}"))
        }
        _ => {
            estado(fase, texto);
            u.formatear(&plan.ruta, plan.fs.tipo_udisks(), &opciones)
                .map_err(|e| format!("No se pudo formatear: {e}"))
        }
    }
}

pub(super) fn id_nuevo() -> Result<String, Error> {
    use std::io::Read;
    let mut b = [0u8; 8];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(|e| Error::Http(500, e.to_string()))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Arranca el formateo en un hilo (puede tardar minutos con borrado) y devuelve el id para consultarlo.
pub(super) fn lanzar(plan: Plan, u: Arc<dyn Udisks>, est: &Estado) -> Result<String, Error> {
    let nombre = plan.nombre.clone();
    lanzar_trabajo(
        nombre,
        u,
        est,
        "Listo: el dispositivo se formateó.",
        Box::new(move |u, avisar| {
            let mut plan = plan;
            let r = ejecutar_plan(&plan, u, &|f, m| avisar(f, m, None));
            olvidar(&mut plan);
            r
        }),
    )
}

/// Lo que hace un trabajo: recibe udisks2 y cómo avisar (fase, mensaje y avance de 0 a 1, si se conoce).
pub(super) type Tarea =
    Box<dyn FnOnce(&dyn Udisks, &dyn Fn(Fase, &str, Option<f64>)) -> Result<(), String> + Send>;

/// Arranca un trabajo sobre un disco (formatear, grabar una imagen) en un hilo y devuelve el id para consultarlo. Uno solo a la vez.
pub(super) fn lanzar_trabajo(
    nombre: String,
    u: Arc<dyn Udisks>,
    est: &Estado,
    listo: &'static str,
    tarea: Tarea,
) -> Result<String, Error> {
    let id = id_nuevo()?;
    let estado = Arc::new(Mutex::new(EstadoTrabajo {
        fase: Fase::Preparando,
        mensaje: "Preparando…".into(),
        progreso: None,
        nombre: nombre.clone(),
        inicio: Instant::now(),
    }));
    {
        let mut g = bloquear(&est.trabajos);
        // se revisa y se registra bajo el mismo candado: dos pedidos a la vez no tocan dos discos
        if g.iter()
            .any(|(_, e)| !matches!(bloquear(e).fase, Fase::Terminado | Fase::Fallido))
        {
            return Err(Error::Http(
                409,
                "Ya hay un trabajo en curso; espera a que termine.".into(),
            ));
        }
        g.push((id.clone(), estado.clone()));
        while g.len() > MAX_TRABAJOS_GUARDADOS {
            g.remove(0);
        }
    }
    let fin = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // seguimiento del avance mientras udisks2 trabaja
    {
        let (estado, fin, u) = (estado.clone(), fin.clone(), u.clone());
        std::thread::spawn(move || {
            while !fin.load(std::sync::atomic::Ordering::Relaxed) {
                if let Some((_, p)) = u.avance(&nombre) {
                    bloquear(&estado).progreso = Some(p.clamp(0.0, 1.0));
                }
                std::thread::sleep(Duration::from_millis(700));
            }
        });
    }
    std::thread::spawn(move || {
        let avisar = |f: Fase, m: &str, p: Option<f64>| {
            let mut e = bloquear(&estado);
            e.fase = f;
            e.mensaje = m.to_string();
            e.progreso = p.map(|p| p.clamp(0.0, 1.0));
        };
        let r = tarea(u.as_ref(), &avisar);
        fin.store(true, std::sync::atomic::Ordering::Relaxed);
        let mut e = bloquear(&estado);
        match r {
            Ok(()) => {
                e.fase = Fase::Terminado;
                e.mensaje = listo.into();
                e.progreso = Some(1.0);
            }
            Err(m) => {
                e.fase = Fase::Fallido;
                e.mensaje = m;
            }
        }
    });
    Ok(id)
}
