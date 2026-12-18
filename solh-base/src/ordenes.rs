//! Órdenes externas (programas del sistema) detrás de un trait, para que la lógica no decida sola si las corre de verdad.
//! Es la única copia: la usan `solhd` y los complementos (`solh_complemento::ordenes` la reexporta).
//!
//! - [`Reales`] las ejecuta: grupo de procesos propio, plazo y, si se vence, las mata con todo su grupo ([`crate::procesos`]).
//! - [`Simuladas`] no ejecuta nada: anota cada orden y devuelve la salida de ejemplo que la propia orden declara con
//!   [`Orden::si_simula`]. Es lo que usa el modo simulado (`SOLH_SIMULAR=1`) y lo que usan las pruebas para ver qué se habría ejecutado.
//!
//! Así un módulo migrado sigue **un solo camino** en los dos modos: valida, arma la orden, la manda y lee la respuesta. Lo único
//! que cambia es quién la recibe. `simulado()` existe solo para avisar a la interfaz (`"simulado": true`), nunca para decidir.
use crate::procesos;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// Lo que se pasa a los módulos: el sistema de órdenes elegido al arrancar.
pub type Sistema = Arc<dyn Ordenes>;

/// Una orden: programa, argumentos, entorno, entrada estándar y plazo. Nunca pasa por un shell.
#[derive(Clone, Debug, PartialEq)]
pub struct Orden {
    pub programa: String,
    pub args: Vec<String>,
    pub entorno: Vec<(String, String)>,
    pub entrada: Option<Vec<u8>>,
    pub plazo: Duration,
    /// Carpeta de trabajo (por omisión, la del servicio).
    pub carpeta: Option<String>,
    /// En [`Ordenes::seguir`]: si pasa este tiempo sin ninguna línea nueva, la orden se da por colgada y se mata (como si venciera el plazo).
    pub sin_avance: Option<Duration>,
    /// Si es `true`, una salida con error se acepta igual (`dpkg-query` termina con 1 si algún paquete no existe, pero lista los demás).
    pub cualquier_estado: bool,
    /// Salida estándar que devuelve [`Simuladas`] (con el mismo formato que la real, así se lee con el mismo código).
    pub simulada: String,
    /// Si es `true`, [`Simuladas`] responde que la orden terminó con error (código 1, sin mensaje): un programa que no está, por ejemplo.
    pub falla_simulada: bool,
    /// Lo que cambia en el estado de ejemplo cuando [`Simuladas`] "ejecuta" la orden (p. ej. un programa queda instalado).
    pub efecto_simulado: Option<Efecto>,
    /// En [`Ordenes::vigilar`]: archivo donde van la salida estándar y la de errores (un archivo, y no una tubería, para que una salida
    /// larga nunca trabe al programa). [`Simuladas`] escribe ahí la salida de ejemplo.
    pub registro: Option<std::path::PathBuf>,
}

/// Un cambio del estado de ejemplo. Dos efectos se consideran iguales: al comparar órdenes solo importa qué se ejecuta.
#[derive(Clone)]
pub struct Efecto(Arc<dyn Fn() + Send + Sync>);
impl std::fmt::Debug for Efecto {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Efecto")
    }
}
impl PartialEq for Efecto {
    fn eq(&self, _: &Efecto) -> bool {
        true
    }
}

impl Orden {
    pub fn nueva(programa: impl Into<String>) -> Orden {
        Orden {
            programa: programa.into(),
            args: vec![],
            entorno: vec![],
            entrada: None,
            plazo: Duration::from_secs(15),
            carpeta: None,
            sin_avance: None,
            cualquier_estado: false,
            simulada: String::new(),
            falla_simulada: false,
            efecto_simulado: None,
            registro: None,
        }
    }
    /// `sudo -n …`: sin pedir contraseña; solo pasa lo que permite la regla de sudoers.
    pub fn sudo<S: AsRef<str>>(args: impl IntoIterator<Item = S>) -> Orden {
        Orden::nueva("sudo").arg("-n").args(args)
    }
    pub fn arg(mut self, a: impl AsRef<str>) -> Orden {
        self.args.push(a.as_ref().to_string());
        self
    }
    pub fn args<S: AsRef<str>>(mut self, a: impl IntoIterator<Item = S>) -> Orden {
        self.args
            .extend(a.into_iter().map(|s| s.as_ref().to_string()));
        self
    }
    pub fn env(mut self, k: &str, v: &str) -> Orden {
        self.entorno.push((k.into(), v.into()));
        self
    }
    pub fn envs(mut self, e: impl IntoIterator<Item = (String, String)>) -> Orden {
        self.entorno.extend(e);
        self
    }
    pub fn entrada(mut self, datos: impl Into<Vec<u8>>) -> Orden {
        self.entrada = Some(datos.into());
        self
    }
    pub fn plazo(mut self, p: Duration) -> Orden {
        self.plazo = p;
        self
    }
    pub fn sin_avance(mut self, p: Duration) -> Orden {
        self.sin_avance = Some(p);
        self
    }
    pub fn si_simula(mut self, salida: impl Into<String>) -> Orden {
        self.simulada = salida.into();
        self
    }
    pub fn falla_si_simula(mut self, falla: bool) -> Orden {
        self.falla_simulada = falla;
        self
    }
    pub fn al_simular(mut self, efecto: impl Fn() + Send + Sync + 'static) -> Orden {
        self.efecto_simulado = Some(Efecto(Arc::new(efecto)));
        self
    }
    pub fn carpeta(mut self, c: impl Into<String>) -> Orden {
        self.carpeta = Some(c.into());
        self
    }
    pub fn cualquier_estado(mut self) -> Orden {
        self.cualquier_estado = true;
        self
    }
    pub fn registro(mut self, archivo: impl Into<std::path::PathBuf>) -> Orden {
        self.registro = Some(archivo.into());
        self
    }
    /// Programa y argumentos en una línea, para comparar en las pruebas.
    pub fn linea(&self) -> String {
        std::iter::once(&self.programa)
            .chain(&self.args)
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Por qué no salió bien una orden.
#[derive(Clone, Debug, PartialEq)]
pub enum Fallo {
    /// No se pudo lanzar (falta el programa, sin permisos…).
    NoArranco(String),
    /// Se venció el plazo: ya se mató con su grupo.
    Vencio,
    /// Terminó con error; `errores` es su salida de errores (recortada).
    Salio {
        codigo: Option<i32>,
        errores: String,
    },
}

impl Fallo {
    /// Texto legible: la primera línea no vacía de la salida de errores, o qué pasó.
    pub fn texto(&self, programa: &str) -> String {
        match self {
            Fallo::NoArranco(e) => e.clone(),
            Fallo::Vencio => format!("{programa} no respondió a tiempo"),
            Fallo::Salio { errores, .. } => errores
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map_or_else(|| format!("{programa} terminó con error"), str::to_string),
        }
    }
}

/// Cómo terminó una orden vigilada ([`Ordenes::vigilar`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fin {
    /// Terminó sola; `true` si salió bien.
    Termino(bool),
    /// El paso pidió cortar (tarea cancelada): ya se mató con su grupo.
    Cortado,
    /// Se venció el plazo: ya se mató con su grupo.
    Vencio,
}

/// De qué salida viene una línea de [`Ordenes::seguir`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Canal {
    Salida,
    Errores,
}

pub trait Ordenes: Send + Sync + std::panic::RefUnwindSafe {
    /// Corre la orden hasta que termina (o vence su plazo) y devuelve su salida estándar.
    fn ejecutar(&self, o: &Orden) -> Result<String, Fallo>;
    /// Corre una orden larga y pasa cada línea de su salida (estándar y de errores) a `linea` a medida que llega. El fin es el del
    /// proceso, no el de sus tuberías: un nieto que las deje abiertas (apt hace eso) no la cuelga.
    fn seguir(&self, o: &Orden, linea: &mut dyn FnMut(Canal, &str)) -> Result<(), Fallo>;
    /// Lanza sin esperar, para procesos que viven más que la petición (el bloqueador). Otro hilo recoge su fin.
    fn soltar(&self, o: &Orden) -> Result<(), Fallo>;
    /// Como `soltar`, y al terminar el proceso llama a `al_terminar` (desde otro hilo) con `true` si salió bien. Si no arranca, no la
    /// llama: el error se devuelve.
    fn soltar_y_avisar(
        &self,
        o: &Orden,
        al_terminar: Box<dyn FnOnce(bool) + Send>,
    ) -> Result<(), Fallo>;
    /// Corre una orden larga cuyo avance se mide por fuera (el tamaño de un archivo, por ejemplo): llama a `paso` cada `cada` y, si
    /// devuelve `false` (tarea cancelada) o se vence el plazo de la orden, la mata con todo su grupo. Su salida va a `Orden::registro`.
    fn vigilar(
        &self,
        o: &Orden,
        cada: Duration,
        paso: &mut dyn FnMut() -> bool,
    ) -> Result<Fin, Fallo>;
    /// Solo para informar a la interfaz. No se usa para elegir qué hacer.
    fn simulado(&self) -> bool;
}

// ---------------------------------------------------------------- reales

pub struct Reales;

const MAX_ERRORES: usize = 8 * 1024;
const MAX_SALIDA: u64 = 4 * 1024 * 1024;

fn lanzar(o: &Orden, salida: bool) -> Result<std::process::Child, Fallo> {
    let mut orden = Command::new(&o.programa);
    orden
        .args(&o.args)
        .envs(o.entorno.iter().map(|(k, v)| (k, v)))
        .stdin(if o.entrada.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(if salida {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(if salida {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    if let Some(r) = &o.registro {
        let archivo = std::fs::File::create(r)
            .map_err(|e| Fallo::NoArranco(format!("No se pudo crear {}: {e}", r.display())))?;
        let copia = archivo
            .try_clone()
            .map_err(|e| Fallo::NoArranco(format!("No se pudo duplicar {}: {e}", r.display())))?;
        orden.stdout(copia).stderr(archivo);
    }
    if let Some(c) = &o.carpeta {
        orden.current_dir(c);
    }
    procesos::en_grupo(&mut orden);
    let mut hijo = orden.spawn().map_err(|e| {
        Fallo::NoArranco(if e.kind() == std::io::ErrorKind::NotFound {
            format!("Falta {}", o.programa)
        } else {
            format!("No se pudo ejecutar {}: {e}", o.programa)
        })
    })?;
    if let (Some(datos), Some(mut entrada)) = (o.entrada.clone(), hijo.stdin.take()) {
        // En otro hilo: si el programa no lee su entrada, escribir aquí no debe trabar la espera. Al soltarla se cierra.
        std::thread::spawn(move || {
            let _ = entrada.write_all(&datos);
        });
    }
    Ok(hijo)
}

fn recortar_errores(mut t: String) -> String {
    if t.len() > MAX_ERRORES {
        let mut i = t.len() - MAX_ERRORES;
        while !t.is_char_boundary(i) {
            i += 1;
        }
        t.drain(..i);
    }
    t
}

impl Ordenes for Reales {
    fn ejecutar(&self, o: &Orden) -> Result<String, Fallo> {
        let mut hijo = lanzar(o, true)?;
        fn recoger<T: Read + Send + 'static>(canal: Option<T>) -> std::thread::JoinHandle<String> {
            std::thread::spawn(move || {
                let mut v = Vec::new();
                if let Some(c) = canal {
                    let _ = c.take(MAX_SALIDA).read_to_end(&mut v);
                }
                String::from_utf8_lossy(&v).into_owned()
            })
        }
        let (salida, errores) = (recoger(hijo.stdout.take()), recoger(hijo.stderr.take()));
        let estado = match procesos::esperar(&mut hijo, o.plazo) {
            Ok(Some(e)) => e,
            Ok(None) => {
                procesos::matar(&mut hijo);
                return Err(Fallo::Vencio);
            }
            Err(e) => {
                procesos::matar(&mut hijo);
                return Err(Fallo::NoArranco(e.to_string()));
            }
        };
        if estado.success() || o.cualquier_estado {
            return Ok(salida.join().unwrap_or_default());
        }
        Err(Fallo::Salio {
            codigo: estado.code(),
            errores: recortar_errores(errores.join().unwrap_or_default()),
        })
    }

    fn seguir(&self, o: &Orden, linea: &mut dyn FnMut(Canal, &str)) -> Result<(), Fallo> {
        let mut hijo = lanzar(o, true)?;
        let (tx, rx) = mpsc::channel::<(Canal, String)>();
        let lectores: Vec<_> = [
            hijo.stdout
                .take()
                .map(|c| (Canal::Salida, Box::new(c) as Box<dyn Read + Send>)),
            hijo.stderr
                .take()
                .map(|c| (Canal::Errores, Box::new(c) as Box<dyn Read + Send>)),
        ]
        .into_iter()
        .flatten()
        .map(|(canal, c)| {
            let tx = tx.clone();
            std::thread::spawn(move || {
                for l in BufReader::new(c).lines().map_while(Result::ok) {
                    if tx.send((canal, l)).is_err() {
                        break;
                    }
                }
            })
        })
        .collect();
        drop(tx);
        let mut errores = String::new();
        let mut anotar = |(canal, l): (Canal, String), linea: &mut dyn FnMut(Canal, &str)| {
            if canal == Canal::Errores {
                errores.push_str(&l);
                errores.push('\n');
                errores = recortar_errores(std::mem::take(&mut errores));
            }
            linea(canal, &l);
        };
        let inicio = Instant::now();
        let mut ultima = inicio;
        let estado = loop {
            if let Ok(l) = rx.recv_timeout(Duration::from_millis(100)) {
                ultima = Instant::now();
                anotar(l, linea);
            }
            let colgada = o.sin_avance.is_some_and(|p| ultima.elapsed() > p);
            match hijo.try_wait() {
                Ok(Some(e)) => break e,
                Ok(None) if colgada || inicio.elapsed() >= o.plazo => {
                    procesos::matar(&mut hijo);
                    return Err(Fallo::Vencio);
                }
                Ok(None) => {}
                Err(e) => {
                    procesos::matar(&mut hijo);
                    return Err(Fallo::NoArranco(e.to_string()));
                }
            }
        };
        // Margen corto para las últimas líneas ya escritas; después no se espera a que se cierren las tuberías.
        let limite = Instant::now() + Duration::from_secs(2);
        while Instant::now() < limite {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(l) => anotar(l, linea),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout)
                    if lectores.iter().all(|l| l.is_finished()) =>
                {
                    break
                }
                Err(_) => {}
            }
        }
        if estado.success() {
            Ok(())
        } else {
            Err(Fallo::Salio {
                codigo: estado.code(),
                errores,
            })
        }
    }

    fn soltar(&self, o: &Orden) -> Result<(), Fallo> {
        let mut hijo = lanzar(o, false)?;
        // Se recoge su fin para no dejar procesos zombi.
        std::thread::spawn(move || {
            let _ = hijo.wait();
        });
        Ok(())
    }

    fn soltar_y_avisar(
        &self,
        o: &Orden,
        al_terminar: Box<dyn FnOnce(bool) + Send>,
    ) -> Result<(), Fallo> {
        let mut hijo = lanzar(o, false)?;
        std::thread::spawn(move || {
            let bien = hijo.wait().is_ok_and(|e| e.success());
            al_terminar(bien);
        });
        Ok(())
    }

    fn vigilar(
        &self,
        o: &Orden,
        cada: Duration,
        paso: &mut dyn FnMut() -> bool,
    ) -> Result<Fin, Fallo> {
        let mut hijo = lanzar(o, false)?;
        match procesos::vigilar(&mut hijo, o.plazo, cada, || {
            if paso() {
                Ok(())
            } else {
                Err(())
            }
        }) {
            Ok(procesos::Fin::Termino(e)) => Ok(Fin::Termino(e.success())),
            Ok(procesos::Fin::Cortado(())) => Ok(Fin::Cortado),
            Ok(procesos::Fin::Vencio) => Ok(Fin::Vencio),
            Err(e) => Err(Fallo::NoArranco(format!(
                "No se pudo esperar a {}: {e}",
                o.programa
            ))),
        }
    }

    fn simulado(&self) -> bool {
        false
    }
}

// ---------------------------------------------------------------- simuladas

/// No ejecuta nada. Anota las órdenes (las últimas [`MAX_ANOTADAS`]) y responde con la salida de ejemplo de cada una.
pub struct Simuladas {
    anotadas: Mutex<VecDeque<Orden>>,
    /// Resultados preparados por una prueba, que se usan en orden antes que la salida de ejemplo.
    preparados: Mutex<VecDeque<Result<String, Fallo>>>,
    /// Pausa entre líneas de [`Ordenes::seguir`], para que el avance simulado se vea en la interfaz.
    pausa: Duration,
}

const MAX_ANOTADAS: usize = 100;

impl Simuladas {
    pub fn nuevas(pausa: Duration) -> Simuladas {
        Simuladas {
            anotadas: Mutex::new(VecDeque::new()),
            preparados: Mutex::new(VecDeque::new()),
            pausa,
        }
    }
    fn anotar(&self, o: &Orden) -> Option<Result<String, Fallo>> {
        let mut a = crate::bloquear(&self.anotadas);
        if a.len() == MAX_ANOTADAS {
            a.pop_front();
        }
        a.push_back(o.clone());
        let preparado = crate::bloquear(&self.preparados).pop_front().or_else(|| {
            o.falla_simulada.then(|| {
                Err(Fallo::Salio {
                    codigo: Some(1),
                    errores: String::new(),
                })
            })
        });
        // Un resultado preparado por una prueba es un fallo o una salida distinta: el efecto solo va con la ejecución normal.
        if preparado.as_ref().is_none_or(|r| r.is_ok()) {
            if let Some(Efecto(f)) = &o.efecto_simulado {
                f();
            }
        }
        preparado
    }
    /// Lo que se habría ejecutado, en orden.
    pub fn anotadas(&self) -> Vec<Orden> {
        crate::bloquear(&self.anotadas).iter().cloned().collect()
    }
    /// La próxima orden devolverá `r` en vez de su salida de ejemplo.
    pub fn preparar(&self, r: Result<String, Fallo>) {
        crate::bloquear(&self.preparados).push_back(r);
    }
}

impl Ordenes for Simuladas {
    fn ejecutar(&self, o: &Orden) -> Result<String, Fallo> {
        self.anotar(o).unwrap_or_else(|| Ok(o.simulada.clone()))
    }
    fn seguir(&self, o: &Orden, linea: &mut dyn FnMut(Canal, &str)) -> Result<(), Fallo> {
        let salida = self.anotar(o).unwrap_or_else(|| Ok(o.simulada.clone()))?;
        for l in salida.lines() {
            std::thread::sleep(self.pausa);
            linea(Canal::Salida, l);
        }
        Ok(())
    }
    fn soltar(&self, o: &Orden) -> Result<(), Fallo> {
        self.anotar(o).map_or(Ok(()), |r| r.map(|_| ()))
    }
    /// El proceso simulado «termina» después de la pausa de las órdenes largas; un fallo preparado (o `falla_si_simula`) termina mal.
    fn soltar_y_avisar(
        &self,
        o: &Orden,
        al_terminar: Box<dyn FnOnce(bool) + Send>,
    ) -> Result<(), Fallo> {
        let bien = match self.anotar(o) {
            Some(Err(Fallo::NoArranco(e))) => return Err(Fallo::NoArranco(e)),
            r => !matches!(r, Some(Err(_))),
        };
        let pausa = self.pausa;
        std::thread::spawn(move || {
            std::thread::sleep(pausa);
            al_terminar(bien);
        });
        Ok(())
    }

    /// Escribe la salida de ejemplo en el registro, pide un paso (que puede cortar) y termina después de la pausa.
    fn vigilar(
        &self,
        o: &Orden,
        _cada: Duration,
        paso: &mut dyn FnMut() -> bool,
    ) -> Result<Fin, Fallo> {
        let r = self.anotar(o);
        if let Some(archivo) = &o.registro {
            std::fs::write(archivo, &o.simulada).map_err(|e| {
                Fallo::NoArranco(format!("No se pudo crear {}: {e}", archivo.display()))
            })?;
        }
        if !paso() {
            return Ok(Fin::Cortado);
        }
        std::thread::sleep(self.pausa);
        match r {
            None | Some(Ok(_)) => Ok(Fin::Termino(true)),
            Some(Err(Fallo::Salio { .. })) => Ok(Fin::Termino(false)),
            Some(Err(Fallo::Vencio)) => Ok(Fin::Vencio),
            Some(Err(e)) => Err(e),
        }
    }
    fn simulado(&self) -> bool {
        true
    }
}

