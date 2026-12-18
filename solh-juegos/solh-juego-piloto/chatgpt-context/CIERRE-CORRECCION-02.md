# Corrección 02 · Ampliación marítima

**83 cuadros generados e integrados.** El inventario pasa a **142 cuadros activos**. Se preservaron byte por byte los atlas y manifiestos marítimos anteriores y los seis manifiestos de aeronaves de la corrección 01.

| Hoja | Cuadros de base | Nuevos | Total |
| --- | --- | --- | --- |
| N-01 Lancha patrullera | 10 | 12 | 22 |
| N-02 Lancha torpedera | 9 | 12 | 21 |
| N-03 Corbeta | 8 | 12 | 20 |
| N-04 Submarino | 12 | 12 | 24 |
| N-05 Destructor | 11 | 12 | 23 |
| N-06 Crucero blindado | 9 | 12 | 21 |
| Transiciones del submarino | 0 | 6 | 6 |
| Efectos marítimos | 0 | 5 | 5 |
| Total | 59 | 83 | 142 |

- Las seis embarcaciones ganaron tres impactos localizados, una pose crítica, tres poses de avería y secuencias de hundimiento. El destructor ganó un giro original a estribor y su hundimiento usa cuatro poses.
- El submarino usa tres cuadros para el periscopio y tres para preparar la inmersión, junto con la emergencia e inmersión que ya estaban integradas.
- El motor dibuja los cinco efectos nuevos en capas independientes. Los cambios conservan las hitboxes, los tiempos, la vulnerabilidad y las reglas de juego.
- Node aprobó 12 archivos. Chromium recorrió 142 celdas y comprobó alfa, unicidad de las 83 nuevas, selección, hundimiento y uso de los cinco efectos. La huella SHA-256 coincide con la de referencia.

Las ocho láminas originales de esta ampliación y los prompts usados quedan en recursos/originales/maritimos/ampliacion/. Los anclajes y recortes exactos están en maritime-animations.json.

Falta la revisión manual en WebKitGTK/SOLH. La corrección 03 sigue en espera. No se publicó ni desplegó el proyecto.
