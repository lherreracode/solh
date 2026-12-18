# Inventario de entidades

La caja lógica se expresa en píxeles del motor de 240 × 320. Los datos originales de catálogo y el detalle por celda están en [inventory.json](inventory.json).

## Aeronaves del jugador

| ID | Nombre | Caja lógica | Nivel mínimo o encuentro | Disponibles / seleccionables / visibles correctamente | Estado |
| --- | --- | --- | --- | --- | --- |
| lh-classic | LH-01 Classic | 8×8 | — | 48 / 41 / 37 | arte integrado, validación parcial |
| lh-thunder | LH-02 Thunder | 10×9 | — | 36 / 48 / 8 | arte integrado, validación parcial |
| lh-ghost | LH-03 Ghost | 8×9 | — | 36 / 48 / 8 | arte integrado, validación parcial |
| lh-viper | LH-04 Viper | 8×9 | — | 36 / 48 / 8 | arte integrado, validación parcial |
| lh-phoenix | LH-05 Phoenix | 10×9 | — | 36 / 48 / 8 | arte integrado, validación parcial |
| lh-omega | LH-06 Omega | 10×10 | — | 36 / 48 / 8 | arte integrado, validación parcial |

### LH-01 Classic · `lh-classic`

- Hoja o recurso de reserva. ui/piloto/sprites/player/lh-classic/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, ascenso, rizo, dano, destruccion, disparo.
- Estados que apuntan a celdas vacías o asignadas a otro estado. reaparicion.
- Faltantes o resueltos por código. descenso dedicado en el selector, inclinación leve con cuadros independientes, habilidad y reaparición propias.
- Observación. Cuadro normal defectuoso omitido; descenso original invertido. La fila declarada de reaparición está vacía; habilidad apunta a fotogramas de reaparición.
- Mejora. Corregir distribución de filas, verificar píxeles por celda y repetir giros, rizo, disparo, daño, destrucción y reaparición en Chromium.

### LH-02 Thunder · `lh-thunder`

- Hoja o recurso de reserva. ui/piloto/sprites/player/lh-thunder/animations.json
- Estados con cuadros seleccionables. normal, habilidad.
- Estados que apuntan a celdas vacías o asignadas a otro estado. izquierda, derecha, ascenso, rizo, disparo, dano, destruccion, reaparicion.
- Faltantes o resueltos por código. descenso dedicado en el selector, inclinación leve con cuadros independientes, habilidad y reaparición dibujadas como estados originales independientes.
- Observación. El atlas compacta los estados y el manifiesto asume una fila por estado; se seleccionan filas cruzadas, y daño, destrucción y reaparición apuntan a filas vacías.
- Mejora. Corregir distribución de filas, verificar píxeles por celda y repetir giros, rizo, disparo, daño, destrucción y reaparición en Chromium.

### LH-03 Ghost · `lh-ghost`

- Hoja o recurso de reserva. ui/piloto/sprites/player/lh-ghost/animations.json
- Estados con cuadros seleccionables. normal, habilidad.
- Estados que apuntan a celdas vacías o asignadas a otro estado. izquierda, derecha, ascenso, rizo, disparo, dano, destruccion, reaparicion.
- Faltantes o resueltos por código. descenso dedicado en el selector, inclinación leve con cuadros independientes, habilidad y reaparición dibujadas como estados originales independientes.
- Observación. El atlas compacta los estados y el manifiesto asume una fila por estado; se seleccionan filas cruzadas, y daño, destrucción y reaparición apuntan a filas vacías.
- Mejora. Corregir distribución de filas, verificar píxeles por celda y repetir giros, rizo, disparo, daño, destrucción y reaparición en Chromium.

### LH-04 Viper · `lh-viper`

- Hoja o recurso de reserva. ui/piloto/sprites/player/lh-viper/animations.json
- Estados con cuadros seleccionables. normal, habilidad.
- Estados que apuntan a celdas vacías o asignadas a otro estado. izquierda, derecha, ascenso, rizo, disparo, dano, destruccion, reaparicion.
- Faltantes o resueltos por código. descenso dedicado en el selector, inclinación leve con cuadros independientes, habilidad y reaparición dibujadas como estados originales independientes.
- Observación. El atlas compacta los estados y el manifiesto asume una fila por estado; se seleccionan filas cruzadas, y daño, destrucción y reaparición apuntan a filas vacías.
- Mejora. Corregir distribución de filas, verificar píxeles por celda y repetir giros, rizo, disparo, daño, destrucción y reaparición en Chromium.

### LH-05 Phoenix · `lh-phoenix`

- Hoja o recurso de reserva. ui/piloto/sprites/player/lh-phoenix/animations.json
- Estados con cuadros seleccionables. normal, habilidad.
- Estados que apuntan a celdas vacías o asignadas a otro estado. izquierda, derecha, ascenso, rizo, disparo, dano, destruccion, reaparicion.
- Faltantes o resueltos por código. descenso dedicado en el selector, inclinación leve con cuadros independientes, habilidad y reaparición dibujadas como estados originales independientes.
- Observación. El atlas compacta los estados y el manifiesto asume una fila por estado; se seleccionan filas cruzadas, y daño, destrucción y reaparición apuntan a filas vacías.
- Mejora. Corregir distribución de filas, verificar píxeles por celda y repetir giros, rizo, disparo, daño, destrucción y reaparición en Chromium.

### LH-06 Omega · `lh-omega`

- Hoja o recurso de reserva. ui/piloto/sprites/player/lh-omega/animations.json
- Estados con cuadros seleccionables. normal, habilidad.
- Estados que apuntan a celdas vacías o asignadas a otro estado. izquierda, derecha, ascenso, rizo, disparo, dano, destruccion, reaparicion.
- Faltantes o resueltos por código. descenso dedicado en el selector, inclinación leve con cuadros independientes, habilidad y reaparición dibujadas como estados originales independientes.
- Observación. El atlas compacta los estados y el manifiesto asume una fila por estado; se seleccionan filas cruzadas, y daño, destrucción y reaparición apuntan a filas vacías.
- Mejora. Corregir distribución de filas, verificar píxeles por celda y repetir giros, rizo, disparo, daño, destrucción y reaparición en Chromium.

## Escolta

| ID | Nombre | Caja lógica | Nivel mínimo o encuentro | Disponibles / seleccionables / visibles correctamente | Estado |
| --- | --- | --- | --- | --- | --- |
| escolta | Escolta lateral | — | — | 32 / 30 / 30 | arte integrado, validación parcial |

### Escolta lateral · `escolta`

- Hoja o recurso de reserva. ui/piloto/sprites/escorts/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, ascenso, disparo, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. descenso dedicado, fogonazo separado, hélice separada.
- Observación. Descenso de la lámina invertido; fogonazo y hélice incorporados.
- Mejora. Recortar descenso corregido y separar el fogonazo.

## Cazas enemigos

| ID | Nombre | Caja lógica | Nivel mínimo o encuentro | Disponibles / seleccionables / visibles correctamente | Estado |
| --- | --- | --- | --- | --- | --- |
| caza | Caza ligero | 10×9 | — | 16 / 15 / 15 | arte integrado, validación parcial |
| rojo | Caza rojo | 10×9 | — | 16 / 15 / 15 | arte integrado, validación parcial |
| pesado | Caza pesado | 14×11 | — | 16 / 16 / 16 | arte integrado, validación parcial |
| interceptor | Interceptor | 9×9 | 4 | 16 / 16 / 16 | arte integrado, validación parcial |
| ataque | Caza de ataque | 12×10 | 6 | 16 / 16 / 16 | arte integrado, validación parcial |
| elite | Caza élite | 12×11 | 9 | 16 / 16 / 16 | arte integrado, validación parcial |
| experimental | Caza experimental | 13×12 | 18 | 16 / 16 / 16 | arte integrado, validación parcial |
| nocturno | Caza nocturno | 11×10 | 16 | 15 / 15 / 15 | arte integrado, validación parcial |

### Caza ligero · `caza`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/fighters/light/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. ataque dedicado, impacto dedicado, daño crítico aplicable: vida de un impacto.
- Observación. El impacto se representa con un destello blanco.
- Mejora. Comprobar reconocimiento en vuelo rápido sobre los cuatro capítulos y diferenciar la silueta.

### Caza rojo · `rojo`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/fighters/red/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. ataque dedicado, impacto dedicado, daño crítico aplicable: vida de un impacto.
- Observación. El impacto se representa con un destello blanco.
- Mejora. Comprobar reconocimiento en vuelo rápido sobre los cuatro capítulos y diferenciar la silueta.

### Caza pesado · `pesado`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/fighters/heavy/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. ataque dedicado, impacto dedicado.
- Observación. El doble motor se distingue poco.
- Mejora. Comprobar reconocimiento en vuelo rápido sobre los cuatro capítulos y diferenciar la silueta.

### Interceptor · `interceptor`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/fighters/interceptor/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. ataque dedicado, impacto dedicado.
- Observación. Estrellas blancas de la lámina original.
- Mejora. Comprobar reconocimiento en vuelo rápido sobre los cuatro capítulos y diferenciar la silueta.

### Caza de ataque · `ataque`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/fighters/assault/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. ataque dedicado, impacto dedicado.
- Observación. Comparte marcas rojas y silueta parecida al experimental.
- Mejora. Comprobar reconocimiento en vuelo rápido sobre los cuatro capítulos y diferenciar la silueta.

### Caza élite · `elite`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/fighters/elite/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. ataque dedicado, impacto dedicado.
- Observación. Paleta negra y roja distinta de la violeta solicitada.
- Mejora. Comprobar reconocimiento en vuelo rápido sobre los cuatro capítulos y diferenciar la silueta.

### Caza experimental · `experimental`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/fighters/experimental/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. ataque dedicado, impacto dedicado.
- Observación. Se parece al caza de ataque a tamaño de juego.
- Mejora. Comprobar reconocimiento en vuelo rápido sobre los cuatro capítulos y diferenciar la silueta.

### Caza nocturno · `nocturno`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/fighters/nocturnal/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. ataque dedicado, impacto dedicado.
- Observación. Disparo y propulsión especial de la fuente quedan como referencia.
- Mejora. Comprobar reconocimiento en vuelo rápido sobre los cuatro capítulos y diferenciar la silueta.

## Bombarderos

| ID | Nombre | Caja lógica | Nivel mínimo o encuentro | Disponibles / seleccionables / visibles correctamente | Estado |
| --- | --- | --- | --- | --- | --- |
| bombardero | B-01 Clásico | 30×20 | 4 | 11 / 10 / 10 | arte integrado, validación parcial |
| bpesado | B-02 Pesado | 34×22 | 6 | 11 / 10 / 10 | arte integrado, validación parcial |
| bnaval | B-03 Naval | 30×20 | 8 | 11 / 10 / 10 | arte integrado, validación parcial |
| bfortaleza | B-04 Fortaleza | 44×26 | 11 | 3 / 3 / 3 | arte integrado, validación parcial |
| bfantasma | B-05 Fantasma | 34×22 | 16 | 11 / 10 / 10 | arte integrado, validación parcial |
| btitan | B-06 Titán | 48×28 | 18 | 10 / 10 / 10 | arte integrado, validación parcial |

### B-01 Clásico · `bombardero`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/bombers/classic/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. impacto dedicado, aviso de ataque en sprite, animación de hélices, segundo cuadro limpio de vuelo.
- Observación. Dos motores visibles frente a cuatro del diseño. Segundo cuadro con ala cortada.
- Mejora. Validar alineación de fuego, motores y daño; completar estados faltantes según modelo.

### B-02 Pesado · `bpesado`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/bombers/heavy/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. impacto dedicado, aviso de ataque en sprite, animación de hélices, segundo cuadro limpio de vuelo.
- Observación. Dos motores visibles frente a cuatro del diseño.
- Mejora. Validar alineación de fuego, motores y daño; completar estados faltantes según modelo.

### B-03 Naval · `bnaval`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/bombers/naval/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. impacto dedicado, aviso de ataque en sprite, animación de hélices, segundo cuadro limpio de vuelo.
- Observación. Hélices fijas y estrellas blancas.
- Mejora. Validar alineación de fuego, motores y daño; completar estados faltantes según modelo.

### B-04 Fortaleza · `bfortaleza`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/bombers/fortress/animations.json
- Estados con cuadros seleccionables. normal, dano, ataque.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. impacto dedicado, giros dibujados, destrucción en sprite, vuelo multicadro.
- Observación. El aviso cambia a la variante con reactor; giro Canvas y explosión por efectos.
- Mejora. Validar alineación de fuego, motores y daño; completar estados faltantes según modelo.

### B-05 Fantasma · `bfantasma`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/bombers/phantom/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. impacto dedicado, aviso de ataque en sprite, animación de hélices, segundo cuadro limpio de vuelo.
- Observación. Negro y rojo en vez de violeta; hélices fijas.
- Mejora. Validar alineación de fuego, motores y daño; completar estados faltantes según modelo.

### B-06 Titán · `btitan`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/bombers/titan/animations.json
- Estados con cuadros seleccionables. normal, izquierda, derecha, dano, ataque, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. impacto dedicado, más cuadros de transición y de explosión.
- Observación. Solo un cuadro por giro y un cuadro de explosión.
- Mejora. Validar alineación de fuego, motores y daño; completar estados faltantes según modelo.

## Enemigos terrestres

| ID | Nombre | Caja lógica | Nivel mínimo o encuentro | Disponibles / seleccionables / visibles correctamente | Estado |
| --- | --- | --- | --- | --- | --- |
| bateria | G-01 Torreta antiaérea | 11×11 | 1 | 0 / 0 / 0 | procedural en uso |
| tanqueLigero | G-02 Tanque ligero | 12×14 | 6 | 11 / 8 / 8 | arte integrado, validación parcial |
| tanquePesado | G-03 Tanque pesado | 16×18 | 7 | 11 / 8 / 8 | arte integrado, validación parcial |
| lanzamisiles | G-04 Lanzamisiles | 14×16 | 8 | 11 / 8 / 8 | arte integrado, validación parcial |
| bunker | G-05 Búnker blindado | 20×16 | 11 | 0 / 0 / 0 | procedural en uso |
| bateriaDoble | G-06 Batería antiaérea doble | 20×14 | 12 | 0 / 0 / 0 | procedural en uso |

### G-01 Torreta antiaérea · `bateria`

- Hoja o recurso de reserva. dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. movimiento, giros y daños en hojas propias.
- Observación. Casco o vehículo procedural.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### G-02 Tanque ligero · `tanqueLigero`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/ground/light-tank/animations.json
- Estados con cuadros seleccionables. normal, disparo, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. giros dedicados en el motor, torreta separada.
- Observación. Torreta incorporada en la lámina.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### G-03 Tanque pesado · `tanquePesado`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/ground/heavy-tank/animations.json
- Estados con cuadros seleccionables. normal, disparo, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. giros dedicados en el motor, torreta separada.
- Observación. Torreta incorporada en la lámina.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### G-04 Lanzamisiles · `lanzamisiles`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/ground/missile-launcher/animations.json
- Estados con cuadros seleccionables. normal, disparo, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. giros dedicados en el motor, torreta separada.
- Observación. Torreta incorporada en la lámina.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### G-05 Búnker blindado · `bunker`

- Hoja o recurso de reserva. dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. movimiento, giros y daños en hojas propias.
- Observación. Casco o vehículo procedural.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### G-06 Batería antiaérea doble · `bateriaDoble`

- Hoja o recurso de reserva. dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. movimiento, giros y daños en hojas propias.
- Observación. Casco o vehículo procedural.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

## Enemigos marítimos

| ID | Nombre | Caja lógica | Nivel mínimo o encuentro | Disponibles / seleccionables / visibles correctamente | Estado |
| --- | --- | --- | --- | --- | --- |
| lancha | N-01 Lancha patrullera | 7×16 | 1 | 0 / 0 / 0 | procedural en uso |
| torpedera | N-02 Lancha torpedera | 7×18 | 2 | 0 / 0 / 0 | procedural en uso |
| corbeta | N-03 Corbeta | 12×30 | 3 | 0 / 0 / 0 | procedural en uso |
| submarino | N-04 Submarino | 8×30 | 4 | 0 / 0 / 0 | procedural en uso |
| destructor | N-05 Destructor | 14×44 | 16 | 11 / 8 / 8 | arte integrado, validación parcial |
| crucero | N-06 Crucero blindado | 18×56 | 17 | 0 / 0 / 0 | procedural en uso |

### N-01 Lancha patrullera · `lancha`

- Hoja o recurso de reserva. dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. navegación limpia, giros, daño localizado, avería de propulsión, crítico, destrucción, hundimiento.
- Observación. Espuma fusionada con los fotogramas del casco en la fuente, por eso se usa la patrullera Canvas.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### N-02 Lancha torpedera · `torpedera`

- Hoja o recurso de reserva. dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. navegación limpia, giros, daño localizado, avería de propulsión, crítico, destrucción, hundimiento.
- Observación. Casco o vehículo procedural.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### N-03 Corbeta · `corbeta`

- Hoja o recurso de reserva. dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. navegación limpia, giros, daño localizado, avería de propulsión, crítico, destrucción, hundimiento.
- Observación. Casco o vehículo procedural.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### N-04 Submarino · `submarino`

- Hoja o recurso de reserva. dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. navegación limpia, giros, daño localizado, avería de propulsión, crítico, destrucción, hundimiento, periscopio independiente, emergencia e inmersión en cuadros propios, preparación de inmersión visible.
- Observación. Emergencia e inmersión se representan por opacidad; periscopio sin sprite propio.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### N-05 Destructor · `destructor`

- Hoja o recurso de reserva. ui/piloto/sprites/enemies/naval/destroyer/animations.json
- Estados con cuadros seleccionables. normal, disparo, dano, destruccion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. giros seleccionados en partida, daño localizado separado, hundimiento con sprite.
- Observación. Torretas incorporadas; fila de giro disponible pero sin selector de rumbo; humo y fuego horneados.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

### N-06 Crucero blindado · `crucero`

- Hoja o recurso de reserva. dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. navegación limpia, giros, daño localizado, avería de propulsión, crítico, destrucción, hundimiento.
- Observación. Casco o vehículo procedural.
- Mejora. Separar casco, armas y efectos con anclas estables; comprobar tamaños contra hitbox.

## Minijefes

| ID | Nombre | Caja lógica | Nivel mínimo o encuentro | Disponibles / seleccionables / visibles correctamente | Estado |
| --- | --- | --- | --- | --- | --- |
| bombardero-pesado | Bombardero pesado | 52×26 | — | 0 / 0 / 0 | procedural en uso |
| m01-barracuda | Barracuda | 56×30 | 1 | 18 / 18 / 18 | arte integrado, validación parcial |
| m02-tiburon | Tiburón de acero | 54×28 | 2 | 18 / 18 / 18 | arte integrado, validación parcial |
| m03-manta | Manta | 62×30 | 3 | 18 / 18 / 18 | arte integrado, validación parcial |
| m04-kraken | Kraken | 66×34 | 4 | 18 / 18 / 18 | arte integrado, validación parcial |
| m05-cobra | Cobra | 56×30 | 6 | 18 / 18 / 18 | arte integrado, validación parcial |
| m06-rinoceronte | Rinoceronte | 58×34 | 7 | 18 / 18 / 18 | arte integrado, validación parcial |
| m07-cocodrilo | Cocodrilo | 64×30 | 8 | 18 / 18 / 18 | arte integrado, validación parcial |
| m08-escorpion | Escorpión | 60×32 | 9 | 18 / 18 / 18 | arte integrado, validación parcial |
| m09-titan | Titán | 68×36 | 11 | 18 / 18 / 18 | arte integrado, validación parcial |
| m10-fenix | Fénix | 62×32 | 12 | 18 / 18 / 18 | arte integrado, validación parcial |
| m11-centinela | Centinela | 72×30 | 13 | 18 / 18 / 18 | arte integrado, validación parcial |
| m12-avispa | Avispa | 50×26 | 14 | 18 / 18 / 18 | arte integrado, validación parcial |
| m13-fantasma | Fantasma | 54×28 | 16 | 18 / 18 / 18 | arte integrado, validación parcial |
| m14-leviatan | Leviatán | 70×36 | 17 | 18 / 18 / 18 | arte integrado, validación parcial |
| m15-tormenta | Tormenta | 56×30 | 18 | 18 / 18 / 18 | arte integrado, validación parcial |
| m16-nemesis | Némesis | 76×40 | 19 | 18 / 18 / 18 | arte integrado, validación parcial |

### Bombardero pesado · `bombardero-pesado`

- Hoja o recurso de reserva. Bombardero pesado generado en arte.js; piezas compartidas o Canvas.
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. hoja propia, transición de daño y destrucción en sprites.
- Observación. Silueta procedural de nivel 1.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Barracuda · `m01-barracuda`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m01-barracuda/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Tiburón de acero · `m02-tiburon`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m02-tiburon/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Manta · `m03-manta`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m03-manta/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Kraken · `m04-kraken`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m04-kraken/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Cobra · `m05-cobra`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m05-cobra/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Rinoceronte · `m06-rinoceronte`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m06-rinoceronte/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Cocodrilo · `m07-cocodrilo`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m07-cocodrilo/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Escorpión · `m08-escorpion`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m08-escorpion/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Titán · `m09-titan`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m09-titan/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Fénix · `m10-fenix`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m10-fenix/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Centinela · `m11-centinela`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m11-centinela/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Avispa · `m12-avispa`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m12-avispa/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Fantasma · `m13-fantasma`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m13-fantasma/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Leviatán · `m14-leviatan`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m14-leviatan/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Tormenta · `m15-tormenta`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m15-tormenta/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

### Némesis · `m16-nemesis`

- Hoja o recurso de reserva. ui/piloto/sprites/minibosses/m16-nemesis/animations.json
- Estados con cuadros seleccionables. esperando, entrada, presentacion, combate, transicionFase, danoCritico, derrota, destruccion, recompensa, eliminacion.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. casco propio de referencia limpia, componentes y transiciones artísticas independientes.
- Observación. Silueta provisional; referencias originales opacas y con efectos.
- Mejora. Crear variantes de silueta por fase y separar las piezas destructibles.

## Jefes principales

| ID | Nombre | Caja lógica | Nivel mínimo o encuentro | Disponibles / seleccionables / visibles correctamente | Estado |
| --- | --- | --- | --- | --- | --- |
| b01-poseidon | Poseidón | 76×44 | 5 | 36 / 29 / 29 | arte integrado, validación parcial |
| b02-coloso | Coloso | 78×48 | 10 | 35 / 30 / 30 | arte integrado, validación parcial |
| b03-anubis | Anubis | 74×46 | 15 | 35 / 32 / 32 | arte integrado, validación parcial |
| b04-omega | Omega | 88×52 | 20 | 36 / 32 / 32 | arte integrado, validación parcial |

### Poseidón · `b01-poseidon`

- Hoja o recurso de reserva. ui/piloto/sprites/bosses/b01-poseidon/animations.json
- Estados con cuadros seleccionables. advertencia, entrada, presentacion, preparacion, combate, transicionFase, transformacion, danoCritico, derrota, destruccion, recompensa, finalizacionNivel, eliminacion, capaDanos.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. transiciones artísticas por fase, componentes definitivos en capas separadas.
- Observación. Poseidón tiene casco redibujado y piezas dinámicas; la transformación sigue compuesta en Canvas.
- Mejora. Distinguir visualmente las fases, las piezas destruidas y la exposición del núcleo.

### Coloso · `b02-coloso`

- Hoja o recurso de reserva. ui/piloto/sprites/bosses/b02-coloso/animations.json
- Estados con cuadros seleccionables. advertencia, entrada, presentacion, preparacion, combate, transicionFase, transformacion, danoCritico, derrota, destruccion, recompensa, finalizacionNivel, eliminacion, capaNucleo, capaDanos.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. transiciones artísticas por fase, componentes definitivos en capas separadas.
- Observación. Silueta provisional; parte de los alias son copias de capas y parte del cambio de fase se obtiene por escala.
- Mejora. Distinguir visualmente las fases, las piezas destruidas y la exposición del núcleo.

### Anubis · `b03-anubis`

- Hoja o recurso de reserva. ui/piloto/sprites/bosses/b03-anubis/animations.json
- Estados con cuadros seleccionables. advertencia, entrada, presentacion, preparacion, combate, transicionFase, transformacion, danoCritico, derrota, destruccion, recompensa, finalizacionNivel, eliminacion, capaNucleo, capaEscudo, capaDanos.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. transiciones artísticas por fase, componentes definitivos en capas separadas.
- Observación. Silueta provisional; parte de los alias son copias de capas y parte del cambio de fase se obtiene por escala.
- Mejora. Distinguir visualmente las fases, las piezas destruidas y la exposición del núcleo.

### Omega · `b04-omega`

- Hoja o recurso de reserva. ui/piloto/sprites/bosses/b04-omega/animations.json
- Estados con cuadros seleccionables. advertencia, entrada, presentacion, preparacion, combate, transicionFase, transformacion, danoCritico, derrota, destruccion, recompensa, finalizacionNivel, eliminacion, capaNucleo, capaEscudo, capaDanos.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. transiciones artísticas por fase, componentes definitivos en capas separadas.
- Observación. Silueta provisional; parte de los alias son copias de capas y parte del cambio de fase se obtiene por escala.
- Mejora. Distinguir visualmente las fases, las piezas destruidas y la exposición del núcleo.

## Jefes de la ruta clásica

| ID | Nombre | Caja lógica | Nivel mínimo o encuentro | Disponibles / seleccionables / visibles correctamente | Estado |
| --- | --- | --- | --- | --- | --- |
| jefe-clasico-1 | Jefe clásico · variante 1 | 70×38 | 5 | 0 / 0 / 0 | procedural en uso |
| jefe-clasico-2 | Jefe clásico · variante 2 | 70×38 | 10 | 0 / 0 / 0 | procedural en uso |
| jefe-clasico-3 | Jefe clásico · variante 3 | 70×38 | 15 | 0 / 0 / 0 | procedural en uso |
| jefe-clasico-4 | Jefe clásico · variante 4 | 70×38 | 20 | 0 / 0 / 0 | procedural en uso |

### Jefe clásico · variante 1 · `jefe-clasico-1`

- Hoja o recurso de reserva. pixel.js: jefe(variante)
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. hoja dedicada por estado.
- Observación. Silueta geométrica generada en Canvas para la configuración clásica.
- Mejora. Revisar solo si se decide renovar el estilo clásico.

### Jefe clásico · variante 2 · `jefe-clasico-2`

- Hoja o recurso de reserva. pixel.js: jefe(variante)
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. hoja dedicada por estado.
- Observación. Silueta geométrica generada en Canvas para la configuración clásica.
- Mejora. Revisar solo si se decide renovar el estilo clásico.

### Jefe clásico · variante 3 · `jefe-clasico-3`

- Hoja o recurso de reserva. pixel.js: jefe(variante)
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. hoja dedicada por estado.
- Observación. Silueta geométrica generada en Canvas para la configuración clásica.
- Mejora. Revisar solo si se decide renovar el estilo clásico.

### Jefe clásico · variante 4 · `jefe-clasico-4`

- Hoja o recurso de reserva. pixel.js: jefe(variante)
- Estados con cuadros seleccionables. —.
- Estados que apuntan a celdas vacías o asignadas a otro estado. —.
- Faltantes o resueltos por código. hoja dedicada por estado.
- Observación. Silueta geométrica generada en Canvas para la configuración clásica.
- Mejora. Revisar solo si se decide renovar el estilo clásico.
