# Cuantización a 4 bits (M9)

Para que un modelo de 7–8B entre en los 8 GB de la RTX 3070: las capas lineales pasan a 4 bits por valor y los kernels trabajan
con esos 4 bits, sin desempaquetarlos a f16 en la VRAM.

## Formato q4

Una matriz W [n, k] (los pesos de una capa lineal, `y = x · Wᵀ`) se parte en grupos de `grupo` valores seguidos de cada fila
(`grupo` múltiplo de 8 que divida a k; por omisión 32). Por grupo:

- `escala` y `mínimo` en f16;
- cada valor como `q = round((w − mínimo) / escala)`, entre 0 y 15, así `w ≈ q · escala + mínimo`.

Es asimétrico y sin datos de calibración (como `q4_1` de llama.cpp). El rango de cada grupo no es siempre [mínimo, máximo]: se
prueban 30 recortes de las dos puntas (de 0 a 16 % del rango cada una) y se queda el de menor error cuadrático. La escala y el mínimo
se redondean a f16 antes de elegir `q`: la reconstrucción es exactamente la que hace la GPU (`ia_tensor::cuantizar`).

En Safetensors, cada capa `X.weight` se vuelve tres tensores:

| Tensor | Tipo | Forma | Contenido |
|---|---|---|---|
| `X.qweight` | U8 | [n, k/2] | dos valores por byte, el de índice par en los 4 bits bajos |
| `X.scales` | F16 | [n, k/grupo] | escala de cada grupo |
| `X.mins` | F16 | [n, k/grupo] | mínimo de cada grupo |

Leídos como `u32` little-endian, el valor j de una palabra queda en los bits 4j..4j+3, que es como lo leen los kernels. El
encabezado lleva `__metadata__ = {"formato": "q4", "grupo": "32"}`.

Se cuantizan Q, K, V, O, gate, up, down y `lm_head` (si no está atada). El embedding, las normas y los bias quedan como vienen: son
pocos bytes, y el embedding en su tipo no pierde calidad en la entrada.

## Conversión

```sh
solh-ia cuantizar CARPETA_DEL_MODELO [--grupo N]
```

Escribe `CARPETA/q4/model.safetensors` y, al final, `CARPETA/q4/cuantizacion.json` (formato, grupo, capas, bytes, tiempo y de qué
archivos salió, con los hashes que registró la descarga). Mientras no está `cuantizacion.json` la cuantización no cuenta, así un
corte no deja algo a medias que el motor tome por bueno. El motor, el bench y la cuenta de VRAM usan `q4/` si está
(`ia_modelo::requisitos::carpeta_pesos`). Cada tensor se procesa entero en RAM (el más grande de un 7B, 1 GB) repartiendo las filas
entre los núcleos, y se escribe enseguida (`ia_safetensors::Escritor`).

Desde la app: si un modelo no entra tal como viene pero sí cuantizado, «Examinar» y los sugeridos lo dicen y la descarga lo
cuantiza al terminar (`"cuantizar": true`); un modelo ya bajado en esa situación ofrece «Cuantizar a 4 bits»
(`POST /api/ia/modelos/cuantizar`, un trabajo con avance). `solh-ia examinar` estima el tamaño en q4 (`requisitos::bytes_q4`,
1 % de error con el 3B).

## Kernels

- `gemv_q4.wgsl` (decode, hasta 8 filas): por grupo, `escala · Σ x·q + mínimo · Σ x`. 64 hilos recorren k y cada hilo hace 4 filas
  con lo que lee de x: con pesos de 4 bits, leer x por cada fila costaba más que los pesos. Camino rápido con grupos múltiplos de
  32: 32 valores por lectura de 16 bytes, la escala y el mínimo con `unpack2x16float` y los valores a float de a 4 con el truco del
  exponente (`bits | 0x4B000000` es 2²³ + q).
- `matmul_q4.wgsl` (prefill): los tiles de 64×64 de `matmul.wgsl`; al cargar el tile de W cada hilo toma una columna y 4 valores
  seguidos (una palabra, una escala y un mínimo).

Medido en la RTX 3070 con el 3B (decode, ms de `gemv_q4` por token): 9,9 la primera versión, 7,7 con 4 filas por hilo (32 × 8
hilos), 6,6 con `unpack2x16float`, 6,1 con 64 × 4 hilos. Peor: 2 filas por hilo (7,3) y 128 × 2 hilos (7,6). Queda lejos todavía de
lo que da el GEMV de bf16 (unos 430 GB/s contra unos 280): margen para más adelante.

## KV cache en f16

Con la KV cache en f32, al 7B en q4 le entraban unos 7700 tokens de contexto. Ahora la caché va en f16 por omisión
(`Decoder::usar_cache`), como hace `transformers` con un modelo en 16 bits: la mitad de VRAM por token. Los kernels de atención
leen K y V en f32 o f16 (`dt_kv`, con `unpack2x16float`) y las claves y valores nuevos se convierten al guardarlos. `logits()`, que
es lo que se compara contra la referencia, sigue en f32, y las pruebas que comparan exacto piden f32. La prueba
`la_cache_en_f16_se_aparta_poco_de_la_de_f32` mide la diferencia: 1,4e-4 de error relativo y los mismos argmax. La calibración de
VRAM se rehízo con el 3B en bf16: 22 000 tokens sí, 24 000 no (la cuenta da 20 846).

## Pruebas

- `ia_tensor::cuantizar`: el error de cada valor es como mucho media escala; grupos constantes, extremos, formatos inválidos.
- `lineal_con_pesos_de_4_bits` (GPU): GEMV y tiles contra `x · Wᵀ` en f64 con la W reconstruida, con y sin bias, grupos de 32 y
  64, n que no es múltiplo de 8 y x con offset.
- `el_decoder_con_pesos_de_4_bits_coincide_con_la_referencia` (GPU): Qwen2 (bias) y Gemma 3 (cabeza en 4 bits) chicos, cuantizados,
  contra la referencia con los pesos reconstruidos (2,7e-7 y 8,4e-7), en prefill y en decode.
- `cuantiza_las_lineales_y_copia_lo_demas`: `solh-ia cuantizar` de punta a punta en un modelo chico.

## Resultados

### Qwen2.5-Coder-3B (q4, grupos de 32)

| | Pesos | Prefill 512 (tokens/s) | Decode (tokens/s) |
|---|---|---|---|
| bf16 | 6,17 GB | 644 | 45,8 |
| q4 | 2,36 GB (el embedding, 0,62 GB, en bf16) | 658 | 74,1 |

Calidad (`solh-ia calidad`, 2048 tokens de `src/revisar/informe.rs`):

| | Perplejidad | Acierto del próximo token | Argmax igual al de bf16 | Cuantizar |
|---|---|---|---|---|
| bf16 | 3,386 | 72,2 % | — | — |
| q4 con [mínimo, máximo] | 3,631 (+7,2 %) | 70,1 % | 92,0 % | 43 s |
| q4 con el recorte de menor error | 3,515 (+3,8 %) | 70,6 % | 93,3 % | 267 s |

El recorte cuesta tiempo una sola vez y la mitad de la pérdida: quedó. La revisión de código (`bench revisar`, 16 casos de R2) no
cambia: 5/12 con 9 falsos en q4 contra 4/12 con 7 en bf16, dentro del ruido.

### Qwen2.5-Coder-7B (q4, grupos de 32) — la aceptación de M9

| | |
|---|---|
| Pesos | 15,23 GB en bf16 → 5,51 GB en q4 (`solh-ia cuantizar`, unos 4 minutos en este equipo) |
| Contexto que entra en la 3070 | unos 15 400 tokens (KV cache en f16; 7 700 con la de f32) |
| Carga | 14 s |
| Prefill de 512 | 300 tokens/s |
| Decode | 51,2 tokens/s (19,5 ms por token) |
| Perplejidad (mismo texto que el 3B) | 3,236, acierto del próximo token 72,5 % (el 3B en bf16: 3,386 y 72,2 %) |

El original en bf16 no entra en la GPU, así que la pérdida del 7B por cuantizar no se puede medir acá; la del 3B (+3,8 %) es la
referencia, y en modelos más grandes suele ser menor.

**Revisión de código** (`bench revisar`, los 16 casos de R2, `metricas/2026-12-01T143945Z-49cb59a25415-revisar.json`): 4/12 errores
encontrados según el bench, con 3 hallazgos falsos y ninguno en los casos limpios; es el más preciso de todos los medidos y el único
que encuentra el XSS de `innerHTML`. Leyendo los hallazgos a mano son 6/12: en `go-error-ignorado` («se omite el manejo de errores
con `_`») y `rust-unwrap-entrada` («`parse::<u16>().unwrap()` puede lanzar un `ParseIntError`») señala el error sembrado en la línea
justa, pero con palabras que no están en las claves del caso. Las claves no se tocaron para no ajustar el bench a un modelo. En los
otros 6 casos dice «Sin hallazgos».

| Modelo | Encontrados (bench) | Falsos | Falsos en limpios |
|---|---|---|---|
| Qwen2.5-Coder-1.5B bf16 | 4/12 | 14 | 7 |
| Qwen2.5-Coder-3B bf16 | 4/12 | 7 | 0 |
| Qwen2.5-Coder-3B q4 | 5/12 | 9 | 1 |
| Qwen2.5-Coder-7B q4 | 4/12 (6/12 a mano) | 3 | 0 |

**Aceptación de M9:** el 7B en INT4 entra en 8 GB con contexto útil, con la memoria medida y la pérdida de calidad informada (en el
3B). Que revise bien es otra cosa: es más preciso, pero sigue sin ver la mitad de los errores. Lo próximo para la revisión no es otro
modelo más grande (un 14B en q4 no entra), sino darle más contexto y pasos (R5, el agente) o un ajuste fino para revisar (P3/P7).
