# Tolerancias del motor

Cómo se decide que un kernel da bien. Las pruebas están en `crates/ia-tensor/src/pruebas_gpu.rs` y se corren en el equipo con la RTX 3070:

```sh
cargo test --locked -p ia-tensor -- --ignored --test-threads=1 --nocapture
SOLH_IA_PRUEBA_INDICE=2 cargo test --locked -p ia-tensor -- --ignored --test-threads=1   # otro dispositivo (RADV, llvmpipe)
```

## Referencia

Cada operación tiene una implementación en el host en **f64** (`crates/ia-tensor/src/referencia.rs`), sobre los mismos datos de
entrada. Los datos salen de un PRNG propio (xorshift64*, `prng.rs`) con semilla fija por prueba: las pruebas son reproducibles y no
dependen de `rand`.

## Criterio

Un valor obtenido `o` frente al esperado `e` pasa si

```
|o − e| ≤ atol + rtol · escala
```

| Caso | rtol | atol |
|---|---:|---:|
| f32 (cálculo y datos en f32) | 1e-5 | 1e-6 |
| Pesos f16/bf16 frente a los pesos originales en f32 | 1e-2 | 1e-6 |
| Conversiones de tipo, embedding, máximo y argmax | exacto | exacto |

La **escala** es `|e|` en las operaciones elemento a elemento, RMSNorm y softmax. En las que **acumulan**, la escala es la suma de los
valores absolutos de los términos, porque el error de redondeo de una suma en f32 es proporcional a esa magnitud y no al resultado,
que por cancelación puede ser casi 0:

| Operación | Escala |
|---|---|
| matmul | Σₜ \|aᵢₜ · bₜⱼ\| |
| suma por filas | Σ \|xⱼ\| |
| atención | Σⱼ pⱼ · \|vⱼ\| (pⱼ: pesos del softmax) |
| RoPE | \|x₁ · cos\| + \|x₂ · sen\| |

Con pesos f16 o bf16 se compara dos veces. Primero contra los pesos ya redondeados al tipo (en el host, con la misma conversión),
con la tolerancia de f32: así se mide solo el error de la acumulación. Después contra los pesos originales en f32, con `rtol = 1e-2`:
eso mide el redondeo del tipo.

NaN e infinitos tienen que coincidir: donde la referencia da NaN, el kernel también, y un infinito tiene que ser el mismo.

## Casos límite que se prueban

- Tamaños que no son múltiplos del tile (37×53×29), K grande (1024 y 1536), lotes, B transpuesta y B compartida entre lotes.
- Vistas: transpuestas, recortes y broadcast con stride 0; `contiguo` de una vista es una copia exacta.
- Softmax con valores de ±1000 (sin restar el máximo daría infinito), con entradas en −∞, con una fila entera en −∞ (da NaN, como
  PyTorch) y con NaN.
- Empates en máximo y argmax (gana el primero) y NaN (gana el primer NaN, como PyTorch).
- Conversiones f32 → f16/bf16 de 2²⁰ patrones de bits al azar (normales, subnormales, infinitos, NaN) idénticas al host bit a bit,
  y los 65536 valores de 16 bits de vuelta a f32. En el host, las mismas conversiones coinciden con el crate `half` en 2 millones de
  valores.
- Ids de embedding y posiciones de RoPE fuera de rango: el host los rechaza antes de subirlos y el kernel da NaN en vez de leer fuera
  del buffer.
- Tensores vacíos, formas cuyo tamaño desborda `usize`, tipos equivocados, tensores de otro motor y falta de VRAM.
- La misma semilla da los mismos bits en dos ejecuciones (matmul bf16, atención y RMSNorm encadenados).

## Resultados (2026-11-30)

RTX 3070, controlador propietario 550.163.01. El peor error de cada operación, como fracción de su tolerancia:

| Operación | Peor error |
|---|---:|
| suma, producto, vistas, broadcast | 0,006 |
| SiLU, SwiGLU | 0,015 – 0,020 |
| matmul f32 (todas las formas) | ≤ 0,019 |
| matmul con pesos f16 / bf16 (acumulación) | 0,015 / 0,025 |
| matmul con pesos f16 / bf16 frente a f32 (con rtol 1e-2) | 0,003 / 0,025 |
| RMSNorm (pesos f32, f16, bf16) | ≤ 0,019 |
| softmax | 0,004 |
| RoPE | 0,006 |
| atención (cinco configuraciones) | ≤ 0,019 |
| embedding, máximo, argmax, conversiones | exacto |

Las mismas pruebas pasan en RADV (Radeon Vega 3) y en llvmpipe. Con la capa de validación de Khronos, incluida la de sincronización,
no hubo errores ni advertencias.

## Para M5

Los logits de referencia de Qwen2 se generan con `transformers` fuera del proyecto (PLAN-IA §14.2). Las tablas de RoPE ya se calculan
como en `transformers` (`inv_freq` y el ángulo en f32), así la comparación de M5 no arrastra una diferencia de método.
