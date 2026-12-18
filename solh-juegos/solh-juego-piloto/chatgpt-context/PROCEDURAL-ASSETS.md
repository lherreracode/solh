# Recursos procedurales

| Entidad | Reserva o efectos |
| --- | --- |
| lh-classic | arte.js y pixel.js, rotación Canvas en inclinación leve |
| lh-thunder | arte.js y pixel.js, rotación Canvas en inclinación leve |
| lh-ghost | arte.js y pixel.js, rotación Canvas en inclinación leve |
| lh-viper | arte.js y pixel.js, rotación Canvas en inclinación leve |
| lh-phoenix | arte.js y pixel.js, rotación Canvas en inclinación leve |
| lh-omega | arte.js y pixel.js, rotación Canvas en inclinación leve |
| escolta | arte.js y pixel.js |
| caza | arte.js y pixel.js; impactos y proyectiles dibujados por el motor |
| rojo | arte.js y pixel.js; impactos y proyectiles dibujados por el motor |
| pesado | arte.js y pixel.js; impactos y proyectiles dibujados por el motor |
| interceptor | arte.js y pixel.js; impactos y proyectiles dibujados por el motor |
| ataque | arte.js y pixel.js; impactos y proyectiles dibujados por el motor |
| elite | arte.js y pixel.js; impactos y proyectiles dibujados por el motor |
| experimental | arte.js y pixel.js; impactos y proyectiles dibujados por el motor |
| nocturno | arte.js y pixel.js; impactos y proyectiles dibujados por el motor |
| bombardero | arte.js, giro Canvas según disponibilidad y efectos.js |
| bpesado | arte.js, giro Canvas según disponibilidad y efectos.js |
| bnaval | arte.js, giro Canvas según disponibilidad y efectos.js |
| bfortaleza | arte.js, giro Canvas según disponibilidad y efectos.js |
| bfantasma | arte.js, giro Canvas según disponibilidad y efectos.js |
| btitan | arte.js, giro Canvas según disponibilidad y efectos.js |
| bateria | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| tanqueLigero | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| tanquePesado | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| lanzamisiles | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| bunker | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| bateriaDoble | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| lancha | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| torpedera | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| corbeta | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| submarino | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| destructor | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| crucero | dibujoSuperficie.js; efectos decorativos Canvas y motor de partículas |
| bombardero-pesado | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m01-barracuda | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m02-tiburon | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m03-manta | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m04-kraken | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m05-cobra | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m06-rinoceronte | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m07-cocodrilo | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m08-escorpion | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m09-titan | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m10-fenix | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m11-centinela | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m12-avispa | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m13-fantasma | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m14-leviatan | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m15-tormenta | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| m16-nemesis | Bombardero pesado generado en arte.js; piezas compartidas o Canvas. |
| b01-poseidon | pixel.js, piezas compartidas y efectos.js |
| b02-coloso | pixel.js, piezas compartidas y efectos.js |
| b03-anubis | pixel.js, piezas compartidas y efectos.js |
| b04-omega | pixel.js, piezas compartidas y efectos.js |
| jefe-clasico-1 | pixel.js: jefe(variante) |
| jefe-clasico-2 | pixel.js: jefe(variante) |
| jefe-clasico-3 | pixel.js: jefe(variante) |
| jefe-clasico-4 | pixel.js: jefe(variante) |

## Sistemas compartidos

- `arte.js` y `pixel.js` dibujan aeronaves de reserva, el estilo clásico, la tipografía y los jefes clásicos.
- `dibujoSuperficie.js` dibuja cascos, vehículos, torretas, espuma separada, trayectoria de estelas, restos y cambios de opacidad del submarino.
- `dibujoSuperficie.js` agrega una chispa breve sobre el punto exacto de impacto marítimo y una llama con humo en la popa durante la pose de propulsión averiada. Son efectos decorativos deterministas; no cambian hitboxes, velocidad ni reglas.
- `dibujoProyectiles.js` y `efectos.js` componen proyectiles, fogonazos, estelas, humo y partículas.
- `dibujoPremios.js` dibuja los íconos de hipervelocidad e imán y sus efectos.
- `dibujo.js`, `escenarios.js` y `escenariosClima.js` generan terreno, fondos de reserva y clima.
- `sonido.js` conserva el sintetizador clásico y los WAV del motor nuevo son prototipos sintetizados.
