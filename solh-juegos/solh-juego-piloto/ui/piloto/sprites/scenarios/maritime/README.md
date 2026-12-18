# Escenarios marítimos (etapa 9)

Fondos derivados de las cinco láminas de hlpiloto/9/91.png…95.png, guardadas sin cambios en originals/. Cada level-0n/ tiene su fondo, su definición, su máscara y sus decoraciones. Las baldosas transparentes están en shared/.

| Nivel | Escenario | Lámina | Paleta |
|---|---|---|---|
| 1 | Mar abierto | etapa9-94.png | #0d3c72 → #2b8fc4 |
| 2 | Archipiélago | etapa9-91.png | #0b4c7e → #67d7d2 |
| 3 | Arrecife | etapa9-95.png | #0a587e → #79e0d4 |
| 4 | Bahía de las gaviotas | etapa9-92.png | #123f62 → #4ea7b5 |
| 5 | La fortaleza del mar | etapa9-93.png | #0b2747 → #2f7d9a |

La dirección artística es pixel art de 16 bits en vista superior; no hay horizonte ni enemigos en los fondos. El agua, las nubes y los reflejos se animan por código sin tocar la simulación. Las máscaras lógicas siguen siendo las celdas de ui/piloto/niveles.js: los archivos terrain.json las documentan y los puntos de aparición se validan contra ellas sin mover enemigos.

Pendiente: las láminas AI son fondos opacos, no hojas de sprites con transparencia; por eso las decoraciones independientes se generan como baldosas procedurales. No hay cuadros de espuma por barco ni oleaje costero dedicado: se reutiliza el motor de efectos de la etapa 7. Tampoco hay arte definitivo para el primer jefe (etapa 9 no lo rediseña).
