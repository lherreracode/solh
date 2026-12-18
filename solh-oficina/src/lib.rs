//! Motor de ofimática de SOLH. Todo lo que toca archivos de terceros pasa por aquí y se prueba con `cargo test`, sin escritorio.
//!
//! - `paquete`: paquetes OOXML (ZIP) leídos con límites y reescritos sin tocar lo que no se entiende.
//! - `guardado`: escritura atómica y «guardar copia» sin pisar nada.
//! - `documento`: DOCX (texto por párrafos; edición que conserva el resto de las partes y del XML byte a byte).
//! - `bloqueo`: detecta si LibreOffice, Word u otra suite tienen abierto el archivo (sus archivos `.~lock.*#` y `~$*`), para avisar antes de pisarlo.
//! - `odt`: ODT (OpenDocument Texto): primer tramo de la etapa 3, texto de los párrafos sin formato interno, conservando el resto del archivo.
//! - `cabecera`: encabezados y pies de página, con sus partes, relaciones y repetición en el PDF.
//! - `hoja`: XLSX (lectura de hojas y celdas); `formula` y `calculo`: motor de fórmulas y recálculo; `escribir_hoja`: guardado de celdas sin tocar el resto del archivo.
//! - `condicionales_hoja`: formatos condicionales del archivo (expresión, celda es, texto, repetidos, mejores, escalas de color), evaluados para mostrarlos.
//! - `estilos_hoja`: formato visual de las celdas (relleno, fuente, alineación, bordes, combinadas), solo lectura, para mostrarlo.
//! - `vista_hoja`: paneles congelados y anchos de columna de una hoja, editando solo esas dos partes del XML.
//! - `nuevo`: archivos nuevos desde plantillas (XLSX y DOCX armados desde cero con las partes mínimas).
//! - `imprimir_hoja`: una hoja como HTML imprimible (formatos, rellenos, anchos y filas fijas como en pantalla) para generar el PDF.
//! - `csv`: texto delimitado para importar y exportar Hojas, con BOM, separadores y límites.
//! - `fuentes`: sustitución de fuentes de documentos por las que trae la imagen, igual en pantalla y en PDF.
pub mod bloqueo;
pub mod cabecera;
pub mod calculo;
pub mod condicionales_hoja;
pub mod csv;
pub mod documento;
pub mod escribir_hoja;
pub mod estilos_hoja;
pub mod formula;
pub mod fuentes;
pub mod grafico;
pub mod guardado;
pub mod hoja;
pub mod html;
pub mod imagen;
pub mod importar;
pub mod imprimir_hoja;
pub mod lista;
pub mod nuevo;
pub mod odt;
pub mod ordenar;
pub mod paquete;
pub mod tabla;
pub mod vista_hoja;

pub type R<T> = Result<T, String>;
pub mod formato_numero;
