#!/usr/bin/env python3
"""Recorta las ocho hojas generadas de la ampliación marítima de LH Piloto."""
from pathlib import Path
import hashlib
import json
from PIL import Image

RAIZ = Path(__file__).resolve().parents[1]
FUENTES = RAIZ / 'recursos/originales/maritimos/ampliacion'
DESTINO = RAIZ / 'ui/piloto/sprites/enemies/naval'
CELDA = 128
CASCOS = {
    'patrol-boat': 33, 'torpedo-boat': 38, 'corvette': 60,
    'submarine': 60, 'destroyer': 86, 'cruiser': 110,
}
DANOS = ('impactoBabor', 'impactoEstribor', 'impactoCentro', 'critico')
EFECTOS = ('estela', 'espuma', 'burbujas', 'ondas', 'restos')


def medidas(im, columnas, filas):
    """Separa filas y celdas por la proyección del alfa de la fuente."""
    alfa = im.getchannel('A').point(lambda a: 255 if a >= 90 else 0)

    def tramos(lienzo, horizontal, minimo):
        largo = lienzo.width if horizontal else lienzo.height
        cortes = []
        primero = None
        for i in range(largo + 1):
            recorte = (i, 0, i+1, lienzo.height) if horizontal else (0, i, lienzo.width, i+1)
            hay = i < largo and lienzo.crop(recorte).getbbox()
            if hay and primero is None:
                primero = i
            if not hay and primero is not None:
                if i - primero >= minimo:
                    cortes.append((primero, i))
                primero = None
        return cortes

    verticales = [(0, alfa.height)] if filas == 1 else tramos(alfa, False, 9)
    if len(verticales) != filas:
        raise ValueError(f'Se esperaban {filas} filas separadas, llegaron {len(verticales)}')
    celdas = []
    for y0, y1 in verticales:
        fila = alfa.crop((0, y0, alfa.width, y1))
        horizontales = tramos(fila, True, 6)
        if len(horizontales) != columnas:
            raise ValueError(f'Se esperaban {columnas} cuadros por fila, llegaron {len(horizontales)}')
        for x0, x1 in horizontales:
            recorte = (x0, y0, x1, y1)
            b = alfa.crop(recorte).getbbox()
            celdas.append((x0+b[0], y0+b[1], x0+b[2], y0+b[3]))
    return celdas


def guardar(nombre, carpeta, columnas, filas, grupos, alto=None):
    ruta = FUENTES / f'{nombre}.png'
    im = Image.open(ruta).convert('RGBA')
    if nombre == 'efectos':
        limites = (0, 440, 900, 1230, 1700, im.width)
        cuadros = []
        for x0, x1 in zip(limites, limites[1:]):
            alfa = im.crop((x0, 0, x1, im.height)).getchannel('A')
            b = alfa.point(lambda a: 255 if a >= 90 else 0).getbbox()
            cuadros.append((x0+b[0], b[1], x0+b[2], b[3]))
    else:
        cuadros = medidas(im, columnas, filas)
    assert len(cuadros) == sum(cantidad for _, cantidad, _, _ in grupos)
    destino = DESTINO / carpeta
    destino.mkdir(parents=True, exist_ok=True)
    atlas = Image.new('RGBA', (CELDA*max(cantidad for _, cantidad, _, _ in grupos), CELDA*len(grupos)))
    factor = alto / max(y1-y0 for _,y0,_,y1 in cuadros[:7]) if alto else None
    animaciones = {}
    usados = set()
    indice = 0
    for fila, (estado, cantidad, pasos, ciclo) in enumerate(grupos):
        registro = {'archivo': f'ampliacion-{nombre}.png', 'fila': fila, 'cuadros': cantidad,
                    'usar': list(range(cantidad)), 'pasosPorCuadro': pasos, 'ciclo': ciclo, 'origen': []}
        for i in range(cantidad):
            caja = cuadros[indice]
            indice += 1
            celda = im.crop(caja)
            proporcion = factor if factor else 50/max(celda.size)
            dims = tuple(max(1, round(d*proporcion)) for d in celda.size)
            if max(dims) >= CELDA:
                raise ValueError(f'{nombre}/{estado}: excede el tamaño de celda, {dims}')
            celda = celda.resize(dims, Image.Resampling.LANCZOS)
            celda.putalpha(celda.getchannel('A').point(lambda a: 255 if a >= 128 else 0))
            if not celda.getbbox():
                raise ValueError(f'{nombre}/{estado}: recorte vacío')
            firma = hashlib.sha256(Image.alpha_composite(Image.new('RGBA', celda.size), celda).tobytes()).hexdigest()
            if firma in usados:
                raise ValueError(f'{nombre}/{estado}: recorte duplicado')
            usados.add(firma)
            y = (CELDA-dims[1])//2
            if estado == 'hundimiento':
                y = (CELDA+alto)//2-dims[1]
            atlas.paste(celda, (i*CELDA+(CELDA-dims[0])//2, fila*CELDA+y))
            registro['origen'].append({'fuente': ruta.relative_to(RAIZ).as_posix(),
                                      'recorte_xyxy': caja, 'dimensiones_px': dims})
        animaciones[estado] = registro
    atlas.save(destino / f'ampliacion-{nombre}.png', optimize=True)
    (destino / f'ampliacion-{nombre}.json').write_text(json.dumps({
        'version': 1, 'celda': CELDA, 'ancla': [64,64], 'animaciones': animaciones,
    }, indent=2, ensure_ascii=False)+'\n')
    return len(cuadros)


if __name__ == '__main__':
    total = 0
    for nombre, alto in CASCOS.items():
        es_destructor = nombre == 'destroyer'
        grupos = [(anim, 1, 6, False) for anim in DANOS]
        grupos += [('propulsion', 3, 9, True), ('hundimiento', 4 if es_destructor else 5, 24, False)]
        if es_destructor:
            grupos.append(('derecha', 1, 7, True))
        total += guardar(nombre, nombre, 4, 3, grupos, alto)
    total += guardar('transiciones', 'submarine', 3, 2,
                     [('preparando', 3, 23, False), ('preparandoInmersion', 3, 8, False)], 60)
    total += guardar('efectos', 'effects', 5, 1, [(anim,1,1,False) for anim in EFECTOS])
    assert total == 83
    print(f'{total} cuadros recortados')
