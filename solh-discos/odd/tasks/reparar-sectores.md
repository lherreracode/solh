Objective: SMART diagnosis, read-only surface scan with a live block map, and an optional repair that rewrites only unreadable sectors.
Branch: current working tree (no commits until the user asks) · Delivery: ask-on-risk · Runner: `cargo test` and `node --test`, run by the user (rule: never compile).

## Specs

- **S1** «tambien quiero que le agregues algo para reparar sectores en discos mecanicos se puede ?» Agreed scope: SMART diagnosis read from udisks (reallocated and pending sectors, warning to replace the disk) and a read-only surface scan of the whole disk.
- **S2** «si y que me de la opcion»: after the scan, an option to repair that rewrites only the unreadable sectors (their data is already lost), with explicit confirmation, so the drive remaps them; then re-read them.
- **S3** «tambien que me muestre algo grafico simulando los sectores que ya estan ok cuales faltan y cuales quedaron nulos o rotos»: live block map with states pending, OK, slow, unreadable, repaired.
- **S4** (assumption, from existing barriers) Never on the system disk; nothing mounted on the disk during scan or repair; one job at a time across Discos.

## Tasks

- T1 · S1 · inline · SMART read (backend + endpoint + tests) · done (cargo test + clippy green, 2026-12-09); real-disk test pending
- T2 · S3,S4 · inline · surface scan job with per-block status and cancel (backend + tests) · done (cargo test + clippy green, 2026-12-09); real-disk test pending
- T3 · S2,S4 · inline · repair of unreadable sectors + re-read (backend + tests) · done (cargo test + clippy green, 2026-12-09); real-disk test pending
- T4 · S1-S3 · inline · UI: SMART panel, block map, repair option, docs · done (cargo test + clippy green, 2026-12-09); real-disk test pending

## Log

- **L1** (2026-12-09, user, verbatim): «tambien quiero que le agregues algo para reparar sectores en discos mecanicos se puede ?» · «si y que me de la opcion, tambien que me muestre algo grafico simulando los sectores que ya estan ok cuales faltan y cuales quedaron nulos o rotos»
- **L2** Engram mirror pending: the engram server is not available in this session.
- **L3** Mapping of the job, OpenDevice, and UI infrastructure delegated to a read-only explorer before the first source write.
- **L4** Written: `src/discos/superficie.rs` (scan, repair, SMART, routes, tests), wiring in `src/discos.rs`, `trabajos.rs`, `udisks.rs`; UI in `ui/discos.js` and `ui/discos.css`; README section. Decisions: whole disk only; cell = worst state of its range; repair writes 4 KiB zeros per unreadable sector, syncs, drops cache, re-reads. SMART attributes via `SmartGetAttributes`; if that call fails, the properties alone are used. No `ROTA` column: the feature is offered for every disk.
- **L5** Checks run: `node --check ui/discos.js`, `node --test polkit/probar-regla.mjs` (8/8), `rustfmt`. Rust not compiled (user rule); the user runs `cargo test` and `cargo clippy`.
- **L6** (2026-12-09) User ran `cargo test` (78 passed, 1 ignored) and `cargo clippy -- -D warnings` (clean) after replacing the deprecated `zvariant::OwnedValue` with `zbus::OwnedVariant`. Pending: try it on a real disk (SMART via `SmartGetAttributes` may need polkit) and install the updated polkit rule.
