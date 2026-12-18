Objetivo: reducir los dos módulos-dios de mayor riesgo sin cambiar comportamiento: `visor/src/vistas.rs` (1 175 líneas) y `solhd/src/main.rs` (~54 KB). Origen: punto 4 del orden sugerido en `../../../docs/solh/AUDITORIA-SOLID.md`. Rama: por definir al iniciar (hoy `feat/equipos-enlazados` tiene cambios sin commitear; no mezclar). Entrega: `ask-on-risk`, commits pequeños por unidad. Pruebas: desde `solh/`, `PATH=$HOME/.cargo/bin:$PATH cargo test --release --manifest-path solhd/Cargo.toml` y lo mismo con `visor/Cargo.toml`, que además necesita el entorno CEF documentado en `AGENTS.md` (`CEF_PATH` y `LD_LIBRARY_PATH`); `cargo clippy --release --all-targets -- -D warnings` con el mismo `PATH`. Es un refactor: no aplica RED de comportamiento nuevo; antes y después deben pasar las mismas pruebas, y se añaden pruebas de caracterización donde hoy no haya cobertura.

## Specs

- **S1** · `visor/src/vistas.rs` se divide por responsabilidad: estado de UI y tareas en el hilo de CEF, eventos hacia el shell, superposiciones/ventanas, descargas, handlers CEF y utilidades de JS (esquinas/devtools). La API pública que usan `visor`, `navegador` y `webapps` se conserva o se reexporta; ningún llamador cambia de comportamiento.
- **S2** · `solhd/src/main.rs` se divide en composición + CLI, `config` (`Config`, `real`, `simulada`), autenticación (`autorizar`, `autorizar_cuerpo`), estáticos (`entrada_estatica`, `estatico`, caché) y servidor (aceptación de conexiones, límite, `responder_sin_caer`). `main.rs` queda como punto de entrada y cableado.
- **S3** · Sin cambios funcionales: mismos códigos HTTP, mensajes, cabeceras y política de navegación. Las pruebas existentes pasan; donde no haya cobertura directa de lo extraído, se añade una prueba de caracterización antes de mover.
- **S4** · Commits separados por concern, en el orden que menos riesgo genere. No se mezcla este refactor con arreglos de comportamiento (S1-S3 de las otras tareas).
- **S5** · `verificar.sh` de la suite termina correctamente para `visor` y `solhd`, o se reporta exactamente qué no se pudo correr. Se actualizan rutas de documentación si algún `mod` cambia de nombre.

## Tasks

- **T1** · S1, S3 · en línea · pendiente · — Extraer descargas de `vistas.rs` a su módulo, con pruebas de caracterización de nombres/rutas/límites.
- **T2** · S1, S3 · en línea · pendiente · — Extraer estado/tareas de UI y eventos al shell; luego superposiciones y handlers CEF. Un concern por commit.
- **T3** · S2, S3 · en línea · pendiente · — Extraer `config`, auth, estáticos y servidor de `main.rs`; `main.rs` solo compone.
- **T4** · S5 · en línea · pendiente · — Verificación real y registro de evidencia.

## Log

- **L1** (2026-12-05, pedido textual): «quiero que evalues todo so/solh/ con principios solid y buenas practicas y que me digas que se puede mejorar»
- **L2** (2026-12-05, pedido textual): «si y guarda el doc en docs/»
- **L3** (2026-12-05): tarea creada desde `docs/solh/AUDITORIA-SOLID.md`. Coincide con C6 de `PLAN-MEJORAS.md`; esta tarea acota el alcance a `vistas.rs` y `main.rs` y exige refactor sin cambio de comportamiento. No se compiló. Espejo en Engram pendiente.
