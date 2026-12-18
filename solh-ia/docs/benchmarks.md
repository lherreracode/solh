# Benchmarks (M8)

Solo números medidos con `solh-ia bench`. Cada corrida queda en `metricas/` con fecha, commit (y si había cambios sin commit),
GPU, controlador, modelo y parámetros.

```sh
cargo build --release --locked
./target/release/solh-ia bench CARPETA_DEL_MODELO                 # prefill de 512, decode de 128, 3 repeticiones
./target/release/solh-ia bench CARPETA_DEL_MODELO --perfil        # además, lo que ocupa cada kernel en la GPU
```

- **Prefill:** desde que empieza el pase de los 512 tokens hasta tener los logits de la última posición en el host.
- **Decode:** cada paso es un token con la KV cache, bajar sus logits y elegir el siguiente en el host (greedy), como en `generar`.
  Se informa la mediana y los percentiles 10 y 90 de los 128 × 3 pasos.
- **GB/s efectivos:** bytes de pesos que se leen por token (todos; con embeddings atados la tabla se lee entera como cabeza) dividido
  por la mediana del decode. El techo de la RTX 3070 es de unos 448 GB/s.
- **Perfil:** una pasada aparte con dos timestamps de Vulkan por kernel (`Contexto::perfilar`). `gpu_ms` es la suma de los kernels;
  la diferencia con `reloj_ms` es lo que se pierde fuera de la GPU (grabar, enviar, esperar al host).

Equipo: RTX 3070 (8 GB), controlador NVIDIA 550.163.01, Vulkan 1.3.277. Modelo: Qwen2.5-Coder-0.5B-Instruct (bf16, 988 MB,
revisión `ea3f2471`).

## Punto de partida (commit `b1ee2f2`, 2026-11-30)

| | Mediana | Tokens/s |
|---|---|---|
| Prefill (512 tokens) | 593 ms | 863 |
| Decode | 61,6 ms (p10 58,8, p90 84,3) | 16,2 (16 GB/s efectivos, 3,6 % del techo) |

Perfil de un paso de decode (con 512–640 posiciones en la cache):

| Kernel | Despachos | GPU (ms) |
|---|---|---|
| matmul | 169 | 30,1 |
| atencion | 24 | 15,6 |
| elemental | 144 | 0,7 |
| filas | 49 | 0,4 |
| rope | 48 | 0,3 |
| **Total GPU** | 435 | **47,0** de 71,0 de reloj |

Prefill: 533 ms de GPU de 575 de reloj; matmul 397 ms y atención 131 ms.

Conclusiones: el matmul de 16 × 16 desperdicia 15 de cada 16 hilos con una sola fila (m = 1) y lee los pesos transpuestos sin
coalescer; la atención reduce q·k con barreras por cada clave; y cada operación es un envío aparte (435 por token), que cuesta
entre 14 y 24 ms de reloj fuera de la GPU. El orden de trabajo sale de esto: GEMV para el decode, atención de decode y un solo
envío por pase.

## Pasos (commit base `2cb2cac`, con los cambios de cada paso sin commit)

Cada fila es una corrida de `solh-ia bench --perfil` (3 × 128 pasos de decode); los archivos están en `metricas/`.

| Paso | Prefill (tokens/s) | Decode (ms) | Decode (tokens/s) | GB/s efectivos | GPU por token (ms) | Archivo |
|---|---|---|---|---|---|---|
| Punto de partida | 863 | 61,6 | 16,2 | 16 | 47,0 | `2026-11-30T180038Z` |
| GEMV para una fila | 829 | 36,2 | 27,7 | 27 | 21,6 (gemv 4,7) | `2026-11-30T180611Z` |
| Atención por bloques de 128 claves | 998 | 24,1 | 41,5 | 41 | 11,5 (atención 5,4) | `2026-11-30T180951Z` |
| Lote diferido (un envío cada 128 operaciones o al leer) | 1047 | 13,1 | **76,1** | 75 | 11,6 de 16,8 de reloj | `2026-11-30T181545Z` |

- **GEMV:** con m = 1 y los pesos transpuestos, 32 hilos recorren cada fila de pesos (coalescido; con bf16, dos elementos por
  palabra) y 8 filas por workgroup. Matmul por token pasó de 30,1 ms a 4,7 ms: 211 GB/s sobre los 988 MB.
- **Atención:** cada hilo calcula el puntaje de una clave, el máximo y la suma salen de dos reducciones por bloque de 128 claves y
  cada hilo acumula una dimensión de V con lecturas coalescidas. En decode bajó de 15,5 a 5,4 ms por token y en el prefill de 131 a
  45 ms.
- **Lote diferido:** el reloj por token pasó de unos 29 ms con 11,5 de GPU a 16,8 con 11,6 (en la pasada con perfil); sin perfil,
  13,1 ms.

## Segunda tanda (commit base `889386b`)

| Paso | Prefill (tokens/s) | Decode (ms) | Decode (tokens/s) | GPU por token (ms) | Archivo |
|---|---|---|---|---|---|
| Atención con split-K en decode | 1009 | 8,7 | 115,3 | 7,9 (atención 1,4 + juntar 0,15) | `2026-11-30T182314Z` |
| GEMV de a 16 bytes (vec4) | 1024 | 7,2 | 139,6 | 6,8 (gemv 3,8) | sin guardar |
| Q/K/V y gate/up juntas; bias dentro de la GEMV | 1000 | 7,1 | 141,9 | 6,0 (gemv 3,1) | sin guardar |
| Lote diferido de 32 en vez de 128 | **1008** | **6,65** (p10 6,4, p90 7,6) | **150,5** | 5,7 | `2026-11-30T183352Z` |

- **Split-K:** con menos de 128 filas (tokens × cabezas), las claves se reparten en hasta 64 partes de bloques de 128, cada una en su
  workgroup, y `atencion_juntar` combina máximos, sumas y acumulados. En decode, de 14 workgroups por capa a 14 × 5 con 600 claves.
- **GEMV vec4:** con la fila alineada a 8 elementos, cada hilo lee 8 bf16 y 8 f32 de A por vez. Por capa, q de 13,3 a 10,7 µs y
  gate/up/down de 35–48 a ~30 µs (~295 GB/s).
- **Fusiones:** al cargar, los pesos de Q, K y V (y sus bias) se suben como una matriz de 1152 filas y los de gate y up como una de
  9728. Por capa quedan 4 GEMV en vez de 7 y no hay sumas de bias aparte (`Motor::lineal`).
- **Lote diferido:** grabar un pase lleva 2,3 ms de CPU (`grabar_mediana_ms`), que se superponen con la GPU; con envíos cada 32
  operaciones la GPU empieza antes. Con 16: 144 tokens/s; con 64: 149; con 128: 142.

Las filas «sin guardar» se midieron con `--perfil` en el scratchpad, mientras se probaba cada paso; la última corrida es la de
`metricas/`.

## Matmul del prefill (commit base `2d8c0d1`)

| Paso | Prefill (tokens/s) | Prefill (ms) | Matmul en el prefill (ms) | Archivo |
|---|---|---|---|---|
| Antes (tiles de 16 × 16, un resultado por hilo) | 1008 | 508 | 414 | `2026-11-30T183352Z` |
| Tiles de 64 × 64, 4 × 4 por hilo en un arreglo | 417 | 1227 | 1132 | sin guardar |
| Lo mismo con los acumuladores en cuatro `vec4` | **2783** | **184** | 100 | `2026-11-30T183817Z` |

El segundo intento fue más lento: naga deja `var acc: array<array<f32, 4>, 4>` indexado en bucles como memoria local, y cada suma
iba a memoria. Con `vec4` sueltos y el producto desenrollado quedan en registros. El matmul del prefill hace unos 0,37 TFLOP en
100 ms (~3,7 TFLOPS de los ~20 de FP32). El decode no cambia (150,5 tokens/s).

Lo que queda, medido: por token, 5,7 ms de GPU (gemv 3,0 con la cabeza en 0,64 a ~420 GB/s; atención 1,5; el resto 1,2) y unos
0,9 ms de reloj fuera de la GPU. En el prefill (después del matmul nuevo): 149 ms de GPU de 194 de reloj, con matmul 100 ms y atención 43 ms.

## Atención del prefill por tiles (commit base `880235d`)

| Paso | Prefill (tokens/s) | Prefill (ms) | Atención en el prefill (ms) | Archivo |
|---|---|---|---|---|
| Antes (un workgroup por token y cabeza, `atencion`) | 2783 | 184 | 43 | `2026-11-30T183817Z` |
| `atencion_tiles`: 32 tokens × bloques de 32 claves en memoria compartida | **3330** | **154** | **7,2** | `2026-11-30T191359Z` |

- Antes, cada workgroup tomaba un token y releía todas sus claves de la memoria global (en el prefill de 512, cada bloque de k y v
  se leía 512 veces por cabeza). Ahora un workgroup de 128 hilos toma 32 tokens de una cabeza: q, el bloque de k (después el de v)
  y los pesos van a memoria compartida (~38 KB), y cada hilo calcula 8 puntajes y 8 `vec4` de la salida en registros. Las filas
  tienen relleno (33 `vec4`, 36 `f32`) para que los accesos de un warp no choquen en los bancos.
- Se usa con d múltiplo de 16 y ≤ 128, al menos 16 tokens de q y 128 filas (tokens × cabezas). Si no se cumple, queda `atencion`
  (con split-K en el decode). El decode no cambia (151,9 tokens/s).

Lo que queda en el prefill: 107 ms de GPU de 145 de reloj (perfil), con matmul en 94,5 ms. La atención ya no pesa. Siguen el matmul
(~3,9 TFLOPS de FP32) y unos 37 ms fuera de la GPU.

## Qwen2.5-Coder-1.5B-Instruct y prefill de a bloques (commit base `1e754de`)

| Prompt (tokens) | Prefill (tokens/s) | Decode después (tokens/s) | Archivo |
|---|---|---|---|
| 512 | 1152 | 76,4 (13,1 ms, 236 GB/s efectivos) | `2026-11-30T194930Z` |
| 8 192, un solo pase | 908 | 54 | sin guardar |
| 16 384, un solo pase | 680 | 42 | sin guardar |
| 30 000, un solo pase | sin VRAM (el MLP del pase ocupa 2 GiB) | — | — |
| 8 192, de a 2048 | 1034 | 53 | sin guardar |
| 16 384, de a 2048 | 820 | 43 | sin guardar |
| 32 000, de a 2048 | 581 | 28 | sin guardar |

En el prefill de 512, el matmul ocupa 358 de 381 ms de GPU y la atención por tiles 11,8 ms. Con prompts largos, el decode baja
porque la atención de cada token nuevo recorre toda la cache. Las filas «sin guardar» son corridas de una repetición
(`--prefill N --decode 16 --repeticiones 1`).

## Calidad de `revisar` (R2, commit base `274e83b`)

`cargo run --release -- bench revisar --modelo … --modelo …` sobre los 16 casos de `pruebas/revisar/` (Rust, Python, JS y Go):
12 con un error sembrado y 4 sin errores. Contexto 8192, respuesta 768, greedy, mismo prompt que `solh-ia revisar`. Un hallazgo
cuenta como verdadero si cae a ≤ 2 líneas del error y su explicación (sin el código citado) nombra el problema (`claves` de cada
caso); si no, es falso. Archivo: `metricas/2026-11-30T221401Z-274e83b577b3-revisar.json`.

| Modelo | Errores encontrados | Hallazgos falsos | Falsos en los 4 casos limpios | Respuestas cortadas | Generación (16 casos) |
|---|---|---|---|---|---|
| Qwen2.5-Coder-0.5B | 0 / 12 | 1 | 1 (3 casos limpios sin hallazgos) | 2 | 22 s |
| Qwen2.5-Coder-1.5B | 4 / 12 | 14 | 7 (ninguno sin hallazgos) | 0 | 26 s |
| Qwen2.5-Coder-3B | 4 / 12 | 7 | 0 (los 4 sin hallazgos) | 0 | 33 s |

- Contar solo por la línea daba 8/12 al 1.5B y 6/12 al 3B, pero a mano la mitad de esos aciertos explicaban otra cosa (el 1.5B pide
  «usar f-string» en la inyección SQL). Por eso las `claves`.
- Con el filtro de ecos sin «última vuelta del for», el 0.5B sacaba 4/12: eran copias del ejemplo del prompt que caían cerca de la
  línea por casualidad.
- Dos variantes del prompt, medidas con el 1.5B y el 0.5B (cuenta por línea): pedir un caso concreto para cada problema dejó al 1.5B
  igual (8/12) con más falsos (16) y al 0.5B en 1/12; agregar «muchos cambios son correctos» bajó los falsos del 1.5B a 6, pero
  también los aciertos a 5/12. Ninguna mejora el conjunto: quedó el prompt de R1.
- Lo que ninguno encuentra: `innerHTML` con texto del usuario (XSS) y el argumento por omisión mutable de Python.

## Llama-3.2-1B-Instruct (commit base `bad5a9b`)

| Prefill de 512 (tokens/s) | Decode (tokens/s) | Archivo |
|---|---|---|
| 1707 | 108 (9,26 ms, 267 GB/s efectivos) | `2026-12-01T110057Z-bad5a9b74921` |

Calidad de `revisar` con los 16 casos de R2 (`metricas/2026-12-01T110302Z-bad5a9b74921-revisar.json`): 0/12 errores encontrados, 3
hallazgos falsos (2 en los casos limpios), 12 respuestas cortadas, 113 s. No sirve para revisar.

## Qwen3, TinyLlama, DeepSeek-Coder y Gemma 3 (commit base `921d02f`)

| Modelo | Prefill de 512 (tokens/s) | Decode (tokens/s) | Archivo |
|---|---|---|---|
| Qwen3-0.6B | 2726 | 124,8 (8,0 ms, 188 GB/s) | `2026-12-01T125735Z-921d02f5dece` |
| TinyLlama-1.1B-Chat | 1742 | 113,9 (8,8 ms, 236 GB/s) | `2026-12-01T125757Z-921d02f5dece` |
| DeepSeek-Coder-1.3B | 1387 | 96,2 (10,4 ms, 246 GB/s) | `2026-12-01T125743Z-921d02f5dece` |
| Gemma-3-1B | 1773 | 88,7 (11,3 ms, 177 GB/s; d = 256 va por la atención sin tiles) | `2026-12-01T125751Z-921d02f5dece` |

Calidad de `revisar` (`metricas/2026-12-01T125722Z-921d02f5dece-revisar.json`): DeepSeek-Coder 1/12 con 16 falsos (0 en los
limpios), Qwen3-0.6B 0/12 con 4, Gemma-3-1B 0/12 con 20, TinyLlama 0/12 con 0 (3 respuestas cortadas).
