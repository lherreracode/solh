#!/usr/bin/env python3
"""Etapa 14: pinta un PNG por estado y por capa de cada jefe, con transparencia real (solo alfa 0 o 255).

Los originales del ZIP (`originals/`) son referencias con fondo y efectos incorporados: no se recortan ni se modifican. Aquí se toma su paleta como
referencia de color y se dibujan siluetas nuevas, deterministas y legibles a 240×320 (los PNG se hacen a escala 2).
    python3 herramientas/pintar-jefes.py
"""
import argparse
import json
import shutil
from pathlib import Path
from PIL import Image, ImageDraw

RAIZ = Path(__file__).resolve().parent.parent / 'ui' / 'piloto' / 'sprites' / 'bosses'
CELDA = 224
PALETAS = {
    'mar':      ('#3d6070', '#1d3540', '#8fc3d0', '#ffcf5a'),
    'selva':    ('#4c7040', '#243c20', '#a5d07a', '#ffd45a'),
    'desierto': ('#a07c46', '#59412a', '#e6c88c', '#ffe08a'),
    'noche':    ('#4a3b70', '#241c3c', '#a99ad6', '#ff6bd6'),
}
ESTADO_COLOR = {
    'esperando': 'apagado', 'advertencia': 'aviso', 'entrada': None, 'presentacion': 'brillo',
    'preparacion': 'brillo', 'combate': None, 'transicionFase': 'brillo', 'transformacion': 'brillo',
    'danoCritico': 'rojo', 'derrota': 'rojo', 'destruccion': 'rojo', 'recompensa': 'oro',
    'finalizacionNivel': 'oro', 'eliminacion': 'apagado',
}
ORIGINAL = {
    'b01-poseidon': 'poseidon.png', 'b02-coloso': 'coloso.png',
    'b03-anubis': 'anubis.png', 'b04-omega': 'omega.png',
}
FRACTURAS_CRITICAS = {
    'b02-coloso': [(-53, -10), (-46, -3), (-40, 0), (-33, 8)],
    'b03-anubis': [(-8, 17), (0, 26), (7, 32)],
    'b04-omega': [(-67, 14), (-58, 8), (-48, 7), (-38, 11)],
}


def rgba(hex_color, alpha=255):
    h = hex_color.lstrip('#')
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), alpha)


def paleta_referencia(id_jefe, capitulo):
    """Color tomado de la referencia (solo pixeles bien opacos); si no hay suficientes, se usa la paleta del capítulo."""
    ruta = RAIZ / 'originals' / ORIGINAL[id_jefe]
    try:
        img = Image.open(ruta).convert('RGBA')
        pixeles = []
        paso = max(1, (img.width * img.height) // 12000)
        planos = img.load()
        for y in range(0, img.height, paso):
            for x in range(0, img.width, paso):
                r, g, b, a = planos[x, y]
                if a < 170 or max(r, g, b) - min(r, g, b) < 18:
                    continue
                pixeles.append((0.299 * r + 0.587 * g + 0.114 * b, r, g, b))
        if len(pixeles) >= 40:
            pixeles.sort(key=lambda p: p[0])
            n = len(pixeles)
            oscuro = pixeles[n // 10]
            base = pixeles[n // 2]
            claro = pixeles[min(n - 1, n * 9 // 10)]
            acento = max(pixeles, key=lambda p: max(p[1:]) - min(p[1:]))
            fmt = lambda p: '#%02x%02x%02x' % (round(p[1]), round(p[2]), round(p[3]))
            return fmt(oscuro), fmt(base), fmt(claro), fmt(acento)
    except Exception:
        pass
    return PALETAS[capitulo]


def colores(definicion, estado, id_jefe):
    if id_jefe == 'b01-poseidon':
        base, oscuro, claro, acento = PALETAS['mar']
    else:
        base, oscuro, claro, acento = paleta_referencia(id_jefe, definicion['capitulo'])
    modo = ESTADO_COLOR[estado]
    if modo == 'rojo':
        return '#8a2c22', '#401612', '#ff8a5a', '#ffd24a'
    if modo == 'oro':
        return '#8c7028', '#4a3a12', '#ffe9a0', '#fff4c0'
    if modo == 'apagado':
        return '#3a3a42', '#202027', '#5e5e68', '#8a8a92'
    if modo == 'aviso':
        return '#7a4a20', '#3a2410', '#ffb45a', '#ffe27a'
    if modo == 'brillo':
        return claro, base, '#ffffff', acento
    return base, oscuro, claro, acento


def rect(d, x0, y0, x1, y1, color):
    a, b = sorted((round(x0), round(x1)))
    c, e = sorted((round(y0), round(y1)))
    d.rectangle((a, c, b, e), fill=rgba(color))


def marco(d, x0, y0, x1, y1, borde, relleno=None):
    rect(d, x0, y0, x1, y0 + 2, borde)
    rect(d, x0, y1 - 2, x1, y1, borde)
    rect(d, x0, y0, x0 + 2, y1, borde)
    rect(d, x1 - 2, y0, x1, y1, borde)
    if relleno:
        rect(d, x0 + 2, y0 + 2, x1 - 2, y1 - 2, relleno)


def casco(d, x0, y0, x1, y1, base, oscuro, claro, forma):
    """Siluetas simétricas de cuatro categorías, con rasgos propios de cada jefe."""
    cx = (x0 + x1) / 2
    if forma == 'acorazado':
        # Cubierta cenital con proa en V, quilla oscura y dos flotadores blindados.
        for lado in (-1, 1):
            def lateral(puntos):
                return [(cx + lado * x, y) for x, y in puntos]

            d.polygon(lateral([(38, y0 + 1), (64, y0 + 6), (76, y0 + 26), (75, y1 - 25),
                               (59, y1 - 5), (40, y1 - 20)]), fill=rgba('#0b1924'))
            d.polygon(lateral([(42, y0 + 5), (62, y0 + 10), (71, y0 + 29), (70, y1 - 25),
                               (59, y1 - 11), (45, y1 - 25)]), fill=rgba(oscuro))
            d.line(lateral([(62, y0 + 13), (68, y0 + 30), (67, y1 - 28), (59, y1 - 17)]),
                   fill=rgba(claro), width=2)
        d.polygon([(cx - 32, y0), (cx + 32, y0), (cx + 53, y0 + 25), (cx + 45, y1 - 24),
                   (cx + 21, y1 - 4), (cx, y1 + 4), (cx - 21, y1 - 4), (cx - 45, y1 - 24),
                   (cx - 53, y0 + 25)], fill=rgba('#0b1924'))
        d.polygon([(cx - 30, y0 + 4), (cx + 30, y0 + 4), (cx + 48, y0 + 26), (cx + 41, y1 - 27),
                   (cx, y1 - 1), (cx - 41, y1 - 27), (cx - 48, y0 + 26)], fill=rgba(base))
        d.polygon([(cx - 21, y0 + 11), (cx + 21, y0 + 11), (cx + 26, y0 + 32),
                   (cx + 19, y1 - 25), (cx, y1 - 11), (cx - 19, y1 - 25), (cx - 26, y0 + 32)], fill=rgba(oscuro))
        d.line([(cx - 41, y1 - 27), (cx, y1 - 1), (cx + 41, y1 - 27)], fill=rgba(claro), width=2)
        for dx in (-36, 36):
            for dy in (22, 32, 42):
                rect(d, cx + dx - 2, y0 + dy, cx + dx + 2, y0 + dy + 1, claro)
        rect(d, cx - 12, y0 + 8, cx + 12, y0 + 10, claro)
    elif forma == 'fortaleza':
        rect(d, x0 + 6, y0 + 10, x1 - 6, y1 - 8, base)
        rect(d, x0, y1 - 20, x1, y1 - 2, oscuro)
        rect(d, x0 + 10, y0 + 2, x1 - 10, y0 + 14, claro)
        rect(d, cx - 14, y0 + 14, cx + 14, y1 - 16, oscuro)
        for i in range(5):
            rect(d, x0 + 6 + i * (x1 - x0 - 12) / 5, y1 - 3, x0 + 12 + i * (x1 - x0 - 12) / 5, y1, claro)
    elif forma == 'asesino':
        # Seis patas mecánicas articuladas: la referencia del ZIP trae orugas, aquí se sigue el pedido.
        d.polygon([(cx - 22, y0 + 8), (cx + 22, y0 + 8), (cx + 16, y1 - 8), (cx - 16, y1 - 8)], fill=rgba(base))
        rect(d, cx - 14, y0 + 2, cx + 14, y0 + 12, claro)
        rect(d, cx - 8, y1 - 12, cx + 8, y1 - 4, oscuro)
        for lado in (-1, 1):
            for i in range(3):
                px = cx + lado * (10 + i * 10)
                d.line([(px, y0 + 14), (px + lado * 6, y0 + 26), (px + lado * 10, y1 + 4)], fill=rgba(claro), width=5)
                rect(d, px + lado * 8, y1 + 2, px + lado * 13, y1 + 7, oscuro)
    else:  # superfortaleza
        d.polygon([(cx - 12, y0 + 2), (cx + 12, y0 + 2), (x1, y0 + 22), (x1 - 12, y1 - 10),
                   (cx + 10, y1 + 2), (cx - 10, y1 + 2), (x0 + 12, y1 - 10), (x0, y0 + 22)], fill=rgba(base))
        rect(d, cx - 8, y0, cx + 8, y1 - 8, claro)
        rect(d, x0 + 14, y0 + 20, x1 - 14, y0 + 26, oscuro)
        rect(d, cx - 5, y1 - 12, cx + 5, y1 - 2, oscuro)


def pieza(d, cx, cy, c, oscuro, claro, roto=False):
    hw, hh = c['w'], c['h']
    rect(d, cx - hw, cy - hh, cx + hw, cy + hh, oscuro)
    if roto:
        d.line([(cx - hw, cy - hh), (cx + hw, cy + hh)], fill=rgba(claro), width=2)
        d.line([(cx + hw, cy - hh), (cx - hw, cy + hh)], fill=rgba(claro), width=2)
    else:
        rect(d, cx - hw + 2, cy - hh + 2, cx + hw - 2, cy + hh - 2, claro)
        if c.get('blindaje'):
            marco(d, cx - hw, cy - hh, cx + hw, cy + hh, '#ffffff')


def debil(d, cx, cy, p, color):
    x, y = cx + p['dx'] * 2, cy + p['dy'] * 2
    hw, hh = p['w'], p['h']
    marco(d, x - hw, y - hh, x + hw, y + hh, color)
    rect(d, x - 2, y - 2, x + 2, y + 2, color)


def fractura_critica(d, cx, cy, id_jefe):
    """Brecha térmica con un pequeño vacío transparente para leer el daño desde lejos."""
    puntos = [(cx + x, cy + y) for x, y in FRACTURAS_CRITICAS[id_jefe]]
    d.line(puntos, fill=rgba('#401612'), width=6)
    d.line(puntos, fill=rgba('#ffb45a'), width=2)
    x, y = puntos[len(puntos) // 2]
    d.rectangle((x - 1, y - 1, x + 1, y + 1), fill=(0, 0, 0, 0))


def despliegue_poseidon(d, cx, y0, cuadro, claro, acento):
    """Muestra las placas laterales abriéndose; el cañón destructible se dibuja en tiempo real."""
    for lado in (-1, 1):
        raiz = cx + lado * 27
        punta = cx + lado * (34 + cuadro * 3)
        d.polygon([(raiz, y0 + 31), (raiz + lado * 12, y0 + 25),
                   (punta, y0 + 35), (punta - lado * 4, y0 + 47),
                   (raiz + lado * 3, y0 + 45)], fill=rgba('#193345'))
        d.line([(raiz + lado * 2, y0 + 34), (punta - lado * 2, y0 + 38)],
               fill=rgba(claro), width=2)
        rect(d, punta - 2, y0 + 35, punta + 2, y0 + 39, acento)


def pintar_estado(definicion, estado, cuadro, ruta, id_jefe):
    anim = definicion['animaciones'][estado]
    ancho = CELDA * anim['cuadros']
    img = Image.new('RGBA', (ancho, CELDA), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    base, oscuro, claro, acento = colores(definicion, estado, id_jefe)
    w, h = definicion['tamano']['w'], definicion['tamano']['h']
    poseidon = id_jefe == 'b01-poseidon'
    for i in range(anim['cuadros']):
        ox = i * CELDA + CELDA / 2
        x0, x1, y0, y1 = ox - w, ox + w, CELDA / 2 - h, CELDA / 2 + h
        if estado in ('esperando', 'eliminacion'):
            rect(d, x0 + 10, y0 + 14, x1 - 10, y1 - 12, oscuro)
            continue
        casco(d, x0, y0, x1, y1, base, oscuro, claro, definicion['tipo'])
        if poseidon and estado == 'transformacion':
            despliegue_poseidon(d, ox, y0, i, claro, acento)
        if estado == 'destruccion':
            for c in definicion['componentes']:
                pieza(d, ox + c['dx'] * 2, CELDA / 2 + c['dy'] * 2, c, oscuro, claro, roto=True)
            d.line([(x0, y0), (x1, y1)], fill=rgba(acento), width=4)
        elif not poseidon:
            for c in definicion['componentes']:
                if c.get('apareceEnFase', 0) > 0 and estado in ('entrada', 'presentacion'):
                    continue
                pieza(d, ox + c['dx'] * 2, CELDA / 2 + c['dy'] * 2, c, oscuro, claro)
            for p in definicion.get('puntosDebiles', []):
                if estado in ('danoCritico', 'transformacion', 'transicionFase'):
                    debil(d, ox, CELDA / 2, p, acento)
        if not poseidon and estado in ('danoCritico', 'derrota'):
            fractura_critica(d, ox, CELDA / 2, id_jefe)
        # Detalle de motor y de fase: oscilación mínima entre cuadros, sin parpadeos agresivos.
        color = acento if (cuadro + (i if poseidon else 0)) % 2 == 0 else claro
        rect(d, x0 + 12, y1 - 8, x0 + 26, y1 - 3, color)
        rect(d, x1 - 26, y1 - 8, x1 - 12, y1 - 3, color)
        if estado in ('presentacion', 'preparacion', 'transicionFase', 'transformacion'):
            if poseidon:
                for dx in (-53, 53):
                    rect(d, ox + dx - 5, y0 + 15, ox + dx + 5, y0 + 17, color)
            else:
                rect(d, x0, y0 - 8, x1, y0 - 5, acento)
        if estado in ('recompensa', 'finalizacionNivel'):
            d.line([(ox, y0 - 14), (ox, y0 + 14)], fill=rgba(acento), width=4)
            d.line([(ox - 14, y0), (ox + 14, y0)], fill=rgba(acento), width=4)
        if estado == 'advertencia':
            rect(d, ox - 3, y0 - 18, ox + 3, y0 - 10, acento)
    img.save(ruta)


def pintar_capas(definicion, ruta_carpeta, id_jefe):
    """Una imagen por capa: el dibujo compone escudo, núcleo y daño sobre la silueta de estado."""
    w, h = definicion['tamano']['w'], definicion['tamano']['h']
    x0, x1 = CELDA / 2 - w, CELDA / 2 + w
    y0, y1 = CELDA / 2 - h, CELDA / 2 + h
    base, oscuro, claro, acento = colores(definicion, 'combate', id_jefe)
    for nombre, anim in definicion['animaciones'].items():
        if not nombre.startswith('capa'):
            continue
        capa = nombre[4].lower() + nombre[5:]
        img = Image.new('RGBA', (CELDA * anim['cuadros'], CELDA), (0, 0, 0, 0))
        d = ImageDraw.Draw(img)
        for i in range(anim['cuadros']):
            ox = i * CELDA + CELDA / 2
            if capa == 'casco':
                casco(d, ox - w, y0, ox + w, y1, base, oscuro, claro, definicion['tipo'])
            elif capa == 'torretas':
                for c in definicion['componentes']:
                    if c['sprite'] in ('turrets', 'components'):
                        pieza(d, ox + c['dx'] * 2, CELDA / 2 + c['dy'] * 2, c, oscuro, claro)
            elif capa == 'motores':
                for c in definicion['componentes']:
                    if c['sprite'] == 'engines':
                        pieza(d, ox + c['dx'] * 2, CELDA / 2 + c['dy'] * 2, c, oscuro, claro)
            elif capa == 'nucleo':
                for p in definicion.get('puntosDebiles', []):
                    debil(d, ox, CELDA / 2, p, acento)
            elif capa == 'escudo':
                marco(d, ox - w - 8, y0 - 8, ox + w + 8, y1 + 8, '#8fe8ff')
                if i:
                    rect(d, ox - w - 8, y0 - 8, ox + w + 8, y0 - 5, '#ffffff')
            else:  # danos
                for c in definicion['componentes'][: max(2, len(definicion['componentes']) // 3)]:
                    cx, cy = ox + c['dx'] * 2, CELDA / 2 + c['dy'] * 2
                    rect(d, cx - 4, cy - 3, cx + 4, cy + 1, '#2a1a16')
                    rect(d, cx - 2, cy + 1, cx + 3, cy + 4, '#ff8a3a')
        img.save(ruta_carpeta / anim['archivo'])


def pintar_compartido():
    carpeta = RAIZ / 'shared'
    definicion = json.loads((carpeta / 'animations.json').read_text())
    for pieza_nombre, anim in definicion['animaciones'].items():
        img = Image.new('RGBA', (32 * anim['cuadros'], 32), (0, 0, 0, 0))
        d = ImageDraw.Draw(img)
        for i in range(anim['cuadros']):
            ox = i * 32 + 16
            color = '#d9e7f0' if i % 2 == 0 else '#ffd45a'
            if pieza_nombre == 'body':
                rect(d, ox - 12, 6, ox + 12, 26, '#5a6b7a')
                rect(d, ox - 7, 10, ox + 7, 22, color)
            elif pieza_nombre == 'turrets':
                rect(d, ox - 10, 13, ox + 10, 22, '#4c5764')
                rect(d, ox - 3, 7, ox + 3, 18, color)
            elif pieza_nombre == 'engines':
                rect(d, ox - 11, 10, ox + 11, 23, '#3a4450')
                rect(d, ox - 6, 13, ox + 6, 20, color)
            elif pieza_nombre == 'core':
                d.polygon([(ox, 5), (ox + 10, 16), (ox, 27), (ox - 10, 16)], fill=rgba(color))
            elif pieza_nombre in ('shield', 'armor'):
                marco(d, ox - 12, 4, ox + 12, 28, '#8fe8ff' if pieza_nombre == 'shield' else '#d9e7f0')
                if pieza_nombre == 'armor':
                    rect(d, ox - 8, 8, ox + 8, 24, '#4c5764')
            elif pieza_nombre == 'warning':
                d.polygon([(ox, 3), (ox + 13, 28), (ox - 13, 28)], fill=rgba('#ffcf5a'))
                rect(d, ox - 1, 11, ox + 1, 20, '#401612')
                rect(d, ox - 1, 23, ox + 1, 25, '#401612')
            elif pieza_nombre == 'energy':
                d.polygon([(ox, 4), (ox + 11, 16), (ox, 28), (ox - 11, 16)], fill=rgba(color))
                rect(d, ox - 3, 12, ox + 3, 20, '#ffffff')
            elif pieza_nombre == 'debris':
                d.polygon([(ox - 12, 7), (ox + 4, 4), (ox + 12, 15), (ox - 2, 27), (ox - 11, 20)], fill=rgba('#48545f'))
                rect(d, ox - 4, 11, ox + 2, 16, color)
            else:
                rect(d, ox - 9, 8, ox + 9, 24, '#48545f')
                rect(d, ox - 4, 12, ox + 4, 20, color)
        img.save(carpeta / (pieza_nombre + '.png'))


# Nombres del pedido que no son animaciones: alias de las capas y estados ya generados. No se añaden a `animations.json`
# para no duplicar cuadros ni cambiar el orden de dibujo; el README de `bosses/` documenta la correspondencia.
ALIAS = {
    'body.png': 'capa-casco.png',
    'armor.png': 'capa-escudo.png',
    'components.png': 'capa-torretas.png',
    'turrets.png': 'capa-torretas.png',
    'engines.png': 'capa-motores.png',
    'core.png': 'capa-nucleo.png',
    'damaged.png': 'danoCritico.png',
    'critical.png': 'danoCritico.png',
    'transformation.png': 'transformacion.png',
    'destruction.png': 'destruccion.png',
}


def pintar_alias(carpeta):
    for alias, origen in ALIAS.items():
        shutil.copyfile(carpeta / origen, carpeta / alias)


def main():
    parser = argparse.ArgumentParser(description='Genera las hojas de jefes principales.')
    parser.add_argument('jefe', nargs='?', choices=ORIGINAL)
    args = parser.parse_args()
    for carpeta in sorted(RAIZ.iterdir()):
        if not carpeta.is_dir() or carpeta.name in ('originals', 'shared'):
            continue
        if args.jefe and carpeta.name != args.jefe:
            continue
        definicion = json.loads((carpeta / 'definition.json').read_text())
        for estado in definicion['estados']:
            anim = definicion['animaciones'][estado]
            pintar_estado(definicion, estado, 0, carpeta / anim['archivo'], definicion['id'])
        pintar_capas(definicion, carpeta, definicion['id'])
        pintar_alias(carpeta)
    if args.jefe is None:
        pintar_compartido()
    print('Etapa 14: PNG generados en ' + str(RAIZ))


if __name__ == '__main__':
    main()
