//! «¿Deseas abandonar el sitio?» (`beforeunload`): en vez del diálogo nativo de CEF, lo dibuja el shell con su estilo.
//!
//! Flujo: CEF llama a `on_before_unload_dialog` (ver `DialogosJs` en `vistas/manejadores.rs`) → [`pedir`] guarda el callback con un número de pedido, tapa las
//! vistas web (van encima del shell y esconderían su diálogo) y manda el evento `solh:salir` `{pedido, recarga}` → el shell responde por el canal `salir` con
//! `{pedido, salir}` → [`mensaje`] llama al callback. Sin shell no hay a quién preguntar: se deja salir (lo mismo que hace CEF sin diálogo).

use crate::vistas;
use cef::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};

thread_local! {
    static PENDIENTE: RefCell<Option<(u32, JsdialogCallback)>> = const { RefCell::new(None) };
    static SIGUIENTE: Cell<u32> = const { Cell::new(0) };
}

/// CEF pregunta si se puede abandonar la página. Devuelve si el visor se hace cargo de la respuesta.
pub fn pedir(recarga: bool, cb: JsdialogCallback) -> bool {
    if !vistas::hay_shell() {
        return false;
    }
    cancelar_todos();
    let pedido = SIGUIENTE.with(|s| {
        s.set(s.get().wrapping_add(1));
        s.get()
    });
    PENDIENTE.with(|p| *p.borrow_mut() = Some((pedido, cb)));
    vistas::tapar_todas();
    vistas::evento(
        "salir",
        &json!({ "pedido": pedido, "recarga": recarga }),
        false,
    );
    true
}

/// El shell respondió (canal `salir`). Lo que no sea un pedido vigente se ignora.
pub fn mensaje(texto: &str) {
    let Ok(datos) = serde_json::from_str::<Value>(texto) else {
        return;
    };
    let (Some(pedido), Some(salir)) = (
        datos.get("pedido").and_then(Value::as_u64),
        datos.get("salir").and_then(Value::as_bool),
    ) else {
        return;
    };
    let vigente = PENDIENTE.with(|p| {
        let mut p = p.borrow_mut();
        match p.as_ref() {
            Some((n, _)) if u64::from(*n) == pedido => p.take(),
            _ => None,
        }
    });
    if let Some((_, cb)) = vigente {
        cb.cont(salir as _, None);
        vistas::destapar_todas();
    }
}

/// ¿Hay un aviso esperando la respuesta del shell?
pub fn hay_pendiente() -> bool {
    PENDIENTE.with(|p| p.borrow().is_some())
}

/// Chromium canceló el aviso por su cuenta (la página navegó o se cerró): ya no hay a quién responder. Se olvida el pedido sin llamar al callback
/// y se destapan las vistas; si no, quedarían ocultas para siempre esperando una respuesta que no va a llegar.
pub fn descartar() {
    if let Some((pedido, _)) = PENDIENTE.with(|p| p.borrow_mut().take()) {
        vistas::destapar_todas();
        // El diálogo del shell sigue abierto y taparía la vista: se le pide que se cierre.
        vistas::evento("salir-cerrar", &json!({ "pedido": pedido }), false);
    }
}

/// El shell empieza de nuevo (arranque o F5): olvidó su diálogo abierto, así que la página se queda donde estaba.
pub fn cancelar_todos() {
    if let Some((_, cb)) = PENDIENTE.with(|p| p.borrow_mut().take()) {
        cb.cont(0, None);
        vistas::destapar_todas();
    }
}
