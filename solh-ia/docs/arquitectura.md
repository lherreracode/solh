# Arquitectura de IA LH (estado actual)

Este documento describe lo que ya está implementado. El motor de inferencia, la API `/api/ia/*` completa y la interfaz de chat siguen pendientes; el plan vigente está en `../PLAN-IA.md`.

## Piezas del binario `solh-ia`

| Módulo | Responsabilidad |
|---|---|
| `src/main.rs` | Punto de entrada: `servir`, `diagnostico`, `vector-add` e `inspeccionar-pesos`. |
| `src/diagnostico.rs` | Lee el bus PCI y reconoce la RTX 3070 por `vendor:device`. |
| `src/vulkan.rs` | Enumera dispositivos Vulkan con `ash` y describe driver, capacidades y heaps. |
| `src/vector_add.rs` | Prueba de humo de cómputo sobre `ia-vulkan`: sube dos vectores, ejecuta `vector_add` y compara con valores fijos. |
| `crates/ia-comun` | Errores, configuración TOML y registro de IA LH. |
| `crates/safetensors` | Lector Safetensors (M3): valida el encabezado, lee con mmap (`Archivo`) y junta shards con su índice (`Modelo`). |
| `crates/ia-descargas` | Descarga verificada desde Hugging Face (cliente HTTPS propio, reanudación, hashes) y registro de los modelos en disco (I1). |
| `src/motor.rs`, `src/protocolo.rs` | `solh-ia motor`: el proceso que tiene el modelo en la GPU; un JSON por línea por stdin/stdout. |
| `src/api.rs`, `src/trabajos.rs`, `src/proceso_motor.rs`, `src/chats.rs` | El servicio: API `/api/ia/*`, trabajos con sondeo largo, el proceso del motor y los chats guardados. |
| `crates/ia-tokenizador` | Tokenizador BPE byte-level de Qwen2 (M4): pre-tokenizador a mano, BPE, decodificación incremental y plantilla de chat como código. Sin GPU. |
| `crates/ia-modelo` | Modelos: la carga de pesos a la GPU por capa (M3), `config.json` y el transformer Qwen2 (M5), y la KV cache, el muestreo y la generación (M6). |
| `crates/ia-shaders` | Kernels: fuente WGSL en `wgsl/`, SPIR-V commiteado en `spv/` y el generador `generar.rs`. |
| `crates/ia-vulkan` | Base Vulkan del motor (M7): selección de la RTX 3070, allocator, buffers, kernels, lotes y sincronización. |
| `crates/ia-tensor` | Motor tensorial (M2): `Motor`, `Tensor`, vistas y las operaciones del transformer, con su referencia en f64. |
| `ui/` | Pantalla del shell con el diagnóstico PCI y Vulkan. |

## Servicio del complemento

`solh-ia servir` usa `solh-complemento` y atiende `GET /api/ia/estado`. El diagnóstico Vulkan se ejecuta en un proceso hijo con un plazo de cinco segundos: el servicio no carga controladores de GPU en su propio proceso y no bloquea si el cargador se cuelga. En modo simulado no se consulta ni el bus PCI ni Vulkan.

`ia-comun` lee `~/.config/solh-ia/config.toml` con valores por omisión y valida el backend preferido, los minutos sin modelo y el puerto de la API local. El registro va a `~/.local/state/solh-ia/registro.log`; solo se escriben mensajes del servicio, nunca prompts ni respuestas. `ocupado()` cuenta los diagnósticos en curso y respeta la bandera de API local para que el servicio no se apague con trabajo pendiente.

## Base Vulkan: `ia-vulkan`

El motor no usa `ash` directamente: todo pasa por `ia_vulkan::Contexto`.

| Pieza | Qué hace |
|---|---|
| `seleccion.rs` | Elige el dispositivo, con lógica pura que se prueba sin GPU. Solo acepta una RTX 3070 (por ID PCI) con Vulkan ≥ 1.2, cola de cómputo y timeline semaphores. Si hay varias, `SOLH_IA_GPU` elige por dirección PCI o por número entre las compatibles. `Eleccion::Indice` acepta cualquier dispositivo que cumpla los requisitos técnicos (desarrollo y pruebas). |
| `contexto.rs` | Abre el dispositivo. Usa una cola solo de cómputo si existe, así no compite con el escritorio, y activa `timelineSemaphore` y, si están, `shaderFloat16`, `storageBuffer16BitAccess` y `VK_EXT_memory_budget`. Maneja buffers, kernels, lotes, staging y la pérdida del dispositivo. |
| `memoria.rs` | Allocator propio. Reparte bloques de 256 MiB (VRAM) o 64 MiB (host) por tipo de memoria; lo que pasa de medio bloque va en una asignación dedicada, y un bloque vacío se devuelve al controlador. Para la VRAM evita la ventana BAR de 256 MiB y para leer prefiere memoria con caché. Antes de pedir memoria mira un presupuesto por heap: el tamaño, o lo que informa `VK_EXT_memory_budget` (descuenta lo que usan el escritorio y Chromium), menos el margen de VRAM (600 MiB por omisión). |
| `subasignador.rs` | La free-list de cada bloque. Toma el primer hueco que entra con la alineación pedida, fusiona huecos vecinos al liberar y rechaza las liberaciones dobles o inventadas. |
| `error.rs` | `SinMemoria` (el motor puede seguir con algo más chico), `DispositivoPerdido` (fatal: hay que abrir otro contexto), `Tiempo`, `Argumento` y `Vulkan`. |

**Buffers.** Se identifican con un `BufferId` (índice más generación), así un ID ya liberado se rechaza aunque su ranura se reuse. Cada buffer recuerda el último envío que lo usó. Si se libera mientras la GPU lo usa, se destruye recién cuando ese envío termina. `subir` y `bajar` copian directo si el buffer es visible por el host; si no, pasan por staging de 64 MiB, en partes.

**Kernels.** Un `Kernel` declara su SPIR-V, el punto de entrada, la cantidad de storage buffers (`set 0`, bindings `0..n`) y los bytes de push constants. La tubería se crea la primera vez y queda en caché. Antes de grabar se comprueban la cantidad de buffers, el tamaño de las push constants, los límites de workgroups y `maxStorageBufferRange`.

**Lotes.** `ctx.lote()` graba copias y dispatch. Antes de cada operación pone una barrera global de cómputo y transferencia, así cada operación ve lo que escribió la anterior, incluso entre lotes. Al final pone una barrera hacia el host. `enviar` señala el timeline con el número siguiente y devuelve un `Ticket`; `esperar(ticket, plazo)` espera ese valor. Los buffers de comandos y los pools de descriptores se reciclan cuando el timeline pasa su envío. Un lote soltado sin enviar no ejecuta nada. `ctx.diferido()` (M8) da el **lote diferido**: lo grabado se acumula entre llamadas (soltarlo no lo descarta) y sale con `vaciar`, con `enviar` o antes de cualquier otro lote o espera, así el orden en la cola es el de las llamadas. Un buffer que usa queda marcado con el número que va a recibir ese envío, y `liberar` no lo destruye antes. `ctx.perfilar(true)` agrega dos timestamps por dispatch y `tomar_perfil` devuelve cuánto tardó cada kernel.

**Pérdida del dispositivo.** Cualquier `VK_ERROR_DEVICE_LOST` marca el contexto como perdido. Desde ahí, toda operación devuelve `DispositivoPerdido`, salvo `liberar`, y el `Drop` igual libera todo. El motor (I1) suelta el contexto y abre otro. `simular_perdida` existe solo para probar ese camino.

## Motor tensorial: `ia-tensor`

`Motor` es el dueño del `Contexto`. Un `Tensor` es una vista (`Forma`: dimensiones, strides en elementos y offset) sobre un almacenamiento compartido en la GPU. Clonarlo es barato. Cuando se suelta la última vista, su buffer vuelve al motor, que lo libera en la operación siguiente. Las vistas (`redimensionar`, `transponer`, `recortar`, `expandir`) no copian. El broadcast es explícito: `expandir` repite una dimensión de tamaño 1 con stride 0.

Cada operación se graba en el lote diferido, que sale cada 32 operaciones (sin esperar) o cuando hay que leer. Las barreras de `ia-vulkan` ordenan las siguientes, y solo `a_f32`, `a_u32` y `a_bytes` esperan. Antes (M2–M6) cada operación era un envío, y por token eso costaba más que los kernels.

| Tipo | Para qué |
|---|---|
| `F32` | Todo el cálculo y las activaciones. |
| `F16`, `BF16` | Pesos: matmul (B), RMSNorm (w) y embedding (tabla) los decodifican al leer y acumulan en f32. Dos elementos por palabra. |
| `U32` | Ids de token y posiciones. |

| Operación | Kernel | Entradas |
|---|---|---|
| `sumar`, `multiplicar`, `silu`, `swiglu`, `contiguo` | `elemental` | f32, cualquier vista de rango ≤ 4 |
| `matmul` (con lotes = bmm) | `matmul` (tiles de 64×64, 4×4 por hilo); con una fila y B transpuesta, `gemv` (32 hilos por fila de B, lecturas de 16 bytes, bias opcional: `Motor::lineal`) | A f32 con filas contiguas; B `[k, n]` o la transpuesta de un `[n, k]` contiguo; `x · Wᵀ` es `matmul(x, w.transponer(0, 1))` |
| `rmsnorm`, `softmax`, `suma`, `maximo`, `argmax` | `filas` (un workgroup por fila) | f32 sobre la última dimensión |
| `embedding`, `embedding_ids` | `embedding` | tabla `[vocab, d]`, ids U32 |
| `rope`, `tablas_rope` | `rope` | x `[tokens, cabezas, d]`, tablas `[max_pos, d/2]`, posiciones U32 |
| `atencion` | `atencion` (bloques de 128 claves, softmax en línea); con pocas filas, split-K en z y `atencion_juntar` | q `[tq, hq, d]`, k y v `[tk, hkv, d]`, GQA, causal desde `pos0`, d ≤ 256 |
| `convertir` | `convertir` | f32 ↔ f16 ↔ bf16 |

Las operaciones que necesitan datos contiguos llaman a `contiguo` solas con entradas f32. Los pesos f16/bf16 tienen que venir contiguos, y así vienen de un safetensors.

Los kernels comparten un **preludio** (`crates/ia-shaders/wgsl/comun/preludio.wgsl`) con los códigos de tipo y las conversiones. Todos los buffers se enlazan como `array<u32>`. Las conversiones a f16 y bf16 redondean al par más cercano con operaciones enteras, igual que `ia-tensor/src/dtype.rs`, así el host y la GPU dan los mismos bits en cualquier controlador. Un id de embedding o una posición de RoPE fuera de rango da NaN en vez de leer fuera del buffer. Las grillas de más de 65535 workgroups se reparten en `y`.

Cómo se prueba y con qué tolerancias: [tolerancias.md](tolerancias.md).

## Pesos: `ia-safetensors` e `ia-modelo`

El encabezado se valida entero antes de exponer un byte de pesos: largo (de 1 byte a 100 MB), JSON objeto sin campos desconocidos, `__metadata__` una sola vez y solo con textos, nombres ASCII visibles y sin repetir, `prod(shape) × tamaño(dtype) == fin − inicio` sin overflow, y rangos que cubren los datos de punta a punta, sin pisarse ni dejar huecos.

`Archivo` mapea el `.safetensors` en solo lectura: los pesos no se copian a RAM y el page cache trae lo que se usa. No sigue enlaces simbólicos. `Modelo` abre `model.safetensors` o, si existe, `model.safetensors.index.json`. En ese caso cada tensor del índice tiene que estar en su shard y cada tensor de los shards tiene que figurar en el índice en ese shard, y los nombres de shard son archivos de la misma carpeta (sin `/`, `..` ni punto inicial). `con_prefijo` y `capas` permiten recorrer el modelo capa por capa.

`ia_modelo::cargar_prefijo` sube a la GPU los tensores de un prefijo (`model.layers.N.`) con su tipo de origen (F32, F16 o BF16). I8 y U8 devuelven un error claro hasta M9. El modelo de desarrollo y sus resultados están en [modelos.md](modelos.md).

## Prueba de cómputo `vector-add`

`solh-ia vector-add` abre un `Contexto` (la RTX 3070, o la que diga `SOLH_IA_GPU`; con `--indice N`, el dispositivo N). Sube `a[i] = i` y `b[i] = 2i` (64 `f32`), ejecuta `vector_add` y compara la salida con `3i` con `rtol=1e-5` y `atol=1e-6`. Informa los tiempos de subida, cómputo y lectura. La subida y la lectura incluyen crear los staging de 64 MiB, así que no se comparan con los tiempos de M0 en `hardware.md`.

## Lo que todavía no existe

- `solh-ia motor` y el protocolo por pipe con el servicio.
- Tokenizador (M4), arquitectura Qwen2 (M5), KV cache y generación (M6), y la versión optimizada de los kernels (M8).
- Registro y descarga de modelos, trabajos con sondeo largo y API local `/v1`.
- Pestañas de chat, modelos, agente y rendimiento en la interfaz.

La separación entre diagnóstico, enumeración y cómputo se mantiene para que esas futuras piezas no dependan de los detalles de `ash`.
