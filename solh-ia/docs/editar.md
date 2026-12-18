# Agente que escribe código (P4)

Objetivo: desde el Editor, con la carpeta del proyecto abierto, pedirle a IA LH un cambio («agregá validación de email al alta»)
y que el modelo lea el código, proponga cambios (modificar, crear o borrar archivos) y que se apliquen **solo los que el usuario
acepta**, viendo cada uno como diff. Primero con el 7B en 4 bits; después con el adaptador propio de PHP/HTML/CSS/JS
([entrenamiento.md](entrenamiento.md)).

## Decisiones

- **El modelo nunca escribe en el disco.** Sus herramientas modifican un borrador en memoria (`src/editar/borrador.rs`); al
  terminar, el borrador da los cambios con su contenido de antes y de después. `aplicar` escribe solo los aceptados, y antes
  comprueba que cada archivo siga como estaba al proponerse: si el usuario lo tocó mientras tanto, no se aplica ninguno.
- **Reemplazo exacto en vez de diff unificado.** El plan (P4) decía «parchear con diff unificado». Un 7B se equivoca seguido con
  los números de línea y el contexto de un diff, así que `reemplazar{ruta, buscar, poner}` cambia el único lugar donde aparece
  `buscar` (si no aparece o aparece más de una vez, vuelve un error que dice cómo corregirlo). Sigue sin ser reescritura libre. El
  diff unificado (Myers, `src/editar/diff.rs`) se usa solo para mostrar.
- **Las mismas reglas de rutas para proponer y para aplicar:** relativas, sin `..`, `.git`, lockfiles ni generados, sin enlaces
  simbólicos, y resueltas dentro de la carpeta del proyecto. `aplicar` las vuelve a validar aunque los cambios vengan de la
  interfaz. Escritura atómica (temporal y `rename`) conservando los permisos.
- **Lo aprendido en R5** ([revisar.md](revisar.md)): el 7B no pide herramientas por su cuenta y contesta sin mirar si no se le
  fuerza el análisis. Así que IA LH le junta el contexto (los archivos que nombra el pedido y las definiciones que usan) y le
  empieza la respuesta con el análisis.
- **Chequeos, no comandos del modelo:** después de proponer, IA LH corre `php -l`, `node --check` o el chequeo que corresponda al
  lenguaje sobre los archivos del borrador (en una carpeta temporal, sin red) y le devuelve el resultado al modelo para que
  corrija. El modelo nunca arma un comando.

## Pasos

### E1 — Borrador, diff y aplicación segura

- [x] `Borrador` con `leer`, `reemplazar`, `crear`, `borrar` y `cambios`; `aplicar` con validación previa de todo y escritura
  atómica; diff unificado de líneas.

**Aceptación:** pruebas de rutas que salen (con `..`, absolutas, `.git`, enlaces a carpetas y a archivos), de reemplazo no único,
de archivo cambiado mientras tanto (no se aplica ninguno) y de permisos. **Estado (2026-12-01): hecho**, 8 pruebas.

### E2 — El agente

- [x] Herramientas de lectura (las de R5 sobre el borrador) y de escritura (`reemplazar`, `crear_archivo`, `borrar_archivo`), con
  esquema y validación (`src/editar/herramientas.rs`).
- [x] Ciclo con `ia_modelo::Sesion`, contexto automático (lista de archivos y los que nombra el pedido), respuesta que
  empieza por el análisis, límites de pasos y tokens (`src/editar/agente.rs`).
- [x] `solh-ia editar <carpeta> "<pedido>"` en la consola: muestra el diff y aplica con `--aplicar`.

**Aceptación:** con el 7B, resuelve tareas chicas de E4 en la consola. **Estado (2026-12-01): hecho**, falta medirlo en serio (E4).
Primera prueba con el 7B (original, no q4): «validá el email en alta.php» → un `reemplazar` correcto con `filter_var`, 0 errores de
llamada, 252 tokens, 9,9 s. Una sola tarea: no es una medición.

### E3 — Chequeos

- [x] `php -l`, `node --check`, JSON y llaves de CSS (HTML no: sin un analizador no hay chequeo que no dé falsos errores) sobre una
  copia del borrador (`src/editar/chequeos.rs`); si fallan, el resultado vuelve al modelo, hasta 2 veces. Sin entorno heredado,
  10 s de tope, y solo sintaxis: no se ejecuta el archivo.

**Estado (2026-12-01): hecho.** Prueba con el 7B (crear `app.js` y enlazarlo): sintaxis bien, pero el resultado es **incorrecto**:
no enlazó `app.js` desde `index.html` y cambió el botón a `type="button"` con un `onclick` que envía igual, o sea que se saltea la
validación. Los chequeos de sintaxis no lo ven: por eso E4 tiene que decidir con pruebas de comportamiento o contenido esperado.

### E4 — Bench de edición (P8)

- [x] Casos en `pruebas/editar/`: un proyecto chico de PHP/HTML/CSS/JS, un pedido y un chequeo que decide si quedó bien (una
  prueba en PHP o JS, o contenido esperado). Incluir pedidos donde lo correcto es cambiar poco.
- [x] `solh-ia bench editar` con el resultado guardado en `metricas/`. Medir la línea base del 7B: es contra lo que se compara el
  adaptador propio.

**Estado (2026-12-01): hecho.** 10 casos (PHP, HTML, CSS y JS; uno pide borrar, uno crear y enlazar, uno renombrar en 3 archivos, dos
piden cambiar poco y uno ya está hecho y no hay que tocar nada). Un caso está resuelto solo si cumple *todo*: contenido esperado
(regex), archivos `intactos` byte a byte, sintaxis (E3) y tope de líneas cambiadas. Se **aplican** los cambios, así que también
prueba `aplicar`. No ejecuta el código del modelo: una solución correcta fuera de los regex cuenta como no resuelta.

**Línea base, Qwen2.5-Coder-7B-Instruct (bf16), contexto 12288, greedy:**

| Corrida | Resueltos | Qué cambió |
|---|---|---|
| `2026-12-01T233420Z` | 3/10 | agente de E2/E3 tal cual |
| `2026-12-01T233951Z` | 5/10 | el lector de llamadas acepta JSON suelto (sin cercas ni `<tool_call>`) y el escape `\$` de PHP |
| `2026-12-01T234407Z` | **6/10** | una escritura que viene después de una lectura en el mismo turno no se ejecuta |

**Bench ampliado a 34 casos (2026-12-09).** Se sumaron 24 (8 PHP, 6 JS, 5 HTML, 5 CSS) con cambios de una a pocas líneas: agregar una
función, cambiar un valor, arreglar una condición, pasar a consulta preparada o a async/await, escapar salida, un atributo, una regla
de CSS. Dos piden no tocar nada (`php-ya-hecho-limite`, `css-ya-hecho`); con los dos de antes son 3 casos que se cumplen sin cambios,
así que **a los resultados hay que restarles esos 3** para ver los que resolvió de verdad. Ningún caso nuevo se cumple de entrada
(se comprobó al armarlos). **Los números de abajo son de dos bancos distintos: no se comparan entre sí.**
- 7B, 34 casos: **22/34** (`metricas/2026-12-09T104919Z-…-editar.json`); 19/31 sin los tres que no piden cambios. Falla en `js-agregar-funcion`,
  `js-async-await`, `js-evento-click`, `js-filtrar` (la exporta sin definirla), `html-agregar-link`, `css-agregar-regla`,
  `css-media-query`, `php-agregar-funcion` y los cuatro que ya fallaban.
- 1.5B, 34 casos: **10/34** (`metricas/2026-12-09T105325Z-…-editar.json`); 7/31 sin los tres que no piden cambios. En 16 casos no propuso ningún cambio.
  **Esta es la línea base contra la que se mide el adaptador de P7** (con el 7B de referencia en 19/31).

**Línea base del Qwen2.5-Coder-1.5B-Instruct (2026-12-09, mismo agente y ajustes): 2/10** (`metricas/2026-12-09T103516Z-…-editar.json`).
De los dos resueltos, uno es `php-ya-esta-hecho`, que se cumple sin tocar nada. En 8 casos no llegó a proponer cambios: 9 de 11
llamadas dieron error (no arma bien las llamadas a herramientas). Es contra lo que se compara el adaptador de P7.

Lo aprendido (cada uno costó casos, y salió de leer la salida cruda, no de adivinar):
- El 7B **escribe varias llamadas juntas sin esperar lo que devuelve la primera** (leer, buscar y reemplazar de una): el reemplazo salía
  con texto adivinado y rompía el archivo, y después «arreglaba» borrándolo. Ahora esa escritura se rechaza con un error que se lo explica.
- Contesta a veces con el JSON de la llamada suelto o dentro de una cerca ```` ```php ````: había que reconocerlo.
- Resuelve bien lo localizado y chico (CSS, agregar un campo, cambiar el `<title>`, borrar, validar un email) y **falla** en lo que pide
  cruzar archivos o pensar (`php-renombrar-funcion`: hace los tres reemplazos bien y después borra `impuestos.php` y entra en un bucle de
  errores; `js-corregir-bucle`; `php-parametro-por-omision`; `js-enlazar-script`: no enlaza el script y rompe el botón). Esos cuatro son
  contra lo que se compara el adaptador de PHP/HTML/CSS/JS (P7).

### E5 — En el Editor

- [x] `POST /api/ia/editar {carpeta, pedido}` como trabajo con avance (`src/api/editar.rs`, `Pedido::Editar` en el motor,
  `src/editar/servicio.rs`): un evento `avance` por llamada (`hecho` = paso, `ruta` = herramienta y archivo, `hallazgos` = archivos
  cambiados) y el `fin` con la propuesta (cada cambio con antes, después, diff y líneas). Mismos ajustes que la línea base de E4
  (contexto 12288, respuesta 1024, greedy).
- [x] `POST /api/ia/aplicar {carpeta, pedido, modelo?, cambios, aceptados}`: escribe solo los aceptados con `borrador::aplicar`
  (revalida rutas y que cada archivo siga como al proponerse; si no, 409 y no se aplica ninguno). No confía en lo que manda la
  interfaz: rutas repetidas o aceptados que no se propusieron son 400.
- [x] En el chat del Editor (`ui/ia/editar.js`): «Cambiar código» manda el texto del mensaje como pedido; cada archivo como diff con
  Aceptar o Rechazar, «Aceptar todos», y «Aplicar N cambios» (o «Descartar todo») cuando están todos decididos. El Editor recarga
  los archivos que cambian en el disco (ya lo hacía con inotify); si alguno tenía cambios sin guardar, avisa.
- [x] Cada pedido se guarda en `~/.local/share/solh-ia/ediciones/<id>.json` con la carpeta, el pedido, el modelo y cada cambio con
  `aceptado` (también cuando se rechaza todo). Queda en el equipo: tiene código del proyecto. **No** se usa para entrenar (los datos salen de la documentación
  oficial, [entrenamiento.md](entrenamiento.md)).

**Estado (2026-12-01): hecho, falta probarlo en el Editor.** Pruebas: validación de `editar` y `aplicar`, aplicar dos de tres (el
rechazado queda intacto), registro con `aceptado`, segundo intento con los archivos ya cambiados (409, nada escrito), rechazar todo
(solo registra); la de punta a punta con la GPU pasa por `/api/ia/editar` (el 0.5B no propone nada útil, pero el camino anda y no
toca el disco). El 7B en 4 bits por el mismo `proponer`: `php-validar-email` bien (1 llamada, 0 errores, 299 tokens, 12,1 s). **No
se probó la interfaz en el Editor real**: solo `node --check`.
