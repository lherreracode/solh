//! Instalador de SOLH en un disco real: solo existe cuando el sistema es el USB en vivo (marca `/etc/solh/usb`). `solhd` valida lo que pide el asistente
//! del shell y se lo pasa al ayudante con privilegios (`sudo -n solh-admin instalar …`, reglas exactas en /etc/sudoers.d/solh-admin) por la entrada
//! estándar, así la contraseña no aparece en la línea de comandos. El ayudante revalida todo, particiona, copia el sistema y escribe líneas JSON de
//! avance que aquí se guardan para que la interfaz las consulte. `--simular` recorre los mismos pasos sin tocar ningún disco.
use crate::error::{Error, Resultado};
use crate::http::{Peticion, Respuesta};
use crate::lecturas::Equipo;
use crate::ordenes::{Fallo, Orden, Sistema};
use crate::respuesta_valor;
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::Duration;

const AYUDANTE: &str = "/usr/local/sbin/solh-admin";

#[derive(Clone, Default)]
struct Avance {
    en_curso: bool,
    etapa: String,
    pct: u8,
    mensaje: String,
    fin: bool,
    ok: bool,
    error: String,
}

static AVANCE: Mutex<Option<Avance>> = Mutex::new(None);

fn avance() -> std::sync::MutexGuard<'static, Option<Avance>> {
    AVANCE.lock().unwrap_or_else(|e| e.into_inner())
}

// ---------------------------------------------------------------- validación (la misma regla que el ayudante)

fn equipo_valido(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 63
        && !s.starts_with('-')
        && !s.ends_with('-')
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

use solh_comun::clave::valida as clave_valida;

struct Pedido {
    disco: String,
    confirmar: String,
    tamano: u64,
    equipo: String,
    zona: String,
    layout: String,
    variante: String,
    usuario: String,
    clave: String,
}

fn leer_pedido(cuerpo: &[u8]) -> Result<Pedido, Error> {
    let v: Value = serde_json::from_slice(cuerpo)
        .map_err(|_| Error::Http(400, "Petición no válida.".into()))?;
    let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let p = Pedido {
        disco: t("disco"),
        confirmar: t("confirmar"),
        tamano: v["tamano"].as_u64().unwrap_or(0),
        equipo: t("equipo"),
        zona: t("zona"),
        layout: t("layout"),
        variante: t("variante"),
        usuario: t("usuario"),
        clave: t("clave"),
    };
    let nombre = p.disco.strip_prefix("/dev/").unwrap_or("");
    if nombre.is_empty() || !nombre.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(Error::Http(400, "El disco no es válido.".into()));
    }
    if p.confirmar != nombre {
        return Err(Error::Http(
            400,
            "Escribe el nombre del disco tal como aparece para confirmar.".into(),
        ));
    }
    if p.tamano == 0 {
        return Err(Error::Http(400, "Falta el tamaño del disco.".into()));
    }
    if !equipo_valido(&p.equipo) {
        return Err(Error::Http(
            400,
            "El nombre del equipo solo admite letras minúsculas, números y guiones.".into(),
        ));
    }
    if !crate::ajustes::zonas()
        .map_err(|e| Error::Http(503, e))?
        .contains(&p.zona)
    {
        return Err(Error::Http(400, "Zona horaria desconocida.".into()));
    }
    crate::ajustes::validar_teclado(&p.layout, &p.variante)?;
    // Same rule as the helper, which checks it again as root: the users and groups of this system are the ones copied to the disk.
    if !solh_comun::usuario::valido(&p.usuario) {
        return Err(Error::Http(400, solh_comun::usuario::motivo()));
    }
    if solh_comun::usuario::ocupado(std::path::Path::new("/"), &p.usuario) {
        return Err(Error::Http(
            400,
            format!(
                "Ya existe un usuario o grupo «{}» en el sistema: elegí otro nombre.",
                p.usuario
            ),
        ));
    }
    if !clave_valida(&p.clave) {
        return Err(Error::Http(400, solh_comun::clave::motivo()));
    }
    Ok(p)
}

// ---------------------------------------------------------------- discos

fn discos(sis: &Sistema) -> Resultado {
    let salida = sis
        .ejecutar(&Orden::sudo([AYUDANTE, "instalar", "discos"]).si_simula(DISCOS_SIMULADOS))
        .map_err(|f| {
            Error::Http(
                500,
                match f {
                    Fallo::NoArranco(e) => format!("No se pudo consultar los discos: {e}"),
                    _ => "No se pudo consultar los discos.".into(),
                },
            )
        })?;
    serde_json::from_str(&salida)
        .map_err(|_| Error::Http(500, "Respuesta de discos no válida.".into()))
}

/// Lo que responde `solh-admin instalar discos` en `--simular`.
const DISCOS_SIMULADOS: &str = r#"{ "vivo": true, "minimo": 6442450944, "discos": [
    { "ruta": "/dev/nvme0n1", "nombre": "nvme0n1", "tamano": 256060514304, "modelo": "Disco simulado NVMe", "serie": "SIM0001", "bus": "nvme" },
    { "ruta": "/dev/sda", "nombre": "sda", "tamano": 1000204886016, "modelo": "Disco simulado SATA", "serie": "SIM0002", "bus": "sata" } ] }"#;

// ---------------------------------------------------------------- instalación

fn poner(f: impl FnOnce(&mut Avance)) {
    if let Some(a) = avance().as_mut() {
        f(a);
    }
}

fn terminar(ok: bool, error: &str) {
    poner(|a| {
        a.en_curso = false;
        a.fin = true;
        a.ok = ok;
        a.error = error.to_string();
        if ok {
            a.pct = 100;
        }
    });
}

fn linea_de_avance(l: &str) {
    let Ok(v) = serde_json::from_str::<Value>(l) else {
        return;
    };
    if v["fin"].as_bool() == Some(true) {
        terminar(
            v["ok"].as_bool() == Some(true),
            v["error"].as_str().unwrap_or(""),
        );
    } else {
        poner(|a| {
            a.etapa = v["etapa"].as_str().unwrap_or("").to_string();
            a.pct = v["pct"].as_u64().unwrap_or(0).min(100) as u8;
            a.mensaje = v["mensaje"].as_str().unwrap_or("").to_string();
        });
    }
}

/// Lo que escribe `solh-admin instalar ejecutar` en `--simular`: los mismos pasos, sin tocar ningún disco.
const AVANCE_SIMULADO: &str = r#"{"etapa":"particionando","pct":5,"mensaje":"Creando las particiones…"}
{"etapa":"formateando","pct":12,"mensaje":"Formateando…"}
{"etapa":"copiando","pct":30,"mensaje":"Copiando el sistema… 20 %"}
{"etapa":"copiando","pct":55,"mensaje":"Copiando el sistema… 55 %"}
{"etapa":"copiando","pct":78,"mensaje":"Copiando el sistema… 95 %"}
{"etapa":"hardware","pct":83,"mensaje":"Se quitaron 1392 archivos de firmware de hardware que este equipo no tiene (167 MB)."}
{"etapa":"configurando","pct":86,"mensaje":"Configurando el sistema instalado…"}
{"etapa":"cargador","pct":92,"mensaje":"Instalando el cargador de arranque…"}
{"etapa":"terminando","pct":97,"mensaje":"Guardando todo en el disco…"}
{"fin":true,"ok":true}"#;

fn ejecutar(p: Pedido, sis: &Sistema) {
    let pedido = json!({ "disco": p.disco, "confirmar": p.confirmar, "tamano": p.tamano, "equipo": p.equipo, "zona": p.zona, "layout": p.layout, "variante": p.variante, "usuario": p.usuario, "clave": p.clave });
    // La contraseña va por la entrada estándar, nunca como argumento.
    let orden = Orden::sudo([AYUDANTE, "instalar", "ejecutar"])
        .entrada(pedido.to_string())
        .plazo(Duration::from_secs(6 * 3600))
        .si_simula(AVANCE_SIMULADO);
    let r = sis.seguir(&orden, &mut |_, l| linea_de_avance(l));
    if avance().as_ref().is_some_and(|a| a.fin) {
        return;
    }
    let motivo = match r {
        Err(Fallo::NoArranco(e)) => format!("No se pudo iniciar la instalación: {e}"),
        Err(Fallo::Salio { errores, .. }) if !errores.trim().is_empty() => {
            errores.trim().chars().take(2048).collect()
        }
        Err(Fallo::Salio { codigo, .. }) => {
            format!("El instalador terminó de forma inesperada ({codigo:?}).")
        }
        Err(Fallo::Vencio) => "La instalación tardó demasiado y se canceló.".into(),
        Ok(()) => "El instalador terminó de forma inesperada (Some(0)).".into(),
    };
    terminar(false, &motivo);
}

fn iniciar(p: &Peticion, sis: &Sistema, equipo: &Equipo) -> Resultado {
    if !equipo.usb_en_vivo() {
        return Err(Error::Http(
            403,
            "El instalador solo está disponible en el USB en vivo de SOLH.".into(),
        ));
    }
    let pedido = leer_pedido(&p.cuerpo)?;
    {
        let mut a = avance();
        if a.as_ref().is_some_and(|x| x.en_curso) {
            return Err(Error::Http(409, "Ya hay una instalación en curso.".into()));
        }
        *a = Some(Avance {
            en_curso: true,
            etapa: "preparando".into(),
            pct: 1,
            mensaje: "Preparando…".into(),
            ..Default::default()
        });
    }
    let sis = sis.clone();
    std::thread::spawn(move || ejecutar(pedido, &sis));
    Ok(json!({ "ok": true }))
}

fn progreso() -> Value {
    match avance().as_ref() {
        None => json!({ "iniciada": false }),
        Some(a) => {
            json!({ "iniciada": true, "en_curso": a.en_curso, "etapa": a.etapa, "pct": a.pct, "mensaje": a.mensaje, "fin": a.fin, "ok": a.ok, "error": a.error })
        }
    }
}

pub(crate) fn rutas(p: &Peticion, sis: &Sistema, equipo: &Equipo) -> Option<Respuesta> {
    let accion = p.ruta.strip_prefix("/api/instalador/")?;
    Some(match (p.metodo.as_str(), accion) {
        ("GET", "estado") => respuesta_valor(Ok(
            json!({ "vivo": equipo.usb_en_vivo(), "en_curso": avance().as_ref().is_some_and(|a| a.en_curso) }),
        )),
        ("GET", "discos") => respuesta_valor(if !equipo.usb_en_vivo() {
            Err(Error::Http(
                403,
                "El instalador solo está disponible en el USB en vivo de SOLH.".into(),
            ))
        } else {
            discos(sis)
        }),
        ("POST", "iniciar") => respuesta_valor(iniciar(p, sis, equipo)),
        ("GET", "progreso") => respuesta_valor(Ok(progreso())),
        (_, "estado" | "discos" | "iniciar" | "progreso") => {
            Respuesta::error(405, "Método no permitido")
        }
        _ => Respuesta::error(404, "No encontrado"),
    })
}

