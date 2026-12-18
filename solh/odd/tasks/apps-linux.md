Objective: the SOLH menu lists native Linux apps installed outside the Store (freedesktop `.desktop` entries, e.g. Cisco AnyConnect) and opens them as labwc windows.
Branch: `feat/apps-linux` (from `feat/simulador-rotar-foto-video`) · Delivery: ask-on-risk, one commit per task · Runner: Rust unit tests in `solhd` (the user compiles: `cd ~/Proyectos/so/solh/solhd && cargo test -- apps_linux`); shell checked with `node --check`.

## Specs

- **S1** «ya agrego al menu […] un icono para eso ?» → answered no; then, to «¿Quieres que el menú de SOLH muestre las apps de Linux instaladas por fuera de la Tienda?» the user said «si».
- **S2** (agreed approach) solhd reads the `.desktop` files of `$XDG_DATA_HOME/applications` and `$XDG_DATA_DIRS/*/applications` and exposes `GET /api/apps-linux` → `{"apps":[{id, nombre, imagen?}]}`. Excluded: not `Type=Application`, `NoDisplay`/`Hidden`, `Terminal=true`, `OnlyShowIn` without SOLH, `NotShowIn` with SOLH, failing `TryExec`, SOLH's own `ar.com.solh.*`. The first file with a desktop id wins (user over system).
- **S3** (agreed approach) `POST /api/apps-linux/abrir?id=` launches only an id from that list, with its `Exec` split per the spec and field codes removed, without a shell, in the graphics session (`entorno_grafico`). Same origin check as the other POST routes.
- **S4** (agreed approach) Icon from the theme (`hicolor`) or `pixmaps`, png/svg only, sent as a `data:` URL (no new token-in-URL route).
- **S5** (agreed approach) The shell adds them to the menu (search and pages included) with their icon, and they can be pinned to the dock like any app.

## Tasks

- **T1** S2-S4 · inline · solhd module `apps_linux.rs` + `GRUPOS` + tests · written; waiting for the user's `cargo test` (not committed)
- **T2** S5 · inline · `main.js` tiles with `abrir` and `imagen`, list refreshed on every menu open · written; `node --check` ok, shell suite 57/57 (not committed)

Risk: item 2 (new API route that starts programs) → independent verifier after T1.

## Log

- **L1** (2026-12-10) User: «si» — to «¿Quieres que el menú de SOLH muestre las apps de Linux instaladas por fuera de la Tienda?», after asking whether the AnyConnect installer added a menu icon.
- **L2** Mapping: compositor is labwc (native windows already handled, Alt+Tab via `/api/ventanas`); no `.desktop` parsing exists; launcher pieces: `Sistema::soltar`, `ajustes::entorno_grafico`, `GRUPOS` in `solhd/src/main.rs`. Engram mirror pending (server not connected).
- **L3** Independent verifier (static, no compile): no security or compile blockers; S2-S5 PASS. Fixed: `\\\\` unescape, bounded reads (`leer_acotado`: FIFO, `/dev/zero`, `/proc`), ids with `,` rejected; regression tests added. Known gaps kept: UTF-8 BOM, `Name[x@MOD]`/`LANGUAGE`, `%i %c %k` dropped, saved `linux:` pins dropped if the list fails at startup.
- **L4** Next: user runs `cd ~/Proyectos/so/solh/solhd && cargo test -- apps_linux` and clippy; then commit T1 and T2 as two commits.
