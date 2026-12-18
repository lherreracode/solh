# Escenarios desérticos (etapa 11, corrección)

Fondos de los niveles 11 a 15. Los niveles 11, 12, 13 y 15 derivan de las tiras del ZIP de la etapa 11; el nivel 14 usa la lámina AI del complemento (`level-14.png`, 469×1004) escalada a 480×1027 conservando la proporción. La antigua variante procedural sigue disponible como alternativa en `originals/level-14-reserva.png` y `level-14/background-reserva.png` (480×1370). Las láminas originales se conservan sin cambios en `originals/`. Cada `level-N/` tiene su fondo, referencias de 480×640/1280/2560, su definición, su máscara documentada y sus decoraciones. Las baldosas transparentes están en `shared/`.

| Nivel | Escenario | Lámina | Paleta |
|---|---|---|---|
| 11 | Dunas | etapa11-dunas.png | #8a5a2b → #e8c27a |
| 12 | Oasis | etapa11-oasis.png | #1d6f7a → #8fe0d0 |
| 13 | Cañones | etapa11-canones.png | #7a2f1a → #d98a4a |
| 14 | Tormenta de arena | level-14.png (complemento AI) | #4a2a1a → #a06a3a |
| 15 | El gigante del desierto | etapa11-fortaleza.png | #3a3a3a → #8a8a7a |

La dirección artística es pixel art de 16 bits en vista cenital; no hay horizonte, textos ni enemigos en los fondos. Las texturas de arena, dunas, rocas, caminos y agua se animan por código.

## Objeto del complemento (`atlas/`)

`objects.png` y `manifest.json` contienen 45 recortes individuales de `dunes.png` (6), `ruins.png` (19), `cliffs.png` (6) y `buildings.png` (14). El manifiesto guarda coordenadas, dimensiones, categoría, escala y punto de anclaje de cada recorte, además de la distribución determinista en los niveles 11–15 (5, 8, 7, 6 y 7 objetos). La transparencia es real (alfa 0/255); se eliminaron 37 motas sueltas y se rellenaron 679 microhuecos, conservando los vanos grandes de ventanas y arcos. Todos los objetos son **decorativos**: `destructible: false`, `colision: false`; no crean entidades ni alteran la simulación. Se dibujan con una semilla visual derivada de `def.semilla`, nunca con `j.rng`.

## Tormenta del nivel 14

La imagen AI ya incluye polvo, así que la capa procedural se redujo a 62 motas, opacidad de velo 0,15 y opacidad de partículas 0,18 (antes 90 / 0,24 / 0,28). Sigue siendo una capa visual independiente: lluvia, polvo, rayos y reflectores no tocan controles, trayectorias, colisiones, premios ni puntuación, y los proyectiles se dibujan por encima. La intensidad se normaliza al final real del nivel (`mapa.largo`, 2930 px), no a 4200, para que la fase «intensa» sí aparezca en partida.

La continuidad vertical se consigue alternando la imagen y su reflejo (empalme exacto borde con borde). Además se suavizaron la franja de más detalle (fila 898) y el mayor desnivel de brillo (fila 1026): el salto máximo entre filas bajó de 10,48 a 5,89.

## Regeneración

- `node pruebas/navegador.mjs herramienta:etapa11-correccion` regenera de forma idempotente el fondo del 14, la reserva, el atlas, el manifiesto y los JSON de los cinco niveles.
- `node pruebas/navegador.mjs herramienta:etapa11` solo regenera los niveles 11, 12, 13 y 15; **no** sobrescribe el nivel 14.

`extra-ruinas.png` se conserva como lámina opcional y no se integra al fondo final por ser opaca. Las celdas lógicas de `ui/piloto/niveles.js` siguen siendo la máscara de juego; los archivos `terrain.json` solo documentan las máscaras del capítulo.
