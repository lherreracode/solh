# Cazas enemigos (etapa 3)

Generado con `node pruebas/navegador.mjs herramienta:recortar config=etapa3.json` a partir de `recursos/originales/etapa3-cazas.png` (el original no se empaqueta). Los siete modelos de esa lámina tienen celdas de 48×48. Cada carpeta contiene `aircraft.png` y `animations.json`.

| Carpeta | Tipo en el juego | Fila de la lámina | Estado |
|---|---|---|---|
| `light/` | caza | 1 | ✔ verde |
| `red/` | rojo | 2 | ✔ rojo |
| `heavy/` | pesado | 3 | ✔ gris (no se ve doble motor) |
| `interceptor/` | interceptor | 4 | ✔ azul (la lámina trae estrellas blancas: insignia real) |
| `assault/` | ataque | 5 | ⚠ beige con círculos rojos (el pedido decía naranja y marrón; insignia real) |
| `elite/` | élite | 6 | ⚠ negro y rojo (el pedido decía negro y violeta) |
| `experimental/` | experimental | 7 | ⚠ plateado con círculos rojos (el pedido decía blanco y violeta) |
| `nocturnal/` | nocturno | Lámina propia | ✔ Caza bimotor con cabina celeste y luces de punta de ala |

Las siete hojas de la primera lámina tienen vuelo (4), giro a la izquierda (3), giro a la derecha (3), daño crítico (1) y destrucción (5). La lámina trae los aviones con la nariz hacia arriba: se giran 180°. No hay cuadro de «impacto» (se usa el destello blanco) ni de «ataque» (se usa el vuelo). El humo del cuadro de daño queda hacia abajo al girar.

## Caza nocturno

La hoja independiente se conserva en `recursos/originales/etapa3-caza-nocturno.png`. El atlas usa celdas de 64×64, cuatro cuadros de vuelo, cuatro por giro, dos de daño y uno de explosión. El recorte usa el canal alfa de la lámina para separar el avión de la cuadrícula y gira los cuadros 180°. Se ajustó la escala de los giros para que el avión mantenga su tamaño aparente. Las imágenes de propulsión y disparo con estela quedan como referencia. En partida se usa el aviso de emboscada y los proyectiles del motor.

Para regenerar: `node pruebas/navegador.mjs herramienta:recortar config=etapa3-nocturno.json`.
