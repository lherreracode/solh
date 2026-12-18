# Efectos visuales (etapa 7)

Hojas generadas con `herramientas/recortar.js` y `herramientas/etapa7.json` a partir de las dos láminas de `hlpiloto/7/`:

| Original | Dónde está | Contenido |
|---|---|---|
| `7.png` | `recursos/originales/etapa7-explosiones.png` | 1536×1024, RGBA. Explosiones, humo, energía, anillos, chorros, restos, chispas. |
| `7-2.png` | `recursos/originales/etapa7-particulas.png` | 1536×1024, RGBA. Explosiones chicas y medianas, energía, anillos, piedras, tierra, estrellas, humo, fuego, fogonazos, estelas, impactos. |

Los originales se guardan sin cambios en `recursos/originales/` y **no** en `originals/` dentro de esta carpeta, como decía el pedido: así no entran en el `.deb` (2 × 2 MB que el juego no usa). Es el mismo criterio de las etapas 1 a 6. `77.png`, de la misma carpeta, es la lámina del avión de la etapa 1 y no se usó acá.

## Problemas de las láminas

- **No tienen fondo transparente.** Cada fila trae un **halo de color semitransparente** (naranja, gris, azul o violeta). En `7-2.png` solo 245 píxeles tienen alfa 0. Se descarta todo lo que tiene alfa menor que 140 (80 en los anillos, que son tenues). Por eso se pierden los últimos cuadros más tenues de algunas filas, cuando el efecto se disipa.
- **No hay cuadrícula.** Los cuadros que se disipan en motas sueltas se separaron con cortes por columna elegidos a mano, verificados con los huecos de cada fila (`perfil` en la herramienta) y con las láminas de control `docs/capturas/recorte-e*.png` y `recorte-p*.png`.
- La fila de anillos azules de `7.png` no se pudo recortar: es demasiado tenue sobre su halo. Se usó la de `7-2.png`.

## Hojas

Una sola escala para las dos láminas (0,438: la explosión grande de 146 px queda en 64 px, es decir 32 lógicos). El dibujo agranda o achica según la entidad. El alfa va **en 4 escalones** (gradiente escalonado de pixel art).

| Archivo | Animaciones (cuadros) | Origen |
|---|---|---|
| `explosions/small.png` | chica (8) | 7.png fila 1 |
| `explosions/medium.png` | mediana (6) | 7-2.png fila 2 |
| `explosions/large.png` | grande (11) | 7.png fila 2 |
| `explosions/bomber.png` | bombardero (7) | 7-2.png fila 2 |
| `explosions/special.png` | especialAzul (6), especialVioleta (6), plasmaAzul (7), plasmaVioleta (8) | 7.png fila 3, 7-2.png fila 3 |
| `impacts/small.png` | impactoChico (8), impactoChicoB (8) | 7-2.png fila 1 |
| `impacts/metal.png` | impactoMetal (8) | 7.png fila 8 |
| `impacts/energy.png` | impactoEnergia (7), impactoSuelo (8) | 7-2.png filas 6 y 11 |
| `smoke/white.png` | humoBlanco (8) | 7.png fila 1 |
| `smoke/gray.png` | humoGris (8) | 7-2.png fila 8 |
| `smoke/black.png` | humoNegro (5) | 7.png fila 7 (humo oscuro con fuego en la base) |
| `fire/flame.png` | llama (8), chorro (5), chorroAzul (5) | 7-2.png fila 8, 7.png fila 5 |
| `fire/sparks.png` | chispas (7) | 7.png fila 6 |
| `particles/debris.png` | restos (7), restosB (8) | 7.png fila 6, 7-2.png fila 5 |
| `particles/dust.png` | tierra (7), piedras (8) | 7-2.png filas 6 y 5 |
| `particles/bubbles.png` | burbujas (8) | ImageGen, hoja pixel art transparente para la explosión submarina |
| `energy/shockwave.png` | ondaNaranja (6), ondaAzul (5), ondaNaranjaB (4) | 7-2.png fila 4, 7.png fila 4 |
| `energy/flash.png` | estrellas (9), brillos (9), destellos (6) | 7-2.png fila 7, 7.png fila 8 |
| `energy/invulnerability.png` | escudo (7, cíclico) | 7.png fila 7 |
| `animations.json` | archivo, celda, fila, cuadros, pasos por cuadro y ciclo de cada animación | generado |
| `preview.png` | todas las animaciones | generado por el laboratorio |

## Láminas nuevas

Las fuentes generadas de la etapa 7 están en `hlpiloto/7/`. Las hojas del juego se recortaron por cuadro y se empaquetaron en una fila de celdas con margen transparente. Se descartó el halo de baja opacidad, especialmente en la descarga eléctrica. Las partículas procedurales se conservan como respaldo.

| Archivo | Cuadros | Uso |
|---|---:|---|
| `explosions/boss.png` | 12 | Explosión central al destruir un jefe |
| `explosions/underwater.png` | 8 | Columna de agua al destruir un submarino |
| `particles/sand.png` | 8 | Polvo de las explosiones sobre arena |
| `particles/water.png` | 8 | Salpicadura de las explosiones sobre agua |
| `particles/bubbles.png` | 8 | Burbujas de la explosión submarina |
| `energy/electric.png` | 6 | Impactos energéticos |

Siguen pendientes los últimos cuadros tenues de algunas hojas antiguas y la validación visual en SOLH.

Las filas de fogonazos (7-2.png fila 9) y estelas (fila 10) corresponden a la etapa 6 (`weapons/effects/muzzle-flash.png` y `trails.png`). En la primera pasada de la herramienta dieron la cantidad de cuadros esperada (zonas `p9-*` y `p10-*`, después quitadas de la configuración), pero **no se procesaron ni se usan todavía**: quedan para cuando se apruebe reemplazar los fogonazos procedurales.
