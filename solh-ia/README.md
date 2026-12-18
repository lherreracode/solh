# IA LH

IA LH es un complemento instalable desde la Tienda de SOLH. La versión inicial muestra el
diagnóstico PCI de la GeForce RTX 3070. Detectar la tarjeta permite identificar el hardware.
La validación del controlador y del cómputo Vulkan corresponde a M0. Ya están la base Vulkan
(`crates/ia-vulkan`, M7) y el motor tensorial con los kernels del transformer
(`crates/ia-tensor`, M2; ver [docs/tolerancias.md](docs/tolerancias.md)). También lee pesos
Safetensors y los sube a la GPU (M3). El tokenizador de Qwen2 está en `crates/ia-tokenizador` (M4: da los mismos ids que
`tokenizers`). El decoder corre en la GPU (M5: `crates/ia-modelo`) con Qwen2, Llama (2 y 3.x, DeepSeek-Coder), Qwen3, Mistral y Gemma 3, cada una reconocida por su `config.json`; `solh-ia examinar` dice antes de bajar si un modelo se puede usar.
La generación con KV cache y muestreo también está (M6). M8 está en curso: `solh-ia bench` mide, y el decode con Qwen2.5-Coder-0.5B va a 150 tokens/s en la RTX 3070 ([docs/benchmarks.md](docs/benchmarks.md)).

## Uso

La app es para administrar el modelo y tiene cuatro pestañas. **Modelos**: qué bajar y cuál usar lo decide cada uno. Hay sugeridos (con tamaño, licencia y si
entran en la GPU) y se puede pedir cualquier repositorio público de Hugging Face con arquitectura Qwen2. Se bajan solo los pesos
Safetensors, la configuración, el tokenizador y la licencia, cada archivo verificado con su hash, a
`~/.local/share/solh-ia/modelos/`. Una descarga cortada se reanuda. Ahí se carga y se suelta el modelo. **Rendimiento** (tokens/s, primer token, VRAM) y
**Diagnóstico**.

El **chat** está en el Editor de SOLH: en el panel de agentes (Ctrl+I) aparece la pestaña «IA LH» solo si IA LH está instalado
(el Editor importa `ui/ia/chat.js`). Respuestas en vivo, detener y regenerar; «@ Archivo actual» agrega al mensaje lo seleccionado
o el archivo abierto. Las conversaciones quedan en `~/.local/share/solh-ia/chats/`. «Revisar cambios» revisa con el modelo cargado los cambios del proyecto abierto (R3,
[docs/revisar.md](docs/revisar.md)) y cada hallazgo abre el archivo en su línea.

En **IA LH → Herramientas** podés instalar OpenSpec y Gentle AI con los instaladores de la Tienda. **Configurar** abre Gentle AI
en la Terminal de SOLH, donde podés habilitar Engram si querés usar memoria persistente.
En el chat del Editor, **Herramientas del proyecto** permite inicializar OpenSpec en la carpeta abierta, adjuntar sus documentos
y preparar una propuesta, un diseño y las tareas con el modelo local. También podés adjuntar el texto de una habilidad que
liste Gentle AI o recuperar la memoria reciente de Engram para esa carpeta. **Guardar nota en Engram** guarda solo
el texto que ingreses en ese campo. Los adjuntos se agregan al borrador y podés revisarlos antes de enviarlo.

El modelo corre en un proceso aparte (`solh-ia motor`) que el servicio lanza al cargarlo y cierra al soltarlo, así la VRAM
vuelve entera. Se suelta solo después de `minutos_sin_modelo` sin uso.

## Verificación

```sh
./verificar.sh
cargo run --locked -- diagnostico
cargo run --locked -- vector-add
cargo run --locked -- vector-add --indice 0
cargo run --release --locked -- bench /ruta/carpeta-del-modelo --perfil   # M8: prefill, decode y tiempo por kernel; guarda en metricas/
cargo run --release --locked -- revisar /ruta/repo --modelo /ruta/carpeta-del-modelo   # R1: revisión de código de solo lectura
cargo run --release --locked -- bench revisar --modelo /ruta/a --modelo /ruta/b   # R2: aciertos y falsos sobre pruebas/revisar/
cargo run --release --locked -- bench editar --modelo /ruta/a   # E4: pedidos de edición resueltos sobre pruebas/editar/
cargo run --release --locked -- editar /ruta/proyecto "pedido" --modelo /ruta/a [--aplicar]   # P4: propone cambios como diff
cargo run --locked -- examinar Qwen/Qwen2.5-Coder-3B-Instruct   # antes de bajar: si el motor lo corre y cuánto contexto entra
cargo run --release --locked -- cuantizar /ruta/carpeta-del-modelo   # M9: capas lineales a 4 bits en carpeta/q4 (un 7B entra en 8 GB)
cargo run --release --locked -- calidad /ruta/carpeta-del-modelo     # M9: perplejidad y argmax, original contra q4
cargo run --locked -- inspeccionar-pesos /ruta/modelo.safetensors
cargo run --locked -- inspeccionar-pesos /ruta/carpeta-del-modelo     # un archivo o shards con índice
cargo test --locked --workspace -- --ignored --test-threads=1   # pruebas en la GPU (RTX 3070); una baja el 0.5B de Hugging Face
cargo build --release && cargo test --release -p solh-ia chat_de_punta -- --ignored   # la API de punta a punta con el modelo real
SOLH_IA_PRUEBA_INDICE=2 cargo test --locked -p ia-vulkan -- --ignored --test-threads=1   # las mismas, en otro dispositivo
```

`vector-add` ejecuta un kernel Vulkan propio y compara 64 sumas con valores fijos. Sin
argumentos busca la RTX 3070; con `--indice N` prueba el dispositivo N de `diagnostico`.
Si hay más de una RTX 3070, `SOLH_IA_GPU` elige cuál usar: por dirección PCI
(`SOLH_IA_GPU=0000:01:00.0`) o por número entre las compatibles (`SOLH_IA_GPU=1`).
`inspeccionar-pesos` valida tipos, dimensiones y offsets leyendo solo el encabezado; con una
carpeta, abre el modelo entero (con mmap) y resume tensores, capas, tamaño y tipos. Las pruebas
con el modelo real necesitan bajarlo antes: ver [docs/modelos.md](docs/modelos.md).

La pantalla de IA LH consulta `GET /api/ia/estado` a través de `solhd`. El botón
«Actualizar diagnóstico» vuelve a leer el bus PCI y enumera los dispositivos Vulkan con su
controlador. La enumeración se ejecuta en un proceso aparte con un plazo de cinco segundos.
En el modo simulado, el servicio informa que el diagnóstico está desactivado.

El servicio lee `~/.config/solh-ia/config.toml`: backend preferido (`automatico`, `nvk` o
`nvidia`), minutos hasta descargar el modelo de memoria, y API local (apagada por defecto en
el puerto 7879). Sin archivo, usa esos valores por omisión. Escribe
`~/.local/state/solh-ia/registro.log` sin prompts ni respuestas, y no se apaga mientras haya
un diagnóstico en curso o la API local encendida.

## Distribución

Desde el directorio superior, `./construir-deb.sh ia` arma el paquete para el repositorio APT
de SOLH. Para que la Tienda ofrezca la instalación, el equipo debe recibir también el catálogo
actualizado de `solh-base` y tener acceso al índice publicado que contiene `solh-ia`.

El paquete funciona solo, sin bajar nada al instalarse. Trae `tokenizers` de Hugging Face
(`/usr/lib/solh-ia/python`) y `solh-ia-referencia-tokenizador`, y depende de `python3-jinja2`.
Antes de armarlo hay que correr `herramientas/preparar-python.sh` (ver [docs/modelos.md](docs/modelos.md)).
No trae ningún modelo: cada uno elige cuál bajar.

Para retomar el trabajo (cómo compilar, probar, convenciones y dónde quedó): [AGENTS.md](AGENTS.md). El orden de desarrollo y los criterios SOLID están en [PLAN-IA.md](../docs/solh-ia/PLAN-IA.md). El estado del
hardware y la decisión del backend están en [docs/hardware.md](docs/hardware.md) y
[docs/adr/0001-backend-gpu.md](docs/adr/0001-backend-gpu.md).
