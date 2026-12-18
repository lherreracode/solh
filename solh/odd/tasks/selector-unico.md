Objective: one file and folder picker, owned by so/solh (`shell/dialogo-archivos.js`, `elegirRutas()`), used by every app with the same look and a side menu of places.
Branch: `feat/selector-unico` in solh, solh-oficina, solh-bd, solh-discos · Delivery: one commit per app · Runner: `node --test` (shell `scripts/probar-shell/`); Rust only if solhd changes (the user compiles).

## Specs

- **S1** «quiro que mejores graficamente esa parte no es nada practiva quiero que sea con el menu lateral de las carpetas» (the Oficina «Abrir documento» dialog).
- **S2** «la idea que cada vez que alla que buscar o selecionar algo alla una sola ventana para eso en so/solh que todas los aplicativos puedan y deban usar para que tenga la misma lokandfile».
- **S3** (agreed plan, 2026-12-09) `elegirRutas()` gains what the other pickers need: starting folder (`inicial`), button label (`boton`), «Nueva carpeta» (`crearCarpeta`), confinement to a root folder (`raiz`).
- **S4** (agreed plan) Replace the custom pickers: Oficina (Documentos and Hojas: open, new/save), Editor (open folder, open file, choose folder for new), Docker (project folder). Remove their code and CSS.
- **S5** (agreed plan) «Elegir…» next to the path fields of solh-bd (SQLite file, CA certificate, export, import) and the remaining destination field of solh-discos.
- **S6** (agreed plan) Document the rule: every app uses `elegirRutas()`, never its own picker.

## Tasks

- T1 · S3,S6 · inline · extend `elegirRutas` + tests + README rule (solh) · done
- T2 · S1,S4 · inline · Oficina uses `elegirRutas`; remove `selector-archivos.js` picker (solh-oficina) · done
- T3 · S4 · inline · Editor and Docker use `elegirRutas` (solh) · done
- T4 · S5 · inline · «Elegir…» in solh-bd and solh-discos · done

## Log

- **L1** (2026-12-09, user, verbatim): «quiro que mejores graficamente esa parte no es nada practiva quiero que sea con el menu lateral de las carpetas» · «eso esta en so/solh-oficina pero la idea que cada vez que alla que buscar o selecionar algo alla una sola ventana para eso en so/solh que todas los aplicativos puedan y deban usar para que tenga la misma lokandfile» · plan accepted with «si».
- **L2** Map (read-only explorer): pickers in `solh-oficina/ui/oficina/selector-archivos.js` (`seleccionarArchivo`), `solh/.../apps/editor/editor/proyecto.js` (`elegirRuta`), `solh/.../apps/docker/proyecto.js` (`elegirCarpetaProyecto`). `<input type=file>` in Correo, Juegos and the shell already reach the shell picker through the visor. All apps are shell modules and can import `dialogo-archivos.js` directly.
- **L3** Engram mirror pending: the engram server is not available in this session.
- **L4** (2026-12-09) Done. solh: `elegirRutas` gained `inicial`, `boton`, `crearCarpeta`, `raiz` (pure helpers `dentroDe` and `opcionesValidas`, tested); Editor (`elegirRuta` is now a 6-line wrapper) and Docker (`raiz: D.casa`) use it; `apps/docker/proyecto.js` and its test removed (confinement now covered by `dentroDe`). Oficina: `seleccionarArchivo` is a wrapper over `elegirRutas`; old picker code and `.of-selector*` CSS removed (`.of-selector-error` kept, used by «Nuevo»). solh-bd: `conElegir` adds «Elegir…» to SQLite, CA, DBeaver export, import and text export. solh-discos: `conElegir` on both image fields and both destination fields. Checks: `node --check` on every touched file, `node --test` dialogo-archivos (6/6) and editor tests. Not run: visual check in the real shell.
