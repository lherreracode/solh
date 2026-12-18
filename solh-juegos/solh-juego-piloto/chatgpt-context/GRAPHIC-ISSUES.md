# Problemas gráficos

## Resuelto · Selección de fotogramas de las aeronaves

El defecto se debía a la lectura de atlas compactos como si hubiera una fila independiente para cada estado. Los manifiestos ahora declaran la celda inicial y el lector sigue la anchura de la imagen. Daño y destrucción usan los PNG auxiliares existentes en los cinco aviones adicionales. Classic recuperó la reaparición de la primera celda de la segunda fila. El contador visual de reaparición comienza con la invulnerabilidad.

Se ejercitaron 66 combinaciones de aeronave y estado en Chromium. El descenso de Classic usa vuelo normal, sus cuatro celdas originales siguen invertidas y su habilidad es un caso no aplicable. Sigue excluido el cuarto cuadro defectuoso de vuelo. Las seis aeronaves conservan la inclinación leve procedural. [Cierre y evidencia](CIERRE-CORRECCION-01.md)

## Integrado · Arte marítimo ampliado

Chromium comprobó los 83 recortes nuevos y los 59 de la base. Los impactos de babor, estribor y centro ya se distinguen por el punto de impacto en el casco; una chispa breve encima del casco mejora su lectura sin modificar hitboxes. Se añadieron poses de propulsión, hundimiento, giro original del destructor, periscopio y preparación de inmersión. La revisión manual de contraste y transiciones en SOLH/WebKitGTK sobre Wayland queda abierta.

La lámina anterior comprimía trece estados en una tira horizontal. La galería de revisión ahora usa cuatro columnas y recortes centrados en cada embarcación; es un cambio de evidencia, no de escala en la partida.

## Medio · Siluetas y estados

- En caza de ataque y experimental se repiten alas y marcas parecidas a tamaño de juego. El nocturno sí tiene hoja activa. Los dos bombarderos nuevos tienen sprites propios y el Titán tiene estados de vuelo, giro, daño, carga y destrucción.
- Los bombarderos Clásico y Pesado muestran dos motores visibles, frente a los cuatro del encargo. Las cuatro hojas originales tienen hélices fijas.
- En los jefes pueden coexistir arte incorporado y piezas dinámicas. Poseidón ya separa parte de su cubierta. Las transformaciones restantes necesitan poses propias y revisión de sus anclas durante las fases.
- Niveles 6 y 10 usan agua y terreno procedurales diferenciados. Los fondos nocturnos se derivan de composiciones en perspectiva, con horizontes y espuma brillante. Revisar proyectiles y contrastes en el visor.

## Limitación de evidencia visual del menú

Las 22 capturas históricas `interfaz16-*.png` son de un solo color. La integración DOM pasó y una revisión previa con capturas de navegador sí mostró el menú real. El rasterizador histórico no aporta evidencia visual del menú, hangar o HUD. Usar capturas del navegador, incluida una ventana de 320 × 480.
