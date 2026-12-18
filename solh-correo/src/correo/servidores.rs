//! Los servidores de correo detrás de traits, como `solh_complemento::ordenes` con los programas externos.
//!
//! - [`Buzon`]: lo que Correo le pide a un servidor IMAP. Lo implementa la conexión de verdad (`imap::Conexion`) y el buzón de ejemplo.
//! - [`Servidores`]: abre buzones, verifica y envía por SMTP y habla con el proveedor de OAuth. [`Red`] usa la red de verdad;
//!   [`ServidoresDeEjemplo`] es un buzón en memoria (bandeja de entrada, Enviados y Papelera con los mensajes de demostración) que
//!   acepta cualquier usuario y contraseña, y un SMTP que acepta todo.
//!
//! Qué piezas se usan lo decide `main.rs` una sola vez ([`Piezas`]). Con las de ejemplo corre el mismo código que con un servidor de
//! verdad: sincronización, filtros, marcas, movimientos, envío con copia en Enviados y la cola de salida.
use super::{imap, mime, smtp};
use crate::bloquear;
use serde_json::{json, Value};
use solh_complemento::ordenes::Sistema;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Lo que Correo le pide a un servidor IMAP (los mismos métodos que `imap::Conexion`).
pub trait Buzon: Send {
    fn autenticar(&mut self, usuario: &str, clave: &str) -> Result<(), String>;
    fn autenticar_oauth(&mut self, usuario: &str, token: &str) -> Result<(), String>;
    /// (nombre, separador, marcas) de cada carpeta.
    fn carpetas(&mut self) -> Result<Vec<(String, String, String)>, String>;
    /// Selecciona una carpeta: (UIDVALIDITY, cantidad de mensajes).
    fn seleccionar(&mut self, carpeta: &str) -> Result<(i64, i64), String>;
    fn buscar_todos(&mut self) -> Result<Vec<i64>, String>;
    fn existe(&mut self, uid: i64) -> bool;
    fn cabeceras(&mut self, uids: &[i64]) -> Result<Vec<imap::CabeceraImap>, String>;
    fn mensaje(&mut self, uid: i64) -> Result<Vec<u8>, String>;
    fn marcar(&mut self, uid: i64, flag: &str, poner: bool) -> Result<(), String>;
    fn crear(&mut self, nombre: &str) -> Result<(), String>;
    fn expurgar(&mut self, uid: i64) -> Result<(), String>;
    fn copiar(&mut self, uid: i64, destino: &str) -> Result<(), String>;
    fn anexar(&mut self, carpeta: &str, datos: &[u8], visto: bool) -> Result<(), String>;
    fn desconectar(self: Box<Self>);
}

impl Buzon for imap::Conexion {
    fn autenticar(&mut self, usuario: &str, clave: &str) -> Result<(), String> {
        imap::Conexion::autenticar(self, usuario, clave)
    }
    fn autenticar_oauth(&mut self, usuario: &str, token: &str) -> Result<(), String> {
        imap::Conexion::autenticar_oauth(self, usuario, token)
    }
    fn carpetas(&mut self) -> Result<Vec<(String, String, String)>, String> {
        imap::Conexion::carpetas(self)
    }
    fn seleccionar(&mut self, carpeta: &str) -> Result<(i64, i64), String> {
        imap::Conexion::seleccionar(self, carpeta)
    }
    fn buscar_todos(&mut self) -> Result<Vec<i64>, String> {
        imap::Conexion::buscar_todos(self)
    }
    fn existe(&mut self, uid: i64) -> bool {
        imap::Conexion::existe(self, uid)
    }
    fn cabeceras(&mut self, uids: &[i64]) -> Result<Vec<imap::CabeceraImap>, String> {
        imap::Conexion::cabeceras(self, uids)
    }
    fn mensaje(&mut self, uid: i64) -> Result<Vec<u8>, String> {
        imap::Conexion::mensaje(self, uid)
    }
    fn marcar(&mut self, uid: i64, flag: &str, poner: bool) -> Result<(), String> {
        imap::Conexion::marcar(self, uid, flag, poner)
    }
    fn crear(&mut self, nombre: &str) -> Result<(), String> {
        imap::Conexion::crear(self, nombre)
    }
    fn expurgar(&mut self, uid: i64) -> Result<(), String> {
        imap::Conexion::expurgar(self, uid)
    }
    fn copiar(&mut self, uid: i64, destino: &str) -> Result<(), String> {
        imap::Conexion::copiar(self, uid, destino)
    }
    fn anexar(&mut self, carpeta: &str, datos: &[u8], visto: bool) -> Result<(), String> {
        imap::Conexion::anexar(self, carpeta, datos, visto)
    }
    fn desconectar(self: Box<Self>) {
        imap::Conexion::desconectar(*self)
    }
}

/// Los servidores con los que habla Correo.
pub trait Servidores: Send + Sync {
    fn imap(&self, host: &str, puerto: u16, tls: &str) -> Result<Box<dyn Buzon>, String>;
    fn smtp_verificar(&self, d: &smtp::Destino) -> Result<(), smtp::Fallo>;
    fn smtp_enviar(
        &self,
        d: &smtp::Destino,
        mensaje: &[u8],
        destinatarios: &[String],
    ) -> Result<(), smtp::Fallo>;
    /// POST al punto de token del proveedor de OAuth (canje del código o renovación).
    fn oauth_token(&self, url: &str, campos: &[(String, String)]) -> Result<Value, String>;
    /// La dirección a la que se manda al usuario para autorizar la cuenta. `retorno` es el host de solhd y `estado` el del flujo.
    fn url_autorizacion(&self, url: String, _retorno: &str, _estado: &str) -> String {
        url
    }
    /// Solo para informar a la interfaz.
    fn simulado(&self) -> bool {
        false
    }
}

/// La red de verdad.
pub struct Red;

impl Servidores for Red {
    fn imap(&self, host: &str, puerto: u16, tls: &str) -> Result<Box<dyn Buzon>, String> {
        imap::Conexion::abrir(host, puerto, tls).map(|c| Box::new(c) as Box<dyn Buzon>)
    }
    fn smtp_verificar(&self, d: &smtp::Destino) -> Result<(), smtp::Fallo> {
        smtp::verificar(d)
    }
    fn smtp_enviar(
        &self,
        d: &smtp::Destino,
        mensaje: &[u8],
        destinatarios: &[String],
    ) -> Result<(), smtp::Fallo> {
        smtp::enviar(d, mensaje, destinatarios)
    }
    fn oauth_token(&self, url: &str, campos: &[(String, String)]) -> Result<Value, String> {
        super::oauth::intercambiar(url, campos)
    }
}

/// Lo que se pasa a las rutas de Correo: los servidores y los programas externos (reales o de ejemplo) y el estado del servicio. Lo arma
/// `main.rs`; el estado es uno solo para todas las peticiones.
#[derive(Clone)]
pub struct Piezas {
    pub red: Arc<dyn Servidores>,
    pub ordenes: Sistema,
    pub estado: Arc<super::Estado>,
}

impl Piezas {
    pub fn simulado(&self) -> bool {
        self.red.simulado()
    }
}

// ---------------------------------------------------------------- buzón de ejemplo

struct Mensaje {
    crudo: Vec<u8>,
    flags: String,
}

struct Ejemplo {
    carpetas: Vec<(String, String)>,
    mensajes: BTreeMap<String, BTreeMap<i64, Mensaje>>,
    siguiente: i64,
    enviados: Vec<(Vec<String>, Vec<u8>)>,
}

/// Un mensaje de demostración en formato RFC 822 (con un adjunto `notas.txt` si se pide).
pub fn mensaje_demo(uid: i64, asunto: &str, de: &str, cuerpo: &str, adjunto: bool) -> Vec<u8> {
    let mut s = format!(
        "From: {}\r\nTo: Yo <yo@solh.local>\r\nSubject: {}\r\nDate: {}\r\nMessage-ID: <demo{}@solh.local>\r\nMIME-Version: 1.0\r\n",
        de, asunto, mime::fecha_rfc(1_795_000_000_000 + uid * 3_600_000), uid
    );
    if adjunto {
        s.push_str("Content-Type: multipart/mixed; boundary=\"demo\"\r\n\r\n");
        s.push_str("--demo\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n");
        s.push_str(cuerpo);
        s.push_str("\r\n--demo\r\nContent-Type: text/plain; name=\"notas.txt\"\r\nContent-Disposition: attachment; filename=\"notas.txt\"\r\n\r\n");
        s.push_str("Notas de la reunión.\r\n");
        s.push_str("--demo--\r\n");
    } else {
        s.push_str("Content-Type: text/plain; charset=utf-8\r\n\r\n");
        s.push_str(cuerpo);
        s.push_str("\r\n");
    }
    s.into_bytes()
}

impl Default for Ejemplo {
    fn default() -> Self {
        let mut mensajes: BTreeMap<String, BTreeMap<i64, Mensaje>> = BTreeMap::new();
        let demo = [
            ("INBOX", 1, "Bienvenido a Correo", "Equipo SOLH <equipo@solh.local>", "Este es un mensaje de ejemplo. El correo funciona sin conexión con los mensajes ya descargados.\n\nResponde este mensaje para probar el envío.", false),
            ("INBOX", 2, "Reunión del jueves", "Ada Lovelace <ada@example.com>", "¿Nos vemos el jueves a las 10 para revisar el plan?\n\nPuedes responder directamente a este correo.", false),
            ("INBOX", 3, "Factura de noviembre", "Facturación <facturas@example.com>", "Adjuntamos la factura del mes.\n\nGracias.", true),
            ("INBOX", 4, "Notas del proyecto", "Gracie Hopper <g@example.com>", "Dejo las notas de la última reunión:\n\n- Motor de correo\n- Pruebas con servidores locales\n- Revisión de accesibilidad", true),
            ("Enviados", 5, "Respuesta anterior", "Yo <yo@solh.local>", "Todo en orden. Saludos.", false),
        ];
        for (carpeta, uid, asunto, de, cuerpo, adjunto) in demo {
            let flags = if carpeta == "INBOX" && uid != 1 {
                ""
            } else {
                "\\Seen"
            };
            mensajes.entry(carpeta.into()).or_default().insert(
                uid,
                Mensaje {
                    crudo: mensaje_demo(uid, asunto, de, cuerpo, adjunto),
                    flags: flags.into(),
                },
            );
        }
        mensajes.entry("Papelera".into()).or_default();
        Ejemplo {
            carpetas: vec![
                ("INBOX".into(), "\\Inbox".into()),
                ("Enviados".into(), "\\Sent".into()),
                ("Papelera".into(), "\\Trash".into()),
            ],
            mensajes,
            siguiente: 6,
            enviados: Vec::new(),
        }
    }
}

/// Servidores de ejemplo para el modo simulado: un buzón en memoria que comparten todas las conexiones y un SMTP que acepta todo.
/// Los cambios (marcas, movimientos, carpetas nuevas, mensajes enviados) duran mientras viva el servicio.
#[derive(Clone, Default)]
pub struct ServidoresDeEjemplo {
    ejemplo: Arc<Mutex<Ejemplo>>,
}

impl ServidoresDeEjemplo {
    /// Destinatarios de lo que se mandó por el SMTP de ejemplo (para las pruebas).
    #[cfg(test)]
    pub fn enviados(&self) -> Vec<Vec<String>> {
        bloquear(&self.ejemplo)
            .enviados
            .iter()
            .map(|(d, _)| d.clone())
            .collect()
    }
}

/// Una conexión al buzón de ejemplo: lleva su carpeta seleccionada, como una sesión IMAP.
struct BuzonDeEjemplo {
    ejemplo: Arc<Mutex<Ejemplo>>,
    elegida: Option<String>,
}

impl BuzonDeEjemplo {
    fn elegida(&self) -> Result<String, String> {
        self.elegida
            .clone()
            .ok_or_else(|| "No hay una carpeta seleccionada.".to_string())
    }
}

impl Buzon for BuzonDeEjemplo {
    fn autenticar(&mut self, _usuario: &str, _clave: &str) -> Result<(), String> {
        Ok(())
    }
    fn autenticar_oauth(&mut self, _usuario: &str, _token: &str) -> Result<(), String> {
        Ok(())
    }
    fn carpetas(&mut self) -> Result<Vec<(String, String, String)>, String> {
        Ok(bloquear(&self.ejemplo)
            .carpetas
            .iter()
            .map(|(n, f)| (n.clone(), "/".into(), f.clone()))
            .collect())
    }
    fn seleccionar(&mut self, carpeta: &str) -> Result<(i64, i64), String> {
        let e = bloquear(&self.ejemplo);
        let m = e
            .mensajes
            .get(carpeta)
            .ok_or_else(|| format!("NO [NONEXISTENT] No existe la carpeta {carpeta}"))?;
        self.elegida = Some(carpeta.to_string());
        Ok((1, m.len() as i64))
    }
    fn buscar_todos(&mut self) -> Result<Vec<i64>, String> {
        let c = self.elegida()?;
        Ok(bloquear(&self.ejemplo)
            .mensajes
            .get(&c)
            .map(|m| m.keys().copied().collect())
            .unwrap_or_default())
    }
    fn existe(&mut self, uid: i64) -> bool {
        let Ok(c) = self.elegida() else { return false };
        bloquear(&self.ejemplo)
            .mensajes
            .get(&c)
            .is_some_and(|m| m.contains_key(&uid))
    }
    fn cabeceras(&mut self, uids: &[i64]) -> Result<Vec<imap::CabeceraImap>, String> {
        let c = self.elegida()?;
        let e = bloquear(&self.ejemplo);
        let Some(m) = e.mensajes.get(&c) else {
            return Ok(vec![]);
        };
        Ok(uids
            .iter()
            .filter_map(|u| {
                m.get(u).map(|x| imap::CabeceraImap {
                    uid: *u,
                    flags: x.flags.clone(),
                    tamano: x.crudo.len() as i64,
                    cabecera: mime::separar(&x.crudo).0.to_vec(),
                })
            })
            .collect())
    }
    fn mensaje(&mut self, uid: i64) -> Result<Vec<u8>, String> {
        let c = self.elegida()?;
        bloquear(&self.ejemplo)
            .mensajes
            .get(&c)
            .and_then(|m| m.get(&uid))
            .map(|x| x.crudo.clone())
            .ok_or_else(|| "El mensaje ya no existe.".to_string())
    }
    fn marcar(&mut self, uid: i64, flag: &str, poner: bool) -> Result<(), String> {
        let c = self.elegida()?;
        let mut e = bloquear(&self.ejemplo);
        let m = e
            .mensajes
            .get_mut(&c)
            .and_then(|m| m.get_mut(&uid))
            .ok_or_else(|| "El mensaje ya no existe.".to_string())?;
        let mut flags: Vec<&str> = m.flags.split_whitespace().filter(|f| *f != flag).collect();
        if poner {
            flags.push(flag);
        }
        m.flags = flags.join(" ");
        Ok(())
    }
    fn crear(&mut self, nombre: &str) -> Result<(), String> {
        let mut e = bloquear(&self.ejemplo);
        if e.carpetas.iter().any(|(n, _)| n == nombre) {
            return Err(format!("NO [ALREADYEXISTS] Ya existe {nombre}"));
        }
        e.carpetas.push((nombre.to_string(), String::new()));
        e.mensajes.entry(nombre.to_string()).or_default();
        Ok(())
    }
    fn expurgar(&mut self, uid: i64) -> Result<(), String> {
        let c = self.elegida()?;
        let mut e = bloquear(&self.ejemplo);
        if let Some(m) = e.mensajes.get_mut(&c) {
            if m.get(&uid).is_some_and(|x| x.flags.contains("\\Deleted")) {
                m.remove(&uid);
            }
        }
        Ok(())
    }
    fn copiar(&mut self, uid: i64, destino: &str) -> Result<(), String> {
        let c = self.elegida()?;
        let mut e = bloquear(&self.ejemplo);
        let original = e
            .mensajes
            .get(&c)
            .and_then(|m| m.get(&uid))
            .map(|x| (x.crudo.clone(), x.flags.clone()))
            .ok_or_else(|| "El mensaje ya no existe.".to_string())?;
        if !e.mensajes.contains_key(destino) {
            return Err(format!("NO [TRYCREATE] No existe la carpeta {destino}"));
        }
        let nuevo = e.siguiente;
        e.siguiente += 1;
        e.mensajes
            .get_mut(destino)
            .expect("se comprobó arriba")
            .insert(
                nuevo,
                Mensaje {
                    crudo: original.0,
                    flags: original.1,
                },
            );
        Ok(())
    }
    fn anexar(&mut self, carpeta: &str, datos: &[u8], visto: bool) -> Result<(), String> {
        let mut e = bloquear(&self.ejemplo);
        if !e.mensajes.contains_key(carpeta) {
            return Err(format!("NO [TRYCREATE] No existe la carpeta {carpeta}"));
        }
        let nuevo = e.siguiente;
        e.siguiente += 1;
        e.mensajes
            .get_mut(carpeta)
            .expect("se comprobó arriba")
            .insert(
                nuevo,
                Mensaje {
                    crudo: datos.to_vec(),
                    flags: if visto {
                        "\\Seen".into()
                    } else {
                        String::new()
                    },
                },
            );
        Ok(())
    }
    fn desconectar(self: Box<Self>) {}
}

impl Servidores for ServidoresDeEjemplo {
    fn imap(&self, _host: &str, _puerto: u16, _tls: &str) -> Result<Box<dyn Buzon>, String> {
        Ok(Box::new(BuzonDeEjemplo {
            ejemplo: self.ejemplo.clone(),
            elegida: None,
        }))
    }
    fn smtp_verificar(&self, _d: &smtp::Destino) -> Result<(), smtp::Fallo> {
        Ok(())
    }
    fn smtp_enviar(
        &self,
        _d: &smtp::Destino,
        mensaje: &[u8],
        destinatarios: &[String],
    ) -> Result<(), smtp::Fallo> {
        bloquear(&self.ejemplo)
            .enviados
            .push((destinatarios.to_vec(), mensaje.to_vec()));
        Ok(())
    }
    /// Sin proveedor de verdad: un token de demostración que vence en una hora, para recorrer el ciclo completo (autorizar,
    /// caducar, reautorizar).
    fn oauth_token(&self, _url: &str, _campos: &[(String, String)]) -> Result<Value, String> {
        let ahora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as i64);
        Ok(
            json!({ "access": "demo-token", "refresh": "demo-refresh", "caduca": ahora + 3_600_000 }),
        )
    }
    /// El propio callback local cierra el flujo, con un código de demostración.
    fn url_autorizacion(&self, _url: String, retorno: &str, estado: &str) -> String {
        format!("http://{retorno}/api/correo/oauth/callback?code=demo&state={estado}")
    }
    fn simulado(&self) -> bool {
        true
    }
}
