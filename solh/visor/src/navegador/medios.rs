//! Cámara y micrófono: los avisos que esperan la respuesta del usuario y cómo se contestan a Chromium.
use super::*;

/// Cómo se contesta a Chromium: por el pedido de medios (con lo que pidió) o por el aviso de permiso.
pub(crate) enum Espera {
    Medios(MediaAccessCallback, u32),
    Aviso(PermissionPromptCallback),
}

impl Espera {
    pub(super) fn responder(self, permitir: bool) {
        match self {
            Espera::Medios(cb, pedidos) if permitir => cb.cont(pedidos),
            Espera::Medios(cb, _) => cb.cancel(),
            Espera::Aviso(cb) => cb.cont(if permitir {
                PermissionRequestResult::ACCEPT
            } else {
                PermissionRequestResult::DENY
            }),
        }
    }
}

pub(super) struct PedidoMedios {
    pub(super) pestana: String,
    /// Host de quien pide: si la pestaña pasa a otro sitio, el aviso ya no corresponde.
    pub(super) host: String,
    /// Origen de quien pide (`https://sitio/`): si el usuario permite, queda recordado para él.
    pub(super) origen: String,
    /// Lo que se pidió: es lo único que queda recordado si se permite.
    pub(super) camara: bool,
    pub(super) microfono: bool,
    pub(super) espera: Espera,
}

/// Una pestaña pide cámara y/o micrófono: se le avisa al shell para que el usuario decida (si permite, queda recordado para el sitio). Devuelve `Some(espera)` si no se pudo preguntar
/// (sin escritorio, pestaña desconocida, origen sin host o ya hay muchos avisos): quien llama debe negar.
pub(crate) fn preguntar_medios(
    id: &str,
    origen: &str,
    camara: bool,
    microfono: bool,
    espera: Espera,
) -> Option<Espera> {
    const MAX_AVISOS: usize = 16;
    let host = url::Url::parse(origen)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string));
    let Some(origen) = origen_web(origen) else {
        return Some(espera);
    };
    let conocida = PESTANAS.with(|p| p.borrow().contains_key(id));
    let (Some(host), true, true) = (host, conocida, vistas::hay_shell()) else {
        return Some(espera);
    };
    if (!camara && !microfono) || MEDIOS.with(|m| m.borrow().len()) >= MAX_AVISOS {
        return Some(espera);
    }
    let pedido = SIGUIENTE_MEDIOS.with(|s| {
        s.set(s.get().wrapping_add(1));
        s.get()
    });
    emitir(
        json!({"tipo": "permiso-medios", "pestana": id, "pedido": pedido, "origen": host, "camara": camara, "microfono": microfono}),
    );
    MEDIOS.with(|m| {
        m.borrow_mut().insert(
            pedido,
            PedidoMedios {
                pestana: id.to_string(),
                host,
                origen,
                camara,
                microfono,
                espera,
            },
        )
    });
    None
}

/// Niega los avisos pendientes de la pestaña (`solo_otro_sitio`: solo los de un host distinto de `host_actual`). Con `avisar`, el shell quita el aviso.
pub(super) fn negar_medios_de(id: &str, host_actual: Option<&str>, avisar: bool) {
    let ids: Vec<u32> = MEDIOS.with(|m| {
        m.borrow()
            .iter()
            .filter(|(_, q)| q.pestana == id && host_actual.is_none_or(|h| h != q.host))
            .map(|(n, _)| *n)
            .collect()
    });
    for n in ids {
        if let Some(q) = MEDIOS.with(|m| m.borrow_mut().remove(&n)) {
            q.espera.responder(false);
            if avisar {
                emitir(json!({"tipo": "permiso-medios-fin", "pestana": id, "pedido": n}));
            }
        }
    }
}

/// La respuesta del usuario al aviso `pedido`. Un número que no existe (ya respondido o retirado) se ignora.
pub(super) fn responder_medios(pedido: u32, permitir: bool) {
    if let Some(q) = MEDIOS.with(|m| m.borrow_mut().remove(&pedido)) {
        registrar(format!(
            "medios: {} en una pestaña -> {}",
            q.host,
            if permitir { "permitido" } else { "bloqueado" }
        ));
        if permitir {
            let privado = es_privada(&q.pestana);
            recordar_medios(&q.origen, q.camara, q.microfono, true, privado);
            // Después de guardarlo (misma cola del perfil): el botón de la barra pasa a "permitido".
            let pestana = q.pestana.clone();
            con_perfil(privado, move |_| emitir_estado(&pestana));
        }
        q.espera.responder(permitir);
    }
}
