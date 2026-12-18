# solh-juego-piloto

**LH Piloto** para **SOLH**: juego de aviones de scroll vertical, estilo arcade de los 80, con la mascota de LH como piloto. Es un juego **original**: los aviones, los escenarios, los jefes, los efectos de sonido y la tipografía están hechos para este proyecto.

Es un proyecto **independiente** de `solh/`, pero **solo funciona dentro de SOLH**. No tiene servicio: es solo interfaz y un manifiesto (paquete `all`, sin dependencias). Los récords se guardan en el navegador del shell. Se distribuye como `.deb` desde el repositorio de SOLH y se instala desde la **Tienda**.

## Cómo se juega

| Tecla | Acción |
|---|---|
| Flechas o WASD | Volar |
| Espacio o Z (mantener) | Disparar |
| X o Shift | **Rizo**: el avión da una vuelta y esquiva todo, pero no dispara. 3 por nivel (más los que dé el premio R) |
| P o Escape | Pausa (también se pausa solo al perder el foco) |
| M | Sonido sí / no |
| G | Gráficos mejorados (480×640, por omisión) o clásicos (240×320, el aspecto de la 1.0) |
| E | Habilidad de la aeronave (solo con las aeronaves nuevas) |
| N | Cambiar de aeronave en el título (si hay más de una desbloqueada) |
| Enter | Despegar o volver al título |

- **20 niveles** en cuatro escenarios: mar (1–5), selva (6–10), desierto (11–15) y noche de tormenta (16–20). En la noche, la lluvia, los rayos y los reflectores son decorativos: no cambian controles, trayectorias ni dificultad. Cada nivel termina con un cartel de derribos y un bono (más si se derriba todo).
- **Jefes** en los niveles 5, 10, 15 y 20, cada vez con más vida y patrones de balas (abanicos, ráfagas, anillos y espirales). Desde el segundo traen escuadrillas de escolta.
- **Enemigos**: cazas en formación (en línea, en picada, de costado, haciendo un rizo o en zigzag), cazas pesados, bombarderos y blancos de superficie (lanchas en el agua y baterías en tierra) que pasan con el escenario.
- **Premios**: una escuadrilla roja derribada completa deja un premio. **P** potencia (cuatro niveles de disparo), **E** dos aviones escolta (cada uno aguanta un balazo), **R** un rizo más y **V** una vida (lo dejan los jefes). También hay vida extra cada 50.000 puntos.
- En la pantalla de título se puede elegir el nivel inicial, hasta el más alto al que se llegó.

## Desarrollo

Ver `PROGRESS.md` (estado y pendientes), `PENDIENTES.md` (arte ausente o provisional), `ROADMAP.md`, `ARCHITECTURE.md` y `AUDITORIA.md`. Pruebas, sin dependencias:

```bash
node --test pruebas/*.test.js
node pruebas/navegador.mjs integracion
node pruebas/navegador.mjs escenarios auto
node pruebas/navegador.mjs minijefes13
node pruebas/navegador.mjs jefes14
node pruebas/navegador.mjs aviones15
node pruebas/navegador.mjs interfaz16
node pruebas/navegador.mjs audio17
node pruebas/navegador.mjs optimizacion17
node pruebas/matriz17.mjs
node pruebas/navegador.mjs integracion audio
node pruebas/huella.mjs | openssl dgst -sha256
```

El laboratorio de escenarios (etapas 9, 10, 11 y 12) se abre con `node pruebas/navegador.mjs servir` y `/pruebas/escenarios.html`; permite elegir nivel 1-20, velocidad, capas, máscaras, puntos de aparición, iluminación, intensidad de tormenta y clima, transiciones y avance a un paso. Los recursos se regeneran con `node pruebas/navegador.mjs herramienta:etapa9`, `herramienta:etapa10`, `herramienta:etapa11` y `herramienta:etapa12`. La corrección del nivel 14 y del atlas desértico se regenera con `herramienta:etapa11-correccion` (idempotente; `herramienta:etapa11` ya no sobrescribe el fondo del 14).

Todo lo de la 2.0 viene **activado por omisión**; `?clasico` vuelve a la 1.0 y `?sin-interfaz`, `?sin-jefes`, `?sin-minijefes`, `?sin-aviones` o `?sin-audio` apagan una sola cosa. Hay seis modos de juego (Campaña, Arcade, Supervivencia, Boss Rush, Contrarreloj y Entrenamiento; ver `GAME-DESIGN.md`).

Las seis aeronaves de la etapa 15: `?aviones` carga las cinco hojas nuevas (con la interfaz ya vienen cargadas). Con `?clasico`, la campaña es la original y LH-01 Classic mantiene sus estadísticas, controles y dibujo. Los desbloqueos se guardan en el perfil v2 y migran los récords/nivel anterior. El laboratorio de desarrollo está en `/herramientas/aviones15.html` y se abre con `node pruebas/navegador.mjs servir`.

Los dieciséis minijefes de la etapa 13 vienen activados (`?sin-minijefes` o `?clasico` los apagan). Sin ellos no se cargan sus hojas y la campaña es la original (el nivel 1 mantiene su bombardero pesado y los niveles 5/10/15/20 sus jefes). Sus definiciones y recursos están en `ui/piloto/minijefes.js` y `ui/piloto/sprites/minibosses/`. El laboratorio exclusivo de desarrollo se abre con `node pruebas/navegador.mjs servir` y `/herramientas/minijefes13.html` (pertenece a `herramientas/`, no al `.deb`). Las hojas se regeneran con `node herramientas/generar-minijefes.mjs` y `python3 herramientas/pintar-minijefes.py`.

Los cuatro jefes principales de la etapa 14 (Poseidón, Coloso, Anubis y Omega; niveles 5, 10, 15 y 20) también vienen activados (`?sin-jefes` o `?clasico` los apagan). Reutilizan la arquitectura de la etapa 13 sin tocar los jefes originales ni los minijefes; tienen 14 estados, 16 fases, componentes, puntos débiles, escudos, transformaciones y recompensas únicas. Sus definiciones están en `ui/piloto/jefes.js` y sus recursos en `ui/piloto/sprites/bosses/` (ver su README). El laboratorio de desarrollo está en `/herramientas/jefes14.html` y se regenera con `node herramientas/generar-jefes.mjs` y `python3 herramientas/pintar-jefes.py`. Se pueden combinar `?minijefes` y `?jefes`.

El audio de la etapa 17 también viene activado: sustituye el sintetizador original por el motor con diez canales, quince músicas y los efectos del ZIP. Con `?sin-audio` o `?clasico` no se crea el `AudioContext` nuevo ni se descarga ningún WAV; la partida suena como en la 1.0. Ver `AUDIO.md` para el mapa de eventos y las limitaciones de los prototipos.

Ninguno de estos parámetros cambia la simulación ni la huella; solo activan recursos ya incluidos en el paquete.

## Piezas

| Archivo | Qué hace |
|---|---|
| `ui/juego.js` | Entrada del juego para el shell: teclado, pausa, récords y el pie con el botón |
| `ui/piloto/mundo.js` | La simulación, sin DOM (paso fijo de 1/60 s): jugador, enemigos, jefes, colisiones, puntaje |
| `ui/piloto/niveles.js` | Los 20 niveles: terreno (ruido con semilla fija) y oleadas; dificultad por nivel |
| `ui/piloto/dibujo.js` | Arma cada cuadro en capas (dos modos gráficos, interpolación, terreno por tramos) |
| `ui/piloto/escenarios.js` | Motor modular de los quince escenarios marítimos, selváticos y desérticos (definiciones, agua, arena, tormenta, capas y decoraciones) |
| `ui/piloto/pixel.js` | Sprites del modo clásico y tipografía de 3×5 |
| `ui/piloto/arte.js` | Generador de aviones en pixel art para el modo mejorado |
| `ui/piloto/particulas.js` | Partículas con pool (fuego, humo, chispas, restos, agua) |
| `ui/piloto/sprites.js`, `animacion.js` | Sistema de sprites (hojas PNG + JSON) y estados gráficos de las aeronaves |
| `ui/piloto/sprites/player/lh-classic/` | Avión de LH de la etapa 1 (atlas, hélice y animaciones; ver `ASSETS.md`) |
| `ui/piloto/sonido.js` | Efectos sintetizados con Web Audio originales (predeterminados) |
| `ui/piloto/audio/` | Motor de audio opt-in: mezclador, música dinámica, efectos y definiciones (ver `AUDIO.md`) |
| `ui/piloto/interfaz/` | Dieciocho pantallas HTML/CSS opt-in, navegación, accesibilidad y persistencia (ver `ARCHITECTURE.md`) |
| `ui/piloto/aviones.js`, `desbloqueos.js` | Registro de aeronaves, habilidades y perfil persistente |
| `ui/piloto/sprites/lh-reposo.png` | La mascota (título y vidas) |

Se instala en `/usr/share/solh/shell/apps/piloto/` con el manifiesto en `/usr/share/solh/apps/piloto.json`.

```bash
./construir-deb.sh --sin-subir-version   # solo construye; NO publica
```

La versión (`1.1.7`) está en `paquete.json` y `manifiesto.json`. Ver `RELEASE.md` antes de cualquier publicación.
