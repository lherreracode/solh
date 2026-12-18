# Enemigos marítimos (etapa 5)

Datos en `ui/piloto/superficie.js` y dibujo en `ui/piloto/dibujoSuperficie.js`, igual que los terrestres.

| Carpeta | Modelo | Recurso | Estado |
|---|---|---|---|
| `patrol-boat/` | N-01 Lancha patrullera | procedural | ⚠ la fila 5 de la lámina trae la **espuma pegada al casco**: no se usa |
| `torpedo-boat/` | N-02 Lancha torpedera | procedural | ✘ no está en la lámina |
| `corvette/` | N-03 Corbeta | procedural | ✘ no está en la lámina. Dos torretas que giran. |
| `submarine/` | N-04 Submarino | procedural | ✘ no está en la lámina. Sin cuadros de inmersión: se resuelve con transparencia, burbujas y ondas. |
| `destroyer/` | N-05 Destructor | lámina, fila 6 | ⚠ rojo y gris oscuro (el pedido decía gris metálico); 3 torretas pegadas al casco |
| `cruiser/` | N-06 Crucero blindado | procedural | ✘ no está en la lámina. Cinco torretas que giran. |

- **Generado con Canvas (no viene en los sprites):** la estela, la espuma, la oscilación, las burbujas y el hundimiento.
- **Noche:** los cascos llevan un borde claro tenue para que se distingan del agua.
