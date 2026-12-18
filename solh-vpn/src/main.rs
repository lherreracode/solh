//! solh-vpn: la VPN de SOLH como programa aparte, para poder instalarla (o no) desde la Tienda. Envuelve OpenConnect (Cisco AnyConnect / Secure Client,
//! Pulse, GlobalProtect, F5, Fortinet, Array): no reimplementa ningún protocolo.
//!
//! Tres usos del mismo binario:
//! - `solh-vpn servir [SOCKET]`: el servicio que `solhd` arranca (como el usuario) y al que el shell llega por `/api/vpn/*`.
//! - `solh-vpn ayudante conectar|desconectar …`: el único paso con privilegios, por `sudo` (ver `ayudante.rs` y `sudoers/solh-vpn`).
//! - `solh-vpn https://…`: así lo llama OpenConnect como «navegador externo» del inicio de sesión SAML; solo anota la dirección para que la abra el shell.
mod ayudante;
mod conexion;
mod perfiles;
mod sso;
mod validar;

use serde_json::json;
use solh_complemento::error::Error;
use solh_complemento::http::{Peticion, Respuesta};
use solh_complemento::respuesta_valor;
use solh_complemento::servicio::Contexto;
use std::sync::Arc;
use std::time::Duration;

fn rutas(p: &Peticion, ctx: &Contexto) -> Option<Respuesta> {
    let id = p.param("id").unwrap_or("");
    let r = match (p.metodo.as_str(), p.ruta.as_str()) {
        ("GET", "/api/vpn") => Ok(json!({
            "simulado": ctx.es_simulado(),
            "openconnect": ctx.es_simulado() || ayudante::openconnect().is_some(),
            "protocolos": validar::PROTOCOLOS,
            "perfiles": perfiles::leer().iter().map(perfiles::Perfil::a_json).collect::<Vec<_>>(),
            "estado": conexion::estado(),
        })),
        ("GET", "/api/vpn/estado") => Ok(conexion::estado()),
        ("POST", "/api/vpn/perfil") => perfiles::guardar(&p.cuerpo),
        ("POST", "/api/vpn/perfil/borrar") => perfiles::borrar(id),
        ("POST", "/api/vpn/conectar") => {
            let clave = serde_json::from_slice::<serde_json::Value>(&p.cuerpo)
                .ok()
                .and_then(|v| v["clave"].as_str().map(str::to_string))
                .unwrap_or_default();
            match perfiles::buscar(id) {
                Some(perfil) => conexion::conectar(&perfil, &clave, ctx.es_simulado()),
                None => Err(Error::de(404, "No existe esa conexión.")),
            }
        }
        ("POST", "/api/vpn/responder") => {
            let texto = serde_json::from_slice::<serde_json::Value>(&p.cuerpo)
                .ok()
                .and_then(|v| v["texto"].as_str().map(str::to_string))
                .unwrap_or_default();
            conexion::responder(&texto, ctx.es_simulado())
        }
        ("POST", "/api/vpn/desconectar") => conexion::desconectar(ctx.es_simulado()),
        ("POST", "/api/vpn/url-abierta") => {
            conexion::url_abierta();
            Ok(json!({"ok": true}))
        }
        _ => return None,
    };
    Some(respuesta_valor(r))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("ayudante") => ayudante::ejecutar(&args[1..]),
        // OpenConnect como «navegador externo»: la dirección sale por stderr y la recoge el servicio.
        Some(url) if url.starts_with("https://") => {
            eprintln!("SOLH-VPN-URL {url}");
        }
        _ => solh_complemento::servicio::principal(
            "vpn",
            env!("CARGO_PKG_VERSION"),
            Duration::from_secs(180),
            Arc::new(rutas),
            Arc::new(conexion::ocupado),
        ),
    }
}
