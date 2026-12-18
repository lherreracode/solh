# Validación de hardware de IA LH

## Sesión de desarrollo, 2026-11-29

El binario local de `solh-ia` detectó por PCI la RTX 3070 en `0000:01:00.0`
(`10de:2484`). El informe Vulkan enumeró únicamente `llvmpipe`, de tipo CPU,
con Mesa `25.0.7-2+deb13u1` y Vulkan `1.4.305`. En esa sesión faltaban
`/dev/dri` y los dispositivos `/dev/nvidia*`. M0 sigue pendiente de ejecución
en la GPU.

## Diagnóstico de SOLH con IA LH 0.0.3

El informe facilitado desde el equipo detectó la RTX 3070 en `0000:01:00.0` por
PCI. Vulkan enumeró la AMD Radeon Vega 3 con RADV y `llvmpipe` en CPU. El informe
de esa versión no incluía el controlador del kernel asociado a la RTX 3070,
así que no permite determinar por qué faltaba el dispositivo Vulkan de NVIDIA.

## Sesión de desarrollo, 2026-11-30

`solh-ia diagnostico` volvió a encontrar la RTX 3070 en `0000:01:00.0`
(`10de:2484`) con el controlador del kernel `nvidia`. Vulkan enumeró solo
`AMD Radeon Vega 3 Graphics (RADV RAVEN)` (`1002:15dd`, integrada) y
`llvmpipe`; en ambos casos `shader_float16: true` y
`cooperative_matrix: false`. La RTX 3070 sigue sin aparecer para el cargador
Vulkan de esta sesión.

La prueba de humo `vector-add` ya está implementada. Se ejecutó con los dos
dispositivos disponibles y en los dos el resultado fue correcto:

| Dispositivo | Copia de entrada | Cómputo y copia de salida | Lectura |
|---|---:|---:|---:|
| RADV RAVEN | 1,55 ms | 0,10 ms | 0,03 ms |
| llvmpipe | 0,07 ms | 56,03 ms | 0,01 ms |

Son tiempos medidos por el host en una ejecución de 64 elementos, no
benchmarks del motor. El SHA-256 del shader embebido es
`558adb1482dd405c3e579bd82dc3d68b80c32a891f1d3f63dc484f730f49af69`.

## RTX 3070 con el controlador propietario, 2026-11-30

**M0 aceptada con el controlador propietario.** El equipo tenía `nvidia-driver`
550.163.01 (módulo cargado), pero no `nvidia-vulkan-icd`: Ajustes → Drivers de
SOLH lo instalaba con `--no-install-recommends` y el ICD de Vulkan es solo
«Recommends». Por eso Vulkan no enumeraba la placa en las sesiones anteriores.
Se corrigió en `solh/` (`comun/src/drivers.rs` y `sesion/src/drivers.rs`): el
driver NVIDIA ahora incluye `nvidia-vulkan-icd`, y un equipo que no lo tenga
vuelve a ver «Instalar» en Ajustes → Drivers.

Para validar sin instalar nada en el sistema se bajaron `nvidia-vulkan-icd`,
`nvidia-vulkan-common` y `libnvidia-rtcore` con `apt-get download`, se
extrajeron con `dpkg-deb -x` y se usaron con `VK_ADD_DRIVER_FILES` (el
`nvidia_icd.json` extraído) y `LD_LIBRARY_PATH`.

El informe completo está en [diagnostico-nvidia.json](diagnostico-nvidia.json):

| Campo | RTX 3070 (NVIDIA 550.163.01) |
|---|---|
| IDs PCI | `10de:2484`, igual que el bus PCI (`0000:01:00.0`) |
| API Vulkan | 1.3.277 |
| `shader_float16` | sí |
| `cooperative_matrix` | **sí** (`VK_KHR_cooperative_matrix`: Tensor Cores accesibles desde Vulkan) |
| Memoria compartida máxima | 48 KiB (RADV: 64 KiB) |
| Subgrupo | 32 |
| Heaps | 8 GiB local (VRAM), 11,6 GiB del host, 246 MiB local visible para el host (BAR) |

`solh-ia vector-add` dio el resultado esperado, y la prueba ignorada
`vector_add::pruebas::la_prueba_de_humo_pasa_en_la_rtx_3070` pasó con
`cargo test --release -- --ignored`. Tiempos de cuatro ejecuciones de
64 elementos, medidos por el host (no son benchmarks):

| Ejecución | Copia de entrada | Cómputo y copia de salida | Lectura |
|---|---:|---:|---:|
| 1 (primera, en frío) | 1,13 ms | 0,17 ms | 0,004 ms |
| 2 | 0,11 ms | 0,04 ms | 0,003 ms |
| 3 | 0,19 ms | 0,10 ms | 0,004 ms |
| 4 | 0,11 ms | 0,05 ms | 0,004 ms |

Más tarde, el mismo día, se instaló `nvidia-vulkan-icd` en el sistema con
`apt` (sin variables de entorno). Vulkan enumeró la RTX 3070 directamente,
`solh-ia vector-add` dio el resultado esperado y la prueba ignorada volvió a
pasar.

## Pruebas pendientes en SOLH

- **NVK:** arrancar el equipo con NVK (sin el controlador propietario), guardar
  `solh-ia diagnostico` en `diagnostico-nvk.json`, ejecutar
  `solh-ia vector-add` y registrar si NVK expone `cooperative_matrix` en Ampere.
  M0 ya no depende de este paso: es para comparar.
- **Instalación desde la Tienda:** comprobar que instalar IA LH en un equipo
  con `nvidia-driver` agrega `nvidia-vulkan-icd` (`"con_nvidia"` del catálogo),
  una vez publicado el `solh-base` con ese cambio.
