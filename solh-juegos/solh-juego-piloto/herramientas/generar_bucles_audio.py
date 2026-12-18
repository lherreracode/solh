#!/usr/bin/env python3
"""Genera loops sintéticos periódicos para motores y ambientes de LH Piloto."""
import json
import math
import random
import struct
import wave
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1] / "ui" / "piloto" / "audio"
FRECUENCIA_MUESTREO = 22050
DURACION = 4.0
MUESTRAS = round(FRECUENCIA_MUESTREO * DURACION)

# Presets de síntesis: fundamental aproximada, brillo y pulsación por vuelta.
PRESETS = {
    "engine-propeller": (78, 0.28, 7),
    "engine-twin": (92, 0.44, 11),
    "engine-turbine": (145, 0.72, 3),
    "engine-energy": (116, 0.88, 5),
    "engine-acceleration": (102, 0.62, 2),
    "engine-loop": (84, 0.38, 9),
    "env-ocean": (42, 0.14, 2),
    "env-waves": (33, 0.20, 3),
    "env-jungle": (180, 0.66, 13),
    "env-wind": (58, 0.10, 4),
    "env-sandstorm": (210, 0.58, 8),
    "env-rain": (240, 0.78, 17),
    "env-thunder": (52, 0.32, 1),
    "env-industrial": (72, 0.74, 6),
}


def sintetizar(identificador: str, fundamental: float, brillo: float, pulsos: int) -> list[int]:
    """Suma parciales periódicos con fases estables: no hay ruido ni cortes al cerrar el loop."""
    rng = random.Random(sum((i + 1) * ord(c) for i, c in enumerate(identificador)))
    cantidad = 20 if identificador.startswith("env-") else 14
    parciales = []
    for parcial in range(1, cantidad + 1):
        peso = 1 / parcial ** (1.15 - brillo * 0.8)
        peso *= math.exp(-((parcial - fundamental / 3) / (fundamental * (1.5 + brillo * 1.5))) ** 2)
        parciales.append((parcial, rng.uniform(-math.pi, math.pi), peso))

    muestras = []
    pico = 0.0
    for i in range(MUESTRAS):
        vuelta = 2 * math.pi * i / MUESTRAS
        campo = sum(peso * math.sin(parcial * vuelta + fase) for parcial, fase, peso in parciales)
        base = math.sin(fundamental * vuelta + 0.2 * math.sin(pulsos * vuelta))
        modulacion = 0.62 + 0.38 * math.sin(pulsos * vuelta + 0.4) ** 2
        if identificador.startswith("engine-"):
            valor = 0.38 * campo + 0.72 * base * modulacion
            valor += 0.16 * math.sin(fundamental * 2 * vuelta) * modulacion
        else:
            valor = 0.46 * campo + 0.30 * base * modulacion
            valor += 0.12 * math.sin(fundamental * 2 * vuelta + math.sin(2 * vuelta))
        muestras.append(valor)
        pico = max(pico, abs(valor))
    return [round(valor * 0.68 / max(pico, 1e-9) * 32767) for valor in muestras]


def escribir_wav(ruta: Path, muestras: list[int]) -> None:
    pcm = struct.pack(f"<{len(muestras)}h", *muestras)
    ruta.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(ruta), "wb") as salida:
        salida.setnchannels(1)
        salida.setsampwidth(2)
        salida.setframerate(FRECUENCIA_MUESTREO)
        salida.writeframes(pcm)


def main() -> None:
    definiciones = json.loads((RAIZ / "definitions" / "sounds.json").read_text(encoding="utf-8"))
    por_id = {e["id"]: e for e in definiciones["efectos"]}
    for identificador, (fundamental, brillo, pulsos) in PRESETS.items():
        efecto = por_id[identificador]
        if not efecto.get("bucle") or efecto.get("reutiliza"):
            raise ValueError(f"{identificador} no es un bucle canónico")
        escribir_wav(RAIZ / efecto["archivo"], sintetizar(identificador, fundamental, brillo, pulsos))
        print(f"{identificador}: {efecto['archivo']}")


if __name__ == "__main__":
    main()
