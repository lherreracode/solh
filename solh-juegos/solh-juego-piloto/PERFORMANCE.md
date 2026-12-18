# Rendimiento medido

Entorno: Chromium 156 sin ventana, `--disable-gpu` (rasterizado por software), en una Intel TigerLake de 12 hilos con Linux. Es la máquina de desarrollo, **no** el hardware de referencia de SOLH: los números no se presentan como resultados en QEMU ni en el equipo destino. Los tiempos son de dibujo por cuadro salvo que se indique lo contrario; la simulación corre en un paso fijo de 1/60 s (16,67 ms de presupuesto).

| Escenario | Media | p95 | Máximo | Detalle |
|---|---:|---:|---:|---|
| Etapa 13, 16 minijefes, 480×640 | 2,83 ms | 11,70 ms | 66,10 ms | 16 hojas, 10 estados, 35 fases |
| Etapa 14, Omega, 480×640 | 1,76 ms | 2,00 ms | 38,50 ms | 14 estados, 16 fases, 7 balas; medición anterior 1,61 ms, el máximo es el cuadro de arranque |
| Etapa 15, Omega con premios, 480×640 | 1,86 ms | 24,00 ms | 29,50 ms | 180 cuadros, seis hojas de aeronave |
| Estrés 240×320, cuatro perfiles | 0,73–1,19 ms | 7,20–9,70 ms | 8,00–17,90 ms | 120 proyectiles y 8 explosiones |
| Estrés 480×640, cuatro perfiles | 4,07–6,10 ms | 21,70–32,90 ms | 36,80–145,30 ms | con tormenta del nivel 14; picos de creación de capas y primer cuadro |
| Mezcla de audio, 24 voces | 0,008 ms | 0,10 ms | 1,10 ms | 400 iteraciones en `audio17` (medición anterior: 0,0132 / 0 / 3,8 ms); el contexto real quedó bloqueado por autoplay y se usó el doble previsto |

La matriz de campaña (`node pruebas/matriz17.mjs` → `docs/matriz17.json`) cubre 20 niveles × 6 aeronaves con semillas deterministas: 120/120 combinaciones terminan sin errores, 6,06 s de simulación total y 14,9 MB de heap final en Node (ejecución anterior: 5,05 s y 13,8 MB). Usa el piloto invulnerable de desarrollo: **no mide dificultad para personas**.

Doce reinicios consecutivos de pantalla y nivel en Chromium dieron 17,6 → 16,4 MB de heap en la última ejecución (delta −1,2 MB después de la recolección) y 20,6 → 30,3 MB en una anterior (delta 9,7 MB; antes de la caché era 13,1 MB). La variación depende de cuándo recolecta el navegador, así que **no se afirma que no haya fuga**: solo que no se observa un crecimiento monótono por reinicio. Los sprites procedurales, el arte por escala, las nubes y las baldosas de oleaje se construyen una sola vez y se comparten entre pintores (`dibujo.js`, etapa 17). El bucle se detiene al cerrar y se quitan los manejadores de `window` y `document`.

La simulación es independiente del perfil gráfico, el escalado y el audio: la prueba `optimizacion17` compara la huella de cada cuadro antes y después de dibujar en las ocho combinaciones de escala (120/480) y perfil (bajo/medio/alto/ultra), y son idénticas.

Los picos altos del p95 corresponden a la primera generación de tramos de terreno y a la creación de lienzos auxiliares, no a un coste sostenido. No se han medido FPS reales dentro de SOLH/QEMU.

