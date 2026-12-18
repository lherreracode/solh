# Auditoría inicial de LH Piloto (versión 1.0.0)

Fecha: 2026-11-26. Todo lo que figura aquí fue **verificado en el código o medido**; lo no verificado está marcado como tal.

## 1. Inventario

| Archivo | Líneas | Responsabilidad |
|---|---|---|
| `ui/juego.js` | 135 | Entrada para el shell: teclado, pausa, título, récords, pie con botón, bucle `requestAnimationFrame` |
| `ui/piloto/mundo.js` | 426 | Simulación pura (sin DOM): jugador, armas, escoltas, rizo, enemigos, rutas, jefes, premios, colisiones, puntaje, fases |
| `ui/piloto/niveles.js` | 114 | 20 nombres, 4 temas, dificultad, terreno por ruido con semilla, oleadas |
| `ui/piloto/dibujo.js` | 263 | Render Canvas 2D: terreno pre-dibujado, brillos, nubes, lluvia, explosiones, HUD, carteles, título |
| `ui/piloto/pixel.js` | 218 | Sprites en cadenas de texto, bombardero y jefes con rectángulos, tipografía 3×5 |
| `ui/piloto/sonido.js` | 57 | 12 efectos sintetizados (Web Audio) |
| `ui/piloto/puntos.js` | 24 | Récord, nivel máximo y mudo en `localStorage` |
| `ui/piloto/constantes.js`, `loop.js` | 31 | Medidas (240×320) y paso fijo de 1/60 s |
| `ui/juegos.css` | 5 | Escalado con `image-rendering: pixelated` |
| `manifiesto.json`, `paquete.json`, `construir-deb.sh` | — | Empaquetado SOLH (id `piloto`, paquete `solh-juego-piloto`, `all`, sin dependencias) |

## 2. Lo que existe (verificado)

- **Simulación** determinista con semilla (`azar`, xorshift), paso fijo de 60 Hz, sin DOM. Corre en Node: 13,7 µs/paso en Node 22 y 4,5 µs/paso en Chromium (nivel 20 con jefe).
- **Jugador**: 8 direcciones con diagonal normalizada; 4 niveles de potencia (1, 2, 4 y 5 balas); 2 escoltas que absorben un balazo; rizo de 72 pasos (1,2 s) con 3 cargas por nivel; 3 vidas; vida extra cada 50.000; reaparición con 2 s de invulnerabilidad; al morir pierde un nivel de potencia y las escoltas.
- **Enemigos**: 6 tipos (caza, rojo, pesado, bombardero, lancha, batería) y 5 rutas (recta, picada, lateral, bucle, zigzag) más 'lento' (bombardero) y 'superficie'.
- **Jefes**: 4, con un solo dibujo cambiando colores (`pixel.js: jefe(v)`); patrones: abanico, ráfagas de motores, anillos con la mitad de la vida, espiral en el 3 y el 4, escoltas desde el 2. **Sin componentes ni fases reales** (solo el umbral de «furia»).
- **Premios**: P, E, R, V. La escuadrilla roja completa deja premio (orden P, E, P, R).
- **Niveles**: 20 con nombre; 4 temas (mar, selva, desierto, noche); tormenta en 17–19; jefes en 5, 10, 15 y 20. **Los niveles de un mismo tema solo difieren en semilla, largo y dificultad**: no hay eventos, objetivos ni composición propia.
- **Render**: 240×320 escalado por CSS; terreno de celdas de 4 px pre-dibujado por nivel; brillos de agua; 3 nubes; noche como capa oscura; lluvia y relámpagos; explosiones de círculos; HUD con tipografía propia.
- **Audio**: 12 efectos sintetizados; sin música; sin canales ni volúmenes separados.
- **Persistencia**: `solh.games.v1.piloto.best`, `.level`, `.mute` en `localStorage`. Récord único (no por nivel, modo ni dificultad).
- **Controles**: teclado (flechas/WASD, espacio/Z/J, X/Shift/K, P/Escape, M, Enter); clic. **Sin gamepad, táctil ni remapeo.**
- **Integración SOLH**: manifiesto `piloto`, catálogo `lh-piloto` (categoría juegos), búsqueda «juegos» en `main.js`, `construir-deb.sh`/`publicar.sh` de la raíz.

## 3. Pruebas

- **Antes de esta auditoría no había pruebas en el proyecto** (las de la versión 1.0 fueron páginas temporales que no se guardaron).
- Ahora: `node --test pruebas/*.test.js` (15 pruebas, nativo, sin dependencias) y `pruebas/navegador.mjs` (Chromium sin ventana) para rendimiento y capturas; `pruebas/balance.mjs` para el balance con pilotos sin trampas.
- Resultado inicial: **15/15** después de corregir el umbral de una prueba (ver hallazgo H6).

## 4. Rendimiento inicial (medido)

Chromium 156 sin ventana, `--disable-gpu` (dibujo por software), en una Intel TigerLake de 12 hilos (la máquina de desarrollo; **no** es SOLH en QEMU ni la PC destino). 600 cuadros por escena (`docs/rendimiento-v1.json`):

| Escena | Dibujo prom. | p50 | p95 | p99 | máx | Balas máx |
|---|---|---|---|---|---|---|
| Nivel 1 (mar) | 0,50 ms | 0,10 | 0,30 | 8,7 | 36,5 | 54 |
| Nivel 7 (selva) | 0,44 ms | 0,10 | 0,20 | 8,6 | 33,0 | 34 |
| Nivel 14 (desierto) | 0,40 ms | 0,10 | 0,20 | 7,8 | 26,3 | 49 |
| Nivel 18 (tormenta) | 0,47 ms | 0,10 | 0,30 | 7,4 | 26,2 | 51 |
| Nivel 20 (jefe final) | 0,46 ms | 0,10 | 0,20 | 7,9 | 29,5 | 103 |

El máximo de 26–36 ms es el **primer cuadro de cada nivel**: `pintarMapa` dibuja el mapa completo (≈60×900 celdas) de una vez → tirón al cambiar de nivel (H3). Falta medir dentro de SOLH (WebKitGTK, QEMU y PC real).

## 5. Balance inicial (medido, `docs/balance-v1.txt`)

Pilotos sin trampas, 3 semillas por nivel, cada nivel empezando con potencia 1:
- **Básico** (dispara y va de lado a lado): termina 1–3; muere desde el 4.
- **Evasivo** (esquiva balas): termina 1–14 y 16 sin morir; 15 (jefe), 17 y 19 con muertes; **0/3 en el 20**.
- **Avanzado** (evasivo + busca premios): parecido al evasivo; muere más al ir por premios.
- **Duración**: 80–105 s los normales y 103–142 s con jefe (el objetivo nuevo es 120–180 y 180–300).

## 6. Hallazgos

| # | Tipo | Hallazgo |
|---|---|---|
| H1 | Error | `montar` no devuelve `cerrar`: los manejadores de `window` (`blur`) y `document` (`visibilitychange`) y el `AudioContext` **nunca se liberan** al cerrar el juego. Cada apertura suma manejadores. |
| H2 | Calidad | Sin interpolación: el dibujo usa la posición del último paso; con monitores de 120/144 Hz hay cuadros repetidos (tirones). |
| H3 | Rendimiento | Pico de 26–36 ms al empezar cada nivel por el pre-dibujo completo del mapa. |
| H4 | Contenido | Los 4 jefes son el mismo dibujo con otros colores; sin componentes, puntos débiles ni fases reales. |
| H5 | Contenido | Los niveles del mismo tema se distinguen solo por la semilla: sin eventos, objetivos ni minijefes. |
| H6 | Contenido | El nivel 1 es escaso: 17 oleadas (14 escuadrillas) en 80 s. |
| H7 | Gráfica | Explosiones de círculos de colores; sin humo, restos ni salpicaduras. El avión no se inclina al girar. |
| H8 | Audio | Sin música, sin motor, sin canales ni volumen. El disparo suena cada dos tiros. |
| H9 | Persistencia | Un solo récord; sin versión del esquema. |
| H10 | Controles | Sin gamepad, táctil ni remapeo; Shift es rizo (el documento nuevo lo quiere para «precisión»: hay que decidir sin romper la costumbre). |
| H11 | Simulación | `paso` usa arreglos nuevos en cada paso (`filter`), sin pools: asignaciones constantes (no medido como problema todavía). |
| H12 | Gráfica | Los 4 escenarios son planos (una capa de terreno): sin vegetación, edificios, sombras de nubes ni reflejos. |

## 7. Lo que hay que conservar

Los 20 niveles y sus nombres, los 4 jefes (niveles 5/10/15/20), la mascota y el avión amarillo y negro, escoltas, rizo, vidas, premios P/E/R/V, escuadrillas rojas, puntaje y vida extra, récords (claves `solh.games.v1.piloto.*`), terreno con semilla, controles actuales, pausa automática, funcionamiento sin conexión, id `piloto`, paquete `solh-juego-piloto` y su entrada en la Tienda.

## 8. Seguimiento

H1, H2 y H3 resueltos en la Fase 1; H6 resuelto para el nivel 1 (guion propio, 125–158 s); H7 resuelto en el modo mejorado (partículas, avión con inclinación). Ver `PROGRESS.md`.

## 9. Verificación de la corrección de la etapa 11 (2026-11-28)

- **Fondo del nivel 14**: la lámina AI del complemento (469×1004) sustituye a la reserva procedural como fondo principal (480×1027, misma proporción). La reserva se conserva como alternativa en `originals/level-14-reserva.png` y `level-14/background-reserva.png`, y se regenera desde `etapa11-dunas.png` para que la herramienta sea idempotente. `docs/etapa11-recursos.json` ya no registra faltantes.
- **Continuidad**: empalme en espejo en el motor (borde con borde, cima con cima) y suavizado de las filas 898 y 1026. Salto máximo de brillo entre filas: 10,48 → 5,89; energía de la franja de detalle: 82,9 → 47,2. **Solo verificado por píxeles**, no por revisión visual humana.
- **Atlas**: 45 recortes (6+19+6+14) con alfa 0/255 verificada en el PNG final (361.986 píxeles opacos y 0 semitransparentes), 37 motas eliminadas y 679 microhuecos rellenados; vanos grandes conservados. Manifiesto con posición, tamaño, categoría, escala, ancla y distribución en 11–15 sin solapes ni colisiones con las decoraciones previas. Todo marcado `destructible: false` / `colision: false`.
- **Aislamiento de la simulación**: la capa se dibuja con semilla visual (`hash(def.semilla, ...)`) y `mascaraDe()`, nunca con `j.rng`. No se tocaron reglas de combate, colisiones, premios ni puntuación. La huella agregada de 20 niveles × 3 pilotos sigue siendo `08d5aa9bdfb70a33b33bb4a1a6ed6a5732d22dc2c64183d7407af270602b1a2d`.
- **Polvo**: reducido a 62 motas / velo 0,15 / partículas 0,18 porque la lámina ya incluye arena suspendida; los proyectiles siguen dibujándose encima. Es un cambio puramente visual.
- **Pruebas**: 135/135 unitarias, 12/12 integración (sin 404), determinismo IDÉNTICO en cuatro capítulos, 60 firmas sin cambios. Rendimiento del nivel 14 a 3,26 ms de media y tormenta intensa a 3,24 ms (objetivo 16,7 ms por cuadro).
- **Sin publicar**: el informe original decía versión `1.1.5`, pero `paquete.json` declara `1.1.6` tras la etapa 13; sin commit ni `.deb`, pendiente de autorización y de revisión visual/manual en SOLH. La etapa 13 se implementó después con registro opt-in (16 minijefes, diez estados, 144/144 pruebas unitarias y huella idéntica); ver `PROGRESS.md`.

## 10. Verificación de la etapa 14 (2026-11-28)

- **Registro y estados**: `ui/piloto/jefes.js` define 4 jefes, 16 fases y 14 estados; las pruebas comprueban que cada transición se ejecuta una sola vez, que las transformaciones no se repiten y que la superbomba no destruye al jefe. La derrota entrega un premio único por id y desactiva las hitboxes antes de eliminar la entidad.
- **Aislamiento**: `crearJuego({ jefes: true })` es opt-in. Sin la opción no se cargan hojas nuevas y los cuatro jefes originales siguen con 230/320/420/640 hp. La huella agregada de 20 niveles × 3 pilotos sigue siendo `08d5aa9bdfb70a33b33bb4a1a6ed6a5732d22dc2c64183d7407af270602b1a2d`.
- **Recursos**: 135 PNG en `ui/piloto/sprites/bosses/` (130 generados con alfa 0/255 y 5 originales intactos). Se verifica canal alfa, existencia de los alias del pedido, las diez piezas compartidas y los 16 originales de la etapa 13. La divergencia de Anubis (patas en vez de orugas) está documentada.
- **Pruebas**: 156/156 unitarias; navegador real con 4 hojas, 14 estados, 16 fases y 48 componentes, sin errores; integración 12/12; regresión de los 20 niveles con minijefes y jefes terminada y acotada. Rendimiento de Omega a 1,61 ms de media por cuadro (p95 1,30 ms, máx 35,30 ms de arranque, 7 balas). 17 capturas generadas.
- **Límites reales**: sin revisión visual humana ni partidas manuales en SOLH con `?jefes`; sin audio producido; sin publicación ni subida. El usuario autorizó continuar con las etapas restantes, pero no ha autorizado publicar.

## 10. Etapa 15 (verificada)

168/168 pruebas unitarias, 12 capturas de las seis aeronaves y sus habilidades en Chromium sin ventana, huella `08d5aa9b…` sin cambios, y regresiones `integracion`, `minijefes13` y `jefes14` repetidas sin fallos. Rendimiento de Omega a 1,61 ms de media en `jefes14` y 1,87 ms en `aviones15` (picos de arranque de 35,30 y 29,50 ms respectivamente); objetivo de 16,7 ms cumplido. Sin revisión visual humana ni publicación. Los manifiestos declaran la candidata `2.0.0-rc.1`.

## 11. Verificación de la etapa 16 (2026-11-28)

- **Interfaz**: 18 pantallas HTML/CSS en `ui/piloto/interfaz/`, navegación con historial, foco/ARIA, animaciones, persistencia v1 con migración e importación/exportación validada. Las doce referencias del ZIP quedan en `originals/` sin modificar. Lo que el motor no registra se muestra como «—».
- **Aislamiento**: `?interfaz` importa el módulo desde `juego.js`; sin ese parámetro no se carga. La interfaz no posee el bucle original: monta el suyo y lo cancela al abrir cualquier menú. `mostrar`, `ocultar` y `cerrar` conservan el contrato del shell y liberan listeners y audio.
- **Pruebas**: 22/22 unitarias de interfaz; 201/201 en la suite completa. `interfaz16`: 105 comprobaciones, 22 capturas, contraste 18,1:1 y pausa real verificada. `integracion-interfaz` con `interfaz` y con `interfaz&audio`: 12/12 en cada una; el Canvas del HUD es 480×640 y la partida no avanza detrás de un menú.
- **Huella**: `08d5aa9bdfb70a33b33bb4a1a6ed6a5732d22dc2c64183d7407af270602b1a2d` (idéntica).
- **Límites**: sin revisión visual humana en SOLH; los cinco modos distintos de Campaña estaban anunciados pero no implementados (ya lo están: ver `CHANGELOG.md`, versión 1.1.7).

## 12. Verificación de la etapa 17 y cierre (2026-11-28)

- **Audio**: 15 músicas, 96 IDs de efecto (80 WAV propios y 16 alias), diez canales, un solo `AudioContext`, síntesis de respaldo, persistencia versionada y transiciones sin duplicar pistas. `?audio` sustituye al sintetizador original; sin él no se descarga nada. Integrado también con `?interfaz&audio`. `audio17` terminó con 0 errores en consola; el contexto real quedó bloqueado por autoplay y se usó el doble previsto, con 0,008 ms de media de mezcla. **No hay escucha humana.**
- **Optimización**: caché de recursos estáticos en `dibujo.js`; la huella por cuadro antes/después de dibujar es idéntica en las ocho combinaciones escala × perfil. Matriz 120/120 combinaciones nivel × aeronave, 6,06 s y 14,9 MB de heap, con piloto invulnerable: detecta bloqueos, no mide dificultad.
- **Suite final**: 201/201 unitarias; `integracion`, `integracion audio`, `minijefes13`, `jefes14`, `aviones15`, `interfaz16`, `audio17`, `optimizacion17` y las dos variantes de `integracion-interfaz` sin fallos; huella idéntica. Cifras y variaciones entre ejecuciones en `PERFORMANCE.md`.
- **Versión y publicación**: candidata `2.0.0-rc.1` en `paquete.json` y `manifiesto.json` (hoy `1.1.7`: ver `RELEASE.md`). No hay `.deb` construido, suma SHA-256, instalación limpia ni publicación. La versión estable `2.0.0` requiere autorización expresa; ver `RELEASE.md`.
