//! El servidor gráfico detrás de un trait, como `ordenes.rs` hace con los programas externos. (El nombre `ServidorX` viene de cuando la sesión era X11.)
//!
//! - [`WaylandReal`] habla con el compositor de la sesión Wayland (`solh_wayland`): una conexión compartida para ventanas, pantallas y monitores (los
//!   identificadores de ventana del protocolo valen mientras viva esa conexión) y una propia para cada captura.
//! - [`XSimulado`] es un escritorio de mentira en memoria: ventanas, pantallas `SIM-N` y lo que se pidió hacer con ellos. Lo usan
//!   `solhd --simular` (sin ventanas; una pantalla, o las que diga `SOLH_SIMULAR_MONITORES`) y las pruebas.
//!
//! Los métodos están al nivel de lo que la lógica necesita, no copian la API entera de `solh_wayland`.
use crate::error::FalloAdaptador;
use solh_comun::pantalla::{Modo, Monitor, Salida};
use std::sync::{Arc, Mutex};

pub(crate) type X = Arc<dyn ServidorX>;

/// Una ventana administrada por el compositor (labwc).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ventana {
    pub(crate) id: u32,
    /// Instancia y clase (en Wayland, las dos son el `app_id`; `None` si la ventana no lo declara).
    pub(crate) clase: Option<(String, String)>,
    pub(crate) titulo: Option<String>,
}

pub(crate) trait ServidorX: Send + Sync + std::panic::RefUnwindSafe {
    /// Las ventanas administradas, en el orden del administrador, y cuál tiene el foco.
    fn ventanas(&self) -> Result<(Vec<Ventana>, Option<u32>), FalloAdaptador>;
    /// Trae una ventana al frente.
    fn activar(&self, id: u32) -> Result<(), FalloAdaptador>;
    /// Las salidas de video, conectadas o no, con sus modos.
    fn salidas(&self) -> Result<Vec<Salida>, FalloAdaptador>;
    /// Pone un modo (uno de los que declara la salida) y una rotación.
    fn fijar_modo(&self, salida: &str, modo: u32, rotacion: &str) -> Result<(), FalloAdaptador>;
    /// Los monitores encendidos y el tamaño del escritorio que los abarca.
    fn monitores(&self) -> Result<(Vec<Monitor>, (u32, u32)), FalloAdaptador>;
    /// Acomoda los monitores: una línea «NOMBRE X Y» por monitor.
    fn organizar(&self, posiciones: &str) -> Result<(), FalloAdaptador>;
    /// Elige la pantalla principal (la de los menús).
    fn fijar_principal(&self, salida: &str) -> Result<(), FalloAdaptador>;
    /// Tamaño de la pantalla (todo el escritorio), para recortar las capturas.
    fn tamano(&self) -> Result<(i64, i64), FalloAdaptador>;
    /// Toma una captura en PNG; `None` si el usuario canceló la selección de una región.
    fn capturar(
        &self,
        objetivo: &crate::captura::Objetivo,
        plazo: std::time::Duration,
    ) -> Result<Option<Vec<u8>>, FalloAdaptador>;
    /// Solo para informar a la interfaz, nunca para decidir.
    fn simulado(&self) -> bool;
    /// Un aviso sobre la última captura (por ejemplo, que se guardó la pantalla entera porque no se sabía dónde estaba la ventana enfocada). `None` si salió como se pidió.
    fn aviso_captura(&self) -> Option<String> {
        None
    }
}

/// El servidor gráfico real: el compositor Wayland de la sesión. Lo usan `main` y el ayudante de capturas.
pub(crate) fn real() -> X {
    Arc::new(WaylandReal::default())
}

/// Usa la conexión de `ranura`; la abre la primera vez y la vuelve a abrir (una vez) si la consulta falla, por ejemplo si el compositor se reinició.
pub(crate) fn con_compartida<C, T>(
    ranura: &Mutex<Option<C>>,
    abrir: impl Fn() -> Result<C, FalloAdaptador>,
    consulta: impl Fn(&C) -> Result<T, FalloAdaptador>,
) -> Result<T, FalloAdaptador> {
    let mut g = ranura.lock().unwrap_or_else(|e| e.into_inner());
    let mut ultimo = FalloAdaptador::nuevo("No se pudo conectar con el compositor.");
    for _ in 0..2 {
        if g.is_none() {
            *g = Some(abrir()?);
        }
        match g.as_ref().map(&consulta) {
            Some(Ok(v)) => return Ok(v),
            Some(Err(e)) => {
                ultimo = e;
                *g = None;
            } // la próxima vuelta abre una conexión nueva
            None => {}
        }
    }
    Err(ultimo)
}

// ---------------------------------------------------------------- Wayland

/// Las consultas que el shell repite (ventanas, pantallas, monitores) usan una conexión compartida; cada captura abre la suya.
#[derive(Default)]
pub(crate) struct WaylandReal {
    compartida: Mutex<Option<solh_wayland::Conn>>,
    aviso: Mutex<Option<String>>,
}

fn conexion_wayland() -> Result<solh_wayland::Conn, FalloAdaptador> {
    solh_wayland::Conn::abrir().map_err(FalloAdaptador::from)
}

impl WaylandReal {
    /// Alt+Impr Pant. wlroots no dice dónde están las ventanas, así que se averigua así, en este orden: (1) si está maximizada o a pantalla completa, es su salida; (2) se busca
    /// su marco en una captura del escritorio (labwc lo dibuja con los colores fijos del tema SOLH en cualquier ventana con marco, también las de Xwayland, sea cual
    /// sea su tamaño); (3) si nada de eso, se guarda la salida principal entera y se avisa en la respuesta.
    fn captura_enfocada(
        &self,
        c: &solh_wayland::Conn,
    ) -> Result<solh_wayland::Imagen, FalloAdaptador> {
        use solh_wayland::{capturas, monitores, ventanas};
        let v = ventanas::listar(c)?
            .into_iter()
            .find(|v| v.activa)
            .ok_or("No hay una ventana con el foco.")?;
        let mons = monitores::monitores(c)?;
        let principal = mons
            .iter()
            .find(|m| m.primario)
            .or(mons.first())
            .ok_or("No hay monitores encendidos.")?;
        if v.ocupa_la_salida {
            return capturas::capturar(
                c,
                principal.x,
                principal.y,
                principal.ancho,
                principal.alto,
            )
            .map_err(FalloAdaptador::from);
        }
        if let Some(imagen) = capturas::ventana_con_marco(c)? {
            return Ok(imagen);
        }
        *self.aviso.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("No se pudo ubicar la ventana enfocada (Wayland no dice dónde está): se guardó toda la pantalla {}.", principal.nombre));
        capturas::salida(c, &principal.nombre).map_err(FalloAdaptador::from)
    }
}

impl ServidorX for WaylandReal {
    fn ventanas(&self) -> Result<(Vec<Ventana>, Option<u32>), FalloAdaptador> {
        con_compartida(&self.compartida, conexion_wayland, |c| {
            let lista = solh_wayland::ventanas::listar(c)?;
            let activa = lista.iter().find(|v| v.activa).map(|v| v.id);
            let ventanas = lista
                .into_iter()
                .map(|v| Ventana {
                    id: v.id,
                    clase: Some((v.app_id.clone(), v.app_id)),
                    titulo: Some(v.titulo).filter(|t| !t.is_empty()),
                })
                .collect();
            Ok((ventanas, activa))
        })
    }
    fn activar(&self, id: u32) -> Result<(), FalloAdaptador> {
        con_compartida(&self.compartida, conexion_wayland, |c| {
            solh_wayland::ventanas::activar(c, id).map_err(FalloAdaptador::from)
        })
    }
    fn salidas(&self) -> Result<Vec<Salida>, FalloAdaptador> {
        con_compartida(&self.compartida, conexion_wayland, |c| {
            solh_wayland::pantallas::salidas(c).map_err(FalloAdaptador::from)
        })
    }
    fn fijar_modo(&self, salida: &str, modo: u32, rotacion: &str) -> Result<(), FalloAdaptador> {
        solh_wayland::pantallas::fijar(&conexion_wayland()?, salida, modo, Some(rotacion))
            .map_err(FalloAdaptador::from)
    }
    fn monitores(&self) -> Result<(Vec<Monitor>, (u32, u32)), FalloAdaptador> {
        con_compartida(&self.compartida, conexion_wayland, |c| {
            let m = solh_wayland::monitores::monitores(c)?;
            let total = solh_wayland::monitores::escritorio(&m);
            Ok((m, total))
        })
    }
    fn organizar(&self, posiciones: &str) -> Result<(), FalloAdaptador> {
        solh_wayland::monitores::organizar_en(&conexion_wayland()?, None, Some(posiciones))
            .map(|_| ())
            .map_err(FalloAdaptador::from)
    }
    fn fijar_principal(&self, salida: &str) -> Result<(), FalloAdaptador> {
        solh_wayland::monitores::fijar_principal(&conexion_wayland()?, salida)
            .map_err(FalloAdaptador::from)
    }
    fn tamano(&self) -> Result<(i64, i64), FalloAdaptador> {
        let (w, h) = con_compartida(&self.compartida, conexion_wayland, |c| {
            solh_wayland::capturas::tamano(c).map_err(FalloAdaptador::from)
        })?;
        Ok((w as i64, h as i64))
    }
    fn capturar(
        &self,
        objetivo: &crate::captura::Objetivo,
        plazo: std::time::Duration,
    ) -> Result<Option<Vec<u8>>, FalloAdaptador> {
        use crate::captura::Objetivo;
        use solh_wayland::capturas;
        *self.aviso.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let c = conexion_wayland()?;
        let imagen = match objetivo {
            Objetivo::Pantalla => capturas::pantalla_completa(&c)?,
            Objetivo::Enfocada => self.captura_enfocada(&c)?,
            Objetivo::Rect(x, y, w, h) => capturas::capturar(&c, *x, *y, *w, *h)?,
            Objetivo::Puntero(lado) => capturas::alrededor_del_puntero(&c, *lado)?,
            Objetivo::Region => match capturas::seleccionar_region(&c, plazo)? {
                Some(i) => i,
                None => return Ok(None),
            },
        };
        Ok(Some(imagen.a_png()?))
    }
    fn simulado(&self) -> bool {
        false
    }
    fn aviso_captura(&self) -> Option<String> {
        self.aviso.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

// ---------------------------------------------------------------- simulado

/// Lo que se le pidió al escritorio de mentira, para que las pruebas lo comprueben.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pedido {
    Activar(u32),
    Modo {
        salida: String,
        modo: u32,
        rotacion: String,
    },
    Organizar(String),
    Principal(String),
    Captura(String),
}

/// Una imagen PNG de 1x1 (gris): lo que «captura» el escritorio de mentira.
const PNG_SIMULADO: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00, 0x3A, 0x7E, 0x9B,
    0x55, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x68, 0x00, 0x00, 0x00,
    0x82, 0x00, 0x81, 0x77, 0xCD, 0x72, 0xB6, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

/// Escritorio de mentira. Monitores: `SOLH_SIMULAR_MONITORES=N` (1 a 4) pone N pantallas de 1920x1080 en fila (`SIM-1`…); por omisión, una.
#[derive(Default)]
pub(crate) struct XSimulado {
    ventanas: Mutex<Vec<Ventana>>,
    activa: Mutex<Option<u32>>,
    principal: Mutex<Option<String>>,
    pedidos: Mutex<Vec<Pedido>>,
}

/// Modos de cada pantalla simulada: 1920x1080 (60 y 50 Hz) y 1280x720.
fn modos_simulados() -> Vec<Modo> {
    vec![
        Modo {
            id: 1,
            ancho: 1920,
            alto: 1080,
            frecuencia: 60.0,
        },
        Modo {
            id: 2,
            ancho: 1920,
            alto: 1080,
            frecuencia: 50.0,
        },
        Modo {
            id: 3,
            ancho: 1280,
            alto: 720,
            frecuencia: 60.0,
        },
    ]
}

impl XSimulado {
    fn cantidad(&self) -> u32 {
        crate::entorno::var("SOLH_SIMULAR_MONITORES")
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1)
            .clamp(1, 4)
    }
    fn existe(&self, salida: &str) -> bool {
        salida
            .strip_prefix("SIM-")
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|i| i >= 1 && i <= self.cantidad())
    }
    fn pedir(&self, p: Pedido) {
        crate::bloquear(&self.pedidos).push(p);
    }
}

impl XSimulado {
    /// Agrega una ventana de ejemplo.
    #[cfg(test)]
    pub(crate) fn con_ventana(self, id: u32, clase: &str, titulo: &str) -> XSimulado {
        crate::bloquear(&self.ventanas).push(Ventana {
            id,
            clase: Some((clase.into(), clase.into())),
            titulo: Some(titulo.into()),
        });
        self
    }
    #[cfg(test)]
    pub(crate) fn pedidos(&self) -> Vec<Pedido> {
        crate::bloquear(&self.pedidos).clone()
    }
}

impl ServidorX for XSimulado {
    fn ventanas(&self) -> Result<(Vec<Ventana>, Option<u32>), FalloAdaptador> {
        Ok((
            crate::bloquear(&self.ventanas).clone(),
            *crate::bloquear(&self.activa),
        ))
    }
    fn activar(&self, id: u32) -> Result<(), FalloAdaptador> {
        if !crate::bloquear(&self.ventanas).iter().any(|v| v.id == id) {
            return Err(format!("La ventana {id} no existe.").into());
        }
        *crate::bloquear(&self.activa) = Some(id);
        self.pedir(Pedido::Activar(id));
        Ok(())
    }
    fn salidas(&self) -> Result<Vec<Salida>, FalloAdaptador> {
        Ok((1..=self.cantidad())
            .map(|i| Salida {
                id: i,
                nombre: format!("SIM-{i}"),
                conectada: true,
                crtc: i,
                actual: modos_simulados().into_iter().next(),
                rotacion: "normal",
                modos: modos_simulados(),
                preferido: modos_simulados().into_iter().next(),
                mm: (527, 296),
                edid: None,
            })
            .collect())
    }
    fn fijar_modo(&self, salida: &str, modo: u32, rotacion: &str) -> Result<(), FalloAdaptador> {
        if !self.existe(salida) {
            return Err(format!("La salida {salida} no existe.").into());
        }
        self.pedir(Pedido::Modo {
            salida: salida.into(),
            modo,
            rotacion: rotacion.into(),
        });
        Ok(())
    }
    fn monitores(&self) -> Result<(Vec<Monitor>, (u32, u32)), FalloAdaptador> {
        let n = self.cantidad();
        let principal = crate::bloquear(&self.principal)
            .clone()
            .filter(|p| self.existe(p))
            .unwrap_or_else(|| "SIM-1".into());
        let lista = (0..n)
            .map(|i| {
                let nombre = format!("SIM-{}", i + 1);
                Monitor {
                    primario: nombre == principal,
                    nombre,
                    x: (i * 1920) as i32,
                    y: 0,
                    ancho: 1920,
                    alto: 1080,
                }
            })
            .collect();
        Ok((lista, (n * 1920, 1080)))
    }
    fn organizar(&self, posiciones: &str) -> Result<(), FalloAdaptador> {
        self.pedir(Pedido::Organizar(posiciones.into()));
        Ok(())
    }
    fn fijar_principal(&self, salida: &str) -> Result<(), FalloAdaptador> {
        if !self.existe(salida) {
            return Err("Esa pantalla no está conectada.".into());
        }
        *crate::bloquear(&self.principal) = Some(salida.into());
        self.pedir(Pedido::Principal(salida.into()));
        Ok(())
    }
    fn tamano(&self) -> Result<(i64, i64), FalloAdaptador> {
        let (_, (w, h)) = self.monitores()?;
        Ok((w as i64, h as i64))
    }
    fn capturar(
        &self,
        objetivo: &crate::captura::Objetivo,
        _: std::time::Duration,
    ) -> Result<Option<Vec<u8>>, FalloAdaptador> {
        self.pedir(Pedido::Captura(format!("{objetivo:?}")));
        Ok(Some(PNG_SIMULADO.to_vec()))
    }
    fn simulado(&self) -> bool {
        true
    }
}

