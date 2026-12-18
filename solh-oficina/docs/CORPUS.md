# Ficha del corpus de pruebas

El plan exige, por cada archivo de terceros usado en las pruebas: **procedencia**, **SHA-256** y **autorización de uso**. Estado al 22/11/2026.

**Los archivos del corpus no están en este repositorio**: viven en la VM de referencia (y los generados con LibreOffice/Excel, en carpetas de trabajo). Por eso esta ficha **no inventa** huellas ni autorizaciones: lista lo que el plan documenta y deja explícito qué falta confirmar. Una fila se da por completa cuando sus tres datos están escritos y alguien con acceso al archivo los verificó.

## Cómo completar una fila

```bash
sha256sum Informe.docx Presupuesto.xlsx Memorando-Word.docx Presupuesto-Excel.xlsx   # SHA-256 (ejecutar donde están los archivos)
```

La procedencia es *quién lo creó y con qué programa*; la autorización es *quién lo permitió y para qué* (solo pruebas internas, sin redistribuir). Un archivo sin autorización escrita **no se publica** ni se sube al repositorio.

## Archivos conocidos

| Archivo | Tamaño / contenido (según el plan) | Procedencia (según el plan) | SHA-256 | Autorización de uso |
| --- | --- | --- | --- | --- |
| `Informe.docx` | 320 párrafos | El plan no dice con qué programa se creó: **confirmar** | pendiente | Propio del proyecto: confirmar |
| `Presupuesto.xlsx` | 10.000 filas × 10 columnas, 315 KB | Generado fuera de SOLH para las pruebas; el plan no dice con qué programa: **confirmar** | pendiente | Propio del proyecto: confirmar |
| `Memorando-Word.docx` | Word, 29 partes, 2,6 MB, 180 párrafos | Hecho con **Microsoft Office** | pendiente | **Pendiente de confirmar con quien lo creó** |
| `Presupuesto-Excel.xlsx` | Excel, 31 partes, 53 KB, 16 hojas, 1.201 fórmulas | Hecho con **Microsoft Office** | pendiente | **Pendiente de confirmar con quien lo creó** |
| Cuatro libros reales hechos con Excel (29 a 9.950 fórmulas) | Validación del motor de fórmulas | Hechos por personas con Excel | pendiente (4 archivos) | **Pendiente: sin confirmación de quién los cedió** |
| Libros de 769 a 600.010 celdas (11 en total) | Equivalencia del lector y del escritor | Excel, LibreOffice o a mano | pendiente (11 archivos) | Mezcla: confirmar archivo por archivo |
| Archivo de 54 fórmulas | Aritmética, lógicas, búsquedas, errores | Generado con LibreOffice | pendiente | Propio del proyecto: confirmar |
| DOCX de 8 y 71 páginas, y documentos de 4, 7 y 27 páginas | Mediciones y comparación de PDF | Generados con LibreOffice | pendiente | Propio del proyecto: confirmar |
| Archivos hostiles (bomba ZIP de 600 MiB, 20.100 partes, XXE, `../` en un nombre de parte) | Pruebas de seguridad | Construidos para las pruebas | no aplica (se generan en la prueba) | Propio del proyecto |
| FreeOffice 2024 build 1238 | Solo como **referencia de interoperabilidad** | Copia local del paquete de SoftMaker | no aplica | Se usó para probar; **no se instaló en la imagen ni se redistribuyó** |

## Regla para archivos nuevos

Antes de agregar un archivo de terceros al corpus: (1) anota quién lo creó y con qué programa, (2) pide permiso por escrito para usarlo en pruebas internas, (3) calcula su SHA-256 y escríbelo aquí, (4) guárdalo fuera del repositorio. Los archivos que genera una prueba (como los hostiles) no necesitan ficha: su receta está en el código.
