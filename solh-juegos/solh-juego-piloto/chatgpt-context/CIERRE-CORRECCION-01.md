# Cierre de la corrección 01 · LH Piloto 2.0

**Resultado.** Corregida y validada en Chromium. Se realizaron 66 verificaciones de selección, correspondientes a seis aeronaves por once estados, y se comprobó el contenido de las 271 celdas activas. La corrección preserva la orientación, los anclajes y las reglas de juego.

## Problemas solucionados

- Las cinco hojas compactas se interpretan desde la celda inicial correcta, incluido el rizo que cruza una fila.
- Daño y destrucción de Thunder, Ghost, Viper, Phoenix y Omega usan sus PNG auxiliares. Las cadencias de 8 y 12 pasos mantienen los 16 y 48 pasos de duración respectivamente.
- Classic usa la primera celda de la segunda fila de su hoja extra para reaparecer. El pintor inicia el tiempo de reaparición al ganar invulnerabilidad.
- El selector usa los cuadros propios de descenso cuando están disponibles. Los cinco modelos adicionales tienen cuatro cuadros válidos cada uno.

## Archivos modificados

- Código de dibujo y selección. ui/piloto/sprites.js, ui/piloto/animacion.js y ui/piloto/dibujo-secciones/jugadores.js.
- Generador. herramientas/pintar-aviones.py. La opción --solo-manifiestos permite actualizar coordenadas sin escribir PNG.
- Los seis manifiestos animations.json bajo ui/piloto/sprites/player/lh-*/.
- Prueba de navegador. pruebas/navegador/aviones15.js.
- Informes. chatgpt-context/ANIMATIONS.md, GRAPHIC-ISSUES.md, inventory.json y este cierre.

## Fotogramas utilizables por animación

| Aeronave | Vuelo | Giro izquierdo | Giro derecho | Ascenso | Descenso | Rizo | Disparo | Habilidad | Daño | Destrucción | Reaparición | Total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| LH-01 Classic | 3 | 4 | 4 | 4 | 0 | 8 | 4 | 0 | 3 | 7 | 4 | 41 |
| LH-02 Thunder | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |
| LH-03 Ghost | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |
| LH-04 Viper | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |
| LH-05 Phoenix | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |
| LH-06 Omega | 4 | 4 | 4 | 4 | 4 | 8 | 4 | 4 | 2 | 4 | 4 | 46 |

En Classic, **0 en Descenso** indica que el selector reutiliza el vuelo. **0 en Habilidad** indica que ese modelo carece de habilidad jugable. Las cifras miden celdas seleccionadas, sin sumar efectos ni cuadros de referencia. Los PNG auxiliares reutilizan cuadros preexistentes. Se compararon por SHA-256 los **38 PNG** de las seis aeronaves con el ZIP de auditoría anterior. Todos son idénticos, por lo que el ZIP de cierre carece de PNG de juego modificados.

## Arte faltante y recursos de reserva

| Modelo o alcance | Recurso faltante o pendiente | Recurso que usa el motor |
| --- | --- | --- |
| Classic | Secuencia de descenso bien orientada. Hay cuatro cuadros originales invertidos y cero utilizables para ese estado. | El vuelo normal durante el descenso. |
| Classic | Cuarto cuadro de vuelo limpio, opcional para completar la secuencia original. | Bucle de tres cuadros válidos. |
| Classic | La habilidad no aplica al diseño actual. | El selector conserva el vuelo ante esa señal y el perfil sigue sin habilidad. |
| Los cinco modelos adicionales | Los once estados probados ya tienen cuadros utilizables. Las versiones de habilidad y reaparición son arte derivado existente. | Sus hojas y PNG auxiliares. |
| Las seis aeronaves | La inclinación leve está resuelta gráficamente en Canvas. | Rotación del cuadro de vuelo y dibujo clásico o procedural cuando la hoja falta o se elige la escala clásica. |

## Pruebas automatizadas y capturas

- Node. 12 archivos de pruebas aprobados, cero fallos.
- Chromium. El selector real recorrió todos los cuadros requeridos. La prueba comparó el recorte con los píxeles del PNG en las coordenadas de referencia y comprobó límites, alfa binario y presencia de píxeles visibles. También verificó las cinco habilidades jugables.
- Simulación. La huella SHA-256 se mantuvo en 08d5aa9bdfb70a33b33bb4a1a6ed6a5732d22dc2c64183d7407af270602b1a2d.
- Capturas. Se inspeccionaron seis tiras de Chromium y un mosaico de 66 estados. El pintor de partida resolvió el estado y el cuadro en cada celda del mosaico. Los PNG contienen múltiples colores y muestran el terreno junto con el avión.
- Evidencia incluida en el ZIP. capturas/seis-aeronaves.png, las seis tiras individuales y resultados/chromium.json.

## Pendientes

La validación de esta corrección se hizo en Chromium. Queda pendiente la revisión manual en WebKitGTK/SOLH y el arte de descenso de Classic. Las cifras de rendimiento de la prueba son locales. No se publicó ni se desplegó el proyecto.
