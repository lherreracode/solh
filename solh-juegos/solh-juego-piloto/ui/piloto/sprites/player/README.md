# Sprites del jugador (etapa 15)

Seis aeronaves: **LH-01 Classic**, **LH-02 Thunder**, **LH-03 Ghost**, **LH-04 Viper**, **LH-05 Phoenix** y **LH-06 Omega**. Todo se regenera de forma determinista con:

```sh
python3 herramientas/pintar-aviones.py
```

El script copia las referencias del ZIP (si están en `/tmp/opencode/etapa15`; se puede cambiar con `--originales`), pinta los PNG nuevos y verifica al final que el alfa sea binario y que los JSON sean válidos. No hay aleatoriedad: las mismas entradas producen los mismos bytes.

## Originales y recursos procesados

- `originals/` contiene **copias sin modificar** de los 7 PNG del ZIP más su `README.txt`. Son recortes con fondo y alfa parcial: se conservan como referencia, **no son sprites finales** ni se recortan para el juego.
- Los recursos finales están separados, en `lh-classic/`, las cinco carpetas nuevas y `shared/`. Ninguno tiene fondo, texto, marcos ni sombras fijas.
- Todas las celdas son de **64×64 px** y el ancla de dibujo es `[32, 32]`. El **alfa de todos los PNG generados es solo 0 o 255**; la suavidad se logra dibujando a 192×192 y reduciendo con umbral, no con semitransparencia.
- `lh-classic/aircraft.png`, `lh-classic/propeller.png` y las ocho entradas originales de `lh-classic/animations.json` no se tocan. En ese JSON solo se añaden tres claves al final de `animaciones`, sin reordenar las anteriores.

| Carpeta | PNG | Uso |
|---|---|---|
| `lh-classic/` | `aircraft.png`, `propeller.png` (originales), `estados-extra.png` | Avión amarillo/negro de la lámina original; los tres estados nuevos van aparte. |
| `lh-thunder/` … `lh-omega/` | 7 cada una | `aircraft.png`, `propeller.png`, `engines.png`, `damaged.png`, `destruccion` → `destruction.png`, `special.png`, `portrait.png`. |
| `shared/` | 5 | `engines.png`, `thrust.png`, `shield.png`, `camo.png`, `energy.png`; dos cuadros por archivo (128×64). |

Cada `aircraft.png` nuevo mide **512×704**: 11 filas de hasta 8 celdas. `estados-extra.png` mide 512×192 (3 filas × 4 cuadros). Las hojas auxiliares de los modelos nuevos miden 256×64 (4 cuadros), salvo `damaged.png` (128×64, 2 cuadros) y `portrait.png` (64×64, 1 cuadro).

## Animaciones

Las cinco aeronaves nuevas comparten este mapa en su `animations.json` (`fila` empieza en 0 y `usar` enumera todos los cuadros de la fila):

| Estado | Fila | Cuadros | Pasos/cuadro | Ciclo | Origen |
|---|---:|---:|---:|---|---|
| `normal` | 0 | 4 | 3 | sí | casco con brillo de motores |
| `izquierda` | 1 | 4 | 3 | sí | casco con sesgo a la izquierda |
| `derecha` | 2 | 4 | 3 | sí | casco con sesgo a la derecha |
| `ascenso` | 3 | 4 | 4 | sí | casco comprimido, llama larga |
| `descenso` | 4 | 4 | 4 | sí | casco estirado, llama corta |
| `rizo` | 5 | 8 | 8 | **no** | proyección de un giro de 360° con vientre oscuro |
| `disparo` | 6 | 4 | 3 | sí | fogonazo en el morro |
| `habilidad` | 0 de `special.png` | 4 | 4 | sí | **no está en `aircraft.png`** |
| `dano` | 8 | 4 | 4 | no | grietas y destellos rojos |
| `destruccion` | 9 | 8 | 6 | **no** | fragmentos y destello |
| `reaparicion` | 10 | 4 | 4 | no | materialización progresiva |

Classic conserva sus ocho entradas (incluidos `normal` con `usar: [0,1,2]`, `descenso` con `usar: []` y `rizo` de 8 cuadros) y añade `disparo` (fila 0), `habilidad` (fila 1, `usar: []`) y `reaparicion` (fila 2), las tres en `estados-extra.png`. En `shared/animations.json` hay una entrada por capa reusable, con dos cuadros y `usar: [0,1]`.

Cada carpeta nueva tiene además `definition.json` con `id`, `nombre`, `descripcion`, `celda`, `ancla`, `hitbox`, `tamano`, `color`, `motores`, `sonidos` y `estado`. La hitbox va de 8×8 a 10×10 y el dibujo de 18×22 a 24×25 según el modelo; Classic mantiene 8×8 y 18×22. Estas medidas son lógicas, no multiplicadores de escala de la imagen.

## Paletas y divergencias respecto al ZIP

- **Classic**: se conserva la lámina original amarilla/negra; la referencia del ZIP y los PNG originales no se reinterpretan. Solo se dibujan los estados nuevos con ese mismo amarillo/negro.
- **Thunder**: el recorte del ZIP no coincide con el color pedido; aquí se dibuja en **azul eléctrico y plateado**, bimotor, con dos turbinas visibles y cola doble. El pedido prevalece sobre la infografía.
- Ghost es negro/violeta y angular (ala voladora), Viper verde esmeralda/negro y aguja (delta con canards), Phoenix rojo/naranja/dorado (alas escalonadas) y Omega negro/dorado con núcleo rojo (alas en media luna). Las cinco siluetas son distintas incluso en blanco y negro.

## Parte procedural o provisional

- La **inclinación leve no tiene cuadros propios**: el motor rota el cuadro normal en Canvas. `izquierda` y `derecha` sí son cuadros dibujados con sesgo para inclinaciones pronunciadas.
- **`habilidad` y `reaparicion` son derivadas**: no existían en el ZIP; se obtienen del casco (anillos y símbolo para la habilidad, máscara de aparición para el reingreso). La habilidad de Classic es un efecto provisional (`usar: []`).
- `rizo`, `destruccion`, las hélices/turbinas, los motores y los retratos son dibujo procedural nuevo. Los retratos son emblemas o mascotas propias, no copias de la cara de la lámina.
- Las cinco capas de `shared/` son efectos genéricos reutilizables, no recortes del ZIP.

El motor **no depende de estos PNG**: los recursos son opcionales; si alguna hoja no carga, el juego sigue con el arte procedural existente. No se ha cableado ninguna aeronave nueva al motor ni se han añadido sonidos; `definition.json` solo declara los nombres coherentes con el modelo.

Verificación de la última generación: **43 PNG** (35 de los modelos nuevos, 1 de estados extra de Classic, 5 compartidos y 2 originales de Classic conservados), **14 JSON válidos**, **0 píxeles semitransparentes**; el recuento exacto de píxeles opacos/transparentes lo imprime el script en cada ejecución.
