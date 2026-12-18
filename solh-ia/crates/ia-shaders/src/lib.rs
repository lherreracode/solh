//! Kernels de cómputo de IA LH. La fuente está en `wgsl/`; el SPIR-V de `spv/` lo genera `generar.rs` con naga y se commitea, así el
//! complemento compila con Rust estable sin herramientas externas (ADR 0001, opción B). La prueba `el_spirv_coincide_con_el_wgsl`
//! recompila cada fuente y falla si un `.spv` quedó viejo.
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

/// Un kernel compilado: SPIR-V, punto de entrada y cómo se enlaza.
#[derive(Debug, Clone, Copy)]
pub struct Shader {
    pub nombre: &'static str,
    pub spirv: &'static [u8],
    pub entrada: &'static std::ffi::CStr,
    /// Cantidad de storage buffers, enlazados en `@group(0) @binding(0..n)`.
    pub buffers: u32,
    /// Bytes de push constants (`var<immediate>`), 0 si no usa.
    pub push_constants: u32,
    /// Hilos por grupo en X (`@workgroup_size`).
    pub grupo_x: u32,
}

/// `salida[i] = a[i] + b[i]`. Sin comprobación de límites: la cantidad de elementos debe ser múltiplo de 64.
pub const VECTOR_ADD: Shader = Shader {
    nombre: "vector_add",
    spirv: include_bytes!("../spv/vector_add.spv"),
    entrada: c"principal",
    buffers: 3,
    push_constants: 0,
    grupo_x: 64,
};

/// `x[i] = x[i] * k + c` para `i < n`, con `{ n: u32, k: f32, c: f32 }` en push constants. Es la prueba de push constants y de grupos incompletos.
pub const ESCALAR: Shader = Shader {
    nombre: "escalar",
    spirv: include_bytes!("../spv/escalar.spv"),
    entrada: c"principal",
    buffers: 1,
    push_constants: 12,
    grupo_x: 64,
};

const fn motor(
    nombre: &'static str,
    spirv: &'static [u8],
    buffers: u32,
    push_constants: u32,
    grupo_x: u32,
) -> Shader {
    Shader {
        nombre,
        spirv,
        entrada: c"principal",
        buffers,
        push_constants,
        grupo_x,
    }
}

/// Elemento a elemento sobre vistas con strides (suma, producto, copia, SiLU, SwiGLU). Ver `wgsl/elemental.wgsl`.
pub const ELEMENTAL: Shader = motor(
    "elemental",
    include_bytes!("../spv/elemental.spv"),
    3,
    80,
    64,
);
/// Un workgroup por fila: RMSNorm, softmax, suma, máximo y argmax.
pub const FILAS: Shader = motor("filas", include_bytes!("../spv/filas.spv"), 3, 32, 256);
/// Producto de matrices por lotes con tiles de 64×64 (4×4 por hilo); B en f32, f16 o bf16, normal o transpuesta.
pub const MATMUL: Shader = motor("matmul", include_bytes!("../spv/matmul.spv"), 3, 48, 16);
/// GEMV para el decode: una fila de A por pesos [N, K] (transpuestos), 32 hilos por fila de B y 8 filas por workgroup; bias opcional.
pub const GEMV: Shader = motor("gemv", include_bytes!("../spv/gemv.spv"), 6, 40, 32);
/// RoPE de mitades rotadas con tablas de coseno y seno.
pub const ROPE: Shader = motor("rope", include_bytes!("../spv/rope.spv"), 5, 16, 64);
/// Embedding: filas de una tabla f32/f16/bf16 por id.
pub const EMBEDDING: Shader = motor(
    "embedding",
    include_bytes!("../spv/embedding.spv"),
    3,
    32,
    64,
);
/// Conversión entre f32, f16 y bf16 con redondeo al par más cercano.
pub const CONVERTIR: Shader = motor(
    "convertir",
    include_bytes!("../spv/convertir.spv"),
    2,
    16,
    64,
);
/// GEMV con pesos de 4 bits (M9): escala · Σ x·q + mínimo · Σ x por grupo; bias opcional.
pub const GEMV_Q4: Shader = motor("gemv_q4", include_bytes!("../spv/gemv_q4.spv"), 7, 20, 64);
/// Producto con pesos de 4 bits para el prefill (M9): tiles de 64×64 que desempaquetan W al cargarlo.
pub const MATMUL_Q4: Shader = motor(
    "matmul_q4",
    include_bytes!("../spv/matmul_q4.spv"),
    5,
    16,
    16,
);
/// Atención con softmax en línea, GQA, máscara causal y ventana deslizante opcional.
pub const ATENCION: Shader = motor(
    "atencion",
    include_bytes!("../spv/atencion.spv"),
    5,
    48,
    128,
);
/// Atención del prefill por tiles de 32 tokens × 32 claves (d múltiplo de 16, d ≤ 128).
pub const ATENCION_TILES: Shader = motor(
    "atencion_tiles",
    include_bytes!("../spv/atencion_tiles.spv"),
    4,
    36,
    128,
);
/// Junta las partes de la atención repartida en z (split-K del decode).
pub const ATENCION_JUNTAR: Shader = motor(
    "atencion_juntar",
    include_bytes!("../spv/atencion_juntar.spv"),
    2,
    12,
    128,
);

pub const TODOS: &[Shader] = &[
    VECTOR_ADD,
    ESCALAR,
    ELEMENTAL,
    FILAS,
    MATMUL,
    GEMV,
    ROPE,
    EMBEDDING,
    CONVERTIR,
    ATENCION,
    GEMV_Q4,
    MATMUL_Q4,
    ATENCION_TILES,
    ATENCION_JUNTAR,
];

