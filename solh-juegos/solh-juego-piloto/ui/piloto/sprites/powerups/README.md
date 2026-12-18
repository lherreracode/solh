# Premios y potenciadores (etapa 8)

Hojas generadas con `herramientas/recortar.js` y `herramientas/etapa8.json` a partir de `hlpiloto/8/8.png`. El original se conserva sin cambios en `recursos/originales/etapa8-premios.png` (1536×1024, RGBA) y **no** se copia a `originals/` dentro de esta carpeta: es el mismo criterio de las etapas 1 a 7, así el `.deb` no crece 2,5 MB con una imagen que el juego no usa.

## Estado de los 16 premios

| Premio | Carpeta | Icono | Origen del icono |
|---|---|---|---|
| Potencia (P) | `power/` | ✔ | ficha + brillo + moneda giratoria (9 cuadros) |
| Escoltas (E) | `escort/` | ✔ | ficha + alas |
| Rizo (R) | `roll/` | ✔ | ficha + alas |
| Vida extra (V) | `life/` | ✔ | ficha + alas + `"unoArriba"` |
| Escudo (S) | `shield/` | ✔ | ficha; `activation.png` con 9 cuadros de la fila del escudo |
| Misiles (M) | `missiles/` | ✔ | ficha |
| Láser (L) | `laser/` | ✔ | ficha + variante alternativa |
| Tiempo lento (T) | `slow-time/` | ✔ | ficha |
| Superbomba (B) | `bomb/` | ✔ | ficha |
| Doble puntuación (D) | `double-score/` | ✔ | ficha |
| Disparo rápido (F) | `rapid-fire/` | ✔ | ficha |
| Hipervelocidad (H) | `hyper-speed/` | ✔ | ImageGen: doble chevrón cian en ficha octogonal azul oscuro con borde plateado |
| Potencia máxima (U) | `max-power/` | ✔ | ficha con matiz magenta |
| Imán (C) | `magnet/` | ✔ | ImageGen: imán rojo en U con puntas metálicas, sobre ficha octogonal azul oscuro con borde plateado |
| Premio sorpresa (?) | `mystery/` | ✔ | estrella; `reveal.png` con 9 cuadros |
| Superpoder LH (LH) | `lh-special/` | ✔ | recorte de la fila LH |

Los dos iconos nuevos son pixel art con esquinas transparentes, sin texto ni sombras externas. El dibujo procedural se conserva como reserva si una hoja no carga. Cada carpeta con icono tiene `icon.png` (celda 32×32) y `animations.json`. La lámina **no trae los 16 premios**: trae 14 fichas reconocibles.

## Efectos

- `effects/pickup.png`: animación `recogida` (6 cuadros, celda 64×64) recortada de la fila de estrellas; se usa al recoger cualquier premio.
- `shield/activation.png` y `mystery/reveal.png`: activación del escudo y revelación del premio sorpresa.
- `effects/spawn.png`, `glow.png`, `activation.png` y `expiration.png` **no existen**: la aparición, el destello, la activación y la expiración se resuelven con el motor de efectos de la etapa 7 y con transformaciones procedurales (`dibujoPremios.js`). Tampoco hay fotogramas definitivos de flotación ni de expiración por premio.

## Problemas de la lámina y recursos a regenerar

- No hay cuadrícula exacta: las zonas se delimitaron a mano en `herramientas/etapa8.json` y se descarta todo píxel con alfa < 200.
- Faltan las cuatro hojas de efectos de la estructura del pedido (`spawn`, `glow`, `activation`, `expiration`) y los cuadros de flotación/expiración de cada premio.
- La ficha de potencia máxima se obtuvo teñiendo otra ficha; conviene regenerarla con arte propio.
- Como en el resto de las etapas, la lámina usa una mascota/estética que no es la del `lh-reposo.png` original; la identidad LH se conserva en el superpoder y en el HUD.

## Configuración

La campaña sigue con **P/E/R/V** y las probabilidades de la 1.0. Los doce premios nuevos son experimentales y solo se activan con `localStorage['solh.games.v1.piloto.powerups'] = '1'` antes de cargar el juego, o con `crearJuego({ premios: { ampliados: true } })` en pruebas. `premios.js` expone tablas por rareza, nivel y capítulo; `pruebas/navegador/premios.html` es el laboratorio de desarrollo (no entra en el `.deb`).

## Verificación

`node --test pruebas/*.test.js`, `node pruebas/huella.mjs`, `node pruebas/navegador.mjs premios auto` y `node pruebas/navegador.mjs integracion`. Resultados y capturas en `PROGRESS.md` y `docs/capturas/etapa8-*.png`.
