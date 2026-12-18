# Proyectiles y armamento (etapa 6)

**No hay lámina de armas.** La imagen que acompañaba al pedido (`hlpiloto/6/6.png`) es la misma lámina de vehículos de la etapa 5 (`recursos/originales/etapa5-vehiculos.png`). Por eso todos los proyectiles son **procedurales provisorios**: pixel art dibujado por código en `ui/piloto/dibujoProyectiles.js`, generado una sola vez al crear el pintor (en sus cuadros, sus 16 ángulos y la variante de alto contraste) y solo copiado durante la partida.

| Archivo | Qué es |
|---|---|
| `animations.json` | Descripción de cada proyectil procedural (forma, color, celda de referencia, caja de choque, cuadros, pasos por cuadro, si gira, estela, haz, crecimiento). Generado por la armería. |
| `preview.png` | Todos los sprites procedurales, ampliados. Generado por la armería (`node pruebas/navegador.mjs armeria auto`). |

## Estructura pedida y estado

| Archivo pedido | Estado |
|---|---|
| `weapons-original.png` | **Falta**: no se recibió lámina de armas. |
| `player/bullets.png`, `cannon.png`, `plasma.png`, `laser.png`, `missiles.png`, `pulse.png`, `special.png` | **Pendientes.** Procedurales: trazadora (1.0), obús, plasma con estela, haz verde, misil blanco, anillo violeta y onda dorada. |
| `enemy/bullets.png`, `energy.png`, `missiles.png`, `mines.png`, `laser.png`, `waves.png` | **Pendientes.** Procedurales: bola (1.0), dardo, bola grande, rombo que gira, misil y cohete, mina con espinas, haz magenta con aviso y onda violeta. |
| `effects/muzzle-flash.png`, `trails.png`, `impacts.png`, `charge.png` | **Pendientes.** Procedurales: fogonazo por arma con luz temporal, estelas (humo de partículas y estelas dibujadas), impactos con el sistema de partículas y carga de los haces. Las láminas `hlpiloto/7/7.png` y `7-2.png` traen fogonazos, estelas y anillos que podrían servir, pero son de la etapa 7 y tienen fondo de color (no transparente). |

No se crearon PNG vacíos ni copias de lo procedural con esos nombres, para no dar por terminados recursos que no existen. Cuando llegue la lámina: procesarla con `herramientas/recortar.js` (como en las etapas 1 a 5), cargarla con `sprites.js` y usar los sprites procedurales como alternativa si falla la carga.

## Convención visual

- **Aliados**: amarillo, dorado, verde, celeste y blanco (y violeta claro en el pulso); formas alargadas hacia arriba (trazadora, obús, plasma, misil) o anillos y ondas que se abren.
- **Enemigos**: rojo, naranja, violeta y magenta; formas redondas, dardos, rombos, minas con espinas y misiles hacia abajo.
- El cuerpo opaco de cada sprite mide lo que su caja de choque; los brillos, halos y estelas no chocan.
- **Alto contraste** (tecla C en el juego): contorno blanco en todos los proyectiles enemigos.
