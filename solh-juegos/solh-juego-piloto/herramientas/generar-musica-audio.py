#!/usr/bin/env python3
"""Produce composiciones y efectos originales para el audio del piloto."""
import hashlib
import json
import math
import random
import struct
import wave
from array import array
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1] / "ui" / "piloto" / "audio"
FRECUENCIA = 22050
TAM_TABLA = 2048
ESCALA = (0, 2, 3, 5, 7, 10)
TABLAS = {}
FRECUENCIAS = {}


def tabla(nota: int, timbre: int = 0) -> tuple[float, ...]:
    clave = (nota, timbre)
    if clave not in TABLAS:
        frecuencia = 440 * 2 ** ((nota - 69) / 12)
        parciales = ((1, 1.0), (2, 0.22), (3, 0.09)) if timbre == 0 else ((1, 1.0), (2, 0.08))
        TABLAS[clave] = tuple(sum(peso * math.sin(2 * math.pi * parcial * i / TAM_TABLA) for parcial, peso in parciales)
                              for i in range(TAM_TABLA))
    return TABLAS[clave]


def tono(nota: int, indice: int, timbre: int = 0) -> float:
    return tono_fase(nota, (indice * frecuencia_nota(nota) / FRECUENCIA) % 1, timbre)


def frecuencia_nota(nota: int) -> float:
    if nota not in FRECUENCIAS:
        FRECUENCIAS[nota] = 440 * 2 ** ((nota - 69) / 12)
    return FRECUENCIAS[nota]


def tono_fase(nota: int, fase: float, timbre: int = 0) -> float:
    """Lee la tabla en una fase explícita para mantener continuidad al cambiar de nota."""
    return tabla(nota, timbre)[int(fase * TAM_TABLA) % TAM_TABLA]


def escribir(ruta: Path, muestras: array) -> None:
    ruta.parent.mkdir(parents=True, exist_ok=True)
    with wave.open(str(ruta), "wb") as salida:
        salida.setnchannels(1)
        salida.setsampwidth(2)
        salida.setframerate(FRECUENCIA)
        salida.writeframes(muestras.tobytes())


def sintetizar_pista(pista: dict) -> float:
    semilla = int(hashlib.sha256(pista["id"].encode()).hexdigest()[:8], 16)
    rng = random.Random(semilla)
    bpm = 94 + semilla % 27
    beats = 64  # 16 compases: ciclo completo, con progresión y resolución.
    duracion = beats * 60 / bpm
    cantidad = round(duracion * FRECUENCIA)
    base = 42 + semilla % 7
    progresion = (0, 5, 3, 4, 0, 3, 5, 4, 0, 5, 3, 4, 2, 3, 4, 0)
    motivo = [rng.choice(ESCALA) for _ in range(8)]
    motivo[-1] = 0
    ataque = 0.32
    muestras = array("h")
    fases = [0.0] * 6
    for i in range(cantidad):
        beat = i * bpm / (60 * FRECUENCIA)
        compas = int(beat) % 16
        pulso = beat % 1
        acorde = base + progresion[compas] + (12 if pista["categoria"] == "bosses" else 0)
        melodia_nota = base + 24 + motivo[(int(beat * 2) // 2) % 8] + (12 if compas in (4, 5, 6, 7, 12, 13, 14, 15) else 0)
        acorde_env = 0.62 + 0.12 * math.sin(2 * math.pi * beat / 4)
        figura = 0.5 + 0.5 * math.sin(math.pi * min(pulso * 2, 1))
        notas = (acorde - 12, acorde, acorde + 3, acorde + 7, melodia_nota,
                 acorde + (7 if int(beat * 2) % 2 else 0) + 12)
        bass = tono_fase(notas[0], fases[0], 1) * 0.34
        pad = (tono_fase(notas[1], fases[1]) + tono_fase(notas[2], fases[2]) + tono_fase(notas[3], fases[3])) * 0.105 * acorde_env
        melody = tono_fase(notas[4], fases[4]) * 0.16 * figura
        arpegio = tono_fase(notas[5], fases[5], 1) * 0.10 * figura
        perc = 0.0
        if pulso < 0.075:
            perc = (0.18 if int(beat) % 4 == 0 else 0.09) * (1 - pulso / 0.075) * math.sin(2 * math.pi * (75 - 38 * pulso) * i / FRECUENCIA)
        valor = (bass + pad + melody + arpegio + perc) * ataque
        muestras.append(max(-32767, min(32767, round(valor * 32767))))
        for voz, nota in enumerate(notas):
            fases[voz] = (fases[voz] + frecuencia_nota(nota) / FRECUENCIA) % 1
    # Los WAV de evento y los loops comparten un remate musical suave.
    fundido = min(round(0.08 * FRECUENCIA), cantidad // 8)
    for j in range(fundido):
        ganancia = 0.5 - 0.5 * math.cos(math.pi * j / fundido)
        muestras[j] = round(muestras[j] * ganancia)
        muestras[-fundido + j] = round(muestras[-fundido + j] * (1 - ganancia))
    escribir(RAIZ / pista["archivo"], muestras)
    return duracion


def sintetizar_efecto(efecto: dict) -> None:
    ident = efecto["id"]
    semilla = int(hashlib.sha256(ident.encode()).hexdigest()[:8], 16)
    rng = random.Random(semilla)
    duracion = float(efecto["duracion"])
    cantidad = round(duracion * FRECUENCIA)
    categoria = efecto["categoria"]
    raiz = {"weapons": 110, "explosions": 58, "impacts": 155, "powerups": 570,
            "abilities": 330, "bosses": 82, "interface": 740, "events": 265}.get(categoria, 220)
    nota = max(24, min(100, round(69 + 12 * math.log2(raiz / 440))))
    ruido = [rng.uniform(-1, 1) for _ in range(256)]
    largo_ataque = max(1, round(FRECUENCIA * (0.003 if categoria in ("weapons", "impacts") else 0.025)))
    muestras = array("h")
    fase_subida = 0.0
    for i in range(cantidad):
        t = i / FRECUENCIA
        x = i / max(1, cantidad - 1)
        ataque = min(1.0, i / largo_ataque)
        decaimiento = (1 - x) ** (1.3 if categoria in ("explosions", "impacts") else 0.7)
        tono_f = tono(nota, i, 1)
        tono_b = tono(nota + 7 + semilla % 5, i)
        n = ruido[(i * (1 + semilla % 13)) % len(ruido)]
        if categoria == "weapons":
            valor = (tono_f * 0.7 + tono_b * 0.18 + n * 0.12) * decaimiento
            valor *= 1 + 0.35 * math.sin(2 * math.pi * (5 + semilla % 8) * t)
        elif categoria in ("explosions", "impacts"):
            barrido = math.sin(2 * math.pi * (nota * 2 + 95 * (1 - x)) * t)
            valor = (0.68 * n + 0.30 * barrido + 0.15 * tono_f) * decaimiento
        elif categoria in ("powerups", "abilities", "interface", "events"):
            nota_subida = nota + round(12 * x)
            subida = tono_fase(nota_subida, fase_subida, 1)
            fase_subida = (fase_subida + frecuencia_nota(nota_subida) / FRECUENCIA) % 1
            brillo = tono(nota + 12 + (semilla % 3) * 2, i)
            valor = (subida * 0.6 + brillo * 0.3 + n * 0.08) * decaimiento
            valor *= 0.7 + 0.3 * math.sin(2 * math.pi * (2 + semilla % 5) * t) ** 2
        else:
            valor = tono_f * decaimiento
        muestra = max(-32767, min(32767, round(valor * ataque * 0.58 * 32767)))
        muestras.append(muestra)
    # Un cierre breve evita clics sin borrar el golpe inicial del efecto.
    cierre = min(round(0.012 * FRECUENCIA), cantidad // 4)
    for j in range(cierre):
        muestras[-cierre + j] = round(muestras[-cierre + j] * (1 - j / cierre))
    escribir(RAIZ / efecto["archivo"], muestras)


def main() -> None:
    ruta_musica = RAIZ / "definitions" / "music.json"
    musica = json.loads(ruta_musica.read_text(encoding="utf-8"))
    for pista in musica["pistas"]:
        pista["duracion"] = round(sintetizar_pista(pista), 3)
    ruta_musica.write_text(json.dumps(musica, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    ruta_sonidos = RAIZ / "definitions" / "sounds.json"
    sonidos = json.loads(ruta_sonidos.read_text(encoding="utf-8"))
    efectos = [e for e in sonidos["efectos"] if not e.get("bucle") and not e.get("reutiliza")]
    for efecto in efectos:
        sintetizar_efecto(efecto)
    print(f"{len(musica['pistas'])} pistas y {len(efectos)} efectos originales generados")


if __name__ == "__main__":
    main()
