# Animaciones y fotogramas

Disponibles son las celdas con píxeles visibles en las posiciones declaradas. Seleccionables son las que puede elegir el código. Visibles correctos excluye celdas vacías y desplazamientos de fila comprobados por el generador. Los modos de laboratorio pueden forzar estados adicionales. Las celdas idénticas mantienen su posición en el atlas y se pueden identificar por SHA-256. La columna de FPS es nominal, a 60 pasos por segundo. Las poses controladas por daño, disparo o fase pueden carecer de cadencia fija.

Las duraciones de estados de simulación y las animaciones del atlas son independientes. Por ejemplo, el rizo avanza por progreso, el daño del bombardero por umbrales y el hundimiento por 150 pasos. Un bucle declarado puede estar activo solo durante el estado correspondiente.

## Corrección 01 · Aeronaves del jugador

Los conteos son celdas activas comprobadas, sin contar rotaciones ni efectos de Canvas. Classic usa vuelo normal durante el descenso y carece de habilidad jugable.

| Aeronave | Vuelo | Giro izquierdo | Giro derecho | Ascenso | Descenso | Rizo | Disparo | Habilidad | Daño | Destrucción | Reaparición | Total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| LH-01 Classic | 3 | 4 | 4 | 4 | 0 | 8 | 4 | 0 | 3 | 7 | 4 | 41 |
| LH-02 Thunder | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |
| LH-03 Ghost | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |
| LH-04 Viper | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |
| LH-05 Phoenix | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |
| LH-06 Omega | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |


### LH-01 Classic · lh-classic

| Estado | Archivo | Primera celda x,y | Disponibles | Usados | Pasos/cuadro | FPS nominal |
| --- | --- | --- | --- | --- | --- | --- |
| normal | aircraft.png | 0,0 | 4 | 3 | 3 | 20.0 |
| izquierda | aircraft.png | 0,64 | 4 | 4 | 3 | 20.0 |
| derecha | aircraft.png | 0,128 | 4 | 4 | 3 | 20.0 |
| ascenso | aircraft.png | 0,192 | 4 | 4 | 4 | 15.0 |
| descenso | aircraft.png | 0,256 | 4 | 0 | — | — |
| rizo | aircraft.png | 0,320 | 8 | 8 | 9 | 6.667 |
| dano | aircraft.png | 0,384 | 4 | 3 | 4 | 15.0 |
| destruccion | aircraft.png | 0,448 | 8 | 7 | 6 | 10.0 |
| disparo | estados-extra.png | 0,0 | 4 | 4 | 3 | 20.0 |
| habilidad | estados-extra.png | 256,0 | 4 | 0 | 4 | 15.0 |
| reaparicion | estados-extra.png | 0,64 | 4 | 4 | 4 | 15.0 |

### LH-02 Thunder · lh-thunder

| Estado | Archivo | Primera celda x,y | Disponibles | Usados | Pasos/cuadro | FPS nominal |
| --- | --- | --- | --- | --- | --- | --- |
| normal | aircraft.png | 0,0 | 4 | 4 | 3 | 20.0 |
| izquierda | aircraft.png | 256,0 | 4 | 4 | 3 | 20.0 |
| derecha | aircraft.png | 0,64 | 4 | 4 | 3 | 20.0 |
| ascenso | aircraft.png | 256,64 | 4 | 4 | 4 | 15.0 |
| descenso | aircraft.png | 0,128 | 4 | 4 | 4 | 15.0 |
| rizo | aircraft.png | 256,128 | 8 | 8 | 9 | 6.667 |
| disparo | aircraft.png | 256,192 | 4 | 4 | 3 | 20.0 |
| habilidad | special.png | 0,0 | 4 | 4 | 4 | 15.0 |
| dano | damaged.png | 0,0 | 2 | 2 | 8 | 7.5 |
| destruccion | destruction.png | 0,0 | 4 | 4 | 12 | 5.0 |
| reaparicion | aircraft.png | 0,384 | 4 | 4 | 4 | 15.0 |

### LH-03 Ghost · lh-ghost

| Estado | Archivo | Primera celda x,y | Disponibles | Usados | Pasos/cuadro | FPS nominal |
| --- | --- | --- | --- | --- | --- | --- |
| normal | aircraft.png | 0,0 | 4 | 4 | 3 | 20.0 |
| izquierda | aircraft.png | 256,0 | 4 | 4 | 3 | 20.0 |
| derecha | aircraft.png | 0,64 | 4 | 4 | 3 | 20.0 |
| ascenso | aircraft.png | 256,64 | 4 | 4 | 4 | 15.0 |
| descenso | aircraft.png | 0,128 | 4 | 4 | 4 | 15.0 |
| rizo | aircraft.png | 256,128 | 8 | 8 | 9 | 6.667 |
| disparo | aircraft.png | 256,192 | 4 | 4 | 3 | 20.0 |
| habilidad | special.png | 0,0 | 4 | 4 | 4 | 15.0 |
| dano | damaged.png | 0,0 | 2 | 2 | 8 | 7.5 |
| destruccion | destruction.png | 0,0 | 4 | 4 | 12 | 5.0 |
| reaparicion | aircraft.png | 0,384 | 4 | 4 | 4 | 15.0 |

### LH-04 Viper · lh-viper

| Estado | Archivo | Primera celda x,y | Disponibles | Usados | Pasos/cuadro | FPS nominal |
| --- | --- | --- | --- | --- | --- | --- |
| normal | aircraft.png | 0,0 | 4 | 4 | 3 | 20.0 |
| izquierda | aircraft.png | 256,0 | 4 | 4 | 3 | 20.0 |
| derecha | aircraft.png | 0,64 | 4 | 4 | 3 | 20.0 |
| ascenso | aircraft.png | 256,64 | 4 | 4 | 4 | 15.0 |
| descenso | aircraft.png | 0,128 | 4 | 4 | 4 | 15.0 |
| rizo | aircraft.png | 256,128 | 8 | 8 | 9 | 6.667 |
| disparo | aircraft.png | 256,192 | 4 | 4 | 3 | 20.0 |
| habilidad | special.png | 0,0 | 4 | 4 | 4 | 15.0 |
| dano | damaged.png | 0,0 | 2 | 2 | 8 | 7.5 |
| destruccion | destruction.png | 0,0 | 4 | 4 | 12 | 5.0 |
| reaparicion | aircraft.png | 0,384 | 4 | 4 | 4 | 15.0 |

### LH-05 Phoenix · lh-phoenix

| Estado | Archivo | Primera celda x,y | Disponibles | Usados | Pasos/cuadro | FPS nominal |
| --- | --- | --- | --- | --- | --- | --- |
| normal | aircraft.png | 0,0 | 4 | 4 | 3 | 20.0 |
| izquierda | aircraft.png | 256,0 | 4 | 4 | 3 | 20.0 |
| derecha | aircraft.png | 0,64 | 4 | 4 | 3 | 20.0 |
| ascenso | aircraft.png | 256,64 | 4 | 4 | 4 | 15.0 |
| descenso | aircraft.png | 0,128 | 4 | 4 | 4 | 15.0 |
| rizo | aircraft.png | 256,128 | 8 | 8 | 9 | 6.667 |
| disparo | aircraft.png | 256,192 | 4 | 4 | 3 | 20.0 |
| habilidad | special.png | 0,0 | 4 | 4 | 4 | 15.0 |
| dano | damaged.png | 0,0 | 2 | 2 | 8 | 7.5 |
| destruccion | destruction.png | 0,0 | 4 | 4 | 12 | 5.0 |
| reaparicion | aircraft.png | 0,384 | 4 | 4 | 4 | 15.0 |

### LH-06 Omega · lh-omega

| Estado | Archivo | Primera celda x,y | Disponibles | Usados | Pasos/cuadro | FPS nominal |
| --- | --- | --- | --- | --- | --- | --- |
| normal | aircraft.png | 0,0 | 4 | 4 | 3 | 20.0 |
| izquierda | aircraft.png | 256,0 | 4 | 4 | 3 | 20.0 |
| derecha | aircraft.png | 0,64 | 4 | 4 | 3 | 20.0 |
| ascenso | aircraft.png | 256,64 | 4 | 4 | 4 | 15.0 |
| descenso | aircraft.png | 0,128 | 4 | 4 | 4 | 15.0 |
| rizo | aircraft.png | 256,128 | 8 | 8 | 9 | 6.667 |
| disparo | aircraft.png | 256,192 | 4 | 4 | 3 | 20.0 |
| habilidad | special.png | 0,0 | 4 | 4 | 4 | 15.0 |
| dano | damaged.png | 0,0 | 2 | 2 | 8 | 7.5 |
| destruccion | destruction.png | 0,0 | 4 | 4 | 12 | 5.0 |
| reaparicion | aircraft.png | 0,384 | 4 | 4 | 4 | 15.0 |
## LH-06 Omega · `lh-omega`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 64 | 3 | 20.0 | sí | — |
| izquierda | 4 | 4 | 0 | 64 | 3 | 20.0 | sí | — |
| derecha | 4 | 4 | 0 | 64 | 3 | 20.0 | sí | — |
| ascenso | 4 | 4 | 0 | 64 | 4 | 15.0 | sí | — |
| descenso | 4 | 0 | 0 | 64 | 4 | 15.0 | sí | — |
| rizo | 8 | 8 | 0 | 64 | 8 | 7.5 | no | — |
| disparo | 4 | 4 | 0 | 64 | 3 | 20.0 | sí | — |
| habilidad | 4 | 4 | 4 | 64 | 4 | 15.0 | sí | — |
| dano | 0 | 4 | 0 | 64 | 4 | 15.0 | no | — |
| destruccion | 0 | 8 | 0 | 64 | 6 | 10.0 | no | — |
| reaparicion | 0 | 4 | 0 | 64 | 4 | 15.0 | no | — |

## Escolta lateral · `escolta`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 32 | 3 | 20.0 | sí | — |
| izquierda | 4 | 4 | 4 | 32 | 3 | 20.0 | sí | un ángulo (giro ~35°): inclinación pronunciada |
| derecha | 4 | 4 | 4 | 32 | 3 | 20.0 | sí | un ángulo (giro ~35°): inclinación pronunciada |
| ascenso | 4 | 4 | 4 | 32 | 4 | 15.0 | sí | — |
| disparo | 4 | 3 | 3 | 32 | 2 | 30.0 | sí | fogonazos dibujados en las alas; se muestra mientras dispara |
| dano | 4 | 3 | 3 | 32 | 4 | 15.0 | no | comienzo de la caída al ser derribada |
| destruccion | 8 | 8 | 8 | 48 | 5 | 12.0 | no | — |

## Caza ligero · `caza`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 48 | 3 | 20.0 | sí | — |
| izquierda | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| derecha | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| dano | 1 | 0 | 0 | 48 | — | — | no | daño crítico (humo): con poca vida |
| destruccion | 5 | 5 | 5 | 48 | 5 | 12.0 | no | — |

## Caza rojo · `rojo`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 48 | 3 | 20.0 | sí | — |
| izquierda | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| derecha | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| dano | 1 | 0 | 0 | 48 | — | — | no | daño crítico (humo): con poca vida |
| destruccion | 5 | 5 | 5 | 48 | 5 | 12.0 | no | — |

## Caza pesado · `pesado`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 48 | 3 | 20.0 | sí | — |
| izquierda | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| derecha | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| dano | 1 | 1 | 1 | 48 | 4 | 15.0 | no | daño crítico (humo): con poca vida |
| destruccion | 5 | 5 | 5 | 48 | 5 | 12.0 | no | — |

## Interceptor · `interceptor`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 48 | 3 | 20.0 | sí | — |
| izquierda | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| derecha | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| dano | 1 | 1 | 1 | 48 | 4 | 15.0 | no | daño crítico (humo): con poca vida |
| destruccion | 5 | 5 | 5 | 48 | 5 | 12.0 | no | — |

## Caza de ataque · `ataque`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 48 | 3 | 20.0 | sí | — |
| izquierda | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| derecha | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| dano | 1 | 1 | 1 | 48 | 4 | 15.0 | no | daño crítico (humo): con poca vida |
| destruccion | 5 | 5 | 5 | 48 | 5 | 12.0 | no | — |

## Caza élite · `elite`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 48 | 3 | 20.0 | sí | — |
| izquierda | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| derecha | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| dano | 1 | 1 | 1 | 48 | 4 | 15.0 | no | daño crítico (humo): con poca vida |
| destruccion | 5 | 5 | 5 | 48 | 5 | 12.0 | no | — |

## Caza experimental · `experimental`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 48 | 3 | 20.0 | sí | — |
| izquierda | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| derecha | 3 | 3 | 3 | 48 | 3 | 20.0 | sí | — |
| dano | 1 | 1 | 1 | 48 | 4 | 15.0 | no | daño crítico (humo): con poca vida |
| destruccion | 5 | 5 | 5 | 48 | 5 | 12.0 | no | — |

## Caza nocturno · `nocturno`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 64 | 4 | 15.0 | sí | — |
| izquierda | 4 | 4 | 4 | 64 | 4 | 15.0 | sí | — |
| derecha | 4 | 4 | 4 | 64 | 4 | 15.0 | sí | — |
| dano | 2 | 2 | 2 | 64 | 10 | 6.0 | sí | — |
| destruccion | 1 | 1 | 1 | 64 | 10 | 6.0 | no | — |

## B-01 Clásico · `bombardero`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | — |
| izquierda | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | giro leve: un solo cuadro |
| derecha | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | giro leve: un solo cuadro |
| dano | 3 | 2 | 2 | 128 | — | — | no | humo/fuego creciente: se elige según el % de vida (ver bombarderos.js estadoDano) |
| destruccion | 5 | 5 | 5 | 128 | 13 | 4.615 | no | — |

## B-02 Pesado · `bpesado`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | — |
| izquierda | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | giro leve: un solo cuadro |
| derecha | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | giro leve: un solo cuadro |
| dano | 3 | 2 | 2 | 128 | — | — | no | humo/fuego creciente: se elige según el % de vida (ver bombarderos.js estadoDano) |
| destruccion | 5 | 5 | 5 | 128 | 13 | 4.615 | no | — |

## B-03 Naval · `bnaval`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | — |
| izquierda | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | giro leve: un solo cuadro |
| derecha | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | giro leve: un solo cuadro |
| dano | 3 | 2 | 2 | 128 | — | — | no | humo/fuego creciente: se elige según el % de vida (ver bombarderos.js estadoDano) |
| destruccion | 5 | 5 | 5 | 128 | 13 | 4.615 | no | — |

## B-04 Fortaleza · `bfortaleza`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 1 | 1 | 1 | 128 | 4 | 15.0 | no | — |
| dano | 1 | 1 | 1 | 128 | — | — | no | — |
| ataque | 1 | 1 | 1 | 128 | 4 | 15.0 | no | — |

## B-05 Fantasma · `bfantasma`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | — |
| izquierda | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | giro leve: un solo cuadro |
| derecha | 1 | 1 | 1 | 128 | 4 | 15.0 | sí | giro leve: un solo cuadro |
| dano | 3 | 2 | 2 | 128 | — | — | no | humo/fuego creciente: se elige según el % de vida (ver bombarderos.js estadoDano) |
| destruccion | 5 | 5 | 5 | 128 | 13 | 4.615 | no | — |

## B-06 Titán · `btitan`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 4 | 4 | 4 | 128 | 5 | 12.0 | sí | — |
| izquierda | 1 | 1 | 1 | 128 | 4 | 15.0 | no | — |
| derecha | 1 | 1 | 1 | 128 | 4 | 15.0 | no | — |
| dano | 2 | 2 | 2 | 128 | — | — | no | — |
| ataque | 1 | 1 | 1 | 128 | 4 | 15.0 | no | — |
| destruccion | 1 | 1 | 1 | 128 | 16 | 3.75 | no | — |

## G-02 Tanque ligero · `tanqueLigero`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 2 | 2 | 2 | 64 | 6 | 10.0 | sí | orugas/marcha: 2 cuadros |
| giro | 3 | 0 | 0 | 64 | — | — | no | no se usa: el rumbo se dibuja rotando el cuerpo |
| disparo | 1 | 1 | 1 | 64 | — | — | no | — |
| dano | 2 | 2 | 2 | 64 | — | — | no | — |
| destruccion | 3 | 3 | 3 | 64 | 10 | 6.0 | no | — |

## G-03 Tanque pesado · `tanquePesado`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 2 | 2 | 2 | 64 | 6 | 10.0 | sí | orugas/marcha: 2 cuadros |
| giro | 3 | 0 | 0 | 64 | — | — | no | no se usa: el rumbo se dibuja rotando el cuerpo |
| disparo | 1 | 1 | 1 | 64 | — | — | no | — |
| dano | 2 | 2 | 2 | 64 | — | — | no | — |
| destruccion | 3 | 3 | 3 | 64 | 10 | 6.0 | no | — |

## G-04 Lanzamisiles · `lanzamisiles`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 2 | 2 | 2 | 64 | 6 | 10.0 | sí | orugas/marcha: 2 cuadros |
| giro | 3 | 0 | 0 | 64 | — | — | no | no se usa: el rumbo se dibuja rotando el cuerpo |
| disparo | 1 | 1 | 1 | 64 | — | — | no | — |
| dano | 2 | 2 | 2 | 64 | — | — | no | — |
| destruccion | 3 | 3 | 3 | 64 | 10 | 6.0 | no | — |

## N-05 Destructor · `destructor`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| normal | 2 | 2 | 2 | 128 | 6 | 10.0 | sí | orugas/marcha: 2 cuadros |
| giro | 3 | 0 | 0 | 128 | — | — | no | no se usa: el rumbo se dibuja rotando el cuerpo |
| disparo | 1 | 1 | 1 | 128 | — | — | no | — |
| dano | 2 | 2 | 2 | 128 | — | — | no | — |
| destruccion | 3 | 3 | 3 | 128 | 10 | 6.0 | no | — |

## Barracuda · `m01-barracuda`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Tiburón de acero · `m02-tiburon`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Manta · `m03-manta`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Kraken · `m04-kraken`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Cobra · `m05-cobra`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Rinoceronte · `m06-rinoceronte`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Cocodrilo · `m07-cocodrilo`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Escorpión · `m08-escorpion`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Titán · `m09-titan`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Fénix · `m10-fenix`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Centinela · `m11-centinela`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Avispa · `m12-avispa`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Fantasma · `m13-fantasma`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Leviatán · `m14-leviatan`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Tormenta · `m15-tormenta`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Némesis · `m16-nemesis`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| combate | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 160 | 8 | 7.5 | sí | — |
| destruccion | 3 | 3 | 3 | 160 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 160 | 8 | 7.5 | sí | — |

## Poseidón · `b01-poseidon`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| advertencia | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| preparacion | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| combate | 3 | 3 | 3 | 224 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| transformacion | 3 | 3 | 3 | 224 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| destruccion | 4 | 4 | 4 | 224 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| finalizacionNivel | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| capaCasco | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaTorretas | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaMotores | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaNucleo | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaEscudo | 2 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaDanos | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |

## Coloso · `b02-coloso`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| advertencia | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| preparacion | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| combate | 3 | 3 | 3 | 224 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| transformacion | 3 | 3 | 3 | 224 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| destruccion | 4 | 4 | 4 | 224 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| finalizacionNivel | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| capaCasco | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaTorretas | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaMotores | 0 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaNucleo | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| capaEscudo | 2 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaDanos | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |

## Anubis · `b03-anubis`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| advertencia | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| preparacion | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| combate | 3 | 3 | 3 | 224 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| transformacion | 3 | 3 | 3 | 224 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| destruccion | 4 | 4 | 4 | 224 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| finalizacionNivel | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| capaCasco | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaTorretas | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaMotores | 0 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaNucleo | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| capaEscudo | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| capaDanos | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |

## Omega · `b04-omega`

| Estado | Disponibles | Seleccionables | Visibles correctos | Celda | Pasos por cuadro | FPS | Bucle declarado | Nota original |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| esperando | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| advertencia | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| entrada | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| presentacion | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| preparacion | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| combate | 3 | 3 | 3 | 224 | 8 | 7.5 | sí | — |
| transicionFase | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| transformacion | 3 | 3 | 3 | 224 | 8 | 7.5 | sí | — |
| danoCritico | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| derrota | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| destruccion | 4 | 4 | 4 | 224 | 8 | 7.5 | sí | — |
| recompensa | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| finalizacionNivel | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| eliminacion | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| capaCasco | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaTorretas | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaMotores | 1 | 0 | 0 | 224 | 8 | 7.5 | sí | — |
| capaNucleo | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |
| capaEscudo | 2 | 2 | 2 | 224 | 8 | 7.5 | sí | — |
| capaDanos | 1 | 1 | 1 | 224 | 8 | 7.5 | sí | — |

## Corrección 02 · Navegación marítima

| Modelo | Estado | Cuadros vigentes | Cadencia |
| --- | --- | --- | --- |
| N-01 Lancha patrullera | Navegación | 3 | 8.571 FPS |
| N-01 Lancha patrullera | Babor | 2 | 8.571 FPS |
| N-01 Lancha patrullera | Estribor | 2 | 8.571 FPS |
| N-01 Lancha patrullera | Daño por vida | 2 | por evento |
| N-01 Lancha patrullera | Destrucción | 1 | 6.0 FPS |
| N-02 Lancha torpedera | Navegación | 2 | 8.571 FPS |
| N-02 Lancha torpedera | Babor | 2 | 8.571 FPS |
| N-02 Lancha torpedera | Estribor | 2 | 8.571 FPS |
| N-02 Lancha torpedera | Daño por vida | 2 | por evento |
| N-02 Lancha torpedera | Destrucción | 1 | 6.0 FPS |
| N-03 Corbeta | Navegación | 2 | 8.571 FPS |
| N-03 Corbeta | Babor | 1 | 8.571 FPS |
| N-03 Corbeta | Estribor | 2 | 8.571 FPS |
| N-03 Corbeta | Daño por vida | 2 | por evento |
| N-03 Corbeta | Destrucción | 1 | 6.0 FPS |
| N-04 Submarino | Navegación | 3 | 8.571 FPS |
| N-04 Submarino | Emergencia | 3 | 5.0 FPS |
| N-04 Submarino | Inmersión | 3 | 5.0 FPS |
| N-04 Submarino | Daño por vida | 2 | por evento |
| N-04 Submarino | Destrucción | 1 | 6.0 FPS |
| N-05 Destructor | Navegación | 2 | 10.0 FPS |
| N-05 Destructor | Giro a babor | 3 | por evento |
| N-05 Destructor | Disparo | 1 | por evento |
| N-05 Destructor | Daño por vida | 2 | por evento |
| N-05 Destructor | Destrucción | 3 | 6.0 FPS |
| N-06 Crucero blindado | Navegación | 2 | 8.571 FPS |
| N-06 Crucero blindado | Babor | 2 | 8.571 FPS |
| N-06 Crucero blindado | Estribor | 2 | 8.571 FPS |
| N-06 Crucero blindado | Daño por vida | 2 | por evento |
| N-06 Crucero blindado | Destrucción | 1 | 6.0 FPS |

La tabla de corrección 02 sustituye los recuentos marítimos históricos. [Coordenadas y anclas](FRAME-INVENTORY.md)

## Ampliación de la corrección 02

| Modelo | Estado nuevo | Cuadros | Pasos/cuadro | Archivo |
| --- | --- | --- | --- | --- |
| N-01 Lancha patrullera | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | critico | 1 | — | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-02 Lancha torpedera | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | critico | 1 | — | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-03 Corbeta | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | critico | 1 | — | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-04 Submarino | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | critico | 1 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | preparando | 3 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-transiciones.png |
| N-04 Submarino | preparandoInmersion | 3 | 8 | ui/piloto/sprites/enemies/naval/submarine/ampliacion-transiciones.png |
| N-05 Destructor | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | critico | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | hundimiento | 4 | 24 | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | derecha | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-06 Crucero blindado | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | critico | 1 | — | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| Efectos marítimos | estela | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |
| Efectos marítimos | espuma | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |
| Efectos marítimos | burbujas | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |
| Efectos marítimos | ondas | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |
| Efectos marítimos | restos | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |
