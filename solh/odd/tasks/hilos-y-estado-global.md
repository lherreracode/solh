Objetivo: dar ciclo de vida a los hilos detached y reducir el estado global mutable de `solhd`. Origen: hallazgo 8 de `../../../docs/solh/AUDITORIA-SOLID.md` (fuera de los puntos 1–4 originales). Rama: por definir al iniciar. Entrega: `ask-on-risk`, commits por unidad. Pruebas: desde `solh/`, `PATH=$HOME/.cargo/bin:$PATH cargo test --release --manifest-path solhd/Cargo.toml` y `cargo clippy --release --all-targets --manifest-path solhd/Cargo.toml -- -D warnings`; prueba de arranque/parada o comprobación manual documentada.

## Specs

- **S1** · Los hilos que hoy se lanzan sin control (`solhd/src/main.rs:377-408`, tope de 64 en `:53-69`; portapapeles `:76-84,161-166`; watcher de Tienda `:412-420`; prearranque de complementos `:345-361`; lector PTY) quedan registrados y se cancelan en el apagado. No quedan hilos huérfanos ni sockets abiertos tras `SIGTERM`.
- **S2** · El estado global mutable (caché de estáticos, terminales, trabajos, portapapeles) se inyecta en `Config`/runtime donde sea posible; los estáticos quedan solo para composición en `main`.
- **S3** · Prueba de arranque y parada que verifique que no quedan hilos ni recursos; si no es viable en unitario, comprobación manual exacta (arrancar, abrir terminal/portapapeles, enviar `SIGTERM`, revisar `/proc/<pid>/task` y sockets) y resultado esperado.
- **S4** · Sin cambio de comportamiento observable en el camino feliz; `cargo clippy -D warnings` y las pruebas de `solhd` pasan.
- **S5** · Documentar el ciclo de vida y los recursos que se cierran.

## Tasks

- **T1** · S1 · en línea · pendiente · — Registrar handles y cancelación en apagado; empezar por conexiones y PTY.
- **T2** · S1 · en línea · pendiente · — Portapapeles, watcher de Tienda y prearranque de complementos.
- **T3** · S2 · en línea · pendiente · — Mover estado global a `Config`/runtime donde sea seguro.
- **T4** · S3-S5 · en línea · pendiente · — Prueba o comprobación manual, evidencia y documentación.

## Log

- **L1** (2026-12-05, pedido textual): «quiero que evalues todo so/solh/ con principios solid y buenas practicas y que me digas que se puede mejorar»
- **L2** (2026-12-05, pedido textual): «si y guarda el doc en docs/»
- **L3** (2026-12-05): tarea creada a pedido («agrega las tareas»). Evidencia: `solhd/src/main.rs:53-69,76-84,161-166,345-361,377-408,412-420`. No se compiló. Espejo en Engram pendiente.
