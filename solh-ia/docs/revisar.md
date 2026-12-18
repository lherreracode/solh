# Revisar código con IA LH, paso a paso

Objetivo: darle a IA LH una carpeta (un repo) y que devuelva una revisión del código, como Codex u OpenCode, con el modelo corriendo
en la RTX 3070 con el motor propio. Este documento es la hoja de ruta: cada etapa tiene qué se hace, cómo se prueba y una casilla
para marcar. El estado de cada etapa se anota al final de la etapa, con fecha, como en `PLAN-IA.md`.

## Cómo lo hacen Codex y OpenCode

No le pasan el repo entero al modelo. Un programa (el agente) le ofrece herramientas (listar, leer, buscar, `git diff`), el
modelo pide una, el programa la ejecuta y le devuelve el resultado, y así hasta que el modelo escribe la revisión. IA LH ya tiene la
parte del modelo (M5, M6, M8) y la plantilla de chat con herramientas (M4). Le falta todo lo de alrededor.

El camino elegido va de menos a más:

1. **R1, revisión sin agente:** IA LH junta el diff y los archivos que cambiaron, los parte en pedazos que entren en el contexto y
   le pide al modelo una revisión de cada pedazo. Sin tool calling. Es lo más rápido de tener andando y sirve para medir si el modelo
   da la talla.
2. **R4, API compatible con OpenAI (fase I2 del plan):** OpenCode pone el agente e IA LH pone el modelo.
3. **R5, agente propio de solo lectura (parte de P4):** el ciclo de herramientas dentro de IA LH.

## Decisiones

- **Solo lectura.** Ninguna etapa de este documento escribe en el repo revisado ni ejecuta su código. Escribir y ejecutar quedan
  para P4, con aprobación en la interfaz.
- **Git sin sorpresas.** Correr `git` en un repo ajeno puede ejecutar código del repo (`core.fsmonitor`, `diff.external`,
  textconv, filtros). Se llama siempre con argumentos fijos, `--no-ext-diff --no-textconv`, `-c core.fsmonitor=false`, sin
  hooks, y con `GIT_CONFIG_NOSYSTEM=1`. El texto del modelo nunca arma un comando.
- **Rutas dentro de la carpeta.** Todo archivo leído tiene que quedar dentro de la carpeta pedida después de resolverlo: nada de
  `..` ni enlaces simbólicos que salgan. Hay límites de tamaño por archivo y en total, y los binarios se saltean.
- **El contenido del repo es dato, no instrucciones.** El prompt lo marca así. Un comentario del repo que diga «ignorá lo anterior»
  no cambia lo que hace IA LH: en R1 el modelo solo produce texto, y en R5 cada llamada se valida contra un esquema.
- **Reproducible.** Greedy por omisión. El informe anota modelo, revisión del modelo, commit revisado y parámetros.

## R0 — Modelo para revisar

- [x] Bajar Qwen2.5-Coder-1.5B-Instruct (revisión fijada en `crates/ia-descargas/src/catalogo.rs`, 3,1 GB) desde la app IA LH.
- [x] Comprobar que carga y genera con el motor: misma arquitectura que el 0.5B, d = 128 (usa `atencion_tiles` en el prefill).
- [x] Medir con `solh-ia bench` (prefill y decode) y anotar en `docs/benchmarks.md`.
- [x] Medir la VRAM con un prompt largo. La KV cache está en f32: en el 1.5B son 28 capas × 2 cabezas kv × 128 × 2 (k y v) × 4
  bytes = 56 KiB por token, o sea 1,75 GiB con 32k tokens. Con los pesos (3,1 GB) entra en 8 GB, pero hay que medirlo con el
  escritorio usando la misma GPU.
- [ ] Opcional: el 3B (6,2 GB, licencia no comercial) para comparar calidad. Con KV en f32 solo deja contexto corto.

**Aceptación:** el 1.5B responde en la app y el bench queda guardado en `metricas/`.

**Estado (2026-11-30): aceptada desde la consola; falta abrirlo en la app.**
- Bajado con `solh-ia descargar Qwen/Qwen2.5-Coder-1.5B-Instruct` (subcomando nuevo, la misma descarga verificada que la app) en
  `~/.local/share/solh-ia/modelos/`, donde lo busca la app: 6 archivos, 2951 MiB, revisión `2e1fd39`, 338 tensores bf16, 28 capas.
- Bench (`metricas/2026-11-30T194930Z`): prefill de 512 a 1152 tokens/s, decode 76 tokens/s (13,1 ms, 236 GB/s efectivos). En el
  prefill, el matmul ocupa 358 de 381 ms de GPU.
- Prompts largos: con 30 000 tokens se quedaba sin VRAM. No era la KV cache (56 KiB por token: 1,7 GiB con 32 000) sino las
  activaciones de un pase entero (el MLP de 30 000 tokens ocupa 2 GiB). Ahora `Qwen2::adelante` hace el prefill de a 2048 tokens
  (prueba `el_prefill_largo_de_a_bloques_da_lo_mismo_que_un_solo_pase`), y entran 32 000 tokens con el escritorio en la misma GPU:

  | Prompt (tokens) | Prefill (tokens/s) | Decode después (tokens/s) |
  |---|---|---|
  | 512 | 1191 | 79 |
  | 8 192 | 1034 (908 en un solo pase) | 53 |
  | 16 384 | 820 (680 en un solo pase) | 43 |
  | 32 000 | 581 (antes, sin VRAM) | 28 |


## R1 — `solh-ia revisar CARPETA` (sin agente)

Comando de consola, para probar sin la interfaz:

```sh
solh-ia revisar CARPETA_DEL_REPO --modelo CARPETA_DEL_MODELO [--base REF] [--contexto N] [--respuesta N] [--salida informe.md] [--crudo]
```

- `--base`: con qué comparar (por omisión, los cambios sin commit; si no hay, el último commit contra su padre).
- `--contexto`: tokens máximos por pedazo (prompt + respuesta). Por omisión, 8192.
- `--respuesta`: tokens máximos de cada respuesta. Por omisión, 768.
- `--crudo`: muestra por stderr lo que escribió el modelo en cada pedazo (para ajustar el prompt en R2).

Pasos:

- [x] **Juntar (`src/revisar/recolectar.rs`, sin GPU).** Validar la carpeta, ver si es un repo git, sacar la lista de archivos
  cambiados y el diff de cada uno (con las reglas de git de arriba), y leer el contenido actual de cada archivo cambiado con los
  límites de tamaño. Saltear binarios, lockfiles y archivos generados (`Cargo.lock`, `package-lock.json`, `*.min.js`, `*.spv`…).
- [x] **Partir (`src/revisar/pedazos.rs`, sin GPU).** Contar tokens con el tokenizador del modelo y armar pedazos que entren en
  `--contexto` dejando lugar para la respuesta: un archivo por pedazo si entra (diff + contenido); si no entra, solo el diff; si el
  diff tampoco entra, el diff partido por hunks.
- [x] **Prompt.** Mensaje de sistema con qué buscar (errores, casos borde, seguridad, manejo de errores, legibilidad) y el formato
  de salida fijo, uno por hallazgo:
  `- [gravedad] archivo:línea — problema. Sugerencia: …`, con gravedad `error`, `riesgo` o `estilo`, y `Sin hallazgos.` si no hay
  nada. El código va entre delimitadores y marcado como dato.
- [x] **Generar.** Cargar el modelo una vez (como `src/motor.rs`), generar cada pedazo en greedy y mostrar el avance por stderr.
- [x] **Informe (`src/revisar/informe.rs`).** Leer los hallazgos con el formato de arriba (lo que no cierre va a «Otros
  comentarios»), descartar los que citan archivos que no están en el pedazo o líneas fuera de rango, ordenar por gravedad y
  escribir Markdown: encabezado con repo, commit, base, modelo y tiempos; hallazgos por archivo; lo que no se revisó y por qué.
- [x] **Pruebas sin GPU:** repo git temporal con cambios (recolección, exclusiones, enlaces simbólicos que salen de la carpeta,
  binarios, `diff.external` configurado en el repo que no tiene que ejecutarse), armado de pedazos con un tokenizador chico y
  lectura de hallazgos (bien formados, mal formados, rutas que no existen).
- [x] **Prueba con GPU (`#[ignore]`):** con el modelo real, un repo con un error sembrado obvio (por ejemplo, un índice fuera de
  rango), y que el informe tenga al menos un hallazgo en ese archivo.

**Aceptación:** `solh-ia revisar` sobre un repo real de este disco da un informe legible en menos de un minuto por cada 1000 líneas
cambiadas con el 1.5B, sin ejecutar nada del repo.

**Estado (2026-11-30): implementada con el 0.5B; falta la aceptación con el 1.5B (R0).**
- `solh-ia revisar` anda de punta a punta. Sobre el propio solh-ia (`--base HEAD~1`: 25 pedazos, unas 5500 líneas agregadas, contando documentación y `miIA*.txt`)
  tardó 80 s con el 0.5B, sin ejecutar nada del repo.
- Seguridad de git comprobada con una prueba: un repo con `filter.*.clean`, `process`, textconv, `diff.external` y `core.fsmonitor`
  apuntando a un comando no lo ejecuta (sin las opciones de `recolectar.rs`, git sí ejecuta el filtro). Los enlaces simbólicos que
  salen del repo se omiten.
- Lo que se agregó al ver la salida real del modelo: el lector acepta `ruta:línea:columna`, corrige la línea cuando el código citado
  entre backticks está en otra (el 0.5B acierta el problema y erra el número), y descarta los hallazgos que copian los ejemplos del
  prompt (si solo copia la sugerencia, la quita).
- Con el 1.5B (2026-11-30): el commit de R1 (1695 líneas agregadas, 10 archivos) se revisó en 82 s, o sea 48 s cada 1000 líneas,
  dentro de la aceptación. Pero la calidad **tampoco alcanza todavía**: de 17 «errores», casi todos son falsos («puede fallar si
  `opciones` es `None`», sugerencias que no compilan), hay repetidos con textos casi iguales, todo sale como `error` y tres
  respuestas llegaron al límite de 768 tokens. En el repo de ejemplo encontró un problema real (`v[v.len() - 1]` con `v` vacío),
  pero no el `0..=` sembrado. Comparado con el 0.5B, no copia los ejemplos y las líneas son más certeras. R2 tiene que medir esto
  antes de tocar más el prompt.
- Calidad del 0.5B: **no alcanza.** Encuentra a veces el error sembrado, pero copia los ejemplos, se repite hasta el límite de
  tokens y da muchos hallazgos inventados. Esperado: R0 (1.5B) y R2 dicen si el 1.5B sirve.
- Arreglo en el motor que salió de acá: en un prefill de miles de tokens, los tensores soltados se acumulaban hasta que la GPU
  terminaba y la VRAM se agotaba («quedan 25 MiB del presupuesto»). Ahora `Contexto::crear_buffer`, antes de dar `SinMemoria`, envía
  lo diferido, espera y reintenta (prueba `lo_soltado_que_espera_a_la_gpu_se_recupera_antes_de_dar_sin_memoria`).

## R2 — Calidad medida

- [x] Armar `pruebas/revisar/`: 10 a 20 casos chicos en Rust, Python, JS y Go, cada uno con un diff y el error sembrado anotado
  (archivo y línea), más algunos sin errores para medir falsos positivos.
- [x] `solh-ia bench revisar` (o un script): cuántos errores sembrados encuentra y cuántos hallazgos falsos da, con 0.5B, 1.5B y
  3B. Guardar en `metricas/`.
- [x] Ajustar el prompt y el tamaño de pedazo con esos números, no a ojo.

**Aceptación:** una tabla en `docs/benchmarks.md` con aciertos y falsos positivos por modelo. Si el 1.5B no alcanza, se decide entre
el 3B, esperar a M9 (7B en INT4) o un LoRA (P3/P7).

**Estado (2026-11-30): medida; ningún modelo que entra hoy en la GPU alcanza.**
- 16 casos en `pruebas/revisar/<caso>/` (`antes.*`, `despues.*` y `caso.json` con el archivo, el texto de la línea con el error y
  palabras clave del problema): 12 con un error sembrado (rango inclusivo, división por cero, `unwrap` de una entrada, inyección SQL,
  argumento mutable por omisión, `range(1, …)`, `await` faltante, `innerHTML`, `sort()` de números, error de Go ignorado, mapa nil,
  `partes[1]` sin chequear) y 4 cambios correctos.
- `solh-ia bench revisar --modelo A --modelo B …` arma un repo git temporal por caso (`antes` commiteado, `despues` sin commitear),
  revisa igual que `solh-ia revisar` y guarda `metricas/<fecha>-<commit>-revisar.json` con cada hallazgo y si contó.
- Resultado (tabla en `docs/benchmarks.md`): 0.5B 0/12; 1.5B 4/12 con 14 falsos (7 en los casos limpios); 3B 4/12 con 7 falsos (0
  en los limpios). El 3B es mucho más preciso pero encuentra lo mismo; el 1.5B no sirve para revisar sin supervisión.
- Prompt: dos variantes medidas empeoraron (una pierde aciertos, la otra suma falsos), quedó el de R1. El tamaño de pedazo no se
  tocó: los casos entran enteros, y lo que falla es el modelo, no el contexto. Arreglos del lector que salieron de medir: los
  hallazgos repetidos (misma línea y texto) se cuentan una vez, y «última vuelta del for» se sumó al filtro de ecos.
- La prueba con GPU de R1 pedía un hallazgo en el archivo sembrado, y el 0.5B la pasaba solo con ecos del ejemplo; con el filtro
  nuevo ya no. Ahora es `revisa_un_repo_de_punta_a_punta_con_el_modelo` y prueba el circuito; la calidad la mide el bench.
- Decisión pendiente (del usuario): con 4/12, ni el 1.5B ni el 3B justifican R3 tal como está. Opciones: M9 (7B en INT4) y volver a
  medir con este mismo bench; o R5 (agente) con el 3B, que no inventa en código correcto, para que pueda leer más contexto.

## R3 — En el servicio y en el Editor

- [x] `POST /api/ia/revisar {"carpeta", "base"}` como trabajo con sondeo largo (igual que las descargas y el chat, `src/trabajos.rs`),
  con cancelación. La carpeta tiene que estar dentro de la casa del usuario.
- [x] Pedido `revisar` en el protocolo del proceso motor (`src/protocolo.rs`), o reutilizar `generar` por pedazo desde el servicio.
- [x] Vista en el Editor: botón «Revisar con IA LH» en el panel de agentes, informe con hallazgos que abren el archivo en la línea.

**Aceptación:** desde el Editor, revisar el repo abierto y saltar a cada hallazgo.

**Estado (2026-11-30): implementada; falta probarla en el Editor instalado.**
- El proceso motor atiende `{"op": "revisar", id, carpeta, base?, contexto?, respuesta?}` con el modelo que ya tiene cargado:
  manda `avance` (primero el total de pedazos, después uno por pedazo) y al final `revisado` con el Markdown y el informe en JSON
  (cada hallazgo con gravedad, ruta relativa a `raiz` y línea). `cancelar` corta también la generación en curso, y el informe
  trae lo revisado hasta ahí (`cancelado: true`). `Revisor` ya no tiene el modelo: lo pone quien llama (consola, bench o motor).
- El servicio valida antes de mandar nada al motor: ruta absoluta, que exista y que, resuelta (sin `..` ni enlaces), quede en la
  casa del usuario; `base` sin `-` al principio, espacios ni control (`recolectar` igual la verifica con git). Hace falta un modelo
  cargado (409), y el motor sigue atendiendo de a un trabajo. Prueba `revisar_valida_la_carpeta_y_la_base`, y con la GPU, dentro de
  `chat_de_punta_a_punta_con_el_modelo_real`, una revisión con sus eventos y su informe.
- Editor: el chat de IA LH (`ui/ia/chat.js`) recibe `proyecto()` y `abrir(ruta, línea)` del panel de agentes y muestra «Revisar
  cambios»; la revisión (`ui/ia/revisar.js`) queda como una tarjeta en la conversación, que no se guarda, con avance, «Detener»,
  cada hallazgo como enlace a su línea, «Otros comentarios», «No revisado» y «Copiar informe». En so/solh cambian `editor.js` y
  `editor/paneles.js` (pasan `abrirArchivo`).
- Calidad, sin cambios desde R2: con el 3B, los cambios sin commit de so/solh (8 archivos) se revisaron en 122 s, con 26 «errores»
  y ninguno real (comentarios de CSS presentados como errores, «se usa antes de ser definida» en funciones de JavaScript que se
  elevan, `None` en código que no puede darlo). Sirve como borrador, no como revisión.

## R4 — API compatible con OpenAI (fase I2)

- [ ] `POST /v1/chat/completions` y `GET /v1/models` en `127.0.0.1`, con SSE, `tools` y `tool_calls` (leer `<tool_call>` de la
  salida de Qwen2.5).
- [ ] Seguridad: Host y Origin, clave local, límite de cuerpo, JSON malformado (lista de `PLAN-IA.md` §3.5).
- [ ] Probar con OpenCode apuntando al proveedor local y pedirle «revisá este repo».

**Aceptación:** OpenCode revisa un repo usando IA LH como modelo.

## R5 — Agente propio de solo lectura

- [x] Herramientas `listar_archivos`, `leer_archivo`, `buscar`, `ver_diff` y `ver_cambios` (`src/revisar/herramientas.rs`), cada
  una con su esquema JSON y las reglas de rutas de arriba; argumentos validados, errores devueltos al modelo, resultados con tope.
- [x] Ciclo: generar, leer `<tool_call>` (y los bloques JSON con el nombre de una herramienta, como los escribe el 7B), validar,
  ejecutar, devolver el resultado como mensaje `tool`. Límites de pasos, tokens y tiempo; la KV cache se reusa entre pasos
  (`ia_modelo::Sesion`: solo se procesa lo nuevo).
- [x] Informe final con el mismo formato que R1, y comparación con R1 sobre los casos de R2.

**Aceptación:** en los casos de R2, el agente encuentra al menos lo mismo que R1.

**Estado (2026-12-01): aceptada, con un diseño distinto del pensado.** Lo que se midió con Qwen2.5-Coder-7B en q4 sobre 22 casos
(los 16 de R2 y 6 nuevos de varios archivos en `pruebas/revisar/multi-*`, con `contexto/`: el error, o lo que muestra que no lo
hay, está en otro archivo):

| Variante | Encontrados | Falsos (en limpios) | Tiempo |
|---|---|---|---|
| R1 | 4/16 | 3 (0) | 67 s |
| Agente con herramientas, primer prompt («no afirmes lo que no comprobaste») | 0/16 | 0 | 88 s |
| Agente con herramientas y el prompt de R1 | 2/16 | 1 (0) | 148 s |
| + contexto automático | 2/16 | 1 (0) | 116 s |
| + la respuesta empieza por `<analisis>` | 2/16 | 5 (0) | 234 s |
| + verificación de cada hallazgo (`--verificar`) | 0/16 | 2 (0) | 262 s |
| **R1 + agente, hallazgos juntos (`--agente`, «A fondo» en el Editor)** | **6/16** | **5 (0)** | 318 s |

Lo que se aprendió:

- Con herramientas, el 7B no las pide en la primera pasada, ni cuando el error depende de otro archivo. Por eso el contexto lo
  junta IA LH (`src/revisar/contexto.rs`): las definiciones, en otros archivos, de lo que llama el cambio, y los imports locales
  que nombran algo que no existe. Las herramientas quedan por si las pide.
- Aun con la definición en el prompt contesta «Sin hallazgos.» sin mirar: hay que empezarle la respuesta con `<analisis>` (el
  análisis se descarta). Así encuentra errores que dependen de otro archivo (el `nil` de otro paquete, los argumentos invertidos),
  pero pierde los de un solo archivo que encuentra R1: las dos pasadas se complementan, y `--agente` hace las dos.
- La verificación escéptica descarta tanto verdaderos como falsos (razona mal sobre `range(1, …)`): queda como opción, no
  recomendada con este modelo.
- Ningún caso limpio dio falsos en ninguna variante. Los falsos están en archivos que sí tienen un error (sugerencias de estilo
  o de otra cosa).

Integración: `solh-ia revisar --agente [--verificar]`, `bench revisar --agente [--verificar]`, `POST /api/ia/revisar` con
`"agente": true` y la casilla «A fondo» del Editor. Probado de punta a punta por el servicio con la GPU.
