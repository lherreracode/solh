Objetivo: Etapa 2 del plan de recuperación de datos de SOLH Discos (origen físico extraíble, solo lectura). Rama: la actual de `solh-discos`. Entrega: `ask-on-risk`, commits por unidad. Pruebas: `cargo test --release` y `cargo clippy --release` de `solh-discos` (las corre el usuario: no se compila aquí).

## Specs

- **S1** (pedido, textual, 2026-12-05): «sigue con la etapa 2» y, tras la propuesta, «si» (sin modificar `50-solh-discos.rules`).
- **S2** (plan, Etapa 2, textual): «Integrar adquisición de solo lectura, bloqueo por dispositivo, verificación del destino y flujo integrado. Publicar la función para USB/SD solo tras probar que los bytes del origen no cambian y que el disco del sistema o una segunda partición del origen son rechazados.»
- **S3** (plan, UDisks): «Método independiente que devuelva una fuente legible, no el `Destino` de grabación. La apertura existente solicita `rw`: no reutilizarla. Evaluar `OpenDevice("r")`, apertura exclusiva y cierre en exec […]; verificar autorización real y modo del descriptor.»
- **S4** (plan, seguridad): «No invocar formato, reparación, escritura de tabla, TRIM, montaje ni apertura de lectura/escritura desde recuperación.» «Rechazar origen montado, en uso o con dependencias activas.» «Bloquear el inicio si el origen cambia entre selección y apertura.»
- **S5** (plan, adquisición): «leer por un descriptor comprobado como solo lectura; escribir exclusivamente en un archivo nuevo en un directorio privado. Registrar tamaño, bytes adquiridos, fecha, identidad […]. Un hueco no equivale a ceros leídos. No forzar lecturas sobre un medio degradado; en la fase inicial, detenerse ante E/S y marcar la imagen incompleta.»
- **S6** (plan, espacio): «Presupuesto por imagen, temporales y exportación […]. Si imagen y exportación coinciden en volumen, sumar ambos consumos.»

Supuestos (a confirmar con el usuario):
- La polkit actual ya autoriza `open-device` sin mirar el modo: `OpenDevice("r")` no necesita ampliar permisos (decidido: no tocar la regla).
- El origen se rechaza si algo suyo está montado (no se monta ni se desmonta desde recuperación); el usuario lo desmonta antes.
- Un dispositivo protegido contra escritura sí sirve de origen (a diferencia de formatear).
- Un solo trabajo a la vez en todo Discos: `hay_trabajo_activo` ya impide formatear o grabar mientras se recupera y al revés (bloqueo más estricto que «por dispositivo»).
- Ante un error de lectura la copia se detiene, se borra la imagen parcial y el trabajo queda `fallido` con código `origen_error`.
- Los bloques de ceros se escriben como huecos (archivo disperso): el contenido leído es idéntico.

## Tasks

- **T1** · S3, S4 · en línea · escrito, sin compilar ni commit · — `Udisks::abrir_origen` (D-Bus en `"r"` + `O_EXCL`, modo comprobado con `fcntl`, cierre en exec; simulado) y rasgo `Origen`.
- **T2** · S2, S4, S5, S6 · en línea · escrito, sin compilar ni commit · — Núcleo: plan de origen físico (validación contra `lsblk`), copia con cancelación y errores, enlace con el análisis de la Etapa 1.
- **T3** · S2 · en línea · escrito (`node --check` bien), sin probar en pantalla ni commit · — Interfaz: elegir «Un dispositivo extraíble» en el asistente, avance de la copia, cancelar.
- **T4** · S2 · en línea · escrito, sin commit · — README, capacidad y prueba manual en VM (`pruebas/`): bytes del origen intactos (hash antes/después).

## Log

- **L1** (2026-12-05, pedido textual): «sigue con la etapa 2» · «si» (a: abrir en `"r"` sin tocar polkit, primero `udisks.rs`, después adquisición, planes e interfaz, y la prueba en VM la corre el usuario).
- **L2** (2026-12-05): documento creado; espejo en Engram **pendiente** (servidor no disponible). No se compila.
- **L3** (2026-12-05): T1-T4 escritos. **Nada de Rust está compilado** (`rustfmt` solo comprobó que los archivos se leen bien). Archivos: `src/discos/recuperacion/origen.rs` (nuevo), cambios en `recuperacion.rs` (`Fuente`, `Situacion::Adquiriendo`, `adquirido`), `trabajos.rs` (rasgo `Origen`, `Udisks::abrir_origen`), `udisks.rs` (D-Bus `"r"` + simulado + `comprobar_solo_lectura`), `ui/discos.js`, README y `pruebas/origen_solo_lectura.py`.
- **L4** (2026-12-05): decisiones mías dentro de lo aprobado, a confirmar: la imagen se conserva hasta eliminar el trabajo; un origen montado se rechaza (no se desmonta desde recuperación; la interfaz remite a «Desmontar todo»); en modo simulado el USB de ejemplo (16 GB, montado por omisión) pide 32 GB libres y está montado, así que el plan se rechaza hasta desmontarlo.
- **L5** (2026-12-05): el usuario decide: «borrala al termina». La imagen `imagen.raw` se borra al terminar el análisis (cualquier desenlace), en `copiar_y_analizar`; README y prueba ajustados. Cierra la primera decisión de L4.
- **L6** (2026-12-05, usuario, textual): «si quiero poder elegir cualquier disco conectado que yo quiera». Propuse tres caminos (polkit amplio, ayudante de solo lectura en `solh-admin`, dejarlo); el usuario eligió «1» y, tras advertirle que el 1 tal cual contradice las normas de seguridad NSSA (mínimo privilegio) y ofrecerle la versión restringida o la 2, volvió a elegir «1» (restringida). Hecho: la regla polkit autoriza discos internos solo si el que pide es `/usr/bin/solh-discos` (`/proc/<pid>/exe`); `validar_origen` ya no exige extraíble; nuevo `destino_en_el_disco` (409 si los resultados caen en el disco de origen); `GET /dispositivos` y selector «O un disco conectado» en el asistente. El disco del sistema sigue rechazado.
- **Riesgos abiertos de L6 (no medidos):** otro proceso de la sesión que se inyecte en `solh-discos` (revisar `ptrace_scope` en SOLH); polkit no recibe el modo de apertura, y `solh-discos` queda autorizado a abrir internos en `"rw"` si un fallo futuro lo hiciera: hoy lo impide `Disco::permitido` (formatear, grabar, expulsar y eliminar partición exigen extraíble). Probar en SOLH que un disco interno se abre desde la interfaz y que el script (otro ejecutable) sigue negado.
- **L7** (2026-12-05): el usuario informa que `cargo test --release` y `cargo clippy --release` están «todo ok». **Sin la salida pegada**: queda como reporte del usuario, no verificado por mí.
- **Siguiente paso:** el usuario corre `cargo test --release` y `cargo clippy --release`, prueba la interfaz con `SOLH_SIMULAR=1` y, con un USB descartable, `pruebas/origen_solo_lectura.py` (hash antes/después, rechazos). Con eso se corrige y se hace el commit por unidad. Sin esas pruebas la función **no debe publicarse** (condición S2).
- **L8** (2026-12-05): cierre de la Etapa 0 con PhotoRec real (`pruebas/recuperacion_limites.py`): sectores 4096 (FAT32/NTFS/exFAT), tablas GPT/MBR borradas o reemplazadas y cancelación SIGTERM/SIGKILL, medidos y documentados en el README. Los 4 archivos se recuperan en todos los casos de sectores y tablas; controles en 0; la imagen no cambia al cancelar. Licencia GPL-2 anotada como orientativa (validar con Legales). `.gitignore` con `pruebas/__pycache__/`.
