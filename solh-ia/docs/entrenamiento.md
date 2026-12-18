# Entrenar un modelo propio (P6, P7 y P8)

Objetivo: un adaptador LoRA propio sobre Qwen2.5-Coder, especializado en PHP, HTML, CSS y JS, que IA LH cargue en la RTX 3070 y que
el agente (P4) use para crear, modificar y borrar código. Entrenar un modelo desde cero no es posible en una sola 3070 (harían falta
miles de días de GPU): «modelo propio» es una base pública más un adaptador entrenado con datos propios.

## Orden

1. **P4:** el agente que escribe con aprobación, con el 7B actual. Sirve sin entrenar nada. Cada pedido aprobado o rechazado queda
   guardado en el equipo, pero no se usa para entrenar (ver «Datos»).
2. **P8 antes que P7:** un bench de tareas de edición en PHP/HTML/CSS/JS (como `pruebas/revisar/`, pero «hacé este cambio» con un
   chequeo que decida si salió bien). Sin él no se puede saber si un entrenamiento mejoró algo. Medir la línea base del modelo sin
   adaptar.
3. **P6:** los datos (abajo).
4. **P7:** entrenar con PyTorch + PEFT en el entorno de abajo. Primero LoRA sobre Qwen2.5-Coder-1.5B (entra holgado y entrena rápido,
   para ajustar los datos); después QLoRA sobre el 7B, midiendo el pico de VRAM antes de fijar lote y largo de secuencia.
5. **P3:** cargar el resultado en IA LH. Lo más simple: fusionar el LoRA con los pesos base, guardar en Safetensors y cuantizar con
   `solh-ia cuantizar`; el motor no cambia. Más adelante, aplicar el adaptador sin fusionar para poder cambiarlo.

El plan original (P7.3) prevé un entrenador propio en Rust/Vulkan; queda para después de tener un adaptador útil hecho con PyTorch.

## Entorno de entrenamiento (fuera del `.deb`)

El equipo tiene el controlador propietario de NVIDIA 550.163 (CUDA hasta 12.4). Los paquetes de PyTorch traen su propio CUDA: no
hace falta el toolkit, pero sí `libcuda1`: sin él PyTorch dice «Found no NVIDIA driver» aunque `nvidia-smi` ande. Si el
entorno queda sin `pip`, es que se creó antes de instalar `python3-venv`: borrarlo y crearlo de nuevo. Debian 13 no deja instalar con `pip` en el sistema, así que va en un entorno virtual aparte (unos 6 GB):

```sh
# libcuda1: la parte del controlador que usa CUDA (Vulkan y nvidia-smi no la necesitan); php-cli: chequeos de P4 y P8
sudo apt install python3-venv python3-dev nvidia-smi libcuda1 php-cli
python3 -m venv ~/.local/share/solh-ia/entrenamiento/venv
source ~/.local/share/solh-ia/entrenamiento/venv/bin/activate
pip install --upgrade pip
pip install torch --index-url https://download.pytorch.org/whl/cu124
pip install transformers peft datasets accelerate bitsandbytes safetensors trl
python -c "import torch; print(torch.__version__, torch.cuda.is_available(), torch.cuda.get_device_name(0))"
nvidia-smi
```

Tiene que imprimir `… True NVIDIA GeForce RTX 3070`. Cuando se use, anotar acá las versiones exactas que quedaron instaladas
(`pip freeze`), para poder repetir un entrenamiento.

**Estado (2026-12-01): instalado y probado.** PyTorch ve la RTX 3070, multiplica en bf16 y una capa NF4 de bitsandbytes hace
forward y backward (lo que usa QLoRA). Versiones: torch 2.6.0+cu124, transformers 5.24.1, peft 0.22.0, trl 1.19.0,
datasets 5.2.0, accelerate 1.16.0, bitsandbytes 0.50.2, safetensors 0.8.0; Python 3.13.5, PHP 8.4.28, Node 22.23.5.

## Datos (P6)

**Decidido el 2026-12-01:** se entrena con la **documentación oficial** de PHP, HTML, CSS y JavaScript. **No** se usa el código de
`/home/solh/Proyectos/lolo/` ni el de otros proyectos del usuario, ni los pedidos guardados en `~/.local/share/solh-ia/ediciones/`.

Fuentes candidatas (confirmar la licencia de cada una al bajarla y registrarla con el ejemplo):

| Lenguaje | Fuente |
|---|---|
| PHP | Manual de PHP (php.net, el repositorio de la documentación en inglés y en español) |
| HTML | El estándar HTML de WHATWG y la referencia de HTML de MDN |
| CSS | Las especificaciones de CSS de W3C y la referencia de CSS de MDN |
| JS | La especificación ECMAScript y la referencia de JavaScript de MDN |

Reglas:

- **Procedencia:** cada ejemplo lleva la fuente, la URL o ruta, la revisión (commit o fecha de la copia) y la licencia. Las copias se
  bajan una vez, quedan fijas y se versionan por hash, así la ingesta se puede repetir.
- **Formato de cada ejemplo:** consigna, contexto de código y respuesta esperada en el formato del agente (análisis, llamadas a
  herramientas y reemplazos), con un chequeo (`php -l`, `node --check`, o el resultado esperado de ejecutar el ejemplo de la
  documentación) que diga si la respuesta es correcta.
- **De la documentación a tareas:** la documentación trae explicaciones y ejemplos, no pedidos. Hay que convertir cada ejemplo en
  tareas («usá `filter_var` para validar este email», «pasá este `float` a grid», «corregí este `for` que se pasa del arreglo»), y
  las preguntas de uso en respuestas. Cómo armarlas (a mano, con plantillas o con el 7B y un chequeo que las filtre) está por
  decidir; lo que no pase su chequeo queda afuera.
- **Tareas:** agregar o cambiar algo, arreglar un error, pasar CSS a otra técnica, revisar cambios. Incluir ejemplos donde lo
  correcto es no cambiar nada, para medir falsos positivos.
- **Separación:** entrenamiento, validación y prueba por página o sección de origen (los ejemplos derivados de la misma página van
  juntos); el conjunto de prueba no se toca hasta evaluar. El bench de edición (`pruebas/editar/`) no sale de la documentación, así
  mide si el adaptador generaliza.

### Cómo se arman

Todo lo bajado y lo generado queda en `docsentre/` (fuera de git; se rehace con los comandos):

```sh
herramientas/descargar-docs.sh          # clones superficiales y parciales; commit, fecha y licencia en docsentre/FUENTES.json
solh-ia datos extraer                   # ejemplos de código → docsentre/datos/ejemplos.jsonl
solh-ia datos generar --modelo DIR_7B [--limite N] [--lenguaje php|js|css|html] [--crudo]
                                        # tareas → docsentre/datos/tareas.jsonl (y rechazadas.jsonl con el motivo); se puede cortar y seguir
solh-ia datos formatear                 # conversaciones del agente → docsentre/datos/{entrenamiento,validacion,prueba}.jsonl
```

- **Bajado (2026-12-01):** manual de PHP en inglés y en español (`php/doc-en`, `php/doc-es`, CC-BY 3.0), MDN en inglés y en español
  (solo HTML, CSS, JS, las API web y las guías de aprendizaje; prosa CC-BY-SA 2.5, ejemplos de código CC0 o MIT, según su
  `LICENSE.md`), el estándar HTML de WHATWG (CC-BY 4.0) y ECMA-262 (política de Ecma: aviso alternativo para el texto, estilo MIT
  para el código). Unos 500 MB. Licencias verificadas en los archivos de cada repositorio.
- **Extraer** (`src/datos/extraer.rs`): cada `<programlisting role="php">` del manual (con su salida esperada si la trae) y cada
  bloque ```` ```js ````/```` ```css ````/```` ```html ```` de MDN, con la página, la sección, el párrafo de antes, el commit y la
  licencia. Afuera: lo marcado obsoleto, quitado, experimental, no estándar o sin documentar, la sintaxis formal, lo muy corto o
  muy largo y los duplicados. La **clave** es lo que la página enseña (`str_contains`, `includes`, `clip-path`); las páginas de una
  interfaz, una clase o una guía no tienen. Resultado: 25.780 ejemplos (PHP 5.942, JS 11.650, CSS 4.798, HTML 3.390).
- **Generar** (`src/datos/generar.rs`): el 7B recibe el ejemplo y escribe un archivo chico al que le falta eso, el pedido en
  rioplatense y el archivo después. Primero lo de uso diario en la web (lenguaje de PHP, strings, arrays, JSON, filter, PDO,
  mysqli, fechas, sesiones…; en MDN, JS, CSS, HTML y las interfaces del DOM más usadas), como mucho 2 tareas por página. Se
  rechaza (y queda el motivo) si: falta algo del formato; el archivo no es de su lenguaje; `antes` y `despues` son iguales o
  tienen «...»; `antes` copia 2 o más líneas del ejemplo; la sintaxis no da; `despues` no usa la clave más que `antes`; cambia más
  de 24 líneas; o **al correr `despues` falla** (PHP y el JS que no es del navegador, en `bwrap`: sin red, sistema de solo lectura,
  5 s; `src/datos/correr.rs`). El CSS sale solo de las páginas de CSS.
- **Formatear** (`src/datos/formato.rs`): cada tarea da dos ejemplos con el prompt de sistema, el primer mensaje y el resultado de
  `reemplazar` que produce el código del agente (no un modelo), así el formato es exactamente el que el agente ve. Se separan por
  página de origen: 90 % entrenamiento, 5 % validación, 5 % prueba.

**Estado (2026-12-01): armado y probado en un lote, sin entrenar todavía.** Lote de 400 ejemplos con el 7B (en 4 bits, `--limite
400`, 36 min): **152 aceptados (38 %)**, 97 de JS, 50 de PHP y 5 de HTML (el CSS con clave es poco y quedó para después del corte).
Rechazos: copia del ejemplo 95, archivo muy corto 57, formato 24, clave 17, falla al correr 14, sintaxis 10, «...» 9, sin cambio 7,
archivo 2. `datos formatear`: 304 ejemplos (272 / 12 / 20), de 1.060 a 1.635 tokens (1.192 de media); la plantilla de Qwen2.5 de
`transformers` los arma igual que el agente.

Calidad, leyendo a mano 20 aceptados al azar: **14 bien**, 4 flojos pero válidos (pasar una función a `var`, una función
`toLocaleStringSupportsLocales` que no usa `toLocaleString`) y 2 mal (`getOrInsert` con una función, que es de
`getOrInsertComputed`). Lo que se vio en los pilotos y ya se filtra: HTML metido en un `.css`, propiedades experimentales,
funciones que no existen (`format()`), siete tareas de la misma página, copias del ejemplo. Lo que queda: el nombre de archivo se
repite (`calculadora.js` para cualquier cosa) y los pedidos casi siempre nombran la función («agregá `slice`…»), que es más fácil
que un pedido real. Antes de entrenar con todo (unas 15.000 páginas con clave, más de un día de GPU) conviene revisar un lote más
grande y decidir si alcanza ese 70 %.

### Para seguir (2026-12-02)

Nada entrenado y el conjunto completo sin generar. Lo que hay en disco: `docsentre/` bajado, `docsentre/datos/ejemplos.jsonl`
(25.780), y el lote de 400 en `tareas.jsonl`, `rechazadas.jsonl` y `{entrenamiento,validacion,prueba}.jsonl`. `datos generar`
sigue donde quedó, así que se puede borrar `tareas.jsonl` y `rechazadas.jsonl` si se cambia el prompt.

Decisión pendiente (es del usuario), antes de generar con todo:

- **A. Mejorar el generador** (`src/datos/generar.rs`): que varíe el nombre de archivo según lo que hace el código (hoy repite
  `calculadora.js`, `index.php`) y que el pedido describa lo que se quiere sin nombrar la función o la propiedad. Después volver a
  correr `--limite 400` y leer 20 a mano, comparando con 14/20 bien.
- **B. Tareas desde los ejemplos con salida** del manual de PHP (3.581 traen la salida esperada): quitar la línea que usa la clave
  y que la tarea sea volver a ponerla; el código es el de la documentación y se verifica corriéndolo y comparando la salida. El
  modelo solo escribe el pedido. Salen menos tareas pero con código confiable.
- **Estado (2026-12-09):** A y B hechas. A: lote de 400 → 130 aceptadas; CSS y HTML (150 pedidos cada uno): HTML dio 40 (descarta sobre
  todo «pedido» y «clave»). B (`datos generar --verificable --limite 200`, solo PHP): 166 aceptadas de 200 pedidas en 611 s; el
  código es el del manual, comprobado con `correr::salida_de`, y `antes` es ese código sin las líneas de la clave. Los descartes de
  B quedan en `rechazadas-verificables.jsonl`, aparte de `rechazadas.jsonl`. Límite visto en una lectura de muestra: los nombres de
  archivo salen algo forzados y algunos pedidos son vagos («agregá las líneas que muestran el valor»); leer 20 a mano antes de entrenar.
- Recomendado: A y B, y entrenar primero el 1.5B (P7) con eso para ver si mejora en el bench de edición antes de generar todo
  (más de un día de GPU) o pasar al 7B.

## Lo aprendido en R5 que vale para P4 y para los datos

- El 7B (Qwen2.5-Coder en 4 bits) **no pide herramientas por su cuenta**: hay que darle el contexto (las definiciones que usa el
  código, como hace `src/revisar/contexto.rs`).
- **Contesta sin mirar** si no se le empieza la respuesta con un análisis (`<analisis>` puesto en el prompt).
- **Verificar con el mismo modelo** sus propias conclusiones no sirve: descarta tanto aciertos como errores.

Un adaptador entrenado con ejemplos que ya tengan ese formato (análisis, llamadas a herramientas, parches) es lo que más puede mejorar
esto. Por eso los datos se arman en el formato del agente.
