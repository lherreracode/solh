# Audio de LH Piloto 2.0 — etapa 17

Motor de audio **opt-in** (`?audio` en la URL del juego): no sustituye a `ui/piloto/sonido.js`, que sigue siendo el predeterminado, pero expone la misma API básica (`activar`, `reproducir`, `alternar`, `cerrar`) y añade `pausar`, `reanudar`, música dinámica, mezclador y persistencia. `ui/juego.js` lo instancia solo con ese parámetro y le envía los eventos del motor y el estado musical (menú, misión, combate, jefe, fase crítica, victoria y derrota) sin modificar la simulación.

## Estructura

```
audio/
  engine/            audio-engine.js, mixer.js, sound-manager.js,
                     music-manager.js, synthesizer.js, spatial-audio.js
  music/menu|campaign|bosses|events/   15 WAV con nombres legibles
  sfx/<categoría>/                     80 WAV con nombres legibles
  definitions/       music.json, sounds.json, mixer.json
  originales/       los 95 WAV del ZIP sin renombrar + manifest.json + README.txt + generar_audio_lh.py
  README.md
```

## Procedencia y licencias de los prototipos

Los 95 WAV proceden de `/tmp/opencode/etapa17` (ZIP de prototipos de la etapa 17): **mono, PCM 16 bits, 22050 Hz**, generados por `generar_audio_lh.py` con Python + NumPy y semilla `42`. La síntesis es propia: escalas y arpegios originales, ruido generado y envolventes simples; **no se han extraído melodías, muestras ni bandas sonoras de 1942, 1943 ni de ningún otro videojuego comercial**. Cada definición conserva `fuente` con la ruta exacta del prototipo y `descripcion`; `originales/manifest.json` permite reconstruir la asignación completa.

`originales/generar_audio_lh.py` es **una herramienta de producción**: no se importa, no se ejecuta en el juego y Python/NumPy **no son dependencias de ejecución**. El motor solo lee WAV con `AudioContext.decodeAudioData` y, si un archivo falta, cae a síntesis procedural determinista ya incluida en JavaScript.

Los 14 recursos marcados como loop de motores y ambiente ya no usan esos prototipos desplegados: son loops sintéticos originales generados por `herramientas/generar_bucles_audio.py`, con una forma de onda periódica diseñada para cerrar sin salto. Las 15 pistas y los 66 efectos one-shot canónicos son síntesis original generada y mezclada por `herramientas/generar-musica-audio.py`; mantiene las asignaciones de las definiciones, mezcla fuentes musicales y normaliza la salida. Los WAV prototipo permanecen intactos en `originales/` para trazabilidad. Ninguno de estos recursos pretende ser una grabación real.

Los prototipos originales se conservan solo como fuentes de comparación: la prueba de integridad verifica que la producción desplegada sea distinta, única donde corresponde y mantenga el formato esperado. No se ejecutó una escucha humana ni una prueba dentro de SOLH; la verificación automática no las sustituye.

### Formatos

El pedido prioriza OGG Vorbis para música, pero **no hay codificador OGG verificado en este entorno** y los prototipos entregados solo son WAV. Se distribuyen WAV para todo y se documenta la limitación; no se introduce un códec no comprobado. Los efectos son mono (no requieren estéreo); el paneo se aplica en tiempo de reproducción.

## Inventario: 95 WAV, 96 IDs de sonido

Las secciones 14–23 del pedido suman **80 efectos** (12 + 10 + 6 + 6 + 8 + 6 + 8 + 10 + 8 + 6) y las secciones 9–13 suman **15 músicas**: 95 recursos, que coinciden con los 95 prototipos. La consigna habla además de «96 efectos pedidos frente a 95 prototipos»; para no inventar un archivo inexistente, `sounds.json` define **96 identificadores semánticos**: 80 efectos canónicos con WAV propio y **16 alias** que reutilizan uno de esos WAV cuando el evento comparte significado (por ejemplo `weapon-pulse` → `weapon-electric`, `boss-component-destroyed` → `explosion-component`). Los alias no añaden archivos ni engañan sobre la procedencia: todos llevan `reutiliza`.

`MUS-01`…`MUS-15` están asignados a las 15 músicas del pedido y se distribuyen en `music/menu` (01–02), `music/campaign` (03–06), `music/bosses` (07–11) y `music/events` (12–15). `sounds.json` también contiene el **mapa de eventos del juego** (`disparo`, `arma:*`, `rizo`, `jefe:*`, `avion:*`, `premio:*`, `ui:*`, `ambiente:*`, etc.) con comodines para variantes no enumeradas.

## Uso

```js
import { crearAudio17 } from './piloto/audio/engine/audio-engine.js';

const audio = crearAudio17();          // no crea AudioContext
boton.onclick = () => { audio.activar(); audio.cargar().then(() => audio.musica('menu')); };

// En el bucle, sin pasar el estado del mundo:
for (const e of j.eventos) audio.reproducir(e, j.eventos, { x: 120 });
audio.musica('combate', { nivel: j.nivel });
audio.pausar(); audio.reanudar();      // pantallas y interpausas
audio.cerrar();                        // al cerrar la ventana
```

El `AudioContext` se crea una sola vez y solo tras una interacción válida. Las definiciones se leen con `fetch` relativo al módulo (funciona con el servidor local y sin red); los WAV se decodifican una vez y se guardan en caché. El primer evento puede ocurrir antes de que termine la carga: se programa y suena en cuanto el buffer está listo; `reproducirAsync` espera explícitamente. No hay `eval`, telemetría, dependencias ni acceso a `window` en tiempo de importación (las pruebas unitarias usan un contexto falso sin DOM).

## Canales y mezcla

Diez buses: `master`, `musica`, `armamento`, `explosiones`, `motores`, `ambiente`, `interfaz`, `habilidades`, `jefes`, `eventos`. Cada uno tiene volumen (0–1), silencio, ganancia (0–2) y prioridad (0–5), persistidos en `definitions/mixer.json` y sobreescritos por `localStorage`. El compresor es moderado (umbral −16 dB, rodilla 12, ratio 3, ataque 4 ms, liberación 180 ms). Límite por omisión: 24 voces; al agotarse se descarta la voz de menor prioridad, nunca una más prioritaria que la entrante. El paneo se calcula desde `x` (0–240) y se limita a ±0,65; es decorativo.

Los estados musicales son `menu`, `hangar`, `mision`, `combate`, `minijefe`, `jefe`, `critica`, `pausa`, `victoria`, `derrota`, `creditos`. `mision`/`combate` eligen pista por capítulo, `jefe` por jefe y `critica` cambia solo de capa sobre la pista ya sonando: no hay reinicios bruscos. Las pistas de evento tienen prioridad alta y `volverMusica()` restaura la pista anterior.

## Persistencia

Clave `solh.games.v1.piloto.audio17`, esquema `version: 1`. Se valida tipo y rango de cada campo; JSON corrupto, versiones futuras y valores fuera de rango vuelven a los defaults. Se migra el mute anterior (`solh.games.v1.piloto.mute`) y se mantiene el espejo para convivir con el motor antiguo. `restablecer()` vuelve a los valores del JSON. Si `localStorage` falla, el juego sigue sonando con configuración en memoria.

## Pruebas

```sh
node --test pruebas/audio17.test.js
node pruebas/navegador.mjs audio17
node pruebas/huella.mjs | openssl dgst -sha256
```

La prueba unitaria usa un `AudioContext` falso, sin DOM, y comprueba contexto único, 15+80 recursos, 96 IDs, canales, prioridades, límite de voces, persistencia y migración, pausa/reanudación sin duplicar pistas, paneo acotado, síntesis determinista por semilla y que el motor no toca el estado de `mundo.js`. La prueba de navegador reproduce una muestra con `AudioContext` real (o simulado si el autoplay está bloqueado), comprueba errores de consola y mide el coste de mezcla.

## Limitaciones

- La música y los one-shots son síntesis original con mezcla de salida controlada, no grabaciones. La escucha humana y validación en SOLH no se ejecutaron en este entorno. Los 14 loops de motor y ambiente también son síntesis periódica, no grabaciones reales.
- La música usa una sola capa musical más una capa `critica` de ganancia/filtro; no hay stems independientes grabados por fase.
- El paneo es estéreo simple; no hay distancia, oclusión ni reverberación espacial.
- No se han medido FPS ni memoria de SOLH con este motor integrado: la medición disponible es solo el coste de mezcla de la prueba de navegador.
- El motor es opt-in: sin `?audio` el juego usa el sintetizador original y no descarga definiciones ni WAV. La integración con la interfaz de la etapa 16 se limita a los controles de la pantalla de configuración que ya usa el juego; no hay un panel de mezclador completo dentro del HUD.
