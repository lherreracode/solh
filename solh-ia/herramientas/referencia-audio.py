#!/usr/bin/python3 -I
"""Genera los fixtures de `crates/ia-audio` (V0-T1) con Python puro, sin numpy ni librosa.

  referencia-audio.py mel PREPROCESSOR_CONFIG.json SALIDA.f32
      Pasa los `mel_filters` de un `preprocessor_config.json` de Whisper (por ejemplo, el de openai/whisper-tiny: 80 × 201) a
      `f32` little-endian, una banda detrás de la otra. Es la referencia oficial del banco mel.

  referencia-audio.py logmel FILTROS.f32 SALIDA.f32
      El espectrograma log-mel de Whisper de una señal de prueba (1 s a 16 kHz, dos senos), con una DFT directa escrita acá. Es un
      oráculo independiente del código en Rust: sigue los pasos de `WhisperFeatureExtractor` (relleno por reflejo, Hann periódica de
      400, salto 160, potencia, filtros mel, log10 con piso en 1e-10, piso en máximo − 8, (x + 4) / 4, sin el último cuadro).
      Con 100 cuadros tarda unos segundos.

La señal de `logmel` tiene que ser la misma que `senal()` en `crates/ia-audio/src/mel.rs`.
"""
import argparse
import json
import math
import struct
import sys

FRECUENCIA = 16000
N_FFT = 400
HOP = 160
BINS = N_FFT // 2 + 1
LONGITUD = 16000


def a_f32(v):
    """Redondea a f32, como hace el programa en Rust al guardar la señal."""
    return struct.unpack("<f", struct.pack("<f", v))[0]


def senal():
    return [
        a_f32(
            0.5 * math.sin(2 * math.pi * 440 * n / 16000)
            + 0.25 * math.sin(2 * math.pi * 1234.5 * n / 16000 + 0.3)
        )
        for n in range(LONGITUD)
    ]


def escribir_f32(ruta, valores):
    with open(ruta, "wb") as f:
        f.write(struct.pack("<%df" % len(valores), *valores))


def leer_f32(ruta):
    with open(ruta, "rb") as f:
        datos = f.read()
    if len(datos) % 4:
        sys.exit("%s no tiene un largo múltiplo de 4" % ruta)
    return list(struct.unpack("<%df" % (len(datos) // 4), datos))


def mel(config, salida):
    with open(config, encoding="utf-8") as f:
        filtros = json.load(f).get("mel_filters")
    if not filtros:
        sys.exit("%s no trae mel_filters (el de large-v3 no los guarda: se calculan al cargar)" % config)
    if len(filtros[0]) == BINS:
        filas = filtros
    elif len(filtros) == BINS:
        filas = [list(c) for c in zip(*filtros)]
    else:
        sys.exit("forma inesperada de mel_filters: %d × %d" % (len(filtros), len(filtros[0])))
    planos = [a_f32(v) for fila in filas for v in fila]
    escribir_f32(salida, planos)
    print("%s: %d bandas × %d bins" % (salida, len(filas), BINS))


def log_mel(ruta_filtros, salida):
    plano = leer_f32(ruta_filtros)
    if len(plano) % BINS:
        sys.exit("los filtros no son un múltiplo de %d valores" % BINS)
    n_mels = len(plano) // BINS
    filtros = [plano[m * BINS : (m + 1) * BINS] for m in range(n_mels)]

    x = senal()
    ventana = [0.5 - 0.5 * math.cos(2 * math.pi * i / N_FFT) for i in range(N_FFT)]
    relleno = N_FFT // 2
    izq = x[1 : relleno + 1][::-1]
    der = x[-relleno - 1 : -1][::-1]
    s = izq + x + der
    cuadros = 1 + (len(s) - N_FFT) // HOP
    coseno = [math.cos(2 * math.pi * k / N_FFT) for k in range(N_FFT)]
    seno = [math.sin(2 * math.pi * k / N_FFT) for k in range(N_FFT)]

    potencias = []
    for c in range(cuadros):
        tramo = [s[c * HOP + j] * ventana[j] for j in range(N_FFT)]
        fila = []
        for k in range(BINS):
            re = sum(tramo[j] * coseno[(j * k) % N_FFT] for j in range(N_FFT))
            im = -sum(tramo[j] * seno[(j * k) % N_FFT] for j in range(N_FFT))
            fila.append(re * re + im * im)
        potencias.append(fila)
    potencias = potencias[:-1]

    log = []
    for m in range(n_mels):
        fila_log = []
        for p in potencias:
            v = sum(f * q for f, q in zip(filtros[m], p))
            fila_log.append(math.log10(max(v, 1e-10)))
        log.append(fila_log)
    maximo = max(max(f) for f in log)
    planos = [a_f32((max(v, maximo - 8.0) + 4.0) / 4.0) for f in log for v in f]
    escribir_f32(salida, planos)
    print("%s: %d bandas × %d cuadros" % (salida, n_mels, len(potencias)))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="orden", required=True)
    m = sub.add_parser("mel")
    m.add_argument("config")
    m.add_argument("salida")
    l = sub.add_parser("logmel")
    l.add_argument("filtros")
    l.add_argument("salida")
    a = p.parse_args()
    if a.orden == "mel":
        mel(a.config, a.salida)
    else:
        log_mel(a.filtros, a.salida)


if __name__ == "__main__":
    main()
