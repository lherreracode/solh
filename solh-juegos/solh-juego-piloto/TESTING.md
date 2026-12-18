# Pruebas de LH Piloto 2.0

Todas las pruebas son locales y no necesitan red. El servidor de navegador es `pruebas/navegador.mjs`: sirve `ui/` en `/apps/piloto/`, el `/dom.js` del shell y las páginas de `pruebas/navegador/`; cada página envía su informe y sus capturas por `POST /fin`. El servidor solo acepta escrituras en `docs/` y en `ui/piloto/sprites/`.

## Comandos

```bash
node --test pruebas/*.test.js                         # unitarias (motor, armas, efectos, escenarios, minijefes, jefes, aviones, interfaz y audio)
node pruebas/huella.mjs | openssl dgst -sha256        # debe dar 08d5aa9b…602b1a2d
node pruebas/matriz17.mjs                             # 20 niveles × 6 aeronaves → docs/matriz17.json
node pruebas/navegador.mjs integracion                # montaje real en el shell con el sonido original
node pruebas/navegador.mjs integracion audio          # montaje real con el motor de audio opt-in
node pruebas/navegador.mjs integracion-interfaz interfaz       # ?interfaz montado desde juego.js (sin audio nuevo)
node pruebas/navegador.mjs integracion-interfaz 'interfaz&audio' # interfaz + audio opt-in a la vez
node pruebas/navegador.mjs minijefes13
node pruebas/navegador.mjs jefes14
node pruebas/navegador.mjs aviones15
node pruebas/navegador.mjs interfaz16
node pruebas/navegador.mjs audio17
node pruebas/navegador.mjs optimizacion17
node pruebas/navegador.mjs escenarios auto
bash -n ../construir-deb.sh 2>/dev/null || true      # el script de publicación está en la raíz del espacio de trabajo
```

`node --test` no compila el juego: las pruebas de navegador cargan los módulos reales desde `ui/`. Ningún modo activa el servicio del shell ni necesita cuenta, fuente remota ni credenciales.

## Qué comprueba cada grupo

- **Motor y reglas** (`simulacion.test.js`, `pilotos.js`): paso fijo, colisiones, vidas, premios, escoltas, rizo, victoria y derrota en los 20 niveles.
- **Armas y efectos** (`armas.test.js`, `efectos.test.js`): pool, prioridades, perfiles y que los efectos visuales no escriben en la simulación.
- **Escenarios** (`escenarios.test.js` y `escenarios auto`): capítulos, transiciones, tormenta y capturas.
- **Minijefes y jefes** (`minijefes13`, `jefes14`): 16 y 4 registros, estados, fases, componentes, escudos, premios únicos, alfa de PNG, transformaciones y regresión de campaña.
- **Aeronaves** (`aviones15.test.js` y `aviones15`): seis registros, ocho direcciones, habilidades, límites de daño a jefes, migración del perfil, determinismo, carga de hojas y 12 capturas.
- **Interfaz** (`interfaz16.test.js` e `interfaz16`): 18 pantallas, navegación con historial, foco/ARIA, contraste, responsive, bloqueos reales, persistencia versionada, migración, importación/exportación, medallas y logros.
- **Audio** (`audio17.test.js` y `audio17`): un solo `AudioContext`, 15 músicas, 80 WAV + 16 alias, 10 canales, prioridades, límite de voces, persistencia, pausa sin duplicar pistas, paneo acotado, síntesis con semilla y coste de mezcla.
- **Optimización** (`optimizacion17`, `matriz17.mjs`): escalas 120/480 y cuatro perfiles, estrés, huella antes/después de dibujar, memoria al reiniciar y las 120 combinaciones nivel × aeronave.
- **Huella** (`huella.mjs`): hash del estado completo paso a paso con tres pilotos. Es la guardia final: cualquier cambio que altere la campaña original se detecta aquí.

## Cómo leer un resultado

`integracion` imprime una línea `OK` o `FALLA` por comprobación y termina con código de salida distinto de cero si hay fallos. Los modos de informe (`audio17`, `optimizacion17`, `aviones15`, `interfaz16`, …) envían un texto a `informe`; si empieza por `ERROR`, el comando falla. Las capturas se guardan en `docs/capturas/` y no se revisan automáticamente: **una captura correcta no sustituye a una partida humana**.

Cuando el autoplay bloquea el `AudioContext` real en Chromium sin ventana, `audio17` lo dice explícitamente y repite con el doble previsto. No se presenta esa medición como audio escuchado.

Los resultados numéricos vigentes están en `PERFORMANCE.md` y el registro cronológico en `PROGRESS.md`. No se eliminan pruebas para obtener resultados favorables; si una falla, se documenta en `PENDIENTES.md`.
