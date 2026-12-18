# Audio de LH Piloto 2.0

El juego tiene **dos motores**. El original (`ui/piloto/sonido.js`) se usa con `?clasico` o `?sin-audio` y conserva los sonidos sintetizados de la versión 1.0. El motor de la etapa 17 (`ui/piloto/audio/`) se activa solo con `?audio` en la URL; sin ese parámetro no se crea `AudioContext`, no se piden definiciones y no se descarga ningún WAV.

## Motor nuevo (activado por omisión)

- Un único `AudioContext`, creado tras una interacción del usuario. Si el navegador bloquea el autoplay, la prueba de navegador lo informa y usa un doble; no oculta el caso.
- Efectos con buffers en caché, síntesis procedural de respaldo (osciladores, ruido, ADSR y filtros) cuando falta un archivo, límite de voces y descarte por prioridad.
- Diez canales de mezcla: `master`, `musica`, `armamento`, `explosiones`, `motores`, `ambiente`, `interfaz`, `habilidades`, `jefes` y `eventos`. Cada uno tiene volumen, silencio, ganancia y prioridad persistentes.
- Paneo estéreo simple derivado de la posición horizontal (0–240), limitado a ±0,65. No hay reverberación, oclusión ni distancia real.
- Compresor moderado, fundidos entre pistas y transiciones por capa sin reinicios bruscos.
- Pausa y reanudación sin duplicar pistas: `ui/juego.js` llama a `pausar()`/`reanudar()` del motor al pausar la partida.
- Ajustes en `localStorage` con clave `solh.games.v1.piloto.audio17` y esquema `version: 1`; migra el mute anterior, tolera JSON corrupto y sigue funcionando en memoria si el almacenamiento falla.

## Recursos y mapa de eventos

- `definitions/music.json`: 15 pistas `MUS-01`…`MUS-15` y 11 estados (`menu`, `hangar`, `mision`, `combate`, `minijefe`, `jefe`, `critica`, `pausa`, `victoria`, `derrota`, `creditos`).
- `definitions/sounds.json`: 96 identificadores semánticos. Hay **80 efectos canónicos con WAV propio** y **16 alias** que reutilizan un recurso equivalente: el pedido habla de 96 efectos, pero el ZIP trae 95 prototipos (15 músicas + 80 efectos). La diferencia se documenta en `ui/piloto/audio/README.md` y en `originales/PROCEDENCIA.txt`; no se inventa un archivo.
- `definitions/mixer.json`: canales, volúmenes y límites.
- Eventos del juego: disparos y familias de armas, rizo, explosiones, impactos, motores, premios, habilidades, avisos y transformaciones de jefes, eventos de interfaz y desbloqueos. El gestor resuelve prefijos (`arma:`, `jefe:`, `avion:`, `premio:`, `ui:`, `ambiente:`, `impacto:`, `explosion:`, `mision:`) y evita repetir el mismo efecto en menos de 40 ms.
- `ui/juego.js` envía la posición horizontal del jugador para el paneo. La música se elige según el nivel y el estado real de la partida; en jefes usa el identificador del jefe o minijefe.

### Bucles de motores y ambiente

Los 14 WAV de `engine-*` y `env-*` marcados como bucle se sustituyeron por síntesis original periódica: cada archivo cierra sin salto audible y tiene un timbre distinto por perfil. Se generan con `python3 herramientas/generar_bucles_audio.py` (solo Python estándar); los prototipos de origen siguen en `ui/piloto/audio/originales/` para trazabilidad. Esto es diseño sintético, no grabación de motores o ambientes reales.

Las 15 pistas y los 66 efectos one-shot canónicos tienen WAV de síntesis original, producidos y mezclados con `python3 herramientas/generar-musica-audio.py` (solo Python estándar). El generador usa las definiciones como mapa, escribe PCM mono a 22050 Hz y conserva los prototipos inmutables en `originales/` para trazabilidad. Los 16 alias semánticos comparten los WAV definidos. La prueba de integridad comprueba sustitución, unicidad, formato, loops y fuentes preservadas. La mezcla sintetizada no equivale a escucha humana en SOLH.

## Estado de la integración

- Por omisión, `montar()` usa `crearMotorAudio()` en lugar de `crearSonido()`. El resto del bucle, la pausa y el cierre son los mismos.
- Con `?sin-audio` o `?clasico`, la campaña y el título son idénticos a la versión 1.0, incluido el sonido.
- La configuración se puede cambiar por API (`configurar`, `volumen`, `silenciar`, `ganancia`, `prioridad`, `restablecer`). La pantalla de configuración de la etapa 16 expone los ajustes que el juego ya guarda; no hay un mezclador visual completo dentro del HUD.

## Pruebas

```sh
node --test pruebas/audio17.test.js
node pruebas/navegador.mjs audio17
node pruebas/navegador.mjs integracion audio   # integración del motor con el juego real
node pruebas/huella.mjs | openssl dgst -sha256
```

La prueba unitaria usa un `AudioContext` falso y comprueba contexto único, recursos, canales, prioridades, límite de voces, persistencia, pausa/reanudación, paneo, síntesis con semilla y que el motor no escribe en `mundo.js`. La de navegador mide el coste de mezcla. Ninguna toca el estado de la simulación.

## Limitaciones

La música y los efectos one-shot son síntesis original con mezcla de salida controlada, no grabaciones. No se ejecutó escucha humana ni validación en SOLH. Los bucles nuevos también son síntesis periódica, no tomas de campo. No hay OGG verificado en este entorno, así que se distribuyen WAV. El paneo es decorativo. No se han medido FPS ni memoria de SOLH/QEMU con este motor integrado: solo hay el coste de mezcla de la prueba de navegador y las mediciones generales de `PERFORMANCE.md`.
