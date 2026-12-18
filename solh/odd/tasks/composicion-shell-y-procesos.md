Objetivo: reducir la composición de shell a los casos inevitables y centralizar plantillas y validación en `solhd`. Origen: hallazgo 7 de `../../../docs/solh/AUDITORIA-SOLID.md` (fuera de los puntos 1–4 originales). Rama: por definir al iniciar. Entrega: `ask-on-risk`, commits por unidad. Pruebas: desde `solh/`, `PATH=$HOME/.cargo/bin:$PATH cargo test --release --manifest-path solhd/Cargo.toml` y `cargo clippy --release --all-targets --manifest-path solhd/Cargo.toml -- -D warnings`.

## Specs

- **S1** · Inventariar los `sh -c` de `solhd/src/agentes.rs:79-93` y `solhd/src/terminal.rs:85-102`. Pasar a argv/`Command` cuando la línea no necesite shell; donde siga haciendo falta, usar una plantilla fija con los datos por argumento o una allowlist explícita.
- **S2** · Sin cambio de interfaz visible (comandos, mensajes, comportamiento) salvo que se autorice. Si un mensaje cambia, se documenta.
- **S3** · Pruebas de inyección: valores con `;`, `$(...)`, backticks, saltos de línea, comillas simples/dobles y `|` no deben ejecutar nada extra. Cada caso prueba el resultado observable (salida, archivo creado, código de salida).
- **S4** · Documentar los casos que deben seguir usando shell y por qué; dejar el resto con argv.
- **S5** · `cargo clippy -D warnings` verde y las pruebas de `solhd` pasan.

## Tasks

- **T1** · S1, S4 · en línea · pendiente · — Inventario y decisión por caso: argv vs. plantilla fija.
- **T2** · S1, S2 · en línea · pendiente · — Cambiar los casos seguros a argv; centralizar las plantillas restantes.
- **T3** · S3 · en línea · pendiente · — Pruebas de inyección y de no regresión.
- **T4** · S5 · en línea · pendiente · — Evidencia y documentación.

## Log

- **L1** (2026-12-05, pedido textual): «quiero que evalues todo so/solh/ con principios solid y buenas practicas y que me digas que se puede mejorar»
- **L2** (2026-12-05, pedido textual): «si y guarda el doc en docs/»
- **L3** (2026-12-05): tarea creada a pedido («agrega las tareas»). Evidencia: `solhd/src/agentes.rs:79-93`, `solhd/src/terminal.rs:85-102`. No se compiló. Espejo en Engram pendiente.
