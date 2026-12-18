# ADR 0001 — Backend GPU para el motor de IA

- Estado: aceptado el 2026-11-30 para la Fase M0.
- Contexto: el motor debe ejecutar todo el cómputo en una GeForce RTX 3070 de 8 GB. El plan original proponía rust-gpu, con WGSL/GLSL a SPIR-V mediante `naga` como plan B.

## Decisión

Se usa Vulkan con `ash` y shaders SPIR-V propios. Para la primera prueba de humo se adopta el plan B: la fuente del kernel se escribe en WGSL, se compila a SPIR-V con `naga` 30.0.2 y el resultado se versiona (desde M7, en `crates/ia-shaders/`: `wgsl/` y `spv/`; ver `docs/toolchain.md`). El complemento compila con Rust estable y no necesita nightly ni un compilador externo instalado.

El dispositivo se elige por fabricante `0x10de` e IDs de RTX 3070; `--indice N` permite probar otros dispositivos durante el desarrollo. El kernel usa `f32`, memoria local al dispositivo para los buffers y memoria visible por el host para transferencias. El resultado se compara con valores fijos antes de dar la prueba por buena.

## Consecuencias

- Lo que ejecuta la GPU es código propio, sin frameworks de inferencia.
- El `.spv` puede quedar desactualizado respecto del WGSL; la prueba del hash lo detecta.
- Tensor Cores: `VK_KHR_cooperative_matrix` **está** en la RTX 3070 con el controlador propietario 550.163.01 (`docs/hardware.md`, 2026-11-30). Los kernels de M2 se escriben primero sin él (y tienen que funcionar sin él, porque NVK puede no exponerlo); en M8 se agrega la variante con matrices cooperativas, elegida en tiempo de ejecución según el informe del dispositivo.
- El rendimiento de esta prueba no es un benchmark del motor: solo comprueba que el pipeline de cómputo funciona.

## Verificación

La prueba pasó en RADV, en llvmpipe y, el 2026-11-30, en la RTX 3070 con el controlador propietario 550.163.01: M0 quedó aceptada (ver `docs/hardware.md`). NVK queda pendiente, solo para comparar. Desde M7, `vector_add` corre sobre `ia-vulkan` y las pruebas de GPU del crate lo ejecutan con un millón de elementos.
