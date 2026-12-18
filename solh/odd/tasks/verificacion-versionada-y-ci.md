Objetivo: que la verificación que ya existe (`so/verificar.sh`) esté versionada, incluya formato y se ejecute de forma automática; hoy `so/` no es un repositorio git y `solh` no tiene remoto. Origen: punto 3 del orden sugerido en `../../../docs/solh/AUDITORIA-SOLID.md`. Rama: por definir al iniciar (hoy `feat/equipos-enlazados` tiene cambios sin commitear; no mezclar). Entrega: `ask-on-risk`, commits por unidad. Pruebas: `PATH=$HOME/.cargo/bin:$PATH ./verificar.sh` desde `so/` con cargo real; si no hay toolchain, informarlo y no fingir el resultado.

## Specs

- **S1** · `verificar.sh`, `publicar.sh` (y `subir.sh`/`construir-deb.sh` si comparten destino) quedan bajo control de versiones. `verificar.sh` calcula `RAIZ` en `so/` y referencia repos hermanos, así que moverlo a `solh/scripts/` rompe las rutas: elegir y registrar (a) un repo mínimo en `so/` con `.gitignore` para `imagenes/`, `cache/`, `dist/`, `configuraciones/`, `publicar.conf` y `solh-repo/gnupg/`, o (b) un repo hermano `so-herramientas`. No se duplican copias divergentes.
- **S2** · La verificación incluye `cargo fmt --check` para los crates de `solh/` que se publican, además de `test`, `clippy -D warnings` y `cargo audit` cuando esté disponible. Un fallo de formato detiene la verificación, igual que un fallo de prueba. La matriz `base` incluye `launcher` y `wayland` (hoy `verificar.sh:51` los omite).
- **S3** · La verificación corre automáticamente antes de publicar y, si hay remoto, en CI al hacer push; si no hay remoto, al menos un hook pre-push versionado. Sin secretos ni credenciales en el hook ni en CI.
- **S4** · La documentación (`README`, `AGENTS.md` o `docs/`) explica cómo se verifica, qué cubre y qué hacer si falta una herramienta (cargo, clippy, rustfmt, cargo-audit). Nada de "verificación correcta" sin evidencia.
- **S5** · `./verificar.sh` termina correctamente con cargo real, o se reporta exactamente qué no se pudo correr y por qué. No se inventa un resultado.
- **S6** · `verificar.sh` falla con un mensaje claro si el `cargo` del `PATH` es el de `/usr/bin` (viejo) o no es rustup; documenta el prefijo `PATH=$HOME/.cargo/bin:$PATH`. No verifica de menos en silencio.

## Tasks

- **T1** · S1 · en línea · pendiente · — Decidir la ubicación y mover/versionar los scripts sin romper invocaciones.
- **T2** · S2 · en línea · pendiente · — Añadir `cargo fmt --check` y `launcher`/`wayland` a `verificar.sh`; corregir el formato si hace falta en un commit separado.
- **T3** · S3 · en línea · pendiente · — CI o hook pre-push; probarlo con un cambio inocuo.
- **T4** · S4-S6 · en línea · pendiente · — Documentar la herramienta y el `PATH`; ejecutar la verificación real y registrar la evidencia.

## Log

- **L1** (2026-12-05, pedido textual): «quiero que evalues todo so/solh/ con principios solid y buenas practicas y que me digas que se puede mejorar»
- **L2** (2026-12-05, pedido textual): «si y guarda el doc en docs/»
- **L3** (2026-12-05): tarea creada desde `docs/solh/AUDITORIA-SOLID.md`. Hechos verificados: `so/` no es repo git; `git remote -v` de `solh` está vacío; no hay `.github` ni hooks; `verificar.sh` no corre `fmt`. No se compiló. Espejo en Engram pendiente.
