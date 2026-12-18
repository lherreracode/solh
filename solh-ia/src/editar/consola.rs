//! `solh-ia editar CARPETA "PEDIDO" --modelo DIR [--aplicar] [--crudo] [--contexto N] [--respuesta N]` (E2 de `docs/editar.md`).
//! Muestra los cambios que propone el modelo como diff; con `--aplicar` los escribe todos (la aceptación uno por uno es del Editor).
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

use ia_modelo::Muestreo;

use super::agente::{proponer, Ajustes};
use super::borrador;

const USO: &str = "uso: solh-ia editar CARPETA \"PEDIDO\" --modelo DIR [--aplicar] [--crudo] [--contexto N] [--respuesta N]";

pub struct Opciones {
    carpeta: PathBuf,
    pedido: String,
    modelo: PathBuf,
    aplicar: bool,
    crudo: bool,
    contexto: usize,
    respuesta: usize,
}

pub fn argumentos(args: &[OsString]) -> Result<Opciones, String> {
    let mut it = args.iter();
    let carpeta = PathBuf::from(it.next().ok_or(USO)?);
    let pedido = it
        .next()
        .and_then(|p| p.to_str())
        .filter(|p| !p.trim().is_empty() && !p.starts_with("--"))
        .ok_or(USO)?
        .to_owned();
    let (mut modelo, mut aplicar, mut crudo) = (None, false, false);
    let (mut contexto, mut respuesta) = (12288, 1024);
    while let Some(a) = it.next() {
        match a.to_str() {
            Some("--aplicar") => aplicar = true,
            Some("--crudo") => crudo = true,
            Some(o @ ("--modelo" | "--contexto" | "--respuesta")) => {
                let v = it.next().ok_or(USO)?;
                let numero = || {
                    v.to_str()
                        .and_then(|v| v.parse::<usize>().ok())
                        .filter(|n| *n >= 64)
                        .ok_or_else(|| format!("{o}: tiene que ser un número desde 64"))
                };
                match o {
                    "--modelo" => modelo = Some(PathBuf::from(v)),
                    "--contexto" => contexto = numero()?,
                    _ => respuesta = numero()?,
                }
            }
            _ => return Err(USO.into()),
        }
    }
    if respuesta * 2 > contexto {
        return Err("--respuesta tiene que ser como mucho la mitad de --contexto".into());
    }
    Ok(Opciones {
        carpeta,
        pedido,
        modelo: modelo.ok_or(USO)?,
        aplicar,
        crudo,
        contexto,
        respuesta,
    })
}

pub fn ejecutar(o: &Opciones) -> Result<String, String> {
    let mut c = crate::motor::cargar(
        o.modelo
            .to_str()
            .ok_or("la carpeta del modelo no es UTF-8")?,
    )?;
    let ajustes = Ajustes {
        capacidad: o.contexto,
        respuesta: o.respuesta,
        muestreo: Muestreo {
            penalizacion_repeticion: c.por_omision.penalizacion_repeticion,
            ..Muestreo::greedy()
        },
        crudo: o.crudo,
    };
    let t0 = std::time::Instant::now();
    let p = proponer(
        &mut c,
        &o.carpeta,
        &o.pedido,
        &ajustes,
        &AtomicBool::new(false),
        |_| {},
    )?;
    let mut s = String::new();
    for cambio in &p.cambios {
        s.push_str(&cambio.diff());
        s.push('\n');
    }
    if p.cambios.is_empty() {
        s.push_str("El modelo no propuso cambios.\n");
    }
    s.push_str(&format!(
        "\n{}\n\n({} cambios, {} llamadas con {} errores, {} tokens, {:.1} s{})\n",
        p.respuesta,
        p.cambios.len(),
        p.llamadas,
        p.errores,
        p.tokens_generados,
        t0.elapsed().as_secs_f64(),
        if p.incompleto { ", incompleto" } else { "" }
    ));
    if p.sin_arreglar > 0 {
        s.push_str(&format!(
            "Atención: {} archivo(s) siguen con errores de sintaxis.\n",
            p.sin_arreglar
        ));
    }
    if o.aplicar && !p.cambios.is_empty() {
        borrador::aplicar(&o.carpeta, &p.cambios)?;
        s.push_str("Cambios aplicados.\n");
    } else if !p.cambios.is_empty() {
        s.push_str("No se aplicó nada (usar --aplicar).\n");
    }
    Ok(s)
}

