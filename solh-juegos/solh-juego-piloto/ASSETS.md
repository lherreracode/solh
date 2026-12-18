# Recursos gráficos de LH Piloto

## Origen y procesamiento

- Las láminas originales se guardan **sin modificar** en `recursos/originales/` (no entran en el `.deb`).
- Se procesan con `herramientas/recortar.js` (Chromium sin ventana, sin dependencias):
  `node pruebas/navegador.mjs herramienta:recortar config=etapa1.json`
  La herramienta recorta por zonas (sin los rótulos de la lámina), separa los cuadros por componentes y columnas vacías, **verifica que la cantidad de cuadros sea la esperada** (si dos cuadros se tocan, corta en el valle de columnas más vacías), descarta el resplandor casi transparente (alfa < 110), reduce todos los cuadros con **la misma escala** (filtro de alta calidad y bordes nítidos) y los centra en celdas. Deja láminas de control en `docs/capturas/recorte-*.png` y `docs/capturas/atlas-*.png`.
- Las imágenes del juego son los archivos procesados; para regenerarlos basta volver a correr la herramienta.

## Etapa 15 — Seis aeronaves

Las referencias originales se conservan en `ui/piloto/sprites/player/originals/`. Debajo de `ui/piloto/sprites/player/` hay una carpeta por aeronave con `definition.json` (id, nombre, ancla, hitbox, tamaño y color), `animations.json` (once estados) y siete PNG: `aircraft.png`, `propeller.png`, `engines.png`, `damaged.png`, `destruction.png`, `special.png` y `portrait.png`. `shared/` reúne las piezas comunes y `estados-extra.png` amplía los estados de Classic. Los 43 PNG se generan con `python3 herramientas/pintar-aviones.py`; todos tienen alfa 0 o 255. Classic conserva sus dos archivos originales de la etapa 1 y no usa la tabla nueva.

## Etapa 1 — LH Classic (avión del jugador)

| Archivo | Contenido |
|---|---|
| `recursos/originales/etapa1-lh-classic.png` | Lámina original (1536×1024, RGBA). Transparencia real: 50 % transparente, sprites opacos y un resplandor casi invisible (alfa 1–25). |
| `ui/piloto/sprites/player/lh-classic/aircraft.png` | Atlas 512×512, celdas de 64×64, escala 0,301 desde la lámina (el avión mide 40 px de ancho = 20 lógicos). |
| `ui/piloto/sprites/player/lh-classic/propeller.png` | 6 cuadros de hélice (3 palas), celdas de 32. **No se usa todavía** (ver abajo). |
| `ui/piloto/sprites/player/lh-classic/animations.json` | Filas, cuadros usados, pasos por cuadro, ciclo, ancla (32, 32) y notas. |

| Animación | Fila | Cuadros en la lámina | Uso |
|---|---|---|---|
| normal | 0 | 4 | Vuelo; cuadros 0–2 en ciclo (hélice animada). **El 4.º tiene un defecto** (garabato verde sobre el «LH» del ala derecha) y no se usa. |
| izquierda / derecha | 1 / 2 | 4 / 4 | Inclinación **pronunciada** (un solo ángulo, giro de ~35°). |
| (inclinación leve) | — | 0 | **No hay cuadros**: el motor rota el cuadro de vuelo hasta 14°. |
| ascenso | 3 | 4 | Al subir. |
| descenso | 4 | 4 | **No se usa**: en los 4 cuadros el avión está dado vuelta (nariz y hélice hacia abajo). Al bajar se usa el vuelo normal. |
| rizo | 5 | 8 | Giro completo, repartido en los 72 pasos del rizo; el motor agrega escala, sombra que se aleja y copias de profundidad. |
| dano | 6 | 4 | Cuadros 1–3 (humo y fuego): comienzo de la caída al ser derribado. No hay reglas de daño nuevas. |
| destruccion | 7 | 8 | Cuadros 1–7 después del daño; el motor agrega fragmentos y chispas. |

**Hélice**: los cuadros del avión ya traen la hélice dibujada (2 palas, borrosa) y la hoja de hélice es de 3 palas: superponerla daría dos hélices distintas. La animación de la hélice sale de los cuadros de vuelo; `propeller.png` queda para usos futuros (hangar, escoltas).

**Mascota**: el piloto de la lámina no es la mascota de LH (lleva antiparras). Se probó componer la cabeza de `lh-reposo.png` en la cabina (`docs/capturas/etapa1-cabina-prueba.png`): a tamaño de juego es una cara de frente pegada en un avión visto desde arriba, y solo se podría poner en los cuadros derechos (en la inclinación y el rizo volvería el piloto de la lámina). **Se decidió no componerla**; la identidad queda en las marcas «LH» de las alas, los colores, el título y el HUD. **Confirmado por el usuario (2026-11-27): queda sin la mascota en la cabina.**

**Modo clásico**: sigue con el avión de la versión 1.0 (240×320).

## Etapa 2 — Escoltas

| Archivo | Contenido |
|---|---|
| `recursos/originales/etapa2-escoltas.png` | Lámina original (1536×1024, RGBA, transparencia real, sin rótulos). 8 filas: 7 de 4 cuadros y una de 8. |
| `ui/piloto/sprites/escorts/escort.png` | 32×32: vuelo, inclinación izquierda/derecha, ascenso, disparo, daño. |
| `ui/piloto/sprites/escorts/destruction.png` | 48×48: destrucción (8). |
| `ui/piloto/sprites/escorts/animations.json`, `preview.png`, `README.md` | Definición, vista previa y notas. |

- Filas identificadas a la vista (la lámina no tiene rótulos): 1 vuelo, 2 izquierda, 3 derecha, 4 ascenso, 5 «descenso» (**dado vuelta, no se usa**), 6 disparo, 7 daño, 8 destrucción.
- **Sin cuadros**: aparición (se hace con la entrada desde abajo, fundido y estela), impacto (destello blanco procedural) e inclinación leve (rotación ≤ 14°).
- El original se guarda en `recursos/originales/` y no en `ui/piloto/sprites/escorts/` como decía el pedido: así no entra en el `.deb` (1,8 MB que el juego no usa).

## Escenarios desérticos (etapa 11 y su corrección)

| Archivo | Contenido |
|---|---|
| `recursos/originales/etapa11-complemento-level-14.png` | Lámina AI del complemento (469×1004, opaca). Copia sin modificar en `recursos/originales/`; original canónico en `.../desert/originals/level-14.png` y copia con sufijo `-ia.png`. |
| `recursos/originales/etapa11-complemento-{dunes,ruins,cliffs,buildings}.png` | Cuatro láminas del complemento con alfa real binario (0/255): 6, 19, 6 y 14 objetos respectivamente. Copias en `.../desert/originals/complemento-*.png`. |
| `ui/piloto/sprites/scenarios/desert/level-14/background.png` | Fondo principal 480×1027 (proporción 469:1004 conservada). Dos pasadas de suavizado en las filas 898 y 1026; salto máximo de brillo 10,48 → 5,89. Referencias `background-640/1280/2560.png` con empalme espejo. |
| `ui/piloto/sprites/scenarios/desert/level-14/background-reserva.png` y `originals/level-14-reserva.png` | Reserva histórica 480×1370 (dunas oscurecidas y polvo procedural), reconstruida desde `etapa11-dunas.png`. Alternativa explícita, no arte principal. |
| `ui/piloto/sprites/scenarios/desert/atlas/objects.png` y `manifest.json` | Atlas 2048×329 con 45 recortes, coordenadas, tamaño, categoría, escala, ancla y distribución determinista en los niveles 11–15. Alfa verificada en el PNG final: 361.986 píxeles opacos y 0 semitransparentes. 37 motas eliminadas y 679 microhuecos rellenados; los vanos grandes se conservan. Todos `destructible: false` y `colision: false`. |

Las baldosas de `desert/shared/` siguen siendo procedurales (13 PNG con transparencia real) y no se sobrescriben. Los fondos de los niveles 11, 12, 13 y 15 siguen viniendo de las tiras del ZIP (480×1370). El polvo procedural del nivel 14 bajó a 62 motas, velo 0,15 y partículas 0,18 porque la imagen AI ya incluye arena en suspensión.

Regeneración idempotente: `node pruebas/navegador.mjs herramienta:etapa11-correccion`. `herramienta:etapa11` solo regenera los niveles 11, 12, 13 y 15. Informes: `docs/etapa11-recursos.json` (ya sin faltantes) y `docs/etapa11-correccion-recursos.json`.

## Escenarios nocturnos (etapa 12)

Cinco fondos de 480×1505/1510/1520/1520/1505 y 13 baldosas en `ui/piloto/sprites/scenarios/night/`; ver su README y `docs/etapa12-recursos.json`. Son recortes de composición, no tiles cenitales continuos.

## Minijefes (etapa 13)

Los originales del ZIP (`original-composicion.png`, 16 referencias y su README) se conservan sin modificar en `ui/piloto/sprites/minibosses/originals/`: son recortes opacos con fondo y efectos, no sprites definitivos. Las 16 carpetas `m01`…`m16` contienen un PNG por cada uno de los diez estados y `definition.json`/`animations.json` generados; `shared/` aporta cuatro piezas reutilizables. 164 PNG nuevos con alfa 0/255 verificada (sin semitransparencias). Se regeneran con `node herramientas/generar-minijefes.mjs` y `python3 herramientas/pintar-minijefes.py`. Solo se cargan con `?minijefes`; la campaña por omisión no paga estas hojas. Detalles: `ui/piloto/sprites/minibosses/README.md`.

## Jefes principales (etapa 14)

Los originales del ZIP (`poseidon.png`, `coloso.png`, `anubis.png`, `omega.png` y `composicion.png`) se conservan sin modificar en `ui/piloto/sprites/bosses/originals/`: son referencias opacas o con alfa parcial, con fondo y efectos. Las 130 imágenes generadas tienen alfa 0/255 (2.254.714 píxeles opacos y 0 semitransparentes). Cada jefe trae 14 estados, 6 capas y 10 alias con los nombres del pedido; `shared/` aporta 10 piezas. Todo se regenera con `node herramientas/generar-jefes.mjs` y `python3 herramientas/pintar-jefes.py`. Solo se cargan con `?jefes`. Detalle y divergencia de Anubis: `ui/piloto/sprites/bosses/README.md`.

## Interfaz (etapa 16)

Las doce referencias conceptuales del ZIP se conservan sin modificar en `ui/piloto/sprites/interface/originals/`: son capturas con fondo y texto, no sprites ni capturas del juego real. Las dieciocho pantallas se construyen con HTML/CSS y componentes reutilizables; el Canvas se usa solo para previsualizaciones del hangar. Se activan con `?interfaz` y no sustituyen al título ni al combate original.

## Audio (etapa 17)

Los 95 prototipos WAV del ZIP (15 músicas y 80 efectos) están sin modificar en `ui/piloto/audio/originales/`, junto al manifiesto y al generador de producción. Los archivos que usa el motor son copias renombradas en `ui/piloto/audio/music/` y `ui/piloto/audio/sfx/`; `definitions/*.json` mapea los 15 temas, los 96 identificadores de efecto (80 canónicos y 16 alias) y los diez canales. `ui/piloto/audio/README.md` documenta la procedencia y la divergencia entre los 96 IDs pedidos y los 95 archivos entregados. El audio nuevo se activa con `?audio`; sin él no se descarga nada.

## Pendiente de revisión humana

Faltan partidas y revisión visual en SOLH, escucha de los prototipos de audio y balance con personas. Las siluetas de minijefes y jefes y los WAV de motores y ambiente son provisionales y sustituibles sin cambiar la simulación. Detalle en `PENDIENTES.md` y `PROGRESS.md`.

## Explosiones y efectos (etapa 7)

Dos láminas (`recursos/originales/etapa7-explosiones.png` y `etapa7-particulas.png`) con **halo de color semitransparente** en lugar de fondo transparente: se descarta con alfa < 140. 18 hojas en `ui/piloto/sprites/effects/` (explosiones, impactos, humo, fuego, partículas, energía), una sola escala, alfa en 4 escalones. Detalle, origen de cada fila y pendientes (boss, underwater, sand, water, bubbles, electric): `ui/piloto/sprites/effects/README.md`.

## Proyectiles y armamento (etapa 6)

**Sin lámina** (`6.png` repetía la de vehículos): todos los proyectiles, fogonazos, estelas e impactos son procedurales provisorios (`ui/piloto/dibujoProyectiles.js`). Estado de cada archivo pedido, convención de colores y cómo reemplazarlos: `ui/piloto/sprites/weapons/README.md`; vista previa en `ui/piloto/sprites/weapons/preview.png`.

## Cazas (etapa 3), bombarderos (etapa 4) y superficie (etapa 5)

| Carpeta | Origen | Estado |
|---|---|---|
| `ui/piloto/sprites/enemies/fighters/` | `recursos/originales/etapa3-cazas.png` (7 modelos) y `recursos/originales/etapa3-caza-nocturno.png` | El nocturno usa una hoja propia de vuelo, giro, daño y destrucción. Ver su README. |
| `ui/piloto/sprites/enemies/bombers/` | `recursos/originales/etapa4-bombarderos.png` y láminas propias de Fortaleza y Titán | Los seis modelos tienen arte propio. Ver su README. |
| `ui/piloto/sprites/enemies/ground/` y `naval/` | `recursos/originales/etapa5-vehiculos.png` (4 de 12 modelos) | 8 modelos procedurales provisorios. Ver sus README. |

Las láminas originales llevan insignias nacionales reales (estrellas blancas, círculos rojos): hay que reemplazarlas antes de publicar. Ver `recursos/PEDIDO-IMAGENES.md`.

## Ornamentos de los cuatro capítulos

Cada `shared/ornamentos.png` tiene cuatro recortes de 64×64 px con alfa limpio. El pintor selecciona el recorte por capítulo y tipo, conserva la distribución y no añade colisiones. Las baldosas y figuras anteriores se usan cuando falta un recorte o no se carga el atlas.

| Capítulo | Recortes en orden de lectura |
|---|---|
| Marítimo | Roca, palmera, muelle, edificio de depósito |
| Selva | Árbol, manglar, cascada, ruina |
| Desierto | Palmera datilera, puente, depósito, radar |
| Nocturno | Faro, hangar, radar, plataforma |

Las fuentes se conservan en `hlpiloto/9/` a `hlpiloto/12/`. El atlas desértico anterior y los fondos no se modificaron. Falta la revisión visual de escala y contraste en SOLH.
