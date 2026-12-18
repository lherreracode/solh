# LH Piloto — Pedido de imágenes (lo que falta y lo que hay que corregir)

Juego arcade de aviones con vista desde arriba (scroll vertical), pixel art de 16 bits, original (inspirado en el género, sin copiar 1942 ni otros juegos).

## Reglas para TODAS las láminas

1. **Fondo totalmente transparente** (canal alfa real). Sin damero pintado, sin degradados, sin resplandor ni neblina alrededor de los sprites.
2. **Sin textos ni rótulos** dentro de la imagen (nada de «Vuelo normal (4 cuadros)»). Si hacen falta, en un archivo de texto aparte.
3. **Cuadrícula exacta**: cada cuadro en su celda, todas las celdas del mismo tamaño, con un margen transparente de al menos 4 px entre sprites (que no se toquen el humo ni las explosiones).
4. **Misma escala** dentro de cada lámina y entre láminas: el avión del jugador mide ~130 px de ancho en la lámina (luego se reduce a 40 px en el juego).
5. **Orientación**: el jugador y las escoltas con la **nariz hacia arriba**; los enemigos con la **nariz hacia abajo**. Nunca el mismo avión dado vuelta en una fila de «descenso».
6. **Sin sombras dibujadas debajo** (el juego las genera). Luz desde arriba a la izquierda.
7. **Sin insignias nacionales reales** (círculo rojo japonés, estrella blanca estadounidense, esvásticas, etc.): usar insignias inventadas (por ejemplo, un rombo naranja para los enemigos y el logo «LH» para el jugador).
8. **Hélice**: o dibujada en cada cuadro del avión, o aparte; no las dos cosas. Si va dibujada, la misma cantidad de palas en todas las láminas.
9. Cada cuadro limpio: sin garabatos, manchas ni restos de otros cuadros.
10. Entregar PNG de 1536×1024 (o el tamaño que se indique), uno por lámina, con un .txt que diga qué hay en cada fila.

## La mascota de LH (aplica a todas las etapas)

La mascota es un **personaje amarillo con gorra negra con «LH» en blanco, ojos grandes, remera negra** (`ui/piloto/sprites/lh-reposo.png`). Las láminas trajeron **otro personaje** (un aviador con casco de cuero y antiparras). Corregir en:
- El piloto dentro de la cabina (que se vea la gorra negra con «LH» desde arriba).
- El logo, la pantalla de título y los íconos de vidas del HUD.

## Etapa 1 — Avión del jugador (LH Classic) — correcciones

- **Descenso (4 cuadros)**: rehacer. Ahora el avión está dado vuelta (nariz y hélice hacia abajo). Debe tener la nariz hacia arriba y verse un poco más pequeño o achatado, como si bajara.
- **Vuelo normal, 4.º cuadro**: rehacer; tiene un garabato verde sobre el «LH» del ala derecha.
- **Inclinación leve** (nueva): 2 cuadros a la izquierda y 2 a la derecha, con un giro de ~15° (los actuales son de ~35° y sirven como «pronunciada»).
- **Hélice**: la lámina de hélice tiene 3 palas y el avión 2. Unificar (recomendado: dejarla dibujada en el avión y quitar la lámina de hélice, o hacer el avión sin hélice y una hélice aparte de 6 cuadros con la misma cantidad de palas).
- **Piloto en la cabina**: la mascota de LH (ver arriba).

## Etapa 2 — Escoltas — correcciones

- **Descenso (fila 5)**: rehacer, mismo error que en la etapa 1 (avión dado vuelta).
- **Aparición** (nuevo, opcional): 4 cuadros del avión apareciendo desde abajo (puede ser con estela o destello).
- **Fogonazo de disparo suelto** (nuevo): 2–3 cuadros de solo el fogonazo, sin avión, ~16×16 px en la lámina, para colocarlo en la boca del arma.

## Etapa 3 — Cazas enemigos — faltantes e inconsistencias

La lámina trae 7 modelos; se piden 8. Cada uno con su propia silueta (no el mismo avión con otro color).

| Modelo | Colores pedidos | Estado en la lámina actual |
|---|---|---|
| Caza ligero | verde militar | ✔ (fila 1) |
| Caza rojo (escuadrilla especial) | rojo | ✔ (fila 2), **quitar los círculos blancos** si representan una insignia |
| Caza pesado | gris metálico, doble motor, fuselaje ancho | ⚠ fila 3: gris, pero no se ve doble motor |
| Interceptor | azul oscuro, fuselaje estrecho | ⚠ fila 4: azul con **estrellas blancas (insignia real)**; cambiar la insignia |
| Caza de élite | **negro y violeta**, alas angulares | ✘ fila 6 es negro y rojo |
| Caza de ataque | naranja y marrón, fuselaje reforzado | ✘ falta (la fila 5 es beige con círculos rojos) |
| Caza nocturno | gris oscuro, **cabina iluminada**, alto contraste | ✘ falta |
| Caza experimental | **blanco y violeta**, motores experimentales | ✘ falta |

- Filas 5 y 7 tienen **círculos rojos (insignia japonesa)**: cambiar por insignias inventadas o reasignarlas a modelos de la lista.
- Por modelo: vuelo (4), inclinación izquierda (3), inclinación derecha (3), ataque/disparo (2), impacto (1, puede ser el avión en blanco), daño crítico con humo (2) y destrucción (6–8).
- Nariz hacia abajo en todos.

## Etapa 4 — Bombarderos — faltantes e inconsistencias

La lámina trae 4 modelos; el pedido pide 6. Celdas de 128×128, nariz hacia abajo.

| Código | Modelo | Colores y motores pedidos | Estado en la lámina |
|---|---|---|---|
| B-01 | Clásico | verde militar, **4 motores** | ⚠ fila 1: bimotor; **estrellas blancas** (insignia real) |
| B-02 | Pesado | gris metálico, **4 motores** reforzados, fuselaje ancho | ⚠ fila 2: bimotor, con calaveras |
| B-03 | Naval | azul y gris, 2 motores grandes | ⚠ fila 3: bien, pero con **estrellas blancas** |
| B-04 | Fortaleza | marrón y arena, **6 motores**, torretas visibles | ✘ falta |
| B-05 | Fantasma | **negro y violeta**, angular, 4 motores | ⚠ fila 4: negro y rojo, bimotor |
| B-06 | Titán | blanco metálico y rojo, **6 motores**, fuselaje experimental | ✘ falta |

- **Vuelo**: 2 cuadros, con la hélice animada o aparte. El 2.º cuadro actual tiene el ala izquierda cortada.
- **Inclinación**: 2 cuadros por lado, sin superponer. Ahora vienen de a dos, encimados.
- **Preparación de ataque**: 1 cuadro, con las torretas iluminadas.
- **Disparo**: 1 cuadro, con fogonazos en las torretas o las alas.
- **Daño**: 3 cuadros **del mismo tamaño que el vuelo**. Ahora vienen dibujados a la mitad.
- **Destrucción**: 6–8 cuadros.
- Para el minijefe («bombardero pesado» de 2 motores destructibles): cada motor sano y destruido.

## Etapa 5 — Terrestres y marítimos — faltantes e inconsistencias

La lámina de vehículos (la misma que `6.png`) trae 6 modelos y el juego usa 4. Los otros 8 se dibujan por código, de forma provisoria.

| Código | Modelo | Estado |
|---|---|---|
| G-01 | Torreta antiaérea (verde y gris, base circular) | ✘ falta |
| G-02 | Tanque ligero | ✔ fila 1; **quitar la estrella blanca** |
| G-03 | Tanque pesado | ✔ fila 2 |
| G-04 | Lanzamisiles | ⚠ fila 3: naranja; el pedido dice **arena** |
| G-05 | Búnker blindado | ✘ falta |
| G-06 | Batería antiaérea doble | ✘ falta |
| — | Jeep (fila 4) | sobra; no se usa |
| N-01 | Lancha patrullera | ⚠ fila 5: **espuma pegada al casco**; rehacer sin agua alrededor |
| N-02 | Lancha torpedera | ✘ falta |
| N-03 | Corbeta | ✘ falta |
| N-04 | Submarino | ✘ falta. Superficie y 3–4 cuadros sumergiéndose. |
| N-05 | Destructor | ⚠ fila 6: rojo; el pedido dice **gris metálico** |
| N-06 | Crucero blindado | ✘ falta |

- **Torretas aparte:** en `turret.png`, con el cañón hacia abajo y el centro de giro marcado. Ahora vienen pegadas al casco y no pueden girar.
- **Sin agua ni espuma alrededor de los barcos:** el juego dibuja la estela.
- **Por modelo:**
  - marcha: 2 cuadros;
  - disparo: 1 cuadro;
  - daño: 2 cuadros;
  - destrucción: 3 cuadros;
  - un cuadro de **restos** (estructura quemada o casco hundiéndose).

## Etapa 6 — Proyectiles y armamento

`6.png` es una copia de una de las láminas de la etapa 5 (vehículos): falta la lámina de proyectiles. La etapa 6 se implementó con sprites procedurales provisorios (ver `ui/piloto/sprites/weapons/preview.png` como referencia de formas, tamaños y colores). Hace falta una lámina con:
- **Jugador** (nariz hacia arriba; amarillo, dorado, verde, celeste o blanco): bala de ametralladora (2 cuadros), obús de cañón (2), plasma (2, con núcleo luminoso), haz láser (núcleo, bordes y 4 cuadros de energía, más 4 de carga), misil con llama (2), pulso (anillo en 4 tamaños), onda dorada de la superarma (4).
- **Enemigos** (rojo, naranja, violeta o magenta; **formas distintas de las del jugador**): bala circular (2), bala rápida o aguja (2), proyectil pesado (2), orbe de energía (4, girando), misil (2), misil perseguidor (2), cohete (2), mina flotante (2, con luz), haz láser con aviso, onda energética (4), proyectil fragmentado (2 + aviso de rotura).
- **Efectos**: fogonazos por arma (3 cuadros cada uno), estelas (humo y energía), impactos (metálico, energético, láser; 4 cuadros) y carga.
- Celdas: 8×8 (chicos), 16×16 (normales), 32×32 (pesados), 32×64 (misiles), 64×64 (especiales). Fondo transparente, sin halo pintado (el juego agrega el brillo).

## Etapa 7 — Explosiones y efectos — correcciones y faltantes

- **Fondo**: las dos láminas (`7.png` y `7-2.png`) traen un **halo de color semitransparente** detrás de cada fila (naranja, gris, azul, violeta). Rehacerlas con fondo totalmente transparente (regla 1): con el halo se pierden los últimos cuadros tenues de humo, anillos y chispas.
- **Faltan**: explosión de jefe (10–12 cuadros, más grande que la de bombardero), explosión submarina (columna de agua y burbujas, 8 cuadros), arena (8), salpicaduras de agua (8), burbujas (6), descargas eléctricas (6).
- La fila de anillos azules de `7.png` es demasiado tenue: no se pudo recortar.
- `77.png` en la carpeta 7 es la lámina del avión de la etapa 1 (sobra).

## Etapa 11 — Escenarios desérticos

Del ZIP llegaron cinco tiras verticales: `level-11-dunas.png` (294×839), `level-12-oasis.png` (295×839), `level-13-canones.png` (294×839), `level-15-fortaleza.png` (294×839) y `extra-ruinas.png` (294×839), más `original-composicion.png` (1536×1024). Se conservan sin modificar en `ui/piloto/sprites/scenarios/desert/originals/`. Se usan tal cual (escaladas a 480×1370 sin deformar) para los niveles 11, 12, 13 y 15; la numeración del ZIP no coincide del todo con la composición: la tira de cañones es la del nivel 13 del pedido y `extra-ruinas.png` es la lámina de ruinas de la composición.

- **Resuelto:** la lámina de tormenta de arena del nivel 14 llegó en el complemento (`level-14.png`, 469×1004) y sustituye a la reserva procedural. La PNG de reserva sigue en `level-14-reserva.png` y `background-reserva.png` como alternativa.
- **Resuelto para cuatro categorías:** las láminas `dunes.png`, `ruins.png`, `cliffs.png` y `buildings.png` del complemento tienen alfa real y se integraron en `desert/atlas/` con 45 recortes, manifiesto y distribución determinista. Siguen pendientes palmeras, puentes, depósitos, radares, muros y luces de advertencia; las de `desert/shared/` son baldosas procedurales de 32×32, 64×64 y 128×128.
- **Continuidad vertical**: el fondo del nivel 14 se repite en espejo y se suavizaron las filas 898 y 1026 (salto máximo de brillo 10,48 → 5,89). Verificado por píxeles; queda la revisión visual en un visor humano.
- La lámina de ruinas es opaca y opcional: se conserva como referencia, no se mezcla en el fondo final. La simulación, los 20 niveles y el modo clásico no se tocan.

## Etapa 12 — Escenarios nocturnos

Del ZIP llegaron cinco recortes de 287–290×909 (`level-16.png` … `level-20.png`) y `original-composicion.png` (1536×1024), conservados sin modificar en `ui/piloto/sprites/scenarios/night/originals/`. El README del ZIP avisa de que son fragmentos de una composición, no tiles continuos ni cenitales puros: 16 con horizonte, 17 costa, 18 cascadas, 19 tormenta y 20 fortaleza.

- **Faltan tiles cenitales nocturnos definitivos.** Los fondos se adaptan por escala sin deformar, nivelación de brillo y sustitución de la franja de horizonte de la fila ~897; la perspectiva del recorte puede seguir visible.
- **No hay luna en los recortes.** No se ha inventado una luna artificial; el pedido la permitía como opcional.
- **Faltan hojas con transparencia real** para faros, reflectores, radares, antenas, hangares, plataformas, luces, nubes, lluvia y rayos. Las de `night/shared/` son baldosas procedurales de reserva.
- **Sin sonido de lluvia ni de rayos.** Los efectos son solo visuales y decorativos, como exige el pedido: no causan daño ni detección.
- La simulación, los 20 niveles y el modo clásico no se tocan. Registro vivo en `PENDIENTES.md`.

## Lámina general («Etapa 1 — Mar abierto»)

Es útil como referencia (jefe 1, premios P/E/R/V, tiles de mar, playa y selva, palmeras, rocas, edificios, HUD, carteles), pero:
- Usa la **mascota equivocada** (aviador) en el título y en los íconos de vidas.
- Los premios, tiles y elementos del HUD vienen como ilustración: para usarlos hacen falta en láminas propias, con fondo transparente, sin texto y en cuadrícula.
