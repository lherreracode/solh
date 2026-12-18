#!/usr/bin/env python3
"""Etapa 15: pinta los seis aviones del jugador con transparencia real (alfa solo 0 o 255).

Los PNG del ZIP se copian SIN MODIFICAR a `ui/piloto/sprites/player/originals/`: son recortes
con fondo y sirven solo de referencia. Las siluetas finales se dibujan aquí, en celdas de 64×64,
con formas y paletas propias. Todo es determinista: no hay aleatoriedad ni dependencia de hora,
fuente ni sistema anticuado de wingdings.

    python3 herramientas/pintar-aviones.py
    python3 herramientas/pintar-aviones.py --originales /ruta/al/zip

No toca `lh-classic/aircraft.png` ni `lh-classic/propeller.png`: en `lh-classic/animations.json`
solo añade tres claves nuevas al final de `animaciones`, sin reordenar las existentes.
"""
import argparse
import hashlib
import json
import math
from pathlib import Path

from PIL import Image, ImageDraw

RAIZ = Path(__file__).resolve().parent.parent
DESTINO = RAIZ / 'ui' / 'piloto' / 'sprites' / 'player'
ORIGINALES_PREDETERMINADOS = Path('/tmp/opencode/etapa15')
CELDA = 64
ANCLA = [32, 32]
ESCALA = 3  # se dibuja a 192×192 y se reduce a 64×64; después se binariza el alfa

NOMBRES_ORIGINALES = [
    'original.png',
    'lh-classic-referencia.png',
    'lh-ghost-referencia.png',
    'lh-omega-referencia.png',
    'lh-phoenix-referencia.png',
    'lh-thunder-referencia.png',
    'lh-viper-referencia.png',
    'README.txt',
]

# fila, cuadros, pasos por cuadro, ciclo
ESTADOS = [
    ('normal', 4, 3, True),
    ('izquierda', 4, 3, True),
    ('derecha', 4, 3, True),
    ('ascenso', 4, 4, True),
    ('descenso', 4, 4, True),
    ('rizo', 8, 8, False),
    ('disparo', 4, 3, True),
    ('habilidad', 4, 4, True),
    ('dano', 4, 4, False),
    ('destruccion', 8, 6, False),
    ('reaparicion', 4, 4, False),
]

CONFIG = {
    'lh-thunder': {
        'tamano': {'w': 22, 'h': 24}, 'hitbox': {'w': 10, 'h': 9},
        'nombre': 'LH-02 Thunder',
        'descripcion': 'Bimotor azul eléctrico y plateado: dos turbinas, alas rectas y cola doble. Veloz y estable.',
        'color': '#2e8fe6',
        'motores': 'dos turbinas gemelas',
        'sonidos': ['disparo', 'rizo', 'habilidad', 'destruccion'],
        'referencia': 'lh-thunder-referencia.png',
        'forma': 'bimotor',
        'pal': {'base': '#2474c8', 'oscuro': '#102f57', 'claro': '#bcd8ef',
                'acento': '#7fe4ff', 'calor': '#ffd25a'},
    },
    'lh-ghost': {
        'tamano': {'w': 20, 'h': 23}, 'hitbox': {'w': 8, 'h': 9},
        'nombre': 'LH-03 Ghost',
        'descripcion': 'Ala voladora furtiva negra y violeta, sin cola y con bordes angulosos. Difícil de ver.',
        'color': '#8a5bd6',
        'motores': 'propulsor de plano oculto',
        'sonidos': ['disparo', 'habilidad', 'reaparicion'],
        'referencia': 'lh-ghost-referencia.png',
        'forma': 'furtivo',
        'pal': {'base': '#221832', 'oscuro': '#08060d', 'claro': '#6a4b98',
                'acento': '#b98cff', 'calor': '#efe0ff'},
    },
    'lh-viper': {
        'tamano': {'w': 19, 'h': 25}, 'hitbox': {'w': 8, 'h': 9},
        'nombre': 'LH-04 Viper',
        'descripcion': 'Interceptor verde esmeralda y negro, morro aguja, canards y ala delta. Muy ágil.',
        'color': '#29c97d',
        'motores': 'turbina única de alta respuesta',
        'sonidos': ['disparo', 'rizo', 'habilidad'],
        'referencia': 'lh-viper-referencia.png',
        'forma': 'interceptor',
        'pal': {'base': '#0f5b3d', 'oscuro': '#052319', 'claro': '#2ad07d',
                'acento': '#a8ffd2', 'calor': '#e8ff8a'},
    },
    'lh-phoenix': {
        'tamano': {'w': 23, 'h': 24}, 'hitbox': {'w': 10, 'h': 9},
        'nombre': 'LH-05 Phoenix',
        'descripcion': 'Cazas rojo, naranja y dorado con alas escalonadas y doble timón. Renace de sus cenizas.',
        'color': '#f07a26',
        'motores': 'dos turbinas de postcombustión',
        'sonidos': ['disparo', 'rizo', 'reaparicion', 'destruccion'],
        'referencia': 'lh-phoenix-referencia.png',
        'forma': 'fantasia',
        'pal': {'base': '#a32b1c', 'oscuro': '#4a110c', 'claro': '#f26a24',
                'acento': '#ffbe38', 'calor': '#fff0a0'},
    },
    'lh-omega': {
        'tamano': {'w': 24, 'h': 25}, 'hitbox': {'w': 10, 'h': 10},
        'nombre': 'LH-06 Omega',
        'descripcion': 'Aeronave negra y dorada con alas en media luna, núcleo rojo y doble cola. Arma final.',
        'color': '#e5b83f',
        'motores': 'anillos de propulsión gemelos',
        'sonidos': ['disparo', 'habilidad', 'destruccion'],
        'referencia': 'lh-omega-referencia.png',
        'forma': 'omega',
        'pal': {'base': '#17161a', 'oscuro': '#050507', 'claro': '#c89b32',
                'acento': '#f6cf5c', 'calor': '#ff4436'},
    },
}


def rgba(color):
    h = color.lstrip('#')
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), 255)


def binario(imagen):
    """Fuerza alfa 0 o 255 (descarta cualquier semitransparencia del antialiasing)."""
    alfa = imagen.getchannel('A').point(lambda v: 255 if v >= 110 else 0)
    imagen.putalpha(alfa)
    return imagen


def huella(ruta):
    return hashlib.sha256(ruta.read_bytes()).hexdigest()


class Celda:
    """Lienzo temporal a ESCALA× para dibujar una celda de 64×64 sin bordes suaves."""

    def __init__(self):
        self.img = Image.new('RGBA', (CELDA * ESCALA, CELDA * ESCALA), (0, 0, 0, 0))
        self.d = ImageDraw.Draw(self.img)

    def pts(self, puntos):
        return [(round(x * ESCALA), round(y * ESCALA)) for x, y in puntos]

    def pol(self, puntos, color):
        self.d.polygon(self.pts(puntos), fill=rgba(color))

    def lin(self, puntos, color, ancho=1):
        self.d.line(self.pts(puntos), fill=rgba(color), width=max(1, round(ancho * ESCALA)), joint='curve')

    def el(self, caja, color=None, borde=None, ancho=1):
        if len(caja) == 2:  # se pasan dos esquinas ya transformadas
            x0, x1 = sorted((caja[0][0], caja[1][0]))
            y0, y1 = sorted((caja[0][1], caja[1][1]))
        else:
            x0, y0, x1, y1 = caja
            x0, x1 = sorted((x0, x1))
            y0, y1 = sorted((y0, y1))
        caja = tuple(round(v * ESCALA) for v in (x0, y0, x1, y1))
        self.d.ellipse(caja, fill=rgba(color) if color else None,
                       outline=rgba(borde) if borde else None, width=max(1, round(ancho * ESCALA)))

    def rect(self, caja, color):
        self.d.rectangle(tuple(round(v * ESCALA) for v in caja), fill=rgba(color))

    def sellar(self):
        return binario(self.img.resize((CELDA, CELDA), Image.Resampling.LANCZOS))


def t(puntos, o):
    """Transformación del casco: compresión/volteo para el rizo y sesgo para la inclinación."""
    sx, sy, skew = o.get('sx', 1), o.get('sy', 1), o.get('skew', 0)
    return [(32 + (x - 32) * sx + skew * (y - 32), 32 + (y - 32) * sy) for x, y in puntos]


def tono(pal, o, clave):
    """Al voltear la nave durante el rizo se muestra el vientre, más oscuro."""
    if o.get('invertido') and clave == 'base':
        return pal['oscuro']
    if o.get('invertido') and clave == 'claro':
        return pal['base']
    return pal[clave]


def forma_thunder(c, pal, o):
    base, claro, oscuro, acento = (tono(pal, o, 'base'), tono(pal, o, 'claro'), pal['oscuro'], pal['acento'])
    c.pol(t([(28, 24), (3, 38), (4, 45), (28, 40)], o), oscuro)
    c.pol(t([(36, 24), (61, 38), (60, 45), (36, 40)], o), oscuro)
    c.pol(t([(28, 26), (8, 37), (27, 36)], o), claro)
    c.pol(t([(36, 26), (56, 37), (37, 36)], o), claro)
    c.pol(t([(32, 3), (36, 10), (38, 24), (38, 42), (35, 54), (29, 54),
             (26, 42), (26, 24), (28, 10)], o), base)
    c.pol(t([(32, 10), (35, 19), (34, 29), (30, 29), (29, 19)], o), claro)
    c.lin(t([(32, 12), (32, 28)], o), oscuro, 1)
    for x in (17, 47):
        c.el(t([(x - 5, 32), (x + 5, 47)], o), oscuro)
        c.el(t([(x - 3, 34), (x + 3, 43)], o), claro)
        c.el(t([(x - 2, 41), (x + 2, 45)], o), acento)
    c.pol(t([(26, 44), (19, 55), (28, 52)], o), oscuro)
    c.pol(t([(38, 44), (45, 55), (36, 52)], o), oscuro)
    c.lin(t([(6, 40), (12, 40)], o), acento, 2)
    c.lin(t([(52, 40), (58, 40)], o), acento, 2)


def forma_ghost(c, pal, o):
    base, claro, oscuro, acento = (tono(pal, o, 'base'), tono(pal, o, 'claro'), pal['oscuro'], pal['acento'])
    c.pol(t([(32, 2), (42, 15), (59, 36), (55, 45), (38, 39), (34, 54),
             (30, 54), (26, 39), (9, 45), (5, 36), (22, 15)], o), oscuro)
    c.pol(t([(32, 7), (40, 19), (53, 37), (49, 41), (34, 35),
             (30, 35), (15, 41), (11, 37), (24, 19)], o), base)
    c.pol(t([(32, 11), (37, 23), (32, 31), (27, 23)], o), claro)
    c.lin(t([(32, 4), (23, 17), (8, 36)], o), acento, 1)
    c.lin(t([(32, 4), (41, 17), (56, 36)], o), acento, 1)
    c.lin(t([(24, 18), (31, 33)], o), oscuro, 1)
    c.lin(t([(40, 18), (33, 33)], o), oscuro, 1)
    c.pol(t([(29, 40), (26, 50), (32, 45)], o), claro)
    c.pol(t([(35, 40), (38, 50), (32, 45)], o), claro)


def forma_viper(c, pal, o):
    base, claro, oscuro, acento = (tono(pal, o, 'base'), tono(pal, o, 'claro'), pal['oscuro'], pal['acento'])
    c.pol(t([(30, 26), (3, 48), (31, 40)], o), oscuro)
    c.pol(t([(34, 26), (61, 48), (33, 40)], o), oscuro)
    c.pol(t([(30, 29), (11, 43), (29, 37)], o), base)
    c.pol(t([(34, 29), (53, 43), (35, 37)], o), base)
    c.pol(t([(25, 22), (16, 28), (27, 30)], o), claro)
    c.pol(t([(39, 22), (48, 28), (37, 30)], o), claro)
    c.pol(t([(32, 2), (35, 17), (35, 42), (32, 56), (29, 42), (29, 17)], o), base)
    c.pol(t([(32, 8), (34, 21), (32, 30), (30, 21)], o), claro)
    c.lin(t([(32, 11), (32, 26)], o), oscuro, 1)
    c.pol(t([(30, 45), (27, 54), (32, 50)], o), claro)
    c.lin(t([(5, 46), (18, 40)], o), acento, 1)
    c.lin(t([(59, 46), (46, 40)], o), acento, 1)


def forma_phoenix(c, pal, o):
    base, claro, oscuro, acento = (tono(pal, o, 'base'), tono(pal, o, 'claro'), pal['oscuro'], pal['acento'])
    for lado in (-1, 1):
        for i in range(3):
            y = 27 + i * 6
            x = 32 + lado * (28 - i * 3)
            c.pol(t([(32 + lado * 5, y), (x, y + 11), (x - lado * 3, y + 16),
                     (32 + lado * 7, y + 7)], o), oscuro if i == 0 else base)
            c.lin(t([(32 + lado * 8, y + 2), (x - lado * 2, y + 10)], o), claro, 1)
    c.pol(t([(32, 5), (37, 14), (38, 39), (34, 53), (30, 53), (26, 39), (27, 14)], o), base)
    c.pol(t([(27, 17), (32, 22), (37, 17), (35, 31), (29, 31)], o), claro)
    c.pol(t([(29, 43), (20, 55), (31, 50)], o), claro)
    c.pol(t([(35, 43), (44, 55), (33, 50)], o), claro)
    c.el(t([(29, 4), (35, 10)], o), acento)
    c.lin(t([(32, 12), (32, 31)], o), oscuro, 1)


def forma_omega(c, pal, o):
    base, claro, oscuro, acento = (tono(pal, o, 'base'), tono(pal, o, 'claro'), pal['oscuro'], pal['acento'])
    izq = [(27, 22), (13, 25), (5, 37), (9, 48), (17, 45), (13, 38), (21, 33), (27, 36)]
    der = [(64 - x, y) for x, y in izq]
    c.pol(t(izq, o), oscuro)
    c.pol(t(der, o), oscuro)
    c.lin(t([(25, 25), (12, 29), (8, 38), (12, 44)], o), claro, 2)
    c.lin(t([(39, 25), (52, 29), (56, 38), (52, 44)], o), claro, 2)
    c.pol(t([(32, 3), (38, 14), (38, 39), (34, 54), (30, 54), (26, 39), (26, 14)], o), base)
    c.pol(t([(32, 12), (35, 21), (32, 30), (29, 21)], o), claro)
    c.el(t([(28, 34), (36, 42)], o), acento)
    c.el(t([(30, 36), (34, 40)], o), pal['calor'])
    c.pol(t([(26, 44), (22, 55), (30, 51)], o), claro)
    c.pol(t([(38, 44), (42, 55), (34, 51)], o), claro)


FORMAS = {
    'lh-thunder': forma_thunder,
    'lh-ghost': forma_ghost,
    'lh-viper': forma_viper,
    'lh-phoenix': forma_phoenix,
    'lh-omega': forma_omega,
}


def opciones(estado, cuadro):
    o = {}
    if estado == 'izquierda':
        o['skew'], o['sx'] = -(0.08 + cuadro * 0.05), 0.92
    elif estado == 'derecha':
        o['skew'], o['sx'] = 0.08 + cuadro * 0.05, 0.92
    elif estado == 'ascenso':
        o['sy'] = 0.92
    elif estado == 'descenso':
        o['sy'] = 1.06
    elif estado == 'rizo':
        angulo = (0, 45, 90, 135, 180, 225, 270, 315)[cuadro]
        o['sx'] = round(math.cos(math.radians(angulo)), 3)
        o['invertido'] = 90 <= angulo <= 270
        if angulo in (90, 270):
            o['sy'] = 0.94
    return o


def llamas(c, pal, id_avion, estado, cuadro, o):
    fuerza = {'normal': 1 + cuadro * 0.25, 'ascenso': 3 + cuadro * 0.6,
              'descenso': 0.6, 'izquierda': 1.5, 'derecha': 1.5,
              'disparo': 1.5, 'habilidad': 3 + cuadro * 0.5,
              'dano': 0.8, 'reaparicion': 1 + cuadro * 0.5}.get(estado, 1)
    largo = 3 + fuerza * 2
    posiciones = [(17, 51), (47, 51)] if CONFIG[id_avion]['forma'] in ('bimotor', 'fantasia', 'omega') else [(32, 53)]
    for x, y in posiciones:
        c.pol(t([(x - 3, y), (x + 3, y), (x + 1, y + largo), (x - 1, y + largo)], o), pal['acento'])
        c.pol(t([(x - 1, y + 1), (x + 1, y + 1), (x, y + largo * 0.6)], o), pal['calor'])


def efecto_disparo(c, pal, cuadro):
    longitud = (4, 8, 11, 6)[cuadro]
    c.lin([(32, 8), (32, 6 - longitud)], pal['calor'], 3)
    c.lin([(32, 6), (24 - cuadro, 2 - longitud // 2)], pal['acento'], 1)
    c.lin([(32, 6), (40 + cuadro, 2 - longitud // 2)], pal['acento'], 1)


def efecto_habilidad(c, pal, cuadro):
    radio = 10 + cuadro * 3
    caja = (32 - radio, 32 - radio, 32 + radio, 32 + radio)
    c.el(caja, borde=pal['acento'], ancho=1 + (cuadro % 2))
    for i in range(6):
        a = i * math.pi / 3 + cuadro * 0.25
        x, y = 32 + math.cos(a) * (radio + 3), 32 + math.sin(a) * (radio + 3)
        c.lin([(x, y - 2), (x + 2, y), (x, y + 2), (x - 2, y), (x, y - 2)], pal['calor'], 1)


def efecto_dano(c, pal, cuadro):
    zonas = [(20, 24), (43, 30), (28, 44), (37, 47)]
    x, y = zonas[cuadro]
    c.lin([(x - 4, y - 3), (x, y + 1), (x + 3, y - 2), (x + 5, y + 3)], pal['calor'], 2)
    c.el((x - 2, y - 2, x + 2, y + 2), pal['acento'] if cuadro % 2 else pal['calor'])


def dibujar_explosion(c, pal, id_avion, cuadro, total=8):
    if cuadro == 0:
        o = {'invertido': False}
        FORMAS[id_avion](c, pal, o)
        efecto_dano(c, pal, 2)
        return
    progreso = cuadro / (total - 1)
    radio = round(7 + 11 * math.sin(min(1, progreso * 1.3) * math.pi / 2))
    c.el((32 - radio, 32 - radio, 32 + radio, 32 + radio), pal['calor'])
    c.el((32 - radio // 2, 32 - radio // 2, 32 + radio // 2, 32 + radio // 2), pal['acento'])
    c.el((28, 28, 36, 36), '#ffffff')
    base_angulo = (sum(ord(ch) for ch in id_avion) % 12) * 0.1
    for i in range(12):
        a = base_angulo + i * math.pi / 6 + progreso * 0.3
        r = 7 + progreso * 24 + (i % 3) * 3
        x, y = 32 + math.cos(a) * r, 32 + math.sin(a) * r
        tam = max(2, round(6 - progreso * 3))
        color = (pal['acento'], pal['claro'], pal['base'])[i % 3]
        c.pol([(x, y - tam), (x + tam, y), (x, y + tam), (x - tam, y)], color)


def reaparecer(imagen, cuadro):
    umbral = (0.12, 0.4, 0.7, 1.0)[cuadro]
    pixeles = imagen.load()
    for y in range(CELDA):
        for x in range(CELDA):
            if pixeles[x, y][3] and ((x * 17 + y * 31) % 100) / 100 >= umbral:
                pixeles[x, y] = (0, 0, 0, 0)
    return imagen


def celda_avion(id_avion, estado, cuadro):
    pal = CONFIG[id_avion]['pal']
    c = Celda()
    if estado == 'destruccion':
        dibujar_explosion(c, pal, id_avion, cuadro)
    else:
        o = opciones(estado, cuadro)
        FORMAS[id_avion](c, pal, o)
        if estado in ('normal', 'ascenso', 'descenso', 'izquierda', 'derecha', 'habilidad', 'dano', 'reaparicion'):
            llamas(c, pal, id_avion, estado, cuadro, o)
        if estado == 'disparo':
            efecto_disparo(c, pal, cuadro)
            llamas(c, pal, id_avion, estado, cuadro, o)
        elif estado == 'habilidad':
            efecto_habilidad(c, pal, cuadro)
        elif estado == 'dano':
            efecto_dano(c, pal, cuadro)
    imagen = c.sellar()
    if estado == 'reaparicion':
        imagen = reaparecer(imagen, cuadro)
    return imagen


def hoja(celdas, filas=1):
    ancho = CELDA * (8 if filas > 1 else len(celdas))
    alto = CELDA * filas
    imagen = Image.new('RGBA', (ancho, alto), (0, 0, 0, 0))
    for i, celda in enumerate(celdas):
        imagen.paste(celda, ((i % 8) * CELDA, (i // 8) * CELDA))
    return binario(imagen)


def hoja_aircraft(id_avion):
    celdas = []
    for estado, cuadros, _, _ in ESTADOS:
        celdas.extend(celda_avion(id_avion, estado, f) for f in range(cuadros))
    return hoja(celdas, filas=len(ESTADOS))


def dibujar_propeller(id_avion, pal, cuadro):
    c = Celda()
    gemelos = CONFIG[id_avion]['forma'] in ('bimotor', 'fantasia', 'omega')
    centros = [(21, 32), (43, 32)] if gemelos else [(32, 32)]
    angulo = cuadro * math.pi / 2
    for x, y in centros:
        c.el((x - 13, y - 13, x + 13, y + 13), borde=pal['oscuro'], ancho=2)
        palas = 3 if gemelos else 5  # impar: cada cuadro de 90° es visiblemente distinto
        for i in range(palas):
            a = angulo + i * 2 * math.pi / palas
            ux, uy = math.cos(a), math.sin(a)
            vx, vy = -uy, ux
            c.pol([(x + ux * 3 + vx * 2, y + uy * 3 + vy * 2),
                   (x + ux * 11 + vx * 3, y + uy * 11 + vy * 3),
                   (x + ux * 11 - vx * 3, y + uy * 11 - vy * 3),
                   (x + ux * 3 - vx * 2, y + uy * 3 - vy * 2)], pal['claro'] if i % 2 else pal['acento'])
        c.el((x - 3, y - 3, x + 3, y + 3), pal['calor'])
    return c.sellar()


def dibujar_engines(id_avion, pal, cuadro):
    c = Celda()
    posiciones = [(20, 41), (44, 41)] if CONFIG[id_avion]['forma'] in ('bimotor', 'fantasia', 'omega') else [(32, 40)]
    for x, y in posiciones:
        largo = 9 + cuadro * 4
        c.pol([(x - 6, y), (x + 6, y), (x + 3, y + largo), (x - 3, y + largo)], pal['acento'])
        c.pol([(x - 3, y + 1), (x + 3, y + 1), (x, y + largo - 3)], pal['calor'])
        c.el((x - 5, y - 5, x + 5, y + 5), borde=pal['claro'], ancho=1)
    return c.sellar()


def dibujar_especial(id_avion, pal, cuadro):
    c = Celda()
    radio = 12 + cuadro * 4
    c.el((32 - radio, 32 - radio, 32 + radio, 32 + radio), borde=pal['acento'], ancho=1 + cuadro % 2)
    if id_avion == 'lh-thunder':
        c.pol([(34, 17), (25, 34), (31, 34), (28, 48), (40, 30), (33, 30)], pal['calor'])
    elif id_avion == 'lh-ghost':
        c.pol([(32, 18), (42, 26), (38, 42), (32, 47), (26, 42), (22, 26)], pal['claro'])
        c.lin([(27, 32), (32, 28), (37, 32)], pal['acento'], 2)
    elif id_avion == 'lh-viper':
        c.lin([(20, 42), (32, 19), (44, 42)], pal['claro'], 3)
        c.lin([(25, 35), (39, 35)], pal['acento'], 2)
    elif id_avion == 'lh-phoenix':
        c.pol([(32, 16), (38, 31), (46, 29), (40, 43), (32, 49), (24, 43),
               (18, 29), (26, 31)], pal['claro'])
        c.pol([(32, 24), (36, 36), (32, 43), (28, 36)], pal['calor'])
    else:
        c.lin([(20, 45), (24, 25), (32, 38), (40, 25), (44, 45)], pal['claro'], 3)
        c.el((28, 30, 36, 38), pal['calor'])
    for i in range(4):
        a = i * math.pi / 2 + cuadro * 0.4
        c.lin([(32 + math.cos(a) * (radio + 2), 32 + math.sin(a) * (radio + 2)),
               (32 + math.cos(a) * (radio + 7), 32 + math.sin(a) * (radio + 7))], pal['calor'], 2)
    return c.sellar()


def dibujar_retrato(id_avion, pal):
    """Emblema/mascota propio de cada modelo: no copia el rostro de la lámina original."""
    c = Celda()
    base, claro, oscuro, acento, calor = pal['base'], pal['claro'], pal['oscuro'], pal['acento'], pal['calor']
    if id_avion == 'lh-thunder':
        c.pol([(32, 7), (49, 17), (46, 42), (32, 55), (18, 42), (15, 17)], base)
        c.pol([(35, 13), (24, 33), (31, 33), (28, 51), (41, 29), (34, 29)], calor)
        c.lin([(18, 19), (11, 15)], acento, 2)
        c.lin([(46, 19), (53, 15)], acento, 2)
    elif id_avion == 'lh-ghost':
        c.pol([(32, 7), (47, 17), (45, 44), (32, 55), (19, 44), (17, 17)], oscuro)
        c.pol([(32, 15), (41, 24), (38, 43), (32, 49), (26, 43), (23, 24)], base)
        c.pol([(24, 28), (30, 26), (30, 31)], acento)
        c.pol([(34, 26), (40, 28), (34, 31)], acento)
        c.lin([(27, 40), (32, 43), (37, 40)], claro, 1)
    elif id_avion == 'lh-viper':
        c.pol([(32, 8), (46, 20), (42, 45), (32, 55), (22, 45), (18, 20)], oscuro)
        c.pol([(32, 14), (43, 23), (38, 43), (32, 50), (26, 43), (21, 23)], base)
        c.pol([(25, 26), (31, 24), (31, 30)], calor)
        c.pol([(33, 24), (39, 26), (33, 30)], calor)
        c.lin([(32, 31), (29, 41), (35, 41)], acento, 2)
    elif id_avion == 'lh-phoenix':
        c.pol([(32, 8), (42, 19), (50, 30), (40, 38), (43, 52), (32, 44),
               (21, 52), (24, 38), (14, 30), (22, 19)], base)
        c.pol([(32, 17), (38, 30), (32, 42), (26, 30)], calor)
        c.el((28, 21, 36, 29), acento)
    else:
        c.pol([(32, 8), (49, 19), (43, 45), (32, 55), (21, 45), (15, 19)], oscuro)
        c.lin([(18, 24), (23, 43), (32, 33), (41, 43), (46, 24)], claro, 3)
        c.el((27, 21, 37, 31), calor)
        c.el((29, 23, 35, 29), acento)
    return c.sellar()


def escribir_json(ruta, datos):
    ruta.write_text(json.dumps(datos, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')


def animaciones_avion(id_avion):
    anim = {}
    inicio = 0
    auxiliares = {'habilidad': ('special.png', 4), 'dano': ('damaged.png', 2),
                  'destruccion': ('destruction.png', 4)}
    for estado, cuadros, pasos, ciclo in ESTADOS:
        archivo, disponibles = auxiliares.get(estado, ('aircraft.png', cuadros))
        anim[estado] = {
            'archivo': archivo,
            'inicio': inicio if archivo == 'aircraft.png' else 0,
            'cuadros': disponibles,
            'usar': list(range(disponibles)),
            'pasosPorCuadro': pasos * cuadros // disponibles,
            'ciclo': ciclo,
        }
        inicio += cuadros
    salida = {
        'version': 1,
        'fuente': 'originales/' + CONFIG[id_avion]['referencia'] + ' (referencia opaca) + dibujo procedural',
        'generadoPor': 'herramientas/pintar-aviones.py',
        'celda': CELDA,
        'ancla': ANCLA,
        'escalaDibujo': 1,
        'animaciones': anim,
        'helice': {'archivo': 'propeller.png', 'celda': CELDA, 'cuadros': 4},
        'capas': {
            'engines': {'archivo': 'engines.png', 'cuadros': 4},
            'damaged': {'archivo': 'damaged.png', 'cuadros': 2},
            'destruction': {'archivo': 'destruction.png', 'cuadros': 4},
            'special': {'archivo': 'special.png', 'cuadros': 4},
            'portrait': {'archivo': 'portrait.png', 'cuadros': 1},
        },
        'notas': [
            'La inclinación leve se obtiene girando el cuadro en Canvas; izquierda y derecha son cuadros con sesgo.',
            'Habilidad y reaparición son derivadas: no estaban en el ZIP y se pintan desde el casco.',
            'El alfa de todos los PNG generados es 0 o 255.',
        ],
    }
    return salida


def definicion_avion(id_avion):
    cfg = CONFIG[id_avion]
    return {
        'id': id_avion,
        'nombre': cfg['nombre'],
        'descripcion': cfg['descripcion'],
        'celda': CELDA,
        'ancla': ANCLA,
        'hitbox': cfg['hitbox'],
        'tamano': cfg['tamano'],
        'color': cfg['color'],
        'motores': cfg['motores'],
        'sonidos': cfg['sonidos'],
        'estado': 'habilitado',
    }


def generar_aviones():
    for id_avion in CONFIG:
        carpeta = DESTINO / id_avion
        carpeta.mkdir(parents=True, exist_ok=True)
        pal = CONFIG[id_avion]['pal']
        hoja_aircraft(id_avion).save(carpeta / 'aircraft.png')
        hoja([dibujar_propeller(id_avion, pal, f) for f in range(4)]).save(carpeta / 'propeller.png')
        hoja([dibujar_engines(id_avion, pal, f) for f in range(4)]).save(carpeta / 'engines.png')
        hoja([celda_avion(id_avion, 'dano', f) for f in (0, 2)]).save(carpeta / 'damaged.png')
        hoja([celda_avion(id_avion, 'destruccion', f) for f in (0, 2, 4, 7)]).save(carpeta / 'destruction.png')
        hoja([dibujar_especial(id_avion, pal, f) for f in range(4)]).save(carpeta / 'special.png')
        dibujar_retrato(id_avion, pal).save(carpeta / 'portrait.png')
        escribir_json(carpeta / 'animations.json', animaciones_avion(id_avion))
        escribir_json(carpeta / 'definition.json', definicion_avion(id_avion))


def dibujar_clasico(estado, cuadro):
    """Avión de hélice amarillo y negro, en el estilo de la lámina conservada."""
    amarillo, negro, blanco, oro = '#f2c400', '#151515', '#f2f2e8', '#ffdf6b'
    c = Celda()
    if estado == 'destruccion':
        dibujar_explosion(c, {'calor': oro, 'acento': amarillo, 'claro': blanco,
                              'base': amarillo, 'oscuro': negro}, 'lh-classic', cuadro)
        return c.sellar()
    c.pol([(28, 24), (3, 37), (5, 45), (29, 40)], negro)
    c.pol([(36, 24), (61, 37), (59, 45), (35, 40)], negro)
    c.pol([(28, 27), (9, 37), (27, 36)], amarillo)
    c.pol([(36, 27), (55, 37), (37, 36)], amarillo)
    c.pol([(32, 7), (36, 15), (37, 41), (34, 53), (30, 53), (27, 41), (28, 15)], amarillo)
    c.pol([(32, 14), (35, 22), (34, 30), (30, 30), (29, 22)], negro)
    c.lin([(32, 16), (32, 28)], blanco, 1)
    c.pol([(27, 44), (21, 54), (30, 51)], negro)
    c.pol([(37, 44), (43, 54), (34, 51)], negro)
    c.el((24, 5, 40, 13), negro)
    for i in range(3):
        a = cuadro * math.pi / 3 + i * 2 * math.pi / 3
        c.lin([(32, 9), (32 + math.cos(a) * 12, 9 + math.sin(a) * 5)], blanco, 2)
    if estado == 'disparo':
        c.lin([(32, 8), (32, 3 - (cuadro % 2) * 5)], oro, 3)
        c.lin([(28, 6), (23, 1)], blanco, 1)
        c.lin([(36, 6), (41, 1)], blanco, 1)
    elif estado == 'habilidad':
        radio = 16 + cuadro * 3
        c.el((32 - radio, 32 - radio, 32 + radio, 32 + radio), borde=oro, ancho=1)
    elif estado == 'reaparicion':
        return reaparecer(c.sellar(), cuadro)
    return c.sellar()


def generar_clasico():
    carpeta = DESTINO / 'lh-classic'
    carpeta.mkdir(parents=True, exist_ok=True)
    definicion = {
        'id': 'lh-classic',
        'nombre': 'LH-01 Classic',
        'descripcion': 'Caza de hélice amarillo y negro, ágil y equilibrado. El primero de la serie LH.',
        'celda': CELDA,
        'ancla': ANCLA,
        'hitbox': {'w': 8, 'h': 8},
        'tamano': {'w': 18, 'h': 22},
        'color': '#f2c400',
        'motores': 'helice',
        'sonidos': ['disparo', 'rizo'],
        'estado': 'habilitado',
    }
    escribir_json(carpeta / 'definition.json', definicion)
    celdas = []
    for estado in ('disparo', 'habilidad', 'reaparicion'):
        celdas.extend(dibujar_clasico(estado, f) for f in range(4))
    hoja(celdas, filas=3).save(carpeta / 'estados-extra.png')

    ruta = carpeta / 'animations.json'
    datos = json.loads(ruta.read_text(encoding='utf-8'))
    actualizar_animaciones_clasico(datos)
    escribir_json(ruta, datos)


def actualizar_animaciones_clasico(datos):
    for inicio, estado in enumerate(('disparo', 'habilidad', 'reaparicion')):
        datos['animaciones'][estado] = {
            'archivo': 'estados-extra.png',
            'inicio': inicio * 4,
            'cuadros': 4,
            'usar': [] if estado == 'habilidad' else list(range(4)),
            'pasosPorCuadro': 3 if estado == 'disparo' else 4,
            'ciclo': estado == 'disparo',
        }
    datos['animaciones']['habilidad']['nota'] = 'Classic no tiene habilidad jugable; estos cuadros quedan como referencia.'


def dibujar_compartido(nombre, cuadro):
    pal = {'base': '#1c3d52', 'claro': '#7fd8ff', 'acento': '#38a9d8',
           'calor': '#ffb44a', 'oscuro': '#0b1c28'}
    c = Celda()
    if nombre == 'engines':
        for x in (20, 44):
            largo = 10 + cuadro * 5
            c.pol([(x - 6, 38), (x + 6, 38), (x + 3, 38 + largo), (x - 3, 38 + largo)], pal['claro'])
            c.pol([(x - 3, 39), (x + 3, 39), (x, 38 + largo - 3)], '#ffffff')
    elif nombre == 'thrust':
        largo = 14 + cuadro * 7
        c.pol([(26, 29), (38, 29), (36, 29 + largo), (32, 24 + largo), (28, 29 + largo)], pal['calor'])
        c.pol([(29, 30), (35, 30), (32, 29 + largo // 2)], '#ffffff')
    elif nombre == 'shield':
        r = 20 + cuadro * 3
        pts = [(32 + math.cos(i * math.pi / 3 - math.pi / 6) * r,
                32 + math.sin(i * math.pi / 3 - math.pi / 6) * r) for i in range(6)]
        c.lin(pts + [pts[0]], pal['claro'], 2)
        c.lin([(32, 32 - r + 5), (32, 32 + r - 5)], pal['acento'], 1)
    elif nombre == 'camo':
        for i in range(7):
            a = i * 2 * math.pi / 7 + cuadro * 0.4
            x, y = 32 + math.cos(a) * 16, 32 + math.sin(a) * 14
            c.pol([(x - 7, y - 5), (x + 3, y - 8), (x + 9, y + 2),
                   (x + 2, y + 8), (x - 8, y + 5)],
                  ('#2d4a35', '#4b4130', '#1d2b33')[i % 3])
    else:  # energy
        for offset in (-7, 7):
            y = 32 + offset
            c.lin([(9, y), (22, y - 7), (30, y + 4), (42, y - 6), (55, y + 1)],
                  pal['claro'] if offset < 0 else '#c08cff', 2)
        c.el((28, 28, 36, 36), pal['calor'])
    return c.sellar()


def generar_compartido():
    carpeta = DESTINO / 'shared'
    carpeta.mkdir(parents=True, exist_ok=True)
    nombres = ['engines', 'thrust', 'shield', 'camo', 'energy']
    for nombre in nombres:
        hoja([dibujar_compartido(nombre, f) for f in range(2)]).save(carpeta / (nombre + '.png'))
    definicion = {
        'id': 'shared',
        'nombre': 'Recursos compartidos de la etapa 15',
        'descripcion': 'Capas reutilizables para propulsión, escudo, camuflaje y energía de los seis aviones.',
        'celda': CELDA,
        'ancla': ANCLA,
        'hitbox': {'w': 8, 'h': 8},
        'tamano': {'w': 18, 'h': 22},
        'color': '#38a9d8',
        'motores': 'comunes',
        'sonidos': [],
        'estado': 'habilitado',
    }
    escribir_json(carpeta / 'definition.json', definicion)
    anim = {}
    for nombre in nombres:
        anim[nombre] = {
            'archivo': nombre + '.png',
            'fila': 0,
            'cuadros': 2,
            'usar': [0, 1],
            'pasosPorCuadro': 8 if nombre in ('engines', 'thrust') else 6,
            'ciclo': True,
        }
    escribir_json(carpeta / 'animations.json', {
        'version': 1,
        'fuente': 'dibujo procedural de la etapa 15',
        'generadoPor': 'herramientas/pintar-aviones.py',
        'celda': CELDA,
        'ancla': ANCLA,
        'escalaDibujo': 1,
        'animaciones': anim,
    })


def copiar_originales(origen):
    destino = DESTINO / 'originals'
    destino.mkdir(parents=True, exist_ok=True)
    for nombre in NOMBRES_ORIGINALES:
        fuente, copia = origen / nombre, destino / nombre
        if fuente.is_file():
            if not copia.is_file() or huella(fuente) != huella(copia):
                copia.write_bytes(fuente.read_bytes())
            if huella(fuente) != huella(copia):
                raise SystemExit('La copia de ' + nombre + ' no coincide con el ZIP')
        elif not copia.is_file():
            print('Aviso: falta ' + str(fuente) + ' y no hay copia previa')


def verificar():
    """Comprueba existence, JSON válido y alfa estrictamente binario en todo lo generado."""
    pngs = sorted(p for p in DESTINO.rglob('*.png') if 'originals' not in p.parts)
    total_opacos = total_transparentes = total_semitransparentes = 0
    for ruta in pngs:
        imagen = Image.open(ruta)
        if 'A' not in imagen.getbands():
            raise SystemExit('Sin canal alfa: ' + str(ruta))
        alfa = imagen.getchannel('A')
        hist = alfa.histogram()
        malos = sum(hist[1:255])
        if malos:
            raise SystemExit('Alfa semitransparente (%d px) en %s' % (malos, ruta))
        total_opacos += hist[255]
        total_transparentes += hist[0]
        total_semitransparentes += malos
    for id_avion in CONFIG:
        carpeta = DESTINO / id_avion
        esperados = ['aircraft.png', 'propeller.png', 'engines.png', 'damaged.png',
                     'destruction.png', 'special.png', 'portrait.png',
                     'animations.json', 'definition.json']
        for nombre in esperados:
            if not (carpeta / nombre).is_file():
                raise SystemExit('Falta ' + str(carpeta / nombre))
        datos = json.loads((carpeta / 'animations.json').read_text(encoding='utf-8'))
        if set(datos['animaciones']) != {estado for estado, _, _, _ in ESTADOS}:
            raise SystemExit('Estados incompletos en ' + id_avion)
        if datos['animaciones']['habilidad']['archivo'] != 'special.png':
            raise SystemExit('habilidad no apunta a special.png en ' + id_avion)
        if datos['animaciones']['rizo']['cuadros'] != 8 or datos['animaciones']['rizo']['ciclo']:
            raise SystemExit('rizo incorrecto en ' + id_avion)
        if datos['animaciones']['destruccion']['ciclo']:
            raise SystemExit('destruccion no es de un solo ciclo en ' + id_avion)
    for ruta in DESTINO.rglob('*.json'):
        json.loads(ruta.read_text(encoding='utf-8'))
    print('Verificación OK: %d PNG generados, %d px opacos, %d px transparentes, '
          '%d px semitransparentes, %d JSON válidos.' % (
              len(pngs), total_opacos, total_transparentes, total_semitransparentes,
              len(list(DESTINO.rglob('*.json')))))


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--originales', type=Path, default=ORIGINALES_PREDETERMINADOS,
                    help='carpeta con el ZIP ya extraído (por defecto %(default)s)')
    ap.add_argument('--solo-manifiestos', action='store_true',
                    help='actualiza las coordenadas en JSON sin modificar los PNG')
    args = ap.parse_args()
    if args.solo_manifiestos:
        for id_avion in CONFIG:
            escribir_json(DESTINO / id_avion / 'animations.json', animaciones_avion(id_avion))
        ruta = DESTINO / 'lh-classic' / 'animations.json'
        datos = json.loads(ruta.read_text(encoding='utf-8'))
        actualizar_animaciones_clasico(datos)
        escribir_json(ruta, datos)
        return
    copiar_originales(args.originales)
    generar_aviones()
    generar_clasico()
    generar_compartido()
    verificar()


if __name__ == '__main__':
    main()
