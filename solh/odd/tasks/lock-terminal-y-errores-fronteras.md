Objetivo: quitar el lock global del registro de terminales durante la creación del PTY y unificar los errores de frontera de `solhd` en `error.rs`. Origen: punto 2 del orden sugerido en `../../../docs/solh/AUDITORIA-SOLID.md`. Rama: por definir al iniciar (hoy `feat/equipos-enlazados` tiene cambios sin commitear; no mezclar). Entrega: `ask-on-risk`, commits por unidad. Pruebas: desde `solh/`, `PATH=$HOME/.cargo/bin:$PATH cargo test --release --manifest-path solhd/Cargo.toml` y `PATH=$HOME/.cargo/bin:$PATH cargo clippy --release --all-targets --manifest-path solhd/Cargo.toml -- -D warnings`.

## Specs

- **S1** · En `solhd/src/terminal.rs`, el lock del registro `SESIONES` no se mantiene durante `openpty` ni `Command::spawn`. Se reserva el slot bajo lock corto (respetando `MAX_SESIONES` y el reciclado de sesiones terminadas) y la creación/registro se hace fuera.
- **S2** · Sin regresión de concurrencia: dos aperturas simultáneas siguen respetando el límite y no se pierde ni se duplica ninguna sesión. Prueba que abra terminales en paralelo y verifique el límite.
- **S3** · Las fronteras que hoy devuelven errores stringly-typed pasan a `crate::error::Error` (o se mapean en el handler conservando código y mensaje): `wifi.rs:12`, `transferencias/mod.rs:25-36`, `captura.rs:11` y el trait `ServidorX` (`servidor_x.rs:24-45`). No se cambian los códigos HTTP ni los mensajes visibles sin autorización.
- **S4** · Pruebas de mapeo de errores para los códigos que ya usan esos módulos (400/401/403/404/409/413/500, y los particulares de cada uno). Cada frontera debe conservar la causa y el texto original.
- **S5** · Sin cambios de API visibles para el shell salvo los que S3 exija; si algún mensaje cambia, se actualiza la documentación y se anota en el Log.

## Tasks

- **T1** · S1-S2 · en línea · pendiente · — Reserva de slot y spawn fuera del lock en `terminal.rs`; prueba de concurrencia. Observar RED antes del arreglo.
- **T2** · S3-S4 · en línea · pendiente · — Unificar `wifi`, `transferencias`, `captura` y `ServidorX`; pruebas de mapeo.
- **T3** · S5 · en línea · pendiente · — Revisar mensajes/documentación y registrar evidencia.

## Log

- **L1** (2026-12-05, pedido textual): «quiero que evalues todo so/solh/ con principios solid y buenas practicas y que me digas que se puede mejorar»
- **L2** (2026-12-05, pedido textual): «si y guarda el doc en docs/»
- **L3** (2026-12-05): tarea creada desde `docs/solh/AUDITORIA-SOLID.md`. No se compiló ni se ejecutaron pruebas. Espejo en Engram pendiente.
