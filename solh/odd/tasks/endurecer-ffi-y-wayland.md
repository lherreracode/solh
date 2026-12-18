Objetivo: que un pánico no cruce una frontera `extern "C"` y que los `expect` de producción de Wayland no tumben la sesión. Origen: hallazgo 9 de `../../../docs/solh/AUDITORIA-SOLID.md` (punto 5 del orden sugerido). Rama: por definir al iniciar. Entrega: `ask-on-risk`, commits por unidad. Pruebas: desde `solh/`, `PATH=$HOME/.cargo/bin:$PATH cargo test --release --manifest-path visor/Cargo.toml` (con el entorno CEF de `AGENTS.md`), `... --manifest-path wayland/Cargo.toml` y `... --manifest-path sesion/Cargo.toml`; `cargo clippy --release --all-targets ... -- -D warnings`.

## Specs

- **S1** · Ningún callback `extern "C"` puede desenrollar. Cubre los manejadores de señales de `visor/src/visor.rs:484,494`, el callback PAM `sesion/src/acceso.rs:52` y los callbacks de CEF que invoquen código Rust. El cuerpo se envuelve en `catch_unwind` (registrando el pánico y devolviendo el código de error seguro) o se demuestra que no puede entrar en pánico; la decisión se documenta.
- **S2** · `libc::signal` se reemplaza por `sigaction` en `visor/src/visor.rs:550-555`, conservando los mismos manejadores y la semántica. Se documentan las banderas (`SA_RESTART` u otras) y por qué.
- **S3** · Los `expect` de producción de Wayland (`wayland/src/capa.rs:183`, `bloqueo.rs:176`, `monitores.rs:87`) pasan a un error recuperable o a un `Option` manejado; el camino feliz no cambia y el fallo deja diagnóstico en vez de abortar.
- **S4** · Comprobación: un chequeo (script o prueba) que falle si vuelve a aparecer `expect(`/`unwrap()` en los archivos FFI de producción; prueba unitaria de la ruta de error donde sea posible. Si el fallo no es inyectable, se documenta la comprobación manual exacta (p. ej. matar el compositor con una capa abierta) y su resultado esperado.
- **S5** · Todo `unsafe` conserva su comentario `SAFETY`; `clippy::undocumented_unsafe_blocks` sigue limpio y `cargo clippy -D warnings` pasa.

## Tasks

- **T1** · S1 · en línea · pendiente · — Envolver o demostrar inocuidad de los callbacks `extern "C"`; registrar el pánico.
- **T2** · S2 · en línea · pendiente · — `signal` → `sigaction` en `visor.rs`; conservar manejadores.
- **T3** · S3 · en línea · pendiente · — Convertir los tres `expect` de Wayland; probar la ruta de error.
- **T4** · S4-S5 · en línea · pendiente · — Chequeo anti-regresión, evidencia y documentación.

## Log

- **L1** (2026-12-05, pedido textual): «quiero que evalues todo so/solh/ con principios solid y buenas practicas y que me digas que se puede mejorar»
- **L2** (2026-12-05, pedido textual): «si y guarda el doc en docs/»
- **L3** (2026-12-05): tarea creada a pedido («agrega las tareas»). Evidencia: `visor/src/visor.rs:484,494,550-555`, `sesion/src/acceso.rs:52`, `wayland/src/capa.rs:183`, `bloqueo.rs:176`, `monitores.rs:87`. No se compiló. Espejo en Engram pendiente.
