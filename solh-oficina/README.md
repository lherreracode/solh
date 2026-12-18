# solh-oficina

**Documentos** (DOCX; importa DOC) y **Hojas** (XLSX; importa XLS y ODS) para **SOLH**, sobre un motor propio en Rust que conserva byte a byte lo que no entiende: paquetes OOXML, fórmulas con recálculo, formatos, gráficos, encabezados, imágenes, importar y exportar CSV y exportar a PDF (con WebKitGTK).

Es un proyecto **independiente** de `solh/`, pero **solo funciona dentro de SOLH**. Cada editor se instala desde la **Tienda** con su propio paquete.

| Paquete | Contenido |
|---|---|
| [`solh-documentos`](solh-documentos/) | Interfaz y manifiesto de Documentos |
| [`solh-hojas`](solh-hojas/) | Interfaz y manifiesto de Hojas |
| `solh-oficina-motor` | Binario `/usr/bin/solh-oficina`, servicio y recursos compartidos. Depende de `chromium`, `fonts-dejavu-core` y `hunspell-es`. |
| `solh-oficina` | Paquete de transición que conserva ambos editores al actualizar una instalación anterior. |

En el espacio de trabajo, `solh-documentos/` y `solh-hojas/` son repositorios Git separados dentro de `solh-oficina/`. Clonar solo el repositorio del motor no trae los editores; para compilar el motor se necesita el checkout de Hojas, que aporta el código de gráficos.

## Cómo funciona

`solhd` valida el token y el origen y le pasa `/api/oficina/*` al servicio por un socket privado (`solh-oficina.sock` para ambos editores). Los archivos de terceros nunca se procesan en el servicio: lo hace un **ayudante** (este mismo binario con `--ayudante oficina …`) con memoria y tiempo limitados, así que un archivo hostil mata al ayudante y no al servicio. Las vistas previas en PDF y las imágenes de un documento viajan por el socket en base64 y `solhd` solo las entrega con un tipo de una lista cerrada. El servicio no se apaga mientras haya un libro abierto en un ayudante persistente; si no, tras 10 minutos sin uso.

El manifiesto del motor declara una ruta de módulo sin archivo para que `solhd` registre el servicio sin mostrar otra aplicación en el menú.

## Verificar

```bash
./scripts/verificar-oficina.sh   # 172 pruebas de Rust (motor + servicio) y las comprobaciones de Node: fuentes, anchos, gráficos, vista previa, series, bloqueo, borradores y ODT
../construir-deb.sh oficina-motor documentos hojas oficina base  # construye los paquetes y actualiza el índice local
```

`PLAN-OFICINA.md` describe el diseño del motor. En `docs/` están la ayuda de usuario y los atajos (`AYUDA.md`), la tabla de compatibilidad por formato (`COMPATIBILIDAD.md`), el cronograma con el registro de riesgos (`CRONOGRAMA-Y-RIESGOS.md`) la ficha del corpus de pruebas (`CORPUS.md`) las mejoras pendientes con su plan por tandas (`MEJORAS-PENDIENTES.md`), la comparación de Hojas con PlanMaker (`MEJORAS-PLANMAKER.md`), el plan de Presentaciones (`MEJORAS-PRESENTACIONES.md`) y la lista de funciones que faltan (`FUNCIONES-FALTANTES.md`). Documentos abre además ODT (primer tramo: edita el texto de párrafos sin formato interno). La vista previa de PDF se abre con el visor que el sistema asocia al formato.
