#!/usr/bin/env python3
"""Recortes trazables de la corrección 02. Requiere Pillow."""
from collections import deque
from pathlib import Path
import json
from PIL import Image, ImageChops, ImageDraw

RAIZ = Path(__file__).resolve().parents[1]
ORIGEN = RAIZ / 'recursos/originales/maritimos'
CENTROS_DANO = {
    'patrol-boat': [(155,267),(269,269)], 'torpedo-boat': [(213,249),(461,248)],
    'corvette': [(245,269),(356,267)], 'submarine': [(194,361),(579,361)],
    'cruiser': [(399,205),(556,205)],
}
DESTINO = RAIZ / 'ui/piloto/sprites/enemies/naval'
CELDA = 128
# Coordenadas de inspección a media resolución, sobre recuadros individuales.
# La referencia de corbeta alternativa se conserva, sin mezclar sus proporciones.
MODELOS = {
    'patrol-boat': ('patrullera', 33, {
        'normal': [(28,5,96,173), (353,7,417,170), (672,5,735,169)],
        'izquierda': [(122,8,217,167), (221,9,330,156)],
        'derecha': [(441,13,548,156), (550,9,639,166)],
        'dano': [(121,185,201,349), (227,185,304,350)],
        'destruccion': [(643,180,756,354)],
    }),
    'torpedo-boat': ('torpedera', 38, {
        'normal': [(15,4,83,166), (682,3,763,166)],
        'izquierda': [(98,8,174,165), (191,8,278,165)],
        'derecha': [(484,5,578,167), (584,6,676,166)],
        'dano': [(176,178,253,335), (426,177,506,334)],
        'destruccion': [(598,343,757,500)],
    }),
    'corvette': ('corbeta', 60, {
        'normal': [(152,10,226,156), (382,10,457,158)],
        'izquierda': [(256,11,344,151)],
        'derecha': [(494,9,583,153), (617,9,715,153)],
        'dano': [(211,198,290,342), (321,197,402,343)],
        'destruccion': [(402,349,560,506)],
    }),
    'submarine': ('submarino', 60, {
        'normal': [(17,6,75,102), (93,6,155,103), (169,5,228,105)],
        'emergiendo': [(17,206,77,303), (94,207,155,306), (169,207,232,309)],
        'sumergiendose': [(19,112,74,201), (93,112,153,202), (170,111,232,204)],
        'dano': [(160,315,224,408), (531,314,606,414)],
        'destruccion': [(250,412,359,511)],
    }),
    'cruiser': ('crucero', 110, {
        'normal': [(138,4,193,129), (212,2,275,129)],
        'izquierda': [(509,0,588,128), (586,0,660,130)],
        'derecha': [(355,0,428,127), (433,0,513,130)],
        'dano': [(365,136,435,276), (524,136,592,276)],
        'destruccion': [(641,281,754,442)],
    }),
}


def casco(imagen):
    """Recupera el casco por su contorno oscuro y cierra huecos internos.

    Las celdas elegidas tienen el contorno del casco oscuro. La espuma exterior
    es más clara o azul; los huecos interiores conservan metal, luces y daños.
    """
    im = imagen.copy()
    w, h = im.size
    pixeles = list(im.getdata())
    candidatos = bytearray(
        a >= 220 and (r >= b - 24 or (b < 81 and r >= 12))
        for r, g, b, a in pixeles
    )
    grupos = []
    for idx in range(w * h):
        if not candidatos[idx]:
            continue
        candidatos[idx] = 0
        pendientes = deque([idx])
        cuerpo = [idx]
        while pendientes:
            i = pendientes.popleft()
            x = i % w
            for j, valido in ((i-1,x>0),(i+1,x<w-1),(i-w,i>=w),(i+w,i<w*(h-1))):
                if valido and candidatos[j]:
                    candidatos[j] = 0
                    pendientes.append(j)
                    cuerpo.append(j)
        grupos.append(cuerpo)
    principal = max(grupos, key=len)
    assert len(principal) > 100, 'casco sin contorno recuperable'
    filas = {}
    for i in principal:
        y, x = divmod(i, w)
        filas.setdefault(y, []).append(x)
    alfa = Image.new('L', im.size)
    pincel = ImageDraw.Draw(alfa)
    for y, xs in filas.items():
        pincel.line((min(xs), y, max(xs), y), fill=255)
    im.putalpha(alfa)
    return im.crop(alfa.getbbox())


def efecto(im):
    a = im.getchannel('A').point(lambda v: 255 if v >= 235 else 0)
    im.putalpha(a)
    return im.crop(a.getbbox())


def atlas(carpeta, origen, alto, estados):
    base = DESTINO / carpeta
    base.mkdir(parents=True, exist_ok=True)
    hoja = Image.new('RGBA', (CELDA * max(map(len, estados.values())), CELDA * len(estados)))
    frames = {}
    fuente = Image.open(ORIGEN / (origen + '.png')).convert('RGBA')
    escala = None
    plantilla = None
    for fila, (estado, zonas) in enumerate(estados.items()):
        datos = {'fila': fila, 'cuadros': len(zonas), 'usar': list(range(len(zonas))),
                 'pasosPorCuadro': 10 if estado == 'destruccion' else 7,
                 'ciclo': estado in ('normal', 'izquierda', 'derecha'), 'origen': []}
        for i, zona in enumerate(zonas):
            xyxy = tuple(v * 2 for v in zona)
            recorte = fuente.crop(xyxy)
            if estado in ('emergiendo', 'sumergiendose', 'dano'):
                # El agua comparte el contorno oscuro de parte de estas celdas.
                # Se aplica la silueta limpia del mismo submarino, inscrita en
                # los carriles de la proa y la popa de cada cuadro.
                centros = {'emergiendo': [(45,255),(124,257),(199,257)],
                           'sumergiendose': [(45,157),(124,157),(199,157)]}
                cx, cy = (CENTROS_DANO[carpeta] if estado == 'dano' else centros[estado])[i]
                mascara = plantilla
                if estado == 'dano' and carpeta == 'cruiser':
                    mascara = plantilla.resize((plantilla.width, round(plantilla.height * 1.10)))
                w, h = mascara.size
                origen_x, origen_y = 2*cx-w//2, 2*cy-h//2
                xyxy = (origen_x, origen_y, origen_x+w, origen_y+h)
                limpio = fuente.crop(xyxy)
                alfa = limpio.getchannel('A').point(lambda v: 255 if v >= 214 else 0)
                limpio.putalpha(ImageChops.multiply(alfa, mascara))
            else:
                limpio = efecto(recorte) if estado == 'destruccion' else casco(recorte)
            if estado == 'normal' and i == 0:
                plantilla = limpio.getchannel('A')
            if escala is None:
                escala = alto / limpio.height
            factor = min(escala, (CELDA - 4) / max(limpio.size))
            if carpeta == 'cruiser' and estado == 'dano':
                factor /= 1.10
            dims = tuple(max(1, round(v*factor)) for v in limpio.size)
            cuadro = limpio.resize(dims, Image.Resampling.LANCZOS)
            cuadro.putalpha(cuadro.getchannel('A').point(lambda v: 255 if v >= 144 else 0))
            pos = (i*CELDA+(CELDA-dims[0])//2,fila*CELDA+(CELDA-dims[1])//2)
            assert cuadro.getchannel('A').getbbox(), (carpeta, estado, i)
            hoja.paste(cuadro, pos)
            datos['origen'].append({'recorte_xyxy': xyxy, 'dimension_casco_px': dims})
        frames[estado] = datos
    hoja.save(base / 'body.png', optimize=True)
    (base / 'animations.json').write_text(json.dumps(
        {'version': 1, 'fuente': 'recursos/originales/maritimos/'+origen+'.png',
         'celda': CELDA, 'ancla': [64,64], 'animaciones': frames},
        indent=2, ensure_ascii=False)+'\n')


if __name__ == '__main__':
    for key, datos in MODELOS.items():
        atlas(key, *datos)
