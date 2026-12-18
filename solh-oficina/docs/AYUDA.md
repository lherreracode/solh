# Ayuda de Documentos y Hojas

Dos aplicaciones del escritorio de SOLH: **Documentos** (archivos DOCX) y **Hojas** (archivos XLSX). Funcionan sin conexión. Al iniciar sin archivo muestran **Nuevo…** (con plantillas) y **Abrir…**; abrir un `.docx` o un `.xlsx` desde **Archivos** elige la aplicación por la extensión.

## Archivos XLS, ODS y DOC (importados)

Hojas abre libros **XLS** (Excel 97-2003) y **ODS** (LibreOffice), y Documentos abre documentos **DOC** (Word 97-2003). Se importan los **datos**: de una hoja, los valores de las celdas (las fechas se ven como fechas); de un documento, el texto de los párrafos. El formato, las fórmulas, las imágenes y los gráficos no se traen. Puedes editar lo importado, y al guardar se crea una **copia** en XLSX o DOCX junto al original, que nunca se modifica; desde ahí sigues trabajando en la copia.

## Archivos ODT (primer soporte)

Documentos también abre archivos **ODT** (LibreOffice y compatibles). Por ahora se edita **solo el texto** de los párrafos y títulos que no tienen formato interno; los que tienen negrita u otro formato dentro, vínculos, notas o imágenes **se muestran pero no se editan** (se conservan intactos al guardar). No hay todavía formato, listas, tablas editables ni vista previa de PDF para ODT. Detalle en `COMPATIBILIDAD.md`.

## Qué pasa con tu archivo

- **Lo que no se entiende no se destruye.** Al guardar solo se cambian las partes que el programa entiende; el resto del archivo queda byte a byte igual. Si algo no se puede conservar, se abre en solo lectura o se ofrece guardar una copia, con el motivo.
- **Guardar** (Ctrl+S) reemplaza el archivo de forma atómica: si el equipo se apaga a mitad, el original queda intacto. **Guardar copia…** nunca pisa nada.
- **Si otro programa cambió el archivo** desde que lo abriste, no se pisa: se ofrece guardar una copia.
- **Si LibreOffice, Word u otra suite lo tiene abierto** (se detecta por su archivo de bloqueo, `.~lock.NOMBRE#` o `~$NOMBRE`), la barra lo avisa al abrir y, al guardar encima, pregunta: *Guardar copia…* (recomendado), *Guardar de todos modos* o *Cancelar*. El aviso puede ser viejo si el otro programa se cerró mal.
- **Macros y vínculos externos** nunca se ejecutan ni se descargan; se conservan.
- **Borradores:** lo que no guardaste se recuerda en este equipo. Al volver a abrir el archivo, si no cambió, se ofrece **Recuperar**. Un borrador de una versión anterior de SOLH se convierte solo.

## Vista previa e impresión (PDF)

**Vista previa** y **Guardar PDF…** generan el PDF con lo que ves en pantalla, incluidos los cambios sin guardar. La vista previa se abre en una ventana del visor de PDF de SOLH. En Hojas puedes elegir hoja activa o todas, selección, orientación, ajuste al ancho, cuadrícula y encabezados; las filas congeladas se repiten en cada página y **los gráficos salen debajo de la tabla de su hoja** (si imprimes solo una selección, no se incluyen).

## Atajos de Documentos

| Atajo | Acción |
| --- | --- |
| Ctrl+S | Guardar |
| Ctrl+B / Ctrl+I / Ctrl+U | Negrita / cursiva / subrayado |
| Ctrl+F / Ctrl+H | Buscar / buscar y reemplazar |
| Ctrl+Z / Ctrl+Y (o Ctrl+Mayús+Z) | Deshacer / rehacer (hasta el último guardado) |
| Intro | Divide el párrafo; continúa una lista |
| Retroceso al inicio / Supr al final | Une con el párrafo anterior / siguiente |
| Tab / Mayús+Tab | En listas, cambia de nivel; en tablas, pasa a la celda siguiente / anterior (en la última agrega una fila) |
| Supr (con una imagen seleccionada) | Quita la imagen |
| Esc | Cierra la búsqueda o la vista previa |

## Atajos de Hojas

| Atajo | Acción |
| --- | --- |
| Flechas · Ctrl+flechas | Mover una celda · saltar al borde del bloque |
| Mayús+flechas · Ctrl+Mayús+flechas | Extender la selección · hasta el borde del bloque |
| Re Pág / Av Pág · Ctrl+Inicio / Ctrl+Fin | Una página arriba/abajo · primera/última celda |
| Ctrl+A | Seleccionar todo |
| Escribir · F2 · doble clic | Reemplazar el contenido · editar la celda |
| Intro / Tab / Esc | Confirmar y bajar / confirmar y avanzar / cancelar la edición |
| Supr o Retroceso | Borrar el contenido de la selección |
| Ctrl+C / Ctrl+X / Ctrl+V | Copiar / cortar / pegar (las fórmulas desplazan sus referencias; el texto de afuera se pega como tabla) |
| Ctrl+D / Ctrl+R | Rellenar hacia abajo / hacia la derecha |
| Ctrl+Z / Ctrl+Y | Deshacer / rehacer |
| Ctrl+S | Guardar |

**Controlador de relleno** (el cuadrito en la esquina de la selección): arrastrarlo repite el patrón y, si la tira son **dos o más números** escritos a mano, **continúa la serie** (1, 2 → 3, 4, 5; 10, 8 → 6, 4, 2) con la misma tendencia lineal que Excel. Con fórmulas, texto o una sola celda se repite el contenido, desplazando las referencias.

## Fórmulas

Se escriben con nombres en español y `;` como separador (`=SUMA(A1:A5)`, `=SI(B2>0;"sí";"no")`, `=BUSCARV(…)`); en el archivo quedan en la forma estándar. Hay 53 funciones (suma, promedio, condicionales, búsqueda, texto y fechas). Una función que no está en la lista da `#NAME?` y, si el archivo traía un valor guardado, se conserva ese valor. Los decimales dentro de una fórmula se escriben con punto (`=A1*1.5`). No se soportan tablas dinámicas ni matrices de varias celdas.

## Límites conocidos

- La paginación del PDF la decide WebKitGTK y puede caer distinta que en Word, sobre todo con tablas largas; una fuente que falta en el equipo se sustituye por una parecida.
- Las tablas con celdas combinadas se editan por dentro, pero no admiten agregar ni quitar filas o columnas.
- Encabezados y pies: solo se respeta la referencia `default` de la última sección.
- Hojas: el relleno de color se guarda como regla condicional (no se mueve al ordenar ni al pegar); deshacer en un libro de 500.000 celdas tarda unos 3 s.

## Accesibilidad

Todo se puede hacer con teclado; los diálogos y los avisos usan texto accesible (`role`, `aria-label`); la selección se distingue por borde además de color y la interfaz respeta la escala del escritorio. No hay una auditoría formal contra un nivel declarado: queda pendiente (ver `PLAN-OFICINA.md`).
