//! Leer y escribir archivos WAV.
//!
//! Se leen PCM de 16 bits y float de 32 bits (también con la cabecera «extensible»), de 1 a 8 canales; los canales se promedian a
//! mono. Lo demás (PCM de 8 o 24 bits, A-law, ADPCM, RF64…) se rechaza con un mensaje que dice qué convertir. El archivo viene de
//! afuera: cada tamaño declarado se compara con lo que hay, y nada que diga la cabecera decide cuánta memoria se pide.

use crate::{Error, Resultado};

/// Lo más que se lee de datos de audio de un archivo (1 GiB).
pub const MAX_BYTES_DATOS: usize = 1 << 30;
/// Cuántos canales se aceptan.
pub const MAX_CANALES: u16 = 8;
/// La frecuencia de muestreo más alta que se acepta.
pub const FRECUENCIA_MAXIMA: u32 = 384_000;

const FORMATO_PCM: u16 = 1;
const FORMATO_FLOAT: u16 = 3;
const FORMATO_EXTENSIBLE: u16 = 0xFFFE;

/// Audio mono en `f32` (entre −1 y 1) con su frecuencia de muestreo.
#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub muestras: Vec<f32>,
    pub frecuencia: u32,
}

impl Audio {
    pub fn duracion_segundos(&self) -> f64 {
        self.muestras.len() as f64 / f64::from(self.frecuencia)
    }
}

#[derive(Debug, Clone, Copy)]
struct Formato {
    etiqueta: u16,
    canales: u16,
    frecuencia: u32,
    bits: u16,
}

fn invalido(mensaje: &str) -> Error {
    Error::WavInvalido(mensaje.to_string())
}

fn u16_le(b: &[u8], desde: usize) -> Option<u16> {
    let s = b.get(desde..desde.checked_add(2)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn u32_le(b: &[u8], desde: usize) -> Option<u32> {
    let s = b.get(desde..desde.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn leer_formato(f: &[u8]) -> Resultado<Formato> {
    let truncado = || invalido("el bloque fmt está truncado");
    let mut etiqueta = u16_le(f, 0).ok_or_else(truncado)?;
    let canales = u16_le(f, 2).ok_or_else(truncado)?;
    let frecuencia = u32_le(f, 4).ok_or_else(truncado)?;
    let alineacion = u16_le(f, 12).ok_or_else(truncado)?;
    let bits = u16_le(f, 14).ok_or_else(truncado)?;
    if etiqueta == FORMATO_EXTENSIBLE {
        // El código real está en los primeros 2 bytes del GUID del subformato.
        if f.len() < 40 {
            return Err(invalido("el bloque fmt extensible está incompleto"));
        }
        etiqueta = u16_le(f, 24).ok_or_else(truncado)?;
    }
    match (etiqueta, bits) {
        (FORMATO_PCM, 16) | (FORMATO_FLOAT, 32) => {}
        (FORMATO_PCM, b) => {
            return Err(Error::FormatoNoSoportado(format!(
                "PCM de {b} bits: se leen 16 bits o float de 32; convertilo antes (por ejemplo con ffmpeg -c:a pcm_s16le)"
            )))
        }
        (FORMATO_FLOAT, b) => {
            return Err(Error::FormatoNoSoportado(format!(
                "float de {b} bits: se lee el de 32"
            )))
        }
        (otro, _) => {
            return Err(Error::FormatoNoSoportado(format!(
                "código de formato {otro}: se leen PCM y float; convertilo antes (por ejemplo con ffmpeg -c:a pcm_s16le)"
            )))
        }
    }
    if canales == 0 || canales > MAX_CANALES {
        return Err(invalido(&format!(
            "tiene {canales} canales (se aceptan de 1 a {MAX_CANALES})"
        )));
    }
    if frecuencia == 0 || frecuencia > FRECUENCIA_MAXIMA {
        return Err(invalido(&format!(
            "la frecuencia de muestreo {frecuencia} Hz está fuera de rango"
        )));
    }
    if usize::from(alineacion) != usize::from(bits / 8) * usize::from(canales) {
        return Err(invalido(
            "la alineación de bloque no coincide con los bits y los canales",
        ));
    }
    Ok(Formato {
        etiqueta,
        canales,
        frecuencia,
        bits,
    })
}

/// Lee un WAV completo desde memoria y lo deja en mono. Si el bloque `data` declara más bytes de los que hay (grabaciones cortadas o en
/// vivo, con largo `0xFFFFFFFF`), se toma hasta el final del archivo.
pub fn leer_wav(bytes: &[u8]) -> Resultado<Audio> {
    if bytes.len() < 12 {
        return Err(invalido("es más corto que la cabecera RIFF"));
    }
    match &bytes[0..4] {
        b"RIFF" => {}
        b"RF64" => {
            return Err(Error::FormatoNoSoportado(
                "RF64 (archivos de más de 4 GiB)".into(),
            ))
        }
        _ => return Err(invalido("no empieza con RIFF")),
    }
    if &bytes[8..12] != b"WAVE" {
        return Err(invalido("no es de tipo WAVE"));
    }
    let mut pos = 12usize;
    let mut formato: Option<Formato> = None;
    let mut datos: Option<&[u8]> = None;
    while datos.is_none() && pos.saturating_add(8) <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let tam = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let ini = pos + 8;
        let disponible = bytes.len() - ini;
        match id {
            b"fmt " => {
                if tam > disponible {
                    return Err(invalido("el bloque fmt se sale del archivo"));
                }
                if tam < 16 {
                    return Err(invalido("el bloque fmt es demasiado chico"));
                }
                formato = Some(leer_formato(&bytes[ini..ini + tam])?);
            }
            b"data" => {
                if formato.is_none() {
                    return Err(invalido("el bloque data viene antes que fmt"));
                }
                datos = Some(&bytes[ini..ini + tam.min(disponible)]);
            }
            _ => {}
        }
        // Los bloques se alinean a 2 bytes.
        pos = match ini.checked_add(tam).and_then(|f| f.checked_add(tam & 1)) {
            Some(p) => p,
            None => break,
        };
    }
    let formato = formato.ok_or_else(|| invalido("falta el bloque fmt"))?;
    let datos = datos.ok_or_else(|| invalido("falta el bloque data"))?;
    if datos.len() > MAX_BYTES_DATOS {
        return Err(invalido(&format!(
            "tiene más de {} MiB de audio",
            MAX_BYTES_DATOS >> 20
        )));
    }
    let por_muestra = usize::from(formato.bits / 8);
    let canales = usize::from(formato.canales);
    let por_cuadro = por_muestra * canales;
    if datos.len() < por_cuadro {
        return Err(invalido("no tiene muestras"));
    }
    let mut muestras = Vec::with_capacity(datos.len() / por_cuadro);
    for cuadro in datos.chunks_exact(por_cuadro) {
        let mut suma = 0.0f32;
        for m in cuadro.chunks_exact(por_muestra) {
            suma += if formato.etiqueta == FORMATO_PCM {
                f32::from(i16::from_le_bytes([m[0], m[1]])) / 32768.0
            } else {
                let v = f32::from_le_bytes([m[0], m[1], m[2], m[3]]);
                if !v.is_finite() {
                    return Err(invalido(
                        "tiene valores que no son números (NaN o infinito)",
                    ));
                }
                v
            };
        }
        muestras.push(suma / canales as f32);
    }
    Ok(Audio {
        muestras,
        frecuencia: formato.frecuencia,
    })
}

fn validar_salida(n: usize, frecuencia: u32) -> Resultado<()> {
    if n == 0 {
        return Err(Error::Parametro("no hay muestras para escribir".into()));
    }
    if frecuencia == 0 || frecuencia > FRECUENCIA_MAXIMA {
        return Err(Error::Parametro(format!(
            "la frecuencia {frecuencia} Hz está fuera de rango (de 1 a {FRECUENCIA_MAXIMA})"
        )));
    }
    Ok(())
}

/// La cabecera de un WAV mono; el float lleva además el bloque `fact`, que ese formato pide.
fn cabecera(etiqueta: u16, bits: u16, frecuencia: u32, datos: usize) -> Resultado<Vec<u8>> {
    let extra = if etiqueta == FORMATO_FLOAT { 12 } else { 0 };
    let demasiado = || Error::Parametro("el audio no entra en un WAV (más de 4 GiB)".into());
    let riff = u32::try_from(36 + extra + datos).map_err(|_| demasiado())?;
    let datos32 = u32::try_from(datos).map_err(|_| demasiado())?;
    let por_muestra = bits / 8;
    let mut v = Vec::with_capacity(44 + extra + datos);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&riff.to_le_bytes());
    v.extend_from_slice(b"WAVE");
    v.extend_from_slice(b"fmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&etiqueta.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&frecuencia.to_le_bytes());
    v.extend_from_slice(&(frecuencia * u32::from(por_muestra)).to_le_bytes());
    v.extend_from_slice(&por_muestra.to_le_bytes());
    v.extend_from_slice(&bits.to_le_bytes());
    if etiqueta == FORMATO_FLOAT {
        v.extend_from_slice(b"fact");
        v.extend_from_slice(&4u32.to_le_bytes());
        v.extend_from_slice(&(datos32 / 4).to_le_bytes());
    }
    v.extend_from_slice(b"data");
    v.extend_from_slice(&datos32.to_le_bytes());
    Ok(v)
}

/// Escribe un WAV mono de PCM de 16 bits. Los valores fuera de [−1, 1] se recortan y los que no son números pasan a 0.
pub fn escribir_wav_pcm16(muestras: &[f32], frecuencia: u32) -> Resultado<Vec<u8>> {
    validar_salida(muestras.len(), frecuencia)?;
    let mut v = cabecera(FORMATO_PCM, 16, frecuencia, muestras.len() * 2)?;
    for &m in muestras {
        let entero = (m.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        v.extend_from_slice(&entero.to_le_bytes());
    }
    Ok(v)
}

/// Escribe un WAV mono de float de 32 bits, sin pérdida.
pub fn escribir_wav_f32(muestras: &[f32], frecuencia: u32) -> Resultado<Vec<u8>> {
    validar_salida(muestras.len(), frecuencia)?;
    let mut v = cabecera(FORMATO_FLOAT, 32, frecuencia, muestras.len() * 4)?;
    for &m in muestras {
        v.extend_from_slice(&m.to_le_bytes());
    }
    Ok(v)
}

