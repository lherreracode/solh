# Herramientas de compilación

Versiones usadas en la sesión de desarrollo del 2026-11-30:

| Herramienta | Versión |
|---|---|
| rustc | 1.100.1 (2026-11-25) |
| cargo | 1.100.1 (2026-11-05) |
| ash | 0.38.0+1.3.281 |
| serde_json | 1.0.154 |
| naga (solo para generar SPIR-V) | 30.0.2 |
| SPIR-V generado | 1.0 |

Hay que usar el cargo de rustup (`PATH=$HOME/.cargo/bin:$PATH`). El de `/usr/bin` es 1.85.1 y no es el que se usó para validar este módulo.

## Shaders

Los kernels siguen la **opción B** del ADR 0001: se escriben en WGSL y se compilan a SPIR-V con `naga`, que es Rust. Viven en `crates/ia-shaders/`:

- `wgsl/*.wgsl`: la fuente.
- `spv/*.spv`: el SPIR-V generado, commiteado. El crate lo incluye con `include_bytes!`, así el complemento compila con Rust estable sin herramientas externas.
- `generar.rs`: compila cada `wgsl/*.wgsl` a `spv/*.spv`.

Las push constants se declaran con `var<immediate>`: naga 30 ya no acepta `var<push_constant>`.

Para regenerar los `.spv`, desde el directorio `solh-ia/`:

```sh
mkdir -p /tmp/ia-shader && cd /tmp/ia-shader
cargo init --bin
cargo add naga@=30.0.2 --features wgsl-in,spv-out
cp /ruta/a/solh-ia/crates/ia-shaders/generar.rs src/main.rs
cd /ruta/a/solh-ia
cargo run --quiet --manifest-path /tmp/ia-shader/Cargo.toml
```

La prueba `ia-shaders::pruebas::el_spirv_coincide_con_el_wgsl` recompila cada fuente con naga (dependencia solo de pruebas) y falla si algún `.spv` quedó viejo. Así no hace falta anotar hashes a mano. Esa prueba se corre sin `--release`: con naga compilado en release el SPIR-V sale distinto y la prueba falla aunque los `.spv` estén al día. Otra prueba exige que cada `.wgsl` tenga su entrada en `TODOS`.

Un kernel con la línea `//! usa: preludio` se compila con `wgsl/comun/preludio.wgsl` antepuesto (tipos de dato y conversiones compartidas). La prueba hace lo mismo.

Generado con naga 30.0.2 (2026-11-30): `vector_add` (260 palabras, SHA-256 `558adb14…49af69`, idéntico al de M0), `escalar`, `elemental`, `filas`, `matmul`, `rope`, `embedding`, `convertir` y `atencion`. No se anotan los hashes de todos: la prueba de arriba es la que detecta un `.spv` viejo.

## Capa de validación

Para revisar el uso de Vulkan sin instalar nada: `apt-get download vulkan-validationlayers`, `dpkg-deb -x` en una carpeta y luego

```sh
VK_LAYER_PATH=<carpeta>/usr/share/vulkan/explicit_layer.d \
LD_LIBRARY_PATH=<carpeta>/usr/lib/x86_64-linux-gnu \
VK_INSTANCE_LAYERS=VK_LAYER_KHRONOS_validation VK_KHRONOS_VALIDATION_VALIDATE_SYNC=true \
cargo test -p ia-vulkan -- --ignored --test-threads=1 --nocapture
```

Con `VK_LOADER_DEBUG=layer` se confirma que la capa se cargó. Con la capa 1.4.309 de Debian 13 no hubo mensajes.
