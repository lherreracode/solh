//! Servidores SFTP: la identidad del servidor se comprueba con known_hosts o con la huella fijada por el usuario.
use super::*;
use russh::keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::OpenFlags;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub(super) const PLAZO_SFTP: Duration = Duration::from_secs(20);

pub(super) struct Verificador {
    servidor: String,
    puerto: u16,
    fijada: String,
    vista: Arc<Mutex<Option<String>>>,
    cambio: Arc<Mutex<bool>>,
    aceptada: Arc<Mutex<Option<String>>>,
}

pub(super) fn archivos_known_hosts() -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from("/etc/ssh/ssh_known_hosts")];
    if let Some(h) = crate::entorno::casa() {
        v.push(h.join(".ssh/known_hosts"));
    }
    v
}

impl russh::client::Handler for Verificador {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        clave: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = clave else {
            return Ok(false);
        };
        let huella = key.fingerprint(HashAlg::Sha256).to_string();
        // Si el servidor ya está en known_hosts, manda eso (una clave distinta es un error, nunca se fija sola).
        for archivo in archivos_known_hosts().iter().filter(|a| a.is_file()) {
            match russh::keys::check_known_hosts_path(&self.servidor, self.puerto, key, archivo) {
                Ok(true) => {
                    *crate::bloquear(&self.aceptada) = Some(huella);
                    return Ok(true);
                }
                Ok(false) => {}
                Err(_) => {
                    *crate::bloquear(&self.cambio) = true;
                    return Ok(false);
                }
            }
        }
        if !self.fijada.is_empty() {
            if self.fijada == huella {
                *crate::bloquear(&self.aceptada) = Some(huella);
                return Ok(true);
            }
            *crate::bloquear(&self.cambio) = true;
            return Ok(false);
        }
        *crate::bloquear(&self.vista) = Some(huella);
        Ok(false)
    }
}

pub struct Sftp {
    rt: tokio::runtime::Runtime,
    sftp: SftpSession,
    huella: Option<String>,
    sesion: russh::client::Handle<Verificador>,
}

pub(super) fn sftp_err(e: impl std::fmt::Display) -> Fallo {
    Fallo::Msg(e.to_string())
}

impl Remoto for Sftp {
    fn listar(&mut self, ruta: &str) -> R<(String, Vec<Fila>)> {
        self.rt.block_on(async {
            let ruta = self.sftp.canonicalize(ruta).await.map_err(sftp_err)?;
            let filas = self
                .sftp
                .read_dir(ruta.clone())
                .await
                .map_err(sftp_err)?
                .map(|e| Fila {
                    nombre: e.file_name(),
                    carpeta: e.file_type().is_dir(),
                    tamano: e.metadata().size,
                })
                .collect();
            Ok((ruta, filas))
        })
    }
    fn bajar(&mut self, ruta: &str, destino: &mut dyn Write) -> R<()> {
        self.rt.block_on(async {
            let mut f = self
                .sftp
                .open_with_flags(ruta, OpenFlags::READ)
                .await
                .map_err(sftp_err)?;
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let n = f.read(&mut buf).await?;
                if n == 0 {
                    break;
                }
                destino.write_all(&buf[..n])?;
            }
            Ok(())
        })
    }
    fn subir(&mut self, ruta: &str, origen: &mut dyn Read) -> R<()> {
        self.subir_temporal(ruta, origen, false)
    }
    fn reemplazar(&mut self, ruta: &str, origen: &mut dyn Read) -> R<()> {
        self.subir_temporal(ruta, origen, true)
    }
    fn operar(&mut self, accion: &str, ruta: &str, otro: &str, carpeta: bool) -> R<()> {
        self.rt.block_on(async {
            match accion {
                "crear" => self.sftp.create_dir(ruta).await,
                "renombrar" => self.sftp.rename(ruta, otro).await,
                _ if carpeta => self.sftp.remove_dir(ruta).await,
                _ => self.sftp.remove_file(ruta).await,
            }
            .map_err(sftp_err)
        })
    }
    fn huella(&self) -> Option<String> {
        self.huella.clone()
    }
}

impl Sftp {
    fn subir_temporal(&mut self, ruta: &str, origen: &mut dyn Read, reemplazar: bool) -> R<()> {
        let temporal = temporal_remoto(ruta);
        self.rt.block_on(async {
            let r: R<()> = async {
                let mut f = self
                    .sftp
                    .open_with_flags(
                        temporal.clone(),
                        OpenFlags::CREATE | OpenFlags::EXCLUDE | OpenFlags::WRITE,
                    )
                    .await
                    .map_err(sftp_err)?;
                let mut buf = vec![0u8; 256 * 1024];
                loop {
                    let n = origen.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    f.write_all(&buf[..n]).await?;
                }
                f.shutdown().await?;
                comprobar_cancelacion()?;
                if reemplazar {
                    let mut permisos = self.sftp.metadata(ruta).await.map_err(sftp_err)?;
                    let atributos = russh_sftp::protocol::FileAttributes {
                        permissions: permisos.permissions.take(),
                        ..Default::default()
                    };
                    self.sftp
                        .set_metadata(temporal.clone(), atributos)
                        .await
                        .map_err(sftp_err)?;
                }
                if !reemplazar || !reemplazar_sftp(&self.sesion, &temporal, ruta).await? {
                    self.sftp
                        .rename(temporal.clone(), ruta)
                        .await
                        .map_err(sftp_err)?;
                }
                Ok(())
            }
            .await;
            let _ = self.sftp.remove_file(temporal.clone()).await;
            r
        })
    }
}

async fn reemplazar_sftp(
    sesion: &russh::client::Handle<Verificador>,
    temporal: &str,
    ruta: &str,
) -> R<bool> {
    use russh_sftp::{
        client::RawSftpSession,
        protocol::{Packet, StatusCode},
    };

    let canal = sesion.channel_open_session().await.map_err(sftp_err)?;
    canal
        .request_subsystem(true, "sftp")
        .await
        .map_err(sftp_err)?;
    let sftp = RawSftpSession::new(canal.into_stream());
    let r = async {
        let version = sftp.init().await.map_err(sftp_err)?;
        let extension = "posix-rename@openssh.com";
        if !version.extensions.get(extension).is_some_and(|v| v == "1") {
            return Ok(false);
        }
        let mut datos = Vec::new();
        for nombre in [temporal, ruta] {
            datos.extend_from_slice(&(nombre.len() as u32).to_be_bytes());
            datos.extend_from_slice(nombre.as_bytes());
        }
        match sftp.extended(extension, datos).await.map_err(sftp_err)? {
            Packet::Status(s) if s.status_code == StatusCode::Ok => Ok(true),
            Packet::Status(s) => Err(sftp_err(s.error_message)),
            _ => msg("El servidor no confirmó el reemplazo del archivo."),
        }
    }
    .await;
    let _ = sftp.close_session();
    r
}

pub(super) fn conectar_sftp(
    datos: &Value,
    servidor: &str,
    puerto: u16,
    usuario: &str,
    clave: &str,
) -> R<Box<dyn Remoto>> {
    if usuario.is_empty() {
        return msg("Para SFTP ingresa el usuario del servidor.");
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let (vista, cambio, aceptada) = (
        Arc::new(Mutex::new(None)),
        Arc::new(Mutex::new(false)),
        Arc::new(Mutex::new(None)),
    );
    let verificador = Verificador {
        servidor: servidor.into(),
        puerto,
        fijada: campo(datos, "huella", "")?,
        vista: vista.clone(),
        cambio: cambio.clone(),
        aceptada: aceptada.clone(),
    };
    let resultado: R<(russh::client::Handle<Verificador>, SftpSession)> = rt.block_on(async {
        let config = Arc::new(russh::client::Config {
            inactivity_timeout: Some(PLAZO_SFTP),
            ..Default::default()
        });
        let mut s = match tokio::time::timeout(
            PLAZO_CONEXION,
            russh::client::connect(config, (servidor, puerto), verificador),
        )
        .await
        {
            Err(_) => return msg("El servidor SFTP no respondió a tiempo."),
            Ok(Err(e)) => return Err(sftp_err(e)),
            Ok(Ok(s)) => s,
        };
        let usuario = usuario.to_string();
        let autenticado = if !clave.is_empty() {
            s.authenticate_password(usuario.clone(), clave)
                .await
                .map_err(sftp_err)?
                .success()
        } else {
            autenticar_sin_clave(&mut s, &usuario).await
        };
        if !autenticado {
            return msg("El servidor rechazó el usuario o la contraseña.");
        }
        let canal = s.channel_open_session().await.map_err(sftp_err)?;
        canal
            .request_subsystem(true, "sftp")
            .await
            .map_err(sftp_err)?;
        let sftp = tokio::time::timeout(PLAZO_SFTP, SftpSession::new(canal.into_stream()))
            .await
            .map_err(|_| Fallo::Msg("El servidor SFTP no respondió a tiempo.".into()))?
            .map_err(sftp_err)?;
        Ok((s, sftp))
    });
    match resultado {
        Ok((sesion, sftp)) => {
            let huella = crate::bloquear(&aceptada).clone();
            Ok(Box::new(Sftp {
                rt,
                sftp,
                huella,
                sesion,
            }))
        }
        Err(e) => {
            if let Some(h) = crate::bloquear(&vista).clone() {
                return Err(Fallo::Huella(h));
            }
            if *crate::bloquear(&cambio) {
                return msg("La clave del servidor SFTP cambió. Revisa la identidad del servidor.");
            }
            Err(e)
        }
    }
}

/// Sin contraseña: el agente de SSH y, después, las claves por omisión de `~/.ssh` (sin frase de paso).
pub(super) async fn autenticar_sin_clave(
    s: &mut russh::client::Handle<Verificador>,
    usuario: &str,
) -> bool {
    use russh::keys::agent::AgentIdentity;
    if let Ok(mut agente) = russh::keys::agent::client::AgentClient::connect_env().await {
        if let Ok(identidades) = agente.request_identities().await {
            for i in identidades {
                if let AgentIdentity::PublicKey { key, .. } = i {
                    let hash = s.best_supported_rsa_hash().await.ok().flatten().flatten();
                    if matches!(s.authenticate_publickey_with(usuario.to_string(), key, hash, &mut agente).await, Ok(r) if r.success())
                    {
                        return true;
                    }
                }
            }
        }
    }
    let Some(casa) = crate::entorno::casa() else {
        return false;
    };
    for nombre in ["id_ed25519", "id_ecdsa", "id_rsa"] {
        let Ok(clave) = russh::keys::load_secret_key(casa.join(".ssh").join(nombre), None) else {
            continue;
        };
        let hash = s.best_supported_rsa_hash().await.ok().flatten().flatten();
        if matches!(s.authenticate_publickey(usuario.to_string(), PrivateKeyWithHashAlg::new(Arc::new(clave), hash)).await, Ok(r) if r.success())
        {
            return true;
        }
    }
    false
}
