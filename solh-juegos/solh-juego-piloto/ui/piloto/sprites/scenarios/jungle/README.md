# Escenarios selváticos (etapa 10)

Fondos de los niveles 6 a 10 derivados de las láminas disponibles en hlpiloto/10/, más dos texturas cenitales de agua para los niveles 6 y 10. Las láminas originales se conservan sin cambios en originals/. Cada level-N/ tiene su fondo de 480×640, referencias de 480×1280 y 480×2560, su definición, su máscara y sus decoraciones. Las baldosas transparentes están en shared/.

| Nivel | Escenario | Lámina | Paleta |
|---|---|---|---|
| 6 | Costa verde | agua esmeralda, arte nuevo | #0c5f78 → #6fd4bd |
| 7 | Selva espesa | 101.png | #0a3b2c → #53a85f |
| 8 | Río ancho | 102.png | #0a4f72 → #67c5d5 |
| 9 | Manglar | 103.png | #0a3a36 → #3f9a82 |
| 10 | El coloso de la selva | agua azul pizarra, arte nuevo | #263a2c → #82925c |

La dirección artística es pixel art de 16 bits en vista superior; no hay horizonte, textos ni enemigos en los fondos. El agua, las cascadas, las hojas y la niebla se animan por código sin tocar la simulación. Las máscaras lógicas siguen siendo las celdas de ui/piloto/niveles.js: los archivos terrain.json las documentan y los puntos de aparición se validan contra ellas sin mover enemigos.

Los fondos nuevos de 6 y 10 se generaron con ImageGen: «agua esmeralda tropical con ondas suaves» y «embalse azul pizarra con ondas largas», respectivamente. Ambos son cenitales, en pixel art de bajo contraste, sin costa, construcciones, barcos, espuma brillante ni horizonte. El motor dibuja la costa y la base por separado; así no se duplican ni se confunden con objetivos. Si falta la textura, se dibuja el gradiente de reserva. Los archivos de `originals/` y las referencias largas se conservaron.

Pendiente: revisar el desplazamiento y el contraste en SOLH. `extra-cascadas.png` se conserva como referencia, pero no se integra al fondo por ser opaca; las cascadas visibles salen de `shared/waterfalls.png`. Las copas se dibujan antes de las entidades para que no tapen enemigos ni proyectiles.
