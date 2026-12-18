# Escenarios nocturnos (etapa 12)

Recursos de los niveles 16 a 20 derivados de los cinco recortes del ZIP de la etapa 12. Los originales se conservan sin modificaciones en `originals/` (y en `recursos/originales/` con nombres `etapa12-*`); `original-composicion.png` se guarda solo como referencia y no se integra. Cada `level-N/` tiene su fondo de 480×(alto exacto), referencias de 480×640/1280/2560, su configuración, su máscara documentada y sus decoraciones. Las baldosas transparentes están en `shared/`.

| Nivel | Escenario | Recorte | Fondo | Paleta |
|---|---|---|---|---|
| 16 | mar-nocturno | etapa12-mar-nocturno.png | 480×1515 | #050a24 → #28406e |
| 17 | tormenta | etapa12-tormenta.png | 480×1510 | #060a1c → #30465a |
| 18 | rayos | etapa12-rayos.png | 480×1520 | #070620 → #37315f |
| 19 | ultimo-frente | etapa12-ultimo-frente.png | 480×1520 | #080b1c → #354054 |
| 20 | gran-escuadra | etapa12-gran-escuadra.png | 480×1505 | #050718 → #2e3a63 |

## Procesado de los fondos

Antes de escalar se aplica una LUT por canal: `x = 255·(v/255)^0.72`, `x = 1.06·(x−128)+128+5`, y compresión suave `x = 200+0.72·(x−200)` cuando `x > 200`. Es un realce de gamma 0.72 con contraste 1.06 y +5 de sombras: levanta las zonas casi negras sin invertir ni recortar contenido. El dibujo final a 480 px de ancho se hace con `imageSmoothingEnabled = false`; la altura se calcula como `round(909·480/anchoOriginal)`, sin deformar. Las referencias largas repiten la tira con empalme en espejo.

Los recortes son fragmentos de una composición en perspectiva, **no tiles continuos ni cenitales puros**. No se han encontrado lunas dentro de los cinco recortes. Sí aparece una franja horizontal muy brillante junto al borde inferior (fila ~896 de 909); se sustituye por filas vecinas reflejadas para que no quede una línea de horizonte al empalmar. El resto de la perspectiva no puede eliminarse sin inventar arte nuevo: **no se garantiza la ausencia total de horizonte/perspectiva** en el fondo final. Es una limitación de las fuentes, no un arte definitivo.

## Paleta y capas

Azul oscuro, violeta y gris frío (`#050a24`, `#101f47`, `#28406e`; violeta en `rayos`) con luces cálidas (`#ffb46a`) y de advertencia rojas (`#ff5a58`). Las capas siguen el orden de referencia del pedido (15 capas, de `terreno` a `interfaz`), con `iluminacion`, `reflectores`, `lluvia` y `criticos` por encima de las entidades.

## Efectos y baldosas

Lluvia, rayos, reflejos y reflectores son **procedurales y decorativos**, generados por Canvas con la función hash determinista de etapa11 (semilla visual separada de la simulación). No causan daño, no alteran colisiones, IA ni trayectorias, y el motor debe aplicarlos con baja opacidad para no tapar proyectiles. Hay una alternativa de intensidad reducida (`lightning.alternativa`). Las 13 baldosas de `shared/` son dibujo procedural con transparencia real; son recursos de reserva, no arte definitivo. Los sprites de decoración (`roca`, `boya`, `faro`, `plataforma`, `torre`, `radar`, `hangar`, `edificio`, `deposito`, `pista`, `muelle`, `puente`, `luz`, `reflector`, `antena`, `nube`) se documentan en `decorations.json` y no añaden hitboxes.

Las celdas lógicas de `ui/piloto/niveles.js` siguen siendo la máscara de juego; `terrain.json` solo documenta las clases, puntos y la altura exacta del segmento. La continuidad vertical se suaviza alternando el fondo en espejo.

## Pendiente

Faltan láminas cenitales definitivas y una composición continua para los cinco niveles; el horizonte/perspectiva de los recortes no se ha podido eliminar por completo. No se ha introducido luna, jefe ni enemigos en los fondos.
