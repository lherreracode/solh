# solh-juego-corre

**LH Corre y Salta** para **SOLH**: corredor infinito: saltá los obstáculos y sumá puntos, con la mascota de LH.

Es un proyecto **independiente** de `solh/`, pero **solo funciona dentro de SOLH**. No tiene servicio: es solo interfaz y un manifiesto, así que el paquete es `all` y no depende de nada. Los récords se guardan en el navegador del shell. Se distribuye como `.deb` desde el repositorio de SOLH y se instala desde la **Tienda**.

| Pieza | Dónde queda |
|---|---|
| Entrada (`ui/juego.js`), estilos (`ui/juegos.css`) y el juego: su definición (`ui/corredor.js`, con el dibujo) y sus reglas (`ui/runner.js`) | `/usr/share/solh/shell/apps/runner/` |
| Motor común y sprites (`ui/juegos/`) | `/usr/share/solh/shell/apps/runner/juegos/` |
| Manifiesto (`manifiesto.json`) | `/usr/share/solh/apps/runner.json` |

Antes los dos juegos venían juntos en `solh-juegos`. Ahora cada uno es un paquete, con **su propia copia del motor** (dos paquetes no pueden instalar los mismos archivos). El motor (`ui/juegos/`: montaje, bucle, récords y sprites) es **byte a byte el mismo** en `solh-juego-corre` y `solh-juego-mundo`: un arreglo en uno se copia al otro (`diff -r ../solh-juego-corre/ui/juegos ../solh-juego-mundo/ui/juegos` no debe mostrar nada). No sabe qué juego monta: `juego.js` le pasa la definición de este juego (tamaño, ayuda, teclas, récord, crear, avanzar, acción, puntos y dibujo), y cada paquete trae solo la suya. Este paquete declara `Replaces`/`Breaks: solh-juegos (<< 1.2.0)` para quedarse con los archivos del paquete viejo, y `solh-juegos` 1.2 es un paquete de transición que trae los dos juegos.

```bash
./construir-deb.sh          # sube la versión de paquete.json y del manifiesto
```

## Pruebas

```bash
node --test pruebas/*.test.js   # reglas de este juego y motor común (motor.test.js es igual en los dos juegos)
```

En el navegador, con el shell de SOLH: `../../solh/scripts/probar-shell/probar-complementos.sh` (abre los juegos, juega un poco y comprueba que al cerrar no queda nada vivo).
