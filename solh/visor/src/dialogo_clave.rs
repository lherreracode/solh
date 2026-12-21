//! Usuario y contraseña que pide un sitio o un proxy (autenticación HTTP): CEF no trae diálogo, así que lo dibuja el shell.
//!
//! Flujo: CEF llama a `get_auth_credentials` (ver `Pedidos` en `vistas/manejadores.rs`) → [`pedir`] guarda el callback con un número de pedido, tapa las vistas web
//! y manda el evento `solh:clave` → el shell responde por el canal `clave` con `{pedido, usuario, clave}` (o sin ellos para cancelar) → [`mensaje`] llama al
//! callback. La clave no se registra ni se guarda: Chromium la recuerda en memoria mientras dura la sesión.

use crate::motor::cs;
use crate::vistas;
use cef::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

thread_local! {
    static PENDIENTES: RefCell<HashMap<u32, AuthCallback>> = RefCell::new(HashMap::new());
    static SIGUIENTE: Cell<u32> = const { Cell::new(0) };
}

/// Lo que se le muestra al usuario para que decida.
pub struct Desafio {
    /// `host:puerto` de quien pide la clave.
    pub sitio: String,
    /// Nombre que el servidor le da a la zona protegida (texto suyo, sin verificar).
    pub zona: String,
    pub proxy: bool,
    /// Sin TLS: la clave viaja sin cifrar.
    pub insegura: bool,
}

/// Pregunta al usuario (en el hilo de interfaz). Sin escritorio no hay a quién preguntar: se cancela.
pub fn pedir(d: Desafio, cb: AuthCallback) {
    if !vistas::hay_shell() {
        cb.cancel();
        return;
    }
    let pedido = SIGUIENTE.with(|s| {
        s.set(s.get().wrapping_add(1));
        s.get()
    });
    PENDIENTES.with(|p| p.borrow_mut().insert(pedido, cb));
    vistas::tapar_todas();
    vistas::evento(
        "clave",
        &json!({ "pedido": pedido, "sitio": d.sitio, "zona": d.zona, "proxy": d.proxy, "insegura": d.insegura }),
        false,
    );
}

/// El shell respondió (canal `clave`). Lo que no sea un pedido vigente se ignora.
pub fn mensaje(texto: &str) {
    let Some((pedido, credenciales)) = respuesta(texto) else {
        return;
    };
    let Some(cb) = PENDIENTES.with(|p| p.borrow_mut().remove(&pedido)) else {
        return;
    };
    match credenciales {
        Some((usuario, clave)) => cb.cont(Some(&cs(&usuario)), Some(&cs(&clave))),
        None => cb.cancel(),
    }
    if !hay_pendiente() {
        vistas::destapar_todas();
    }
}

/// `(pedido, credenciales)`; `None` en las credenciales es «Cancelar».
fn respuesta(texto: &str) -> Option<(u32, Option<(String, String)>)> {
    let v: Value = serde_json::from_str(texto).ok()?;
    let pedido = u32::try_from(v.get("pedido")?.as_u64()?).ok()?;
    let campo = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    Some((pedido, campo("usuario").zip(campo("clave"))))
}

/// ¿Hay un pedido esperando la respuesta del shell?
pub fn hay_pendiente() -> bool {
    PENDIENTES.with(|p| !p.borrow().is_empty())
}

/// El shell empieza de nuevo (arranque o F5): olvidó sus diálogos abiertos.
pub fn cancelar_todos() {
    let pendientes: Vec<AuthCallback> =
        PENDIENTES.with(|p| p.borrow_mut().drain().map(|(_, c)| c).collect());
    if pendientes.is_empty() {
        return;
    }
    for cb in pendientes {
        cb.cancel();
    }
    vistas::destapar_todas();
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_respuesta_del_shell_distingue_entrar_de_cancelar() {
        let entrar = r#"{"pedido":3,"usuario":"ana","clave":""}"#;
        assert_eq!(
            respuesta(entrar),
            Some((3, Some(("ana".into(), String::new()))))
        );
        assert_eq!(respuesta(r#"{"pedido":3}"#), Some((3, None)));
        assert_eq!(respuesta(r#"{"usuario":"ana","clave":"x"}"#), None);
        assert_eq!(respuesta("no es json"), None);
    }
}
