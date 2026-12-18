Objetivo: Etapa 1 del plan de recuperación de datos de SOLH Discos (MVP desde imagen con PhotoRec). Rama: la actual de `solh-discos` (sin rama propia hasta que lo pida el usuario). Entrega: `ask-on-risk`, commits por unidad. Pruebas: `cargo test` y `cargo clippy` de `solh-discos` (las corre el usuario: no se compila aquí); la prueba de `pruebas/recuperacion_formateo.py` ya existe.

## Specs

- **S1** (pedido, textual, 2026-12-05): «continúa con la Etapa 1 del plan». Plan: `../docs/solh-discos/PLAN-RECUPERACION-DATOS.md`.
- **S2** (plan, Etapa 1, textual): «Integrar PhotoRec para búsqueda por firmas, primero en formatos con validación reproducible (p. ej., JPEG, PNG, PDF y ZIP). Exportación local, cancelación, paginación y errores.»
- **S3** (plan, alcance inicial, textual): «importación de imágenes locales sin comprimir; resultados locales. Sin discos internos físicos, RAID, volúmenes distribuidos, reparación, escritura de particiones […] nube ni telemetría.» Por tanto la Etapa 1 **no abre dispositivos**: solo archivos de imagen.
- **S4** (plan, API candidata): `GET /capacidad`, `POST /plan`, `POST /trabajos`, `GET /trabajos/{id}`, `POST /trabajos/{id}/cancelar`, `GET /trabajos/{id}/resultados` (paginada por cursor), `POST /trabajos/{id}/exportar`, bajo `/api/discos/recuperacion`. Estados: «pendiente → adquiriendo → analizando → terminado», o «cancelando → cancelado», «parcial», «fallido». Una imagen importada omite la adquisición. El servicio no expira mientras haya un trabajo.
- **S5** (plan, seguridad, textual): «Binarios aprobados con versión comprobada y argumentos tipados, sin shell; entorno mínimo, sin privilegios elevados […]. Limitar tiempo, memoria, archivos, bytes y salida de diagnóstico; cancelar el grupo de procesos.» «Exportar mediante descriptores relativos a un directorio validado, sin seguir enlaces simbólicos, aceptar rutas ascendentes, crear nodos especiales ni conservar permisos ejecutables.» «Nunca sobrescribir resultados existentes.» «No inferir progreso a partir de texto no contractual.»
- **S6** (plan, flujo): distinguir «candidato identificado», «formato validado» y «parcial»; no abrir archivos ni generar miniaturas; avisar que los resultados pueden incluir archivos no borrados, privados, dañados o duplicados; no decir «irrecuperable» solo porque no hubo coincidencias; el límite del producto es «intentar recuperar».
- **S7** (plan, Etapa 1, textual): «Aceptar la historia "reformateé un dispositivo y recupero desde una imagen" solo con un caso positivo con hash y su control negativo.» Ya cubierto por `pruebas/recuperacion_formateo.py` (matriz de la Etapa 0).

Supuestos (a confirmar con el usuario):
- Una sola recuperación activa a la vez; no bloquea formatear ni grabar (no tocan el mismo recurso: aquí solo hay un archivo de imagen).
- Sin reanudación de análisis (plan: «no ofrecer ninguna hasta probar su compatibilidad»). Sí se guarda el estado y el índice en disco para no perder los resultados si el servicio se apaga.
- Resultados en `~/.local/share/solh/recuperacion/<id>/` (0700); exportar solo a la carpeta personal o a unidades montadas en `/run/media`.
- `prlimit` y `env -i` de util-linux/coreutils limitan el proceso; no hay aislamiento por espacios de nombres: se informa como límite conocido.
- Todo resultado de la Etapa 1 es «candidato» (sin validación de formato por tipo).

## Tasks

- **T1** · S2-S6 · en línea · escrito, sin compilar ni commit · — Núcleo: `src/discos/recuperacion.rs` (validar imagen, plan, trabajo con PhotoRec por `Ordenes::vigilar`, estado persistente, índice, resultados paginados, cancelar, eliminar) y rutas en `discos.rs`. Pruebas en `pruebas_recuperacion.rs`.
- **T2** · S5 · en línea · escrito, sin compilar ni commit · — Exportar: descriptores relativos, sin enlaces, sin sobrescribir, sin permisos ejecutables, espacio comprobado.
- **T3** · S2, S6 · en línea · escrito (`node --check` bien), sin probar en pantalla ni commit · — Interfaz: asistente «Recuperar archivos…» en `ui/discos.js` y `discos.css`.
- **T4** · S4 · en línea · escrito, sin commit · — Empaquetado (`paquete.json`, `testdisk`), README y capacidad en `herramientas.rs`.

## Log

- **L1** (2026-12-05, pedido textual): «continúa con la Etapa 1 del plan»
- **L2** (2026-12-05): documento creado; el espejo en Engram queda **pendiente** (el servidor de Engram no conectó en esta sesión). No se compila: las pruebas las corre el usuario.
- **L3** (2026-12-05): T1-T4 escritos. **Nada de Rust está compilado** (regla del usuario: no se compila aquí): `rustfmt` solo comprobó que `recuperacion.rs` y `recuperacion/pruebas.rs` se leen bien. Pendiente del usuario: `cargo test --release --manifest-path solh-discos/Cargo.toml` y `cargo clippy` (los avisos de tipos o de `too_many_arguments` los habría visto un compilador; ya se redujo `correr` a 3 argumentos).
- **L4** (2026-12-05): comprobado con la herramienta real (sin compilar): la orden `prlimit --nofile=256 --core=0 --fsize=N -- env -i PATH=… HOME=… photorec /log /d … /cmd IMAGEN opciones` sale con 0 y recupera PNG, JPEG, PDF y ZIP (1 coincidencia SHA-256 de cada uno) sobre FAT32 reformateado a ext4. Hallazgo: PhotoRec nombra el ZIP con el nombre de su contenido (`f0002205_datos.zip`), que puede llevar espacios o acentos; la regla de nombres aceptados se relajó para no descartar candidatos válidos.
- **L5** (2026-12-05): decisiones tomadas por mí dentro del plan, a confirmar: `testdisk` como dependencia dura de `solh-discos` (el plan pide que sin motor la función se deshabilite; `solh-repo` no admite «recomienda»); resultados fuera de la carpeta personal visible (`~/.local/share/solh/recuperacion`); exportar solo a `$HOME` y `/run/media`; sin reanudación; todo resultado es «candidato».
- **Siguiente paso:** el usuario corre las pruebas de `solh-discos` y las de interfaz a mano en `SOLH_SIMULAR=1`; con eso se corrigen errores y se hace el commit por unidad.
- **L6** (2026-12-05): el usuario confirma: «que sea dependencia dura en solh-discos». `testdisk` queda en `depende` de `paquete.json`; la decisión de L5 sobre este punto queda cerrada.
