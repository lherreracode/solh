# Enemigos terrestres (etapa 5)

Los datos de juego (vida, puntos, superficie, torretas, puntos de disparo, movimiento, ataque, nivel y capítulos) están en `ui/piloto/superficie.js`. El dibujo está en `ui/piloto/dibujoSuperficie.js`. Recursos generados con `node pruebas/navegador.mjs herramienta:recortar config=etapa5.json` a partir de `recursos/originales/etapa5-vehiculos.png`. La lámina original queda en `recursos/` y no acá, porque `ui/` se empaqueta.

| Carpeta | Modelo | Recurso | Estado |
|---|---|---|---|
| `anti-aircraft/` | G-01 Torreta antiaérea | procedural | ✘ no está en la lámina. Base circular y cañón que gira. |
| `light-tank/` | G-02 Tanque ligero | lámina, fila 1 | ✔ ⚠ **estrella blanca** (insignia real) |
| `heavy-tank/` | G-03 Tanque pesado | lámina, fila 2 | ✔ gris |
| `missile-launcher/` | G-04 Lanzamisiles | lámina, fila 3 | ⚠ naranja (el pedido decía arena) |
| `bunker/` | G-05 Búnker blindado | procedural | ✘ no está en la lámina |
| `double-battery/` | G-06 Batería antiaérea doble | procedural | ✘ no está en la lámina. Dos torretas que giran. |

- **Archivos:** `body.png` trae marcha (2 cuadros), giro (3, no se usa: el rumbo se dibuja rotando el cuerpo), disparo (1) y daño (2). `destruction.png` trae 3 cuadros.
- **Sin `turret.png`:** en la lámina las torretas están pegadas al casco y no se pueden separar. En esos modelos la torreta no gira a la vista; en la simulación sí, y el fogonazo sale hacia donde apunta. No se dibuja una segunda torreta encima.
- **Fila 4 (jeep) sin usar:** no está en el pedido.
