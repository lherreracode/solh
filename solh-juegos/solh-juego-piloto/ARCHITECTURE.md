# Arquitectura de LH Piloto

## Principios

1. **La simulación es la fuente de verdad** (`ui/piloto/mundo.js`): sin DOM, paso fijo de 1/60 s, determinista con semilla. Se prueba en Node.
2. **El dibujo solo lee** el estado (`ui/piloto/dibujo.js`): nunca cambia la simulación. Por eso el modo gráfico (clásico o mejorado) no puede alterar velocidades, cajas de choque, trayectorias ni dificultad.
3. **Coordenadas**: la simulación trabaja en una pantalla lógica de 240×320. El dibujo multiplica por `escala` (1 clásico, 2 mejorado) al pintar. Los recursos del modo mejorado se dibujan a doble resolución (no se duplican píxeles).
4. **Interpolación**: cada entidad guarda su posición del paso anterior (`px`, `py`); el dibujo pinta en `anterior + (actual − anterior) × α`, con α = fracción del paso transcurrida. A 60 Hz exactos se ve igual; a 120/144 Hz desaparecen los cuadros repetidos.
5. **Sin dependencias de ejecución**: JavaScript nativo, Canvas 2D, Web Audio. Las pruebas usan `node:test` y el Chromium del sistema.
6. **Todo lo nuevo viene activado** (`?minijefes`, `?jefes`, `?aviones`, `?interfaz` y `?audio`); `?clasico` los apaga y deja el título, la campaña y el sonido de la versión 1.0. La interfaz y el audio son observadores: no escriben en la simulación.
7. **Recursos estáticos compartidos**: desde la etapa 17, `dibujo.js` construye una sola vez los sprites procedurales, el arte por escala, las nubes y las baldosas de oleaje y los reutiliza entre pintores. Solo se cachean lienzos de lectura; el estado por cuadro sigue en el juego.

## Módulos

| Módulo | Qué hace | Depende de |
|---|---|---|
| `constantes.js` | Medidas, límites | — |
| `niveles.js` | Datos y generación de los 20 niveles (terreno y oleadas, con semilla), dificultad | `constantes` |
| `mundo.js` | Simulación: `crearJuego` (con `armas`: configuración de armamento), `paso`, `eventos` del paso | `constantes`, `niveles`, `proyectiles` |
| `pixel.js` | Sprites del modo clásico (cadenas de texto), tipografía 3×5 | — |
| `arte.js` | Recursos del modo mejorado, dibujados por código a 2× (avión con inclinación, enemigos del nivel 1, minijefe) | `pixel` |
| `armas.js` | Registro central (solo datos): proyectiles, armas del jugador, niveles de potencia (original y ampliada), patrones de disparo, colores | — |
| `proyectiles.js` | Motor único de proyectiles: pool, movimiento, guiado, haces, fragmentación, patrones de varios pasos, choques (barrido, penetración, rejilla), impactos | `constantes`, `armas` |
| `dibujoProyectiles.js` | Sprites procedurales de proyectiles (pregenerados), fogonazos, estelas, carga de haces, impactos, alto contraste | `armas` |
| `efectos.js` | Motor central de efectos visuales: pool con tope por perfil, emisores, recetas de explosión, luces, vibración de cámara, azar propio | — |
| `particulas.js` | Partículas con pool (humo, chispas, restos, salpicaduras, destellos). Son visuales: viven en el dibujo, no en la simulación | — |
| `aviones.js`, `desbloqueos.js` | Registro de seis aeronaves con habilidades y armamento; perfil versionado con migración, eventos de desbloqueo y selección persistente | `constantes` |
| `dibujo.js` | Arma cada cuadro en capas (terreno, agua, sombras, superficie, aire, jugador, balas, efectos, nubes, clima, HUD) | todos los anteriores |
| `sonido.js` | Efectos de Web Audio originales (predeterminados) | `puntos` |
| `audio/engine/`, `audio/definitions/` | Motor de audio opt-in: un contexto, mezclador de diez canales, música dinámica, efectos, síntesis y persistencia; nunca importa `mundo.js` | Web Audio, JSON propios |
| `interfaz/` | Dieciocho pantallas HTML/CSS y navegación opt-in (`?interfaz`); componentes reutilizables y estado versionado | datos del motor y del perfil; nunca posee el bucle |
| `puntos.js` | Persistencia en `localStorage` | — |
| `loop.js` | Acumulador de paso fijo | — |
| `juego.js` | Integración con el shell: entrada, bucle, pausa, cierre | todos |

### Minijefes experimentales (etapa 13)

`ui/piloto/minijefes.js` es el registro de los dieciséis minijefes (diez estados, fases, componentes, anclas y recompensas). `mundo.js` los integra solo si `crearJuego({ minijefes: true })`; reutiliza `armas.js` para los patrones y los proyectiles existentes, y mantiene separados el daño a componentes, la destrucción del núcleo y la entrega única de premios. `sprites.js` carga sus hojas solo en modo experimental y `dibujo.js` pinta el estado y la fase actuales con transparencia real. El laboratorio (`herramientas/minijefes13.*`) no entra en `ui/` ni en el paquete. La campaña por omisión y su huella no cambian.

### Jefes principales experimentales (etapa 14)

`ui/piloto/jefes.js` registra cuatro jefes para los niveles 5/10/15/20 con catorce estados y dieciséis fases. `mundo.js` reutiliza las fábricas y el resolvedor de componentes de `minijefes.js` (`componente`, `fases2`, `fases3`, `golpearJefe`) y añade escudos, puntos débiles, transformaciones únicas y una secuencia de destrucción de diez pasos; solo se activa con `crearJuego({ jefes: true })` / `?jefes`. La barra, las avisos y la cinemática viven en `dibujo.js`; los eventos `jefe:*` se normalizan en `ui/juego.js` antes de llegar a `sonido.js`. Las hojas se cargan solo en modo experimental desde `sprites/bosses/`. El laboratorio (`herramientas/jefes14.*`) queda fuera del paquete. Los cuatro jefes originales siguen siendo la alternativa de compatibilidad; la huella de la campaña por omisión no cambia.

### Aeronaves (etapa 15)

`ui/piloto/aviones.js` registra seis aeronaves con tablas de potencia y habilidad; `desbloqueos.js` guarda un perfil v2 con migración de las claves v1 y evaluación de eventos reales. `mundo.js` aplica los multiplicadores y los estados de habilidad, pero Classic sigue con los valores originales. Los desbloqueos nuevos se entregan en `j.desbloqueosNuevos`, fuera de `j.eventos`, para conservar la huella. Las hojas nuevas se cargan solo con `?aviones` o cuando el perfil ya tiene más de una aeronave.

### Audio opt-in (etapa 17)

`ui/piloto/audio/engine/audio-engine.js` crea un único `AudioContext` bajo demanda y expone la API de `sonido.js` más `pausar`, `reanudar` y `musica(estado, contexto)`. `ui/juego.js` instancia el motor nuevo solo con `?audio`, reenvía los eventos del paso con la posición horizontal del jugador y cambia de estado musical según nivel, jefe, fase crítica y resultado. El motor no importa `mundo.js`: no puede alterar la simulación. Definiciones en `definitions/`, documentación en `ui/piloto/audio/README.md` y `AUDIO.md`.

### Interfaz opt-in (etapa 16)

`ui/piloto/interfaz/` separa las dieciocho pantallas del bucle de combate: pantallas HTML/CSS, componentes reutilizables, navegación con historial, animaciones, accesibilidad y un estado versionado con importación/exportación validada. Se monta solo con `?interfaz`. Las opciones de partida vuelven a `ui/juego.js` mediante devoluciones de llamada; cuando una pantalla está encima se detiene el bucle, de modo que no se simula partida detrás del menú. El Hangar lee el mismo registro de aeronaves y las mismas condiciones de desbloqueo que el juego; no hay compras.

### Escenarios por capítulo (etapas 9, 10, 11 y 12)

`ui/piloto/escenarios.js` es un único motor declarativo. Cada nivel tiene definición con identificador, nombre, capítulo, semilla, paleta, texturas, segmentos, velocidad, capas, zonas, decoraciones, animaciones, eventos, iluminación, transiciones y presupuestos. Los capítulos no duplican código:

| Capítulo | Niveles | Fondos | Capas propias | Tormenta |
|---|---|---|---|---|
| 1 · mar (etapa 9) | 1–5 | `scenarios/maritime/`, 480×640 | agua profunda/fondo/superficie, arrecifes, costas | — |
| 2 · selva (etapa 10) | 6–10 | `scenarios/jungle/`, 480×640 | río, cascadas, vegetación, manglar | — |
| 3 · desierto (etapa 11) | 11–15 | `scenarios/desert/`, 480×1370 | arena, dunas, rocas, caminos, agua, polvo | `estadoTormenta()` (5 estados, semilla visual) |
| 4 · noche (etapa 12) | 16–20 | `scenarios/night/`, 480×1505–1520 | agua, luces, reflectores, nubes, lluvia, rayos | `estadoClima()` (5 estados, semilla visual) |

Los capítulos 3 y 4 usan la altura real de la imagen para repetir el fondo sin huecos; los capítulos 1 y 2 conservan su paso de 640×E. Las baldosas nocturnas se cargan con prefijo `noche_`. `ES.clima()` dibuja lluvia, rayos, luces y reflectores antes de los proyectiles; `estadoClima()` normaliza la curva al `mapa.largo` real del nivel y usa `hash()` con la semilla visual, nunca `j.rng`. Las baldosas desérticas se cargan con prefijo `desierto_` (`cargarEscenarios(..., prefijo)`) para no reemplazar las compartidas de los otros capítulos. `mascaraDe()` y `puntoValido()` siguen leyendo las celdas de `niveles.js`: las máscaras de los JSON solo documentan el capítulo. El polvo se deriva de `hash()` con la semilla del escenario y la intensidad de la tormenta de una curva normalizada al final real del nivel (`mapa.largo`, 2930 px en el 14), nunca de `j.rng`; ambos se pintan en `cielo()` antes de las balas. Los efectos reducidos bajan la densidad dibujada sin tocar la simulación.

## Capas de dibujo (de abajo hacia arriba)

1. Terreno (pre-dibujado por tramos de 320 px y cacheado; se dibujan solo los tramos visibles).
2. Agua animada y brillos.
3. Sombras de nubes.
4. Objetivos de superficie.
5. Premios.
6. Sombras de los aviones.
7. Enemigos en el aire y jefe.
8. Jugador y escoltas.
9. Balas (jugador, luego enemigas: las enemigas siempre por encima de los efectos para que se vean).
10. Explosiones y partículas.
11. Nubes.
12. Clima e iluminación (noche, lluvia, relámpagos).
13. HUD y carteles.

## Eventos

`juego.eventos` lista lo que pasó en el último paso (`disparo`, `explosion`, `muerte`, `premio`, `jefe`, …). El sonido y las partículas los consumen; la simulación no sabe de ellos. Las explosiones de la simulación (`j.explosiones`) siguen existiendo para el modo clásico; el modo mejorado agrega partículas a partir de ellas.

## Pruebas

- `pruebas/simulacion.test.js`: reglas de juego y pilotos automáticos (`pruebas/pilotos.js`).
- `pruebas/navegador.mjs`: Chromium sin ventana; rendimiento (`docs/rendimiento.json`) y capturas (`docs/capturas/`).
- `pruebas/balance.mjs`: balance con pilotos sin trampas.
- `pruebas/armas.test.js`: armas, proyectiles y patrones (etapa 6).
- `pruebas/efectos.test.js`: motor de efectos, perfiles, determinismo y memoria (etapa 7).
- `pruebas/navegador/laboratorio.html`: laboratorio de efectos (manual con `servir`; automático con `laboratorio auto`).
- `pruebas/minijefes13.test.js` y `pruebas/jefes14.test.js`: registros, estados, fases, componentes, escudos, recompensas únicas, alfa de los PNG y regresión de los 20 niveles en modo experimental.
- `pruebas/navegador/aviones15.*`: carga real de las seis hojas, once estados por avión, demostración de habilidades, capturas y rendimiento.
- `pruebas/navegador/minijefes13.*` y `pruebas/navegador/jefes14.*`: carga real de las hojas, capturas por jefe/fase/estado, transformaciones, escudos y rendimiento en Chromium sin ventana.
- `pruebas/audio17.test.js` y `pruebas/navegador/audio17.*`: motor con `AudioContext` falso y en Chromium sin ventana; comprueba recursos, canales, prioridades, persistencia, pausa y que no toca `mundo.js`.
- `pruebas/matriz17.mjs`: 20 niveles × 6 aeronaves con piloto invulnerable de desarrollo → `docs/matriz17.json`; detecta bloqueos, no mide dificultad humana.
- `pruebas/navegador/optimizacion17.*`: matriz 120/480 × cuatro perfiles, estrés de proyectiles y tormenta, determinismo del dibujo y memoria al reiniciar.
- `pruebas/huella.mjs`: hash del estado completo paso a paso en los 20 niveles con 3 pilotos; sirve para comprobar que un cambio interno no altera la partida.
- `pruebas/navegador/armeria.html`: armería de desarrollo (manual con `node pruebas/navegador.mjs servir`; automática con `armeria auto`: capturas, estrés, `preview.png`).
- `pruebas/navegador/escenarios.html`: laboratorio de las etapas 9, 10 y 11 (manual con `servir`; niveles 1–15, capas, máscara, puntos, iluminación, intensidad de tormenta, transición y un paso. Automática con `escenarios auto`: capturas de los quince niveles, demostraciones de desplazamiento, tormenta intensa, rendimiento, determinismo y tres jefes).
- `herramientas/etapa9.js`: procesa las cinco láminas originales en fondos de 480×640 y genera las baldosas compartidas y los JSON por nivel (`herramienta:etapa9`).
- `herramientas/etapa10.js`: procesa las láminas selváticas disponibles, genera fondos de reserva para las dos ausentes, referencias de 480×1280/2560, 12 baldosas y los JSON por nivel (`herramienta:etapa10`).
- `herramientas/etapa11.js`: procesa las tiras desérticas a 480×1370, genera la variante de tormenta, referencias de 480×640/1280/2560, 13 baldosas, los JSON por nivel y el inventario (`herramienta:etapa11`).
- Nada de `pruebas/` ni `docs/` entra en el `.deb` (`paquete.json` solo empaqueta `ui/` y el manifiesto).
