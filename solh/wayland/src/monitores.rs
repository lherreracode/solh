//! Monitores físicos: dónde están, cuál es el principal y cómo se acomodan, con los tipos de `solh_comun::pantalla`. Wayland no tiene un monitor lógico que abarque todo (el escritorio lo cubre el visor, que se redimensiona al
//! rectángulo total: ver `design.md`, decisión 7) ni «pantalla principal»: esa elección se guarda en `$XDG_RUNTIME_DIR/solh-pantalla-principal` para que valga entre conexiones.
pub use solh_comun::pantalla::{
    disposicion, principal_por_omision, rotada, Colocacion, Entrada, Monitor,
};

use crate::pantallas::{self, aplicar, Plan};
use crate::{Conn, R};
use solh_comun::pantalla::aplicar_posiciones;
use std::path::PathBuf;

fn archivo_principal() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("solh-pantalla-principal"))
}

fn principal_guardada() -> Option<String> {
    let t = std::fs::read_to_string(archivo_principal()?).ok()?;
    Some(t.trim().to_string()).filter(|t| !t.is_empty())
}

/// Monitores físicos encendidos con su geometría actual y cuál es el principal, ordenados por posición.
pub fn monitores(c: &Conn) -> R<Vec<Monitor>> {
    let salidas = pantallas::salidas(c)?;
    let posiciones: Vec<(String, i32, i32)> = {
        let est = c.estado();
        est.salidas_posiciones()
    };
    let mut v = Vec::new();
    for s in &salidas {
        let (Some(m), true) = (&s.actual, s.crtc != 0) else {
            continue;
        };
        let (x, y) = posiciones
            .iter()
            .find(|(n, _, _)| *n == s.nombre)
            .map_or((0, 0), |(_, x, y)| (*x, *y));
        let (ancho, alto) = rotada(s.rotacion, m.ancho, m.alto);
        v.push(Monitor {
            nombre: s.nombre.clone(),
            x,
            y,
            ancho,
            alto,
            primario: false,
        });
    }
    let entradas: Vec<Entrada> = v
        .iter()
        .map(|m| Entrada {
            nombre: m.nombre.clone(),
            x_actual: Some(m.x),
            ancho: m.ancho,
            alto: m.alto,
        })
        .collect();
    let principal = principal_por_omision(&entradas, None, principal_guardada().as_deref());
    for m in &mut v {
        m.primario = principal.as_deref() == Some(m.nombre.as_str());
    }
    v.sort_by_key(|m| (m.x, m.y));
    Ok(v)
}

/// Marca una salida como la principal (la que el shell usa para los menús).
pub fn fijar_principal(c: &Conn, nombre: &str) -> R<()> {
    if !pantallas::salidas(c)?.iter().any(|s| s.nombre == nombre) {
        return Err("Esa pantalla no está conectada.".into());
    }
    let archivo = archivo_principal().ok_or("Falta XDG_RUNTIME_DIR.")?;
    std::fs::write(archivo, format!("{nombre}\n")).map_err(|x| x.to_string())
}

/// En Wayland no hay monitor lógico que quitar.
pub fn quitar_monitor_logico(_c: &Conn) -> R<()> {
    Ok(())
}

/// Acomoda todos los monitores conectados en una fila (la principal primero) y fija la principal. Con un solo monitor encendido no hay nada que acomodar.
/// Devuelve `true` si cambió algo. `principal` es la que se prefiere (la elegida en Ajustes), si hay.
pub fn organizar(c: &Conn, principal: Option<&str>) -> R<bool> {
    organizar_en(c, principal, None)
}

/// Aplica coordenadas explícitas conservando los modos y la pantalla principal.
pub fn organizar_en(c: &Conn, principal: Option<&str>, posiciones: Option<&str>) -> R<bool> {
    let salidas = pantallas::salidas(c)?;
    if posiciones.is_some() && salidas.len() < 2 {
        return Err("Se necesitan dos pantallas conectadas.".into());
    }
    // Un solo monitor y encendido: nada que acomodar. Si está conectado pero apagado, se sigue para encenderlo con su modo preferido.
    if salidas.len() < 2 && salidas.iter().all(|s| s.crtc != 0) {
        return Ok(false);
    }
    let posicion_actual = |nombre: &str| {
        c.estado()
            .salidas_posiciones()
            .into_iter()
            .find(|(n, _, _)| n == nombre)
            .map(|(_, x, _)| x)
    };
    // Qué va a usar cada salida: su modo actual o, si estaba apagada, el preferido (o el primero que declare).
    let mut entradas = Vec::new();
    let mut modos = Vec::new();
    for s in &salidas {
        let modo = s
            .actual
            .clone()
            .or_else(|| s.preferido.clone())
            .or_else(|| s.modos.first().cloned())
            .ok_or_else(|| format!("La pantalla {} no tiene modos.", s.nombre))?;
        let x_actual = if s.crtc != 0 {
            posicion_actual(&s.nombre)
        } else {
            None
        };
        let (ancho, alto) = rotada(s.rotacion, modo.ancho, modo.alto);
        entradas.push(Entrada {
            nombre: s.nombre.clone(),
            x_actual,
            ancho,
            alto,
        });
        modos.push(modo.id);
    }
    let actual_principal = principal_guardada();
    let principal = principal_por_omision(&entradas, principal, actual_principal.as_deref());
    let (mut colocaciones, _) = disposicion(&entradas, principal.as_deref());
    if let Some(p) = posiciones {
        aplicar_posiciones(&mut colocaciones, p)?;
    }

    // ¿Ya está todo como se quiere? Entonces no se toca nada.
    let actuales = monitores(c)?;
    let igual = colocaciones.len() == actuales.len()
        && colocaciones.iter().all(|k| {
            actuales.iter().any(|m| {
                m.nombre == k.nombre
                    && m.x == k.x
                    && m.y == k.y
                    && m.ancho == k.ancho
                    && m.alto == k.alto
            })
        });
    let principal_igual = principal
        .as_deref()
        .is_none_or(|p| actuales.iter().any(|m| m.nombre == p && m.primario));
    if igual && principal_igual {
        return Ok(false);
    }

    let planes: Vec<Plan> = salidas
        .iter()
        .zip(&modos)
        .map(|(s, modo)| {
            let k = colocaciones
                .iter()
                .find(|k| k.nombre == s.nombre)
                .expect("cada salida tiene su colocación");
            Plan {
                nombre: s.nombre.clone(),
                encendida: true,
                modo: Some(*modo),
                x: k.x,
                y: k.y,
                rotacion: None,
            }
        })
        .collect();
    aplicar(c, &planes)?;
    if let Some(p) = &principal {
        fijar_principal(c, p)?;
    }
    Ok(true)
}

/// Tamaño del rectángulo que abarca todos los monitores encendidos: lo que debe medir la ventana del escritorio.
pub fn escritorio(monitores: &[Monitor]) -> (u32, u32) {
    let ancho = monitores
        .iter()
        .map(|m| m.x.max(0) as u32 + m.ancho)
        .max()
        .unwrap_or(0);
    let alto = monitores
        .iter()
        .map(|m| m.y.max(0) as u32 + m.alto)
        .max()
        .unwrap_or(0);
    (ancho, alto)
}

