# Modelos

## Modelo de desarrollo

| | |
|---|---|
| Repositorio | `Qwen/Qwen2.5-Coder-0.5B-Instruct` |
| Revisión | `ea3f2471cf1b1f0db85067f1ef93848e38e88c25` |
| Licencia | Apache-2.0 |
| Pesos | `model.safetensors`, 988 097 824 bytes, SHA-256 `f9523886352217ded3aeeef552b381af79d568c6d49a4b9e423288cea56b0a44` |
| Contenido | 290 tensores en BF16, 24 capas, embeddings atados (no hay `lm_head.weight`) |

Es la variante **Instruct**: la v0.1 es un chat, y el modelo base no sigue instrucciones. Se usa para las pruebas de M3 en adelante.

### Bajarlo

Solo los archivos que admite el plan (I1): pesos, configuración, tokenizador y licencia. Nunca `*.py`, `*.bin` ni nada ejecutable.

```sh
REV=ea3f2471cf1b1f0db85067f1ef93848e38e88c25
D=~/.cache/solh-ia/modelos/Qwen2.5-Coder-0.5B-Instruct/$REV
mkdir -p $D && cd $D
for f in config.json generation_config.json tokenizer.json tokenizer_config.json LICENSE model.safetensors; do
  curl -sSfL -C - -o "$f.parcial" "https://huggingface.co/Qwen/Qwen2.5-Coder-0.5B-Instruct/resolve/$REV/$f" && mv "$f.parcial" "$f"
done
echo "f9523886352217ded3aeeef552b381af79d568c6d49a4b9e423288cea56b0a44  model.safetensors" | sha256sum -c
```

El SHA-256 de los pesos es el del objeto LFS que informa `https://huggingface.co/api/models/Qwen/Qwen2.5-Coder-0.5B-Instruct/tree/$REV`. Los archivos chicos no están en LFS: la misma API da su id de git (SHA-1 de `blob <largo>\0<contenido>`). El 2026-11-30 los seis coincidieron.

Las pruebas buscan el modelo en esa carpeta, o en `SOLH_IA_MODELO_QWEN`:

```sh
cargo test --locked --release -p ia-modelo -- --ignored --test-threads=1 --nocapture
```

## Referencia de los tensores (M3)

`pruebas/fixtures/qwen2.5-coder-0.5b-instruct.json` tiene, por tensor, el dtype, la forma y el SHA-256 de sus bytes, más el SHA-256 del archivo entero. Lo genera, **fuera del proyecto**, un parser independiente escrito solo con la biblioteca estándar de Python (PLAN-IA §14.2: no entra Python al repo; se commitea solo el resultado):

```python
# Genera los valores de referencia de M3 con un parser independiente (solo la biblioteca estándar de Python).
# Uso: python3 -I fixtures_safetensors.py CARPETA_DEL_MODELO REPO REVISION SALIDA.json
import hashlib, json, struct, sys

carpeta, repo, revision, salida = sys.argv[1:5]
ruta = carpeta + "/model.safetensors"
with open(ruta, "rb") as f:
    (largo,) = struct.unpack("<Q", f.read(8))
    encabezado = json.loads(f.read(largo))
    inicio = 8 + largo
    tensores = {}
    for nombre, info in sorted(encabezado.items()):
        if nombre == "__metadata__":
            continue
        a, b = info["data_offsets"]
        f.seek(inicio + a)
        datos = f.read(b - a)
        assert len(datos) == b - a
        tensores[nombre] = {"dtype": info["dtype"], "shape": info["shape"], "sha256": hashlib.sha256(datos).hexdigest()}
total = hashlib.sha256()
with open(ruta, "rb") as f:
    for bloque in iter(lambda: f.read(1 << 24), b""):
        total.update(bloque)
json.dump(
    {
        "repo": repo,
        "revision": revision,
        "archivo": "model.safetensors",
        "archivo_sha256": total.hexdigest(),
        "metadatos": encabezado.get("__metadata__", {}),
        "tensores": tensores,
    },
    open(salida, "w"),
    indent=1,
    sort_keys=True,
)
print(len(tensores), "tensores")
```

```sh
python3 -I fixtures_safetensors.py $D Qwen/Qwen2.5-Coder-0.5B-Instruct $REV pruebas/fixtures/qwen2.5-coder-0.5b-instruct.json
```

El SHA-256 del archivo que calculó el script coincide con el LFS de Hugging Face: la referencia es del archivo correcto.

## Resultados (2026-11-30, RTX 3070)

- `cada_tensor_coincide_con_la_referencia`: los 290 tensores coinciden en nombre, dtype, forma y contenido. El encabezado se valida en menos de 1 ms y la comparación de los 988 MB tarda 0,67 s.
- `el_modelo_entero_sube_a_la_gpu_capa_por_capa_sin_cambiar_un_byte`: 27 prefijos (24 capas, embeddings, norma final y `lm_head` vacío) suben en 0,68 s y ocupan 988 MB de VRAM. Leídos de vuelta, los bytes son idénticos. El page cache estaba caliente: la primera lectura del disco tarda más.

## Referencia del tokenizador (M4)

`pruebas/fixtures/tokenizador-corpus.json` tiene las entradas: textos (español, Unicode, emojis, código, espacios raros, contracciones, tokens especiales escritos como texto) y conversaciones con y sin herramientas. `pruebas/fixtures/tokenizador.json` agrega los ids que da `tokenizers` de Hugging Face.

Los genera `herramientas/solh-ia-referencia-tokenizador`. El `.deb` lo instala en `/usr/bin` junto con todo lo que necesita: `tokenizers` 0.23.3 en `/usr/lib/solh-ia/python`, el corpus en `/usr/share/solh-ia/` y `python3-jinja2` como dependencia. No hace falta bajar nada al instalar. El paquete **no trae ningún modelo**: la carpeta del modelo la elige quien corre el comando.

La plantilla de chat se ejecuta con Jinja configurado igual que `transformers` (`trim_blocks`, `lstrip_blocks`, `loopcontrols` y su `tojson`, que es `json.dumps(x, ensure_ascii=False)`), y el texto resultante se codifica con `encode`. No hace falta instalar `transformers`.

Con el paquete instalado:

```sh
solh-ia-referencia-tokenizador $D pruebas/fixtures/tokenizador.json --repo Qwen/Qwen2.5-Coder-0.5B-Instruct --revision $REV
cargo test --locked --release -p ia-tokenizador -- --ignored --nocapture
```

Sin el paquete, desde el proyecto: `herramientas/preparar-python.sh` baja `tokenizers` de PyPI a `python/`, comprobando su SHA-256, y `SOLH_IA_PYTHON=$PWD/python herramientas/solh-ia-referencia-tokenizador …` lo usa (hace falta `jinja2` instalado: `python3-jinja2`).

### Armar el `.deb`

`python/` no se versiona: antes de `./construir-deb.sh ia`, correr `herramientas/preparar-python.sh` (necesita red y `python3-venv`). Baja la versión fijada en `herramientas/requisitos-tokenizers.txt` y se niega si el SHA-256 no coincide; para subirla, cambiar la versión y las sumas ahí y `VERSION` en el script. Sin `python/`, `construir-deb.sh` se detiene con un aviso.

Ningún contenido del corpus de chats tiene tokens especiales escritos como texto: ahí `codificar_chat` difiere a propósito (los trata como texto, ver `crates/ia-tokenizador/src/chat.rs`).

### Resultado (2026-11-30)

`los_ids_coinciden_con_tokenizers`: los 33 textos y los 5 chats dan los mismos ids que `tokenizers` 0.23.3 (jinja2 para la plantilla). El `tokenizer.json` real carga en 0,4 s y el corpus entero (587 tokens) se codifica en 1 ms.

## Qwen2 en la GPU (M5)

`crates/ia-modelo/src/pruebas_qwen2.rs` compara los logits de la GPU con `referencia.rs`, un Qwen2 en f64 en el host escrito con las operaciones de `ia_tensor::referencia`:

```sh
cargo test --locked --release -p ia-modelo -- --ignored --test-threads=1 --nocapture qwen2
```

Resultados (2026-11-30, RTX 3070, controlador propietario 550.163.01):

- `qwen2_chico_coincide_con_la_referencia`: un Qwen2 de 2 capas con pesos al azar, en bf16, f16 y f32, con y sin embeddings atados. Peor error relativo: 5,7·10⁻⁷.
- `qwen2_real_coincide_con_la_referencia_en_cpu`: Qwen2.5-Coder-0.5B-Instruct con `def suma(a, b):\n    return` (8 tokens). Peor error relativo: 3,7·10⁻⁶, con el mismo argmax en cada posición. La GPU tarda 57 ms y la CPU en f64, 7,3 s. La carga de los pesos, 2,4 s.
- `qwen2_real_genera_texto_en_greedy`: con la plantilla de chat y el pedido de una función `add`, escribe `def add(a, b):\n    return a + b` en 16 tokens (1,6 s sin KV cache).

La referencia propia comparte autor con el código que verifica: sirve para encontrar errores de los kernels y de cómo se combinan, no los de interpretación de la arquitectura. Eso lo cubre la aceptación con `transformers` (PLAN-IA, M5), todavía pendiente.

## Generación (M6)

```sh
cargo test --locked --release -p ia-modelo -- --ignored --test-threads=1 --nocapture generar
cargo test --locked --release -p ia-modelo -- --ignored --test-threads=1 --nocapture qwen2_real_genera_lo_mismo
```

Resultados (2026-11-30, RTX 3070):

- `la_cache_da_los_mismos_logits_que_la_secuencia_entera`: procesando de a bloques (9, 1, 1, 1, 5, 1 y 12 tokens), los logits son bit a bit iguales a los de la secuencia entera. Pasarse de la capacidad da `Error::Contexto` sin tocar la cache, y después de `recortar` se puede seguir.
- `generar_coincide_con_el_greedy_sin_cache_y_respeta_los_limites`: la generación con cache da los mismos tokens que el greedy sin cache. También se prueban la parada, la cancelación, el contexto lleno, los ids válidos y que la misma semilla da lo mismo.
- `qwen2_real_genera_lo_mismo_dos_veces`: con el pedido de una función en Rust que devuelva el máximo de un slice, el modelo contesta en español con código correcto. El greedy da el mismo texto en dos corridas, igual que el muestreo (temperatura 0.7, top-k 20, top-p 0.8, penalización 1.05) con la misma semilla. El texto armado con el `Flujo` del tokenizador, token a token, es igual al decodificado al final. Velocidad: 18 tokens/s con un prompt de 49 tokens.

## Qué modelos se pueden usar (requisitos, 2026-12-01)

Antes de bajar un modelo, IA LH baja solo su `config.json` (verificado con el hash de Hugging Face) y decide con eso
(`crates/ia-modelo/src/requisitos.rs`):

- **Si el motor lo corre.** Qwen2 (Qwen2.5, Qwen2.5-Coder), Llama (Llama 2 y 3.x, TinyLlama, CodeLlama, DeepSeek-Coder 1.x),
  Qwen3, Mistral y Gemma 3 (solo texto), sin cuantizar (bf16, f16 o f32). Si no, dice por qué: otra arquitectura (Phi-3, Gemma 2…),
  un modelo cuantizado (GPTQ, AWQ: fase M9) o algo que falta (otro escalado de RoPE, bias en el MLP, softcapping). Los repos con acceso
  restringido (por ejemplo los de `meta-llama`) piden sesión en Hugging Face y no se bajan.
- **Si el tokenizador y la plantilla se pueden usar** (`src/compatibilidad.rs`). Si la arquitectura sí, baja también
  `tokenizer.json` y `tokenizer_config.json` (verificados; la descarga no los vuelve a pedir) y prueba que el tokenizador acepte
  la tubería y que la plantilla de chat compile, así no se bajan gigas que después no cargan.
- **Si entra en la GPU, y con cuánto contexto.** Pesos + KV cache en f16 (`capas × 2 × cabezas kv × dim de cabeza × 2` bytes por
  token; antes de M9 era f32, el doble) + el trabajo de un bloque de prefill de 2048 tokens (contado dos veces) + un margen de
  856 MiB (los 600 del motor y unos 256 del escritorio). Hace falta lugar para 2048 tokens como mínimo. Calibrado en la RTX 3070:
  el 3B en bf16 corre 22 000 tokens y no 24 000, y la cuenta da 20 846 (con la KV cache en f32 eran 10 000 y 10 422). Si no entra
  tal como viene, se calcula también cuantizado a 4 bits ([cuantizacion.md](cuantizacion.md)).

Dónde se usa:

- `solh-ia examinar ORG/MODELO [--revision REF] [--vram GIB]` lo muestra en la consola, y `solh-ia descargar` no baja lo que el
  motor no corre.
- En la app, «Otro modelo de Hugging Face» examina primero (`GET /api/ia/modelos/examinar`) y solo deja descargar lo que se puede
  usar. Cada modelo bajado muestra cuánto contexto entra, y «Cargar» se desactiva si no se puede usar. La descarga vuelve a
  examinar antes de bajar los pesos.
- Al cargar, el motor repite la cuenta con el presupuesto real de la GPU (que descuenta lo que usa el escritorio en ese momento)
  y no sube los pesos si no entran; la respuesta trae `contexto_util`.

Algunos resultados de `solh-ia examinar` con 8 GiB:

| Repo | Arquitectura | Pesos | Resultado |
|---|---|---|---|
| Qwen/Qwen2.5-Coder-3B-Instruct | Qwen2 | 6,17 GB | entra con 10 422 tokens (20 846 con la KV cache en f16) |
| Qwen/Qwen2.5-Coder-7B-Instruct | Qwen2 | 15,23 GB | no entra; en q4 (5,51 GB) entra con 15 380 tokens |
| Qwen/Qwen2.5-Coder-1.5B-Instruct-GPTQ-Int4 | Qwen2 | 1,15 GB | cuantizado (M9) |
| deepseek-ai/deepseek-coder-1.3b-instruct | Llama | 2,69 GB | entra con 11 342 tokens |
| unsloth/Llama-3.2-1B-Instruct | Llama | 2,47 GB | entra con 70 174 tokens |
| Qwen/Qwen3-1.7B | Qwen3 | 4,06 GB | se puede (no medido) |
| microsoft/Phi-3.5-mini-instruct | Phi3 | 7,64 GB | arquitectura todavía no soportada |

## Llama (paso 2 de las arquitecturas, 2026-12-01)

Qwen2 y Llama comparten el decoder (`crates/ia-modelo/src/decoder.rs`); cada arquitectura se reconoce por su nombre en
`config.json` y tiene sus reglas (`crates/ia-modelo/src/config.rs`, `Arquitectura`). Lo que cambia en Llama: sin bias en Q, K y V,
`head_dim` explícito (puede no ser `hidden_size / cabezas`) y RoPE escalado (`llama3` de Llama 3.1/3.2 y `linear`), que solo cambia
las frecuencias (`Config::frecuencias_rope`, la cuenta de `transformers` en f32), no el kernel.

- Tokenizador: la tubería de Llama 3 (regex con números de hasta tres dígitos, sin NFC, `ignore_merges`) además de la de Qwen2.
  Los 33 textos del corpus dan los mismos ids que `tokenizers` 0.23.3 (`pruebas/fixtures/tokenizador-llama3.json`).
- Plantilla de chat: la de Qwen2.5 sigue escrita en código (se elige si el `chat_template` es exactamente
  `crates/ia-tokenizador/plantillas/qwen2.5.jinja`); las demás se ejecutan con Jinja (`minijinja`, configurado como
  `transformers`). El contenido de los mensajes nunca se vuelve tokens especiales: se renderiza con marcadores para saber qué es
  contenido (`crates/ia-tokenizador/src/jinja.rs`). Contra Jinja de Python: los 3 chats que acepta la plantilla de Llama 3.2 y la
  de Qwen2.5 ejecutada como Jinja dan los mismos ids. Las herramientas (`tools`) por ahora solo con la de Qwen2.5.
- `herramientas/solh-ia-referencia-tokenizador` ahora codifica con `add_special_tokens=False` (como `apply_chat_template`; en
  Qwen no cambia nada), pasa `bos_token`/`eos_token` y acepta `--fecha` para `strftime_now`.

Con Llama-3.2-1B-Instruct (unsloth, `5a8abab`) en la RTX 3070:

- Pesos chicos al azar (sin bias, `head_dim` 16 con hidden 32, RoPE `llama3`, `linear` y sin escalado): GPU contra la referencia
  en f64, peor error relativo 5,8e-7.
- El modelo real, 16 tokens: peor error relativo 2,7e-6 contra la referencia en f64.
- Con su plantilla, «What is the capital of France? Answer with one word.» → «Paris.» y para en `<|eot_id|>`.
- Bench: prefill de 512 a 1707 tokens/s, decode 108 tokens/s (9,3 ms, 267 GB/s efectivos), `metricas/2026-12-01T110057Z-*`.
- Revisión (`bench revisar`): 0/12, 3 falsos, 12 respuestas cortadas. Copia el ejemplo del prompt y lo repite en una línea; la
  plantilla está bien, le falta tamaño (igual que al Qwen 0.5B).

## Qwen3, Mistral, Gemma 3 y los tokenizadores SentencePiece (pasos 3 y 4, 2026-12-01)

Arquitecturas (`crates/ia-modelo/src/config.rs`), todas sobre el mismo decoder:

- **Qwen3:** sin bias y con RMSNorm de Q y K por cabeza (`q_norm`, `k_norm`) antes de RoPE.
- **Mistral:** como Llama, con ventana deslizante opcional en todas las capas (`sliding_window`).
- **Gemma 3** (`Gemma3ForCausalLM`, solo texto): GeGLU (`gelu_pytorch_tanh`, operación nueva en `elemental.wgsl`), normas
  `x · (1 + w)` (el 1 se suma al cargar), normas antes y después de la atención y del MLP, normas de Q y K, embedding por √hidden
  redondeado al tipo de los pesos (como `transformers`: √1152 = 34 en bf16), escala de atención `query_pre_attn_scalar^-½`,
  ventana deslizante en las capas locales (`layer_types` o `sliding_window_pattern`) con su propio θ de RoPE
  (`rope_local_base_freq`). La ventana es un parámetro nuevo de `atencion.wgsl`: los bloques fuera de la ventana no se recorren.
  Gemma 2 queda afuera por el softcapping de los logits.
- Si falta `tie_word_embeddings`, vale lo que pone `transformers` en cada una (Gemma sí; las demás no).

Tokenizador (`crates/ia-tokenizador/src/tuberia.rs`): además de byte-level con los regex de Qwen2 y Llama 3, byte-level con una
secuencia de `Split` y `Digits` (DeepSeek-Coder; crate `regex`) y SentencePiece con respaldo a bytes `<0xNN>` en sus variantes:
`Prepend` (Llama 2, TinyLlama, CodeLlama), `Metaspace` con `prepend_scheme` (Mistral v0.3) y solo `Replace` (Gemma), con el `Strip`
del espacio inicial al decodificar. Los tokens agregados no especiales se reconocen también dentro del contenido de los mensajes,
como en `transformers` (los especiales nunca). Plantillas Jinja con `enable_thinking`: la revisión le pide a Qwen3 que no
«piense».

Contra `tokenizers` 0.23.3 y Jinja de Python (`pruebas/fixtures/tokenizador-*.json`, prueba
`tuberias_y_plantillas_dan_los_mismos_ids_que_python`): los 33 textos del corpus y los chats que acepta cada plantilla dan los
mismos ids en Qwen3, TinyLlama, CodeLlama, Mistral v0.3, Gemma 3 y DeepSeek-Coder (además de Qwen2.5 y Llama 3).

En la RTX 3070 (pruebas `pruebas_arquitecturas`): pesos chicos de Qwen3, Mistral (con y sin ventana) y Gemma 3 contra la
referencia en f64, también token a token con la caché; modelos reales contra la referencia (peor error relativo) y respondiendo
con su plantilla:

| Modelo | Error relativo | Respuesta | Prefill 512 (tokens/s) | Decode (tokens/s) | Revisión (R2) |
|---|---|---|---|---|---|
| Qwen3-0.6B | 2,6e-6 | «Paris» (sin pensar) | 2726 | 125 | 0/12, 4 falsos |
| TinyLlama-1.1B-Chat | 1,2e-5 | «The capital of France is Paris.» | 1742 | 114 | 0/12, 0 falsos |
| DeepSeek-Coder-1.3B | 4,0e-6 | escribe `def add(…)` (se niega a lo que no es código) | 1387 | 96 | 1/12, 16 falsos |
| Gemma-3-1B | 3,8e-5 | «Paris» | 1773 | 89 | 0/12, 20 falsos |

Mistral 7B y CodeLlama 7B no entran sin cuantizar: quedan probados con pesos chicos y con su tokenizador, y el modelo real espera
a M9.
