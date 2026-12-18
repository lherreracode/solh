use super::*;

// ---------------------------------------------------------------- udisks2

/// udisks2 de verdad: los cambios por D-Bus y el desmontaje con `udisksctl` (por las órdenes del servicio).
pub struct Dbus {
    ordenes: Sistema,
}

impl Dbus {
    pub fn nuevo(ordenes: Sistema) -> Dbus {
        Dbus { ordenes }
    }
}

pub(super) const UDISKS: &str = "org.freedesktop.UDisks2";

pub(super) fn ruta_bloque(nombre: &str) -> Result<String, String> {
    if nombre.is_empty()
        || !nombre
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err("Nombre de dispositivo no válido.".into());
    }
    Ok(format!("/org/freedesktop/UDisks2/block_devices/{nombre}"))
}

/// Comprueba que el descriptor que entregó el sistema es de solo lectura (no se confía en lo que se pidió) y lo marca para cerrarse al ejecutar otro programa.
pub(super) fn comprobar_solo_lectura(f: &std::fs::File) -> Result<(), String> {
    use std::os::fd::AsRawFd;
    let fd = f.as_raw_fd();
    // SAFETY: `fd` es un descriptor abierto que pertenece a `f` mientras dura la llamada; `fcntl` con estas órdenes no toca memoria.
    let banderas = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if banderas < 0 || banderas & libc::O_ACCMODE != libc::O_RDONLY {
        return Err("El sistema no entregó el dispositivo en solo lectura; no se usa.".into());
    }
    // SAFETY: igual que arriba.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err("No se pudo proteger el descriptor del dispositivo.".into());
    }
    Ok(())
}

pub(super) fn nombre_de_ruta(ruta: &str) -> Result<&str, String> {
    ruta.strip_prefix("/dev/")
        .filter(|n| !n.contains('/'))
        .ok_or_else(|| "Ruta de dispositivo no válida.".to_string())
}

/// Opciones de `Format`/`CreatePartitionAndFormat` como diccionario D-Bus.
pub(super) fn dict(o: &Opciones) -> HashMap<&'static str, zbus::Variant<'static>> {
    let mut d: HashMap<&'static str, zbus::Variant<'static>> = HashMap::new();
    if !o.etiqueta.is_empty() {
        d.insert("label", zbus::Variant::from(o.etiqueta.clone()));
    }
    if o.borrar {
        d.insert("erase", zbus::Variant::from("zero".to_string()));
    }
    if let Some(c) = &o.clave {
        d.insert("encrypt.passphrase", zbus::Variant::from(c.clone()));
        d.insert("encrypt.type", zbus::Variant::from("luks2".to_string()));
    }
    if o.tomar_propiedad {
        d.insert("take-ownership", zbus::Variant::from(true));
    }
    // Nunca se pasan `mkfs-args` ni `tear-down`: probado con udisks2, ambas opciones piden una autorización de administrador que el escritorio no tiene
    // (la llamada se queda esperando o responde «NotAuthorizedCanObtain»). Lo montado se suelta antes con `desmontar`.
    d
}

impl Udisks for Dbus {
    fn desmontar(&self, dispositivo: &str) -> Result<(), String> {
        // `udisksctl unmount -b` (como el resto del escritorio); un dispositivo que ya no está montado no es un fallo
        nombre_de_ruta(dispositivo)?;
        match self
            .ordenes
            .ejecutar(&udisksctl("unmount", dispositivo, None))
        {
            Ok(_) => Ok(()),
            Err(Fallo::Salio { errores, .. })
                if errores.contains("not mounted")
                    || errores.contains("NotMounted")
                    || errores.contains("No such") =>
            {
                Ok(())
            }
            Err(f) => Err(f.texto("udisksctl").chars().take(200).collect()),
        }
    }

    fn eliminar_particion(&self, ruta: &str) -> Result<(), String> {
        let camino = ruta_bloque(nombre_de_ruta(ruta)?)?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            let p = zbus::Proxy::new(
                &c,
                UDISKS,
                camino.as_str(),
                "org.freedesktop.UDisks2.Partition",
            )
            .await
            .map_err(|e| e.to_string())?;
            if p.get_property::<bool>("IsContainer")
                .await
                .map_err(mensaje_dbus)?
            {
                return Err("Para liberar el espacio de una partición extendida, usa «Formatear disco…» cuando puedas borrar toda la unidad.".into());
            }
            let opciones: HashMap<&str, zbus::Variant<'_>> = HashMap::new();
            p.call_method("Delete", &(opciones,))
                .await
                .map(|_| ())
                .map_err(mensaje_dbus)
        })
    }

    fn tomar_posesion(&self, ruta: &str) -> Result<(), String> {
        let camino = ruta_bloque(nombre_de_ruta(ruta)?)?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            let f = zbus::Proxy::new(
                &c,
                UDISKS,
                camino.as_str(),
                "org.freedesktop.UDisks2.Filesystem",
            )
            .await
            .map_err(|e| e.to_string())?;
            // si no está montada, udisks2 la monta un momento para cambiar los dueños y la vuelve a desmontar
            let mut opciones = sin_interaccion();
            opciones.insert("recursive", zbus::Variant::from(true));
            f.call_method("TakeOwnership", &(opciones,))
                .await
                .map(|_| ())
                .map_err(mensaje_dbus)
        })
    }

    fn formatear(&self, ruta: &str, tipo: &str, o: &Opciones) -> Result<(), String> {
        let camino = ruta_bloque(nombre_de_ruta(ruta)?)?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            let p = zbus::Proxy::new(&c, UDISKS, camino.as_str(), "org.freedesktop.UDisks2.Block")
                .await
                .map_err(|e| e.to_string())?;
            p.call_method("Format", &(tipo, dict(o)))
                .await
                .map(|_| ())
                .map_err(mensaje_dbus)
        })
    }

    fn particionar_y_formatear(
        &self,
        ruta_disco: &str,
        tipo: &str,
        o: &Opciones,
    ) -> Result<(), String> {
        let camino = ruta_bloque(nombre_de_ruta(ruta_disco)?)?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            let p = zbus::Proxy::new(
                &c,
                UDISKS,
                camino.as_str(),
                "org.freedesktop.UDisks2.PartitionTable",
            )
            .await
            .map_err(|e| e.to_string())?;
            // desde 1 MiB (alineada), todo el disco (tamaño 0), sin tipo ni nombre propios
            let vacio: HashMap<&str, zbus::Variant<'_>> = HashMap::new();
            p.call_method(
                "CreatePartitionAndFormat",
                &(1_048_576u64, 0u64, "", "", vacio, tipo, dict(o)),
            )
            .await
            .map(|_| ())
            .map_err(mensaje_dbus)
        })
    }

    fn abrir_dispositivo(&self, ruta: &str) -> Result<Box<dyn Destino>, String> {
        let camino = ruta_bloque(nombre_de_ruta(ruta)?)?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            let p = zbus::Proxy::new(&c, UDISKS, camino.as_str(), "org.freedesktop.UDisks2.Block")
                .await
                .map_err(|e| e.to_string())?;
            // uso exclusivo (O_EXCL): si algo del disco sigue montado o abierto, el sistema no lo entrega
            let mut o = sin_interaccion();
            o.insert("flags", zbus::Variant::from(libc::O_EXCL));
            let fd: zbus::OwnedFd = p
                .call("OpenDevice", &("rw", o))
                .await
                .map_err(mensaje_apertura)?;
            let fd: std::os::fd::OwnedFd = fd.into();
            Ok(Box::new(Archivo(std::fs::File::from(fd))) as Box<dyn Destino>)
        })
    }

    fn abrir_superficie(
        &self,
        ruta: &str,
        escribir: bool,
    ) -> Result<Box<dyn superficie::Superficie>, String> {
        let camino = ruta_bloque(nombre_de_ruta(ruta)?)?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            let p = zbus::Proxy::new(&c, UDISKS, camino.as_str(), "org.freedesktop.UDisks2.Block")
                .await
                .map_err(|e| e.to_string())?;
            // uso exclusivo (O_EXCL): si algo del disco sigue montado o abierto, el sistema no lo entrega
            let mut o = sin_interaccion();
            o.insert("flags", zbus::Variant::from(libc::O_EXCL));
            let modo = if escribir { "rw" } else { "r" };
            let fd: zbus::OwnedFd = p
                .call("OpenDevice", &(modo, o))
                .await
                .map_err(mensaje_apertura)?;
            let archivo = std::fs::File::from(std::os::fd::OwnedFd::from(fd));
            if !escribir {
                comprobar_solo_lectura(&archivo)?;
            }
            Ok(Box::new(archivo) as Box<dyn superficie::Superficie>)
        })
    }

    fn smart(&self, ruta: &str) -> Result<Value, String> {
        let camino = ruta_bloque(nombre_de_ruta(ruta)?)?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            let b = zbus::Proxy::new(&c, UDISKS, camino.as_str(), "org.freedesktop.UDisks2.Block")
                .await
                .map_err(|e| e.to_string())?;
            let unidad: zbus::OwnedObjectPath =
                b.get_property("Drive").await.map_err(mensaje_dbus)?;
            if unidad.as_str() == "/" {
                return Ok(superficie::sin_smart("No es un disco físico."));
            }
            let a = zbus::Proxy::new(
                &c,
                UDISKS,
                unidad.as_str(),
                "org.freedesktop.UDisks2.Drive.Ata",
            )
            .await
            .map_err(|e| e.to_string())?;
            // pendrives, lectores de tarjetas y discos NVMe no tienen la interfaz Ata
            let Ok(soporta) = a.get_property::<bool>("SmartSupported").await else {
                return Ok(superficie::sin_smart(
                    "Este disco no informa SMART (pendrives, lectores de tarjetas y discos NVMe no lo dan por este medio).",
                ));
            };
            if !soporta
                || !a
                    .get_property::<bool>("SmartEnabled")
                    .await
                    .unwrap_or(false)
            {
                return Ok(superficie::sin_smart(
                    "El disco tiene SMART apagado o no lo tiene.",
                ));
            }
            let falla = a
                .get_property::<bool>("SmartFailing")
                .await
                .unwrap_or(false);
            let temperatura = a
                .get_property::<f64>("SmartTemperature")
                .await
                .unwrap_or(0.0);
            let horas = a
                .get_property::<u64>("SmartPowerOnSeconds")
                .await
                .unwrap_or(0)
                / 3600;
            // (id, nombre, banderas, valor, peor, umbral, valor legible, unidad, extra): el legible de 5, 197 y 198 es una cantidad de sectores
            type Atributo = (
                u8,
                String,
                u16,
                i32,
                i32,
                i32,
                i64,
                i32,
                HashMap<String, zbus::OwnedVariant>,
            );
            let atributos: Vec<Atributo> = a
                .call("SmartGetAttributes", &(sin_interaccion(),))
                .await
                .unwrap_or_default();
            let valor = |id: u8| atributos.iter().find(|x| x.0 == id).map(|x| x.6);
            Ok(superficie::con_smart(
                falla,
                temperatura,
                horas,
                valor(5),
                valor(197),
                valor(198),
            ))
        })
    }

    fn abrir_origen(&self, ruta: &str) -> Result<Box<dyn Origen>, String> {
        let camino = ruta_bloque(nombre_de_ruta(ruta)?)?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            let p = zbus::Proxy::new(&c, UDISKS, camino.as_str(), "org.freedesktop.UDisks2.Block")
                .await
                .map_err(|e| e.to_string())?;
            // solo lectura y uso exclusivo (O_EXCL): si algo del disco sigue montado o abierto, el sistema no lo entrega
            let mut o = sin_interaccion();
            o.insert("flags", zbus::Variant::from(libc::O_EXCL));
            let fd: zbus::OwnedFd = p
                .call("OpenDevice", &("r", o))
                .await
                .map_err(mensaje_apertura)?;
            let archivo = std::fs::File::from(std::os::fd::OwnedFd::from(fd));
            comprobar_solo_lectura(&archivo)?;
            Ok(Box::new(archivo) as Box<dyn Origen>)
        })
    }

    fn releer(&self, ruta: &str) {
        let Ok(camino) = nombre_de_ruta(ruta).and_then(ruta_bloque) else {
            return;
        };
        let _ = zbus::block_on(async {
            let c = zbus::Connection::system().await?;
            let p = zbus::Proxy::new(&c, UDISKS, camino.as_str(), "org.freedesktop.UDisks2.Block")
                .await?;
            p.call_method("Rescan", &(sin_interaccion(),))
                .await
                .map(|_| ())
        });
    }

    fn montar_iso(&self, iso: &std::path::Path) -> Result<IsoMontada, String> {
        use std::os::fd::AsFd;
        let archivo =
            std::fs::File::open(iso).map_err(|e| format!("No se pudo leer la ISO: {e}"))?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            let m = zbus::Proxy::new(
                &c,
                UDISKS,
                "/org/freedesktop/UDisks2/Manager",
                "org.freedesktop.UDisks2.Manager",
            )
            .await
            .map_err(|e| e.to_string())?;
            let mut o = sin_interaccion();
            o.insert("read-only", zbus::Variant::from(true));
            let bucle: zbus::OwnedObjectPath = m
                .call("LoopSetup", &(zbus::Fd::from(archivo.as_fd()), o))
                .await
                .map_err(mensaje_dbus)?;
            let objeto = bucle.as_str().to_string();
            // udisks2 tarda un momento en reconocer el sistema de archivos del bucle
            match montar_objeto(&c, &objeto, true).await {
                Ok(montaje) => Ok(IsoMontada { objeto, montaje }),
                Err(e) => {
                    borrar_bucle(&c, &objeto).await;
                    Err(format!("No se pudo abrir la ISO: {e}"))
                }
            }
        })
    }

    fn soltar_iso(&self, iso: &IsoMontada) {
        let _ = zbus::block_on(async {
            let c = zbus::Connection::system().await?;
            if let Ok(f) = zbus::Proxy::new(
                &c,
                UDISKS,
                iso.objeto.as_str(),
                "org.freedesktop.UDisks2.Filesystem",
            )
            .await
            {
                let _ = f.call_method("Unmount", &(sin_interaccion(),)).await;
            }
            borrar_bucle(&c, &iso.objeto).await;
            Ok::<(), zbus::Error>(())
        });
    }

    fn montar(&self, dispositivo: &str) -> Result<std::path::PathBuf, String> {
        let camino = ruta_bloque(nombre_de_ruta(dispositivo)?)?;
        zbus::block_on(async {
            let c = zbus::Connection::system()
                .await
                .map_err(|e| format!("Sin acceso al servicio de discos: {e}"))?;
            montar_objeto(&c, &camino, false)
                .await
                .map_err(|e| format!("No se pudo montar {dispositivo}: {e}"))
        })
    }

    fn avance(&self, nombre: &str) -> Option<(String, f64)> {
        let camino = ruta_bloque(nombre).ok()?;
        zbus::block_on(async {
            let c = zbus::Connection::system().await.ok()?;
            let p = zbus::Proxy::new(
                &c,
                UDISKS,
                "/org/freedesktop/UDisks2",
                "org.freedesktop.DBus.ObjectManager",
            )
            .await
            .ok()?;
            type Objetos = HashMap<
                zbus::OwnedObjectPath,
                HashMap<String, HashMap<String, zbus::OwnedVariant>>,
            >;
            let objetos: Objetos = p.call("GetManagedObjects", &()).await.ok()?;
            for (_, ifaces) in objetos {
                let Some(j) = ifaces.get("org.freedesktop.UDisks2.Job") else {
                    continue;
                };
                let toca = j
                    .get("Objects")
                    .and_then(|v| <Vec<zbus::OwnedObjectPath>>::try_from(v.try_clone().ok()?).ok())
                    .is_some_and(|l| {
                        l.iter().any(|o| {
                            o.as_str().starts_with(camino.as_str())
                                || camino.starts_with(o.as_str())
                        })
                    });
                if !toca {
                    continue;
                }
                let valido = j
                    .get("ProgressValid")
                    .and_then(|v| bool::try_from(v.try_clone().ok()?).ok())
                    .unwrap_or(false);
                let operacion = j
                    .get("Operation")
                    .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
                    .unwrap_or_default();
                let avance = if valido {
                    j.get("Progress")
                        .and_then(|v| f64::try_from(v.try_clone().ok()?).ok())
                } else {
                    None
                };
                return Some((operacion, avance?));
            }
            None
        })
    }
}

/// Opciones con `auth.no_user_interaction`: si polkit no lo permite, la llamada falla enseguida en vez de esperar una autorización que nadie va a dar.
pub(super) fn sin_interaccion() -> HashMap<&'static str, zbus::Variant<'static>> {
    HashMap::from([("auth.no_user_interaction", zbus::Variant::from(true))])
}

/// Monta el sistema de archivos de ese objeto de udisks2 (o devuelve dónde ya está montado). Reintenta unos segundos: un bucle o una partición
/// recién creados tardan en mostrar su sistema de archivos.
async fn montar_objeto(
    c: &zbus::Connection,
    objeto: &str,
    solo_lectura: bool,
) -> Result<std::path::PathBuf, String> {
    let mut ultimo = String::new();
    for _ in 0..50 {
        if let Ok(f) =
            zbus::Proxy::new(c, UDISKS, objeto, "org.freedesktop.UDisks2.Filesystem").await
        {
            if let Ok(puntos) = f.get_property::<Vec<Vec<u8>>>("MountPoints").await {
                if let Some(p) = puntos.first() {
                    let p = p.strip_suffix(&[0]).unwrap_or(p);
                    return Ok(std::path::PathBuf::from(
                        String::from_utf8_lossy(p).to_string(),
                    ));
                }
                let mut o = sin_interaccion();
                if solo_lectura {
                    o.insert("options", zbus::Variant::from("ro".to_string()));
                }
                match f.call::<_, _, String>("Mount", &(o,)).await {
                    Ok(ruta) => return Ok(ruta.into()),
                    Err(e) => ultimo = mensaje_dbus(e),
                }
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(if ultimo.is_empty() {
        "No tiene un sistema de archivos que se pueda leer.".into()
    } else {
        ultimo
    })
}

async fn borrar_bucle(c: &zbus::Connection, objeto: &str) {
    if let Ok(l) = zbus::Proxy::new(c, UDISKS, objeto, "org.freedesktop.UDisks2.Loop").await {
        let _ = l.call_method("Delete", &(sin_interaccion(),)).await;
    }
}

/// Error al abrir el disco para escribirle una imagen: sin la regla de polkit de Discos, el sistema pide una autorización de administrador.
fn mensaje_apertura(e: zbus::Error) -> String {
    let t = e.to_string();
    if t.contains("NotAuthorized") || t.contains("not authorized") {
        eprintln!("discos: error de udisks2: {t}");
        return "El sistema no autorizó escribir en este dispositivo (falta la regla de polkit de Discos: reinstala solh-discos).".into();
    }
    if t.contains("busy") || t.contains("Busy") {
        return "El dispositivo está en uso: cierra lo que lo use y vuelve a intentarlo.".into();
    }
    mensaje_dbus(e)
}

/// Mensaje de un error de D-Bus sin detalles internos; la clave nunca viaja en ellos.
pub(super) fn mensaje_dbus(e: zbus::Error) -> String {
    let t = e.to_string();
    // el detalle técnico va al registro de solhd (sin datos del usuario ni claves: son los textos de error de D-Bus)
    eprintln!("discos: error de udisks2: {t}");
    if t.contains("NotAuthorized") || t.contains("not authorized") {
        "El sistema no autorizó la operación sobre este dispositivo.".into()
    } else if t.contains("DeviceBusy") || t.contains("busy") {
        "El dispositivo está en uso: cierra lo que lo use y vuelve a intentarlo.".into()
    } else if t.contains("NotSupported") || t.contains("not supported") {
        "El sistema de archivos elegido no está disponible en esta imagen.".into()
    } else if t.contains("Failed") || t.contains("failed") {
        t.split(':')
            .next_back()
            .unwrap_or("Falló la operación.")
            .trim()
            .chars()
            .take(200)
            .collect()
    } else {
        "Falló la operación del servicio de discos.".into()
    }
}

// ---------------------------------------------------------------- simulado
/// udisks2 de mentira para el modo simulado: hace el formateo sobre el pendrive de ejemplo, con pausas que imitan el trabajo, y ofrece todos
/// los sistemas de archivos y el cifrado.
pub struct UdisksSimulado {
    pub pausa: Duration,
    pub ejemplo: Arc<Mutex<Ejemplo>>,
}

impl Udisks for UdisksSimulado {
    fn desmontar(&self, dispositivo: &str) -> Result<(), String> {
        nombre_de_ruta(dispositivo)?;
        bloquear(&self.ejemplo).montado = false;
        Ok(())
    }
    fn formatear(&self, ruta: &str, tipo: &str, o: &Opciones) -> Result<(), String> {
        nombre_de_ruta(ruta)?;
        std::thread::sleep(self.pausa);
        let mut e = bloquear(&self.ejemplo);
        e.montado = false;
        if ruta == "/dev/sda" {
            e.particion = false;
            e.tabla = match tipo {
                "gpt" => Some("gpt"),
                "dos" => Some("dos"),
                _ => None,
            };
            if e.tabla.is_some() {
                return Ok(());
            }
        }
        e.fs = match tipo {
            "exfat" => "exfat",
            "ntfs" => "ntfs",
            "ext4" => "ext4",
            _ => "vfat",
        };
        e.etiqueta = o.etiqueta.clone();
        Ok(())
    }
    fn eliminar_particion(&self, ruta: &str) -> Result<(), String> {
        if ruta != "/dev/sda1" {
            return Err("No se encontró esa partición.".into());
        }
        bloquear(&self.ejemplo).particion = false;
        Ok(())
    }
    fn tomar_posesion(&self, ruta: &str) -> Result<(), String> {
        if ruta != "/dev/sda1" {
            return Err("No se encontró esa partición.".into());
        }
        Ok(())
    }
    fn particionar_y_formatear(
        &self,
        ruta_disco: &str,
        tipo: &str,
        o: &Opciones,
    ) -> Result<(), String> {
        nombre_de_ruta(ruta_disco)?;
        self.formatear("/dev/sda1", tipo, o)?;
        bloquear(&self.ejemplo).particion = true;
        Ok(())
    }
    fn avance(&self, _: &str) -> Option<(String, f64)> {
        None
    }
    fn herramientas(&self) -> Value {
        json!({ "fat32": true, "exfat": true, "ntfs": true, "ext4": true, "cifrado": true, "xz": true, "gzip": true, "zstd": true, "dmg2img": true, "wimlib": true, "photorec": true, "sleuthkit": true })
    }
    fn abrir_dispositivo(&self, ruta: &str) -> Result<Box<dyn Destino>, String> {
        if ruta != "/dev/sda" {
            return Err("No se encontró ese dispositivo.".into());
        }
        let mut e = bloquear(&self.ejemplo);
        e.particion = false;
        e.tabla = None;
        e.montado = false;
        Ok(Box::new(DestinoSimulado {
            pausa: self.pausa,
            bloques: HashMap::new(),
        }))
    }
    fn abrir_superficie(
        &self,
        ruta: &str,
        _escribir: bool,
    ) -> Result<Box<dyn superficie::Superficie>, String> {
        if ruta != "/dev/sda" {
            return Err("No se encontró ese dispositivo.".into());
        }
        if bloquear(&self.ejemplo).montado {
            return Err("El dispositivo está en uso: desmóntalo antes.".into());
        }
        Ok(Box::new(superficie::SuperficieSimulada {
            pausa: self.pausa,
            ejemplo: self.ejemplo.clone(),
        }))
    }
    fn smart(&self, ruta: &str) -> Result<Value, String> {
        if ruta != "/dev/sda" {
            return Err("No se encontró ese dispositivo.".into());
        }
        Ok(superficie::smart_de_ejemplo(&self.ejemplo))
    }
    fn abrir_origen(&self, ruta: &str) -> Result<Box<dyn Origen>, String> {
        if ruta != "/dev/sda" {
            return Err("No se encontró ese dispositivo.".into());
        }
        if bloquear(&self.ejemplo).montado {
            return Err("El dispositivo está en uso: desmóntalo antes.".into());
        }
        Ok(Box::new(OrigenSimulado {
            restante: 16_000_000_000,
        }))
    }
    fn montar_iso(&self, _iso: &std::path::Path) -> Result<IsoMontada, String> {
        // una ISO de Windows de ejemplo, chica, en una carpeta temporal
        let c = carpeta_simulada("iso")?;
        for d in ["efi/boot", "sources"] {
            std::fs::create_dir_all(c.join(d)).map_err(|e| e.to_string())?;
        }
        for (a, x) in [
            ("setup.exe", "MZ"),
            ("efi/boot/bootx64.efi", "EFI"),
            ("sources/install.wim", "WIM"),
        ] {
            std::fs::write(c.join(a), x).map_err(|e| e.to_string())?;
        }
        Ok(IsoMontada {
            objeto: "loop0".into(),
            montaje: c,
        })
    }
    fn soltar_iso(&self, iso: &IsoMontada) {
        let _ = std::fs::remove_dir_all(&iso.montaje);
    }
    fn montar(&self, dispositivo: &str) -> Result<std::path::PathBuf, String> {
        nombre_de_ruta(dispositivo)?;
        bloquear(&self.ejemplo).montado = true;
        carpeta_simulada("usb")
    }
}

/// El pendrive de ejemplo como origen: puro ceros (la copia los guarda como huecos).
struct OrigenSimulado {
    restante: u64,
}

impl std::io::Read for OrigenSimulado {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = buf
            .len()
            .min(usize::try_from(self.restante).unwrap_or(usize::MAX));
        buf[..n].fill(0);
        self.restante -= n as u64;
        Ok(n)
    }
}

impl Origen for OrigenSimulado {
    fn tamano(&mut self) -> std::io::Result<u64> {
        Ok(16_000_000_000)
    }
}

/// Carpeta temporal vacía del modo simulado (`/tmp/solh-discos-simulado-<nombre>`).
fn carpeta_simulada(nombre: &str) -> Result<std::path::PathBuf, String> {
    let c = std::env::temp_dir().join(format!("solh-discos-simulado-{nombre}"));
    let _ = std::fs::remove_dir_all(&c);
    std::fs::create_dir_all(&c).map_err(|e| e.to_string())?;
    Ok(c)
}

/// El pendrive de ejemplo como destino de una imagen: no guarda los datos, solo una huella de cada trozo para la verificación.
struct DestinoSimulado {
    pausa: Duration,
    bloques: HashMap<u64, u64>,
}

fn huella(datos: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    datos.hash(&mut h);
    h.finish()
}

impl Destino for DestinoSimulado {
    fn escribir(&mut self, desde: u64, datos: &[u8]) -> std::io::Result<()> {
        std::thread::sleep(self.pausa / 20);
        self.bloques.insert(desde, huella(datos));
        Ok(())
    }
    fn sincronizar(&mut self) -> std::io::Result<()> {
        std::thread::sleep(self.pausa);
        Ok(())
    }
    fn coincide(&mut self, desde: u64, datos: &[u8]) -> std::io::Result<bool> {
        Ok(self.bloques.get(&desde) == Some(&huella(datos)))
    }
}
