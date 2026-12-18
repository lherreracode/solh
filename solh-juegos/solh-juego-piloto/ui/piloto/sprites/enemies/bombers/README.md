# Bombarderos enemigos (etapa 4)

Generado con `node pruebas/navegador.mjs herramienta:recortar config=etapa4.json` a partir de `recursos/originales/etapa4-bombarderos.png`. La lámina original se conserva ahí y **no** en esta carpeta, porque `ui/` se empaqueta entero y la lámina pesa 2,4 MB. Cada carpeta tiene `aircraft.png` (celdas de 128×128) y `animations.json`. `preview.png`: captura histórica de los seis modelos, previa a las hojas de Fortaleza y Titán.

Los datos de juego (vida, puntos, nivel, premio, motores, puntos de disparo, movimiento y ataque) están en `ui/piloto/bombarderos.js`, no en estas carpetas.

| Carpeta | Modelo | Fila de la lámina | Estado |
|---|---|---|---|
| `classic/` | B-01 Clásico | 1 | ✔ verde; ⚠ **estrellas blancas** (insignia real) |
| `heavy/` | B-02 Pesado | 2 | ✔ gris; calaveras en las alas |
| `naval/` | B-03 Naval | 3 | ✔ azul; ⚠ **estrellas blancas** (insignia real) |
| `phantom/` | B-05 Fantasma | 4 | ⚠ negro y rojo (el pedido decía negro y violeta) |
| `fortress/` | B-04 Fortaleza | Lámina propia | ✔ Vuelo, daño y reactor encendido en el aviso de ataque |
| `titan/` | B-06 Titán | Lámina propia | ✔ Vuelo animado, giros, daño, reactor y destrucción |

## Qué traen las cuatro hojas originales

- **Vuelo**: 1 cuadro. El 2.º cuadro de la lámina tiene el ala izquierda cortada y no se usa. **No hay hélices animadas**: vienen dibujadas y quietas.
- **Inclinación**: 1 cuadro por lado. La lámina trae 6 cuadros de giro, superpuestos de a dos; se usan los dos más inclinados.
- **Daño**: 3 cuadros con humo y fuego crecientes, dibujados más chicos en la lámina. Se escalan para igualar el vuelo.
- **Destrucción**: 5 cuadros de explosión.
- **Sin recurso definitivo**: preparación de ataque y disparo (el juego ilumina los puntos de disparo), impacto (destello blanco) y daño leve (marcas de quemado). Los cuatro se resuelven por código.

La lámina tiene la nariz hacia arriba y se gira 180°. Los aviones bimotores de la lámina no coinciden con el pedido en dos casos: el Clásico y el Pesado se pidieron de **4 motores**.

## Fortaleza y Titán

Las imágenes aportadas se conservan en `recursos/originales/etapa4-fortaleza.png` y `recursos/originales/etapa4-titan-b06.png`. La primera ilustración de Titán queda como referencia en `recursos/originales/etapa4-titan.png`. Los atlas de juego recortan el alfa, giran la nariz hacia abajo y respetan el ancho visual de cada modelo. Del Fortaleza se usan los dos cuadros superiores y el inferior derecho para el reactor durante el aviso de ataque. La variante inferior izquierda queda como referencia.

Titán usa cuatro cuadros de vuelo, uno por giro, dos niveles de daño, un aviso con el reactor encendido y un cuadro de destrucción. El Fortaleza se inclina en Canvas al girar. Ambos comparten las marcas de daño, humo, avisos y explosiones del motor.

Para regenerar: `node pruebas/navegador.mjs herramienta:recortar config=etapa4-fortaleza-titan.json`.
