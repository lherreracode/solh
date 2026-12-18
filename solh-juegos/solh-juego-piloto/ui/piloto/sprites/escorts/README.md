# Escoltas de LH (etapa 2)

Generado con `node pruebas/navegador.mjs herramienta:recortar config=etapa2.json` a partir de `recursos/originales/etapa2-escoltas.png` (el original no se empaqueta).

| Archivo | Contenido |
|---|---|
| `escort.png` | Celdas de 32×32: vuelo (4), inclinación izquierda (4), derecha (4), ascenso (4), disparo (4) y daño (4). Escala 0,200 desde la lámina (26 px de ancho, 13 lógicos). |
| `destruction.png` | Celdas de 48×48: destrucción (8). |
| `animations.json` | Filas, archivo y celda de cada animación, cuadros usados y notas. |
| `preview.png` | Vista previa de `escort.png` (×3). |

No hay `propeller.png` ni `muzzle-flash.png`: la lámina no los trae sueltos (la hélice y los fogonazos vienen dibujados en los cuadros) y no se duplican. La fila 5 de la lámina («descenso») tiene el avión dado vuelta y no se exporta.
