# Fotogramas marítimos · Corrección 02

Se inspeccionaron las seis láminas del ZIP. Corbeta se entrega en dos variantes; la alternativa queda como referencia para conservar proporciones coherentes. El destructor usa su hoja histórica. Las tablas enumeran los cuadros integrados y su recorte en coordenadas originales exclusivas x0, y0, x1, y1. El ancla es 64,64 en celdas de 128. Los FPS se calculan con 60 pasos por segundo.

## N-01 Lancha patrullera

| Estado | Cuadros | Posiciones originales xyxy | Pasos/cuadro | FPS | Reproducción |
| --- | --- | --- | --- | --- | --- |
| Navegación | 3 | 56,10,192,346<br>706,14,834,340<br>1344,10,1470,338 | 7 | 8.571 | continua |
| Babor | 2 | 244,16,434,334<br>442,18,660,312 | 7 | 8.571 | continua |
| Estribor | 2 | 882,26,1096,312<br>1100,18,1278,332 | 7 | 8.571 | continua |
| Daño por vida | 2 | 259,378,361,691<br>487,382,589,695 | por estado | — | por evento |
| Destrucción | 1 | 1286,360,1512,708 | 10 | 6.0 | por evento |

## N-02 Lancha torpedera

| Estado | Cuadros | Posiciones originales xyxy | Pasos/cuadro | FPS | Reproducción |
| --- | --- | --- | --- | --- | --- |
| Navegación | 2 | 30,8,166,332<br>1364,6,1526,332 | 7 | 8.571 | continua |
| Babor | 2 | 196,16,348,330<br>382,16,556,330 | 7 | 8.571 | continua |
| Estribor | 2 | 968,10,1156,334<br>1168,12,1352,332 | 7 | 8.571 | continua |
| Daño por vida | 2 | 367,351,485,645<br>863,349,981,643 | por estado | — | por evento |
| Destrucción | 1 | 1196,686,1514,1000 | 10 | 6.0 | por evento |

## N-03 Corbeta

| Estado | Cuadros | Posiciones originales xyxy | Pasos/cuadro | FPS | Reproducción |
| --- | --- | --- | --- | --- | --- |
| Navegación | 2 | 304,20,452,312<br>764,20,914,316 | 7 | 8.571 | continua |
| Babor | 1 | 512,22,688,302 | 7 | 8.571 | continua |
| Estribor | 2 | 988,18,1166,306<br>1234,18,1430,306 | 7 | 8.571 | continua |
| Daño por vida | 2 | 442,402,539,674<br>664,398,761,670 | por estado | — | por evento |
| Destrucción | 1 | 804,698,1120,1012 | 10 | 6.0 | por evento |

## N-04 Submarino

| Estado | Cuadros | Posiciones originales xyxy | Pasos/cuadro | FPS | Reproducción |
| --- | --- | --- | --- | --- | --- |
| Navegación | 3 | 34,12,150,204<br>186,12,310,206<br>338,10,456,210 | 7 | 8.571 | continua |
| Emergencia | 3 | 42,421,138,600<br>200,425,296,604<br>350,425,446,604 | 12 | 5.0 | por evento |
| Inmersión | 3 | 42,225,138,404<br>200,225,296,404<br>350,225,446,404 | 12 | 5.0 | por evento |
| Daño por vida | 2 | 340,633,436,812<br>1110,633,1206,812 | por estado | — | por evento |
| Destrucción | 1 | 500,824,718,1022 | 10 | 6.0 | por evento |

## N-05 Destructor

| Estado | Cuadros | Posiciones originales xyxy | Pasos/cuadro | FPS | Reproducción |
| --- | --- | --- | --- | --- | --- |
| Navegación | 2 | 28,811,129,1008<br>159,812,256,1008 | 6 | 10.0 | continua |
| Giro a babor | 3 | 284,812,382,1007<br>406,816,522,994<br>536,816,650,988 | por estado | — | por evento |
| Disparo | 1 | 661,797,758,1006 | por estado | — | por evento |
| Daño por vida | 2 | 912,797,1022,1006<br>1026,800,1133,993 | por estado | — | por evento |
| Destrucción | 3 | 1133,804,1247,986<br>1253,832,1394,967<br>1394,822,1520,950 | 10 | 6.0 | por evento |

## N-06 Crucero blindado

| Estado | Cuadros | Posiciones originales xyxy | Pasos/cuadro | FPS | Reproducción |
| --- | --- | --- | --- | --- | --- |
| Navegación | 2 | 276,8,386,258<br>424,4,550,258 | 7 | 8.571 | continua |
| Babor | 2 | 1018,0,1176,256<br>1172,0,1320,260 | 7 | 8.571 | continua |
| Estribor | 2 | 710,0,856,254<br>866,0,1026,260 | 7 | 8.571 | continua |
| Daño por vida | 2 | 759,277,837,543<br>1073,277,1151,543 | por estado | — | por evento |
| Destrucción | 1 | 1282,562,1508,884 | 10 | 6.0 | por evento |

Los giros espejados, el estilo sumergido, las ondas, la espuma y el hundimiento de reserva aportan cero originales adicionales. Los detalles de alfa, dimensiones de caja visible, anclas y huellas por celda están en maritime-animations.json.

## Ampliación confirmada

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

| Modelo | Estado nuevo | Cuadros | Pasos/cuadro | Archivo |
| --- | --- | --- | --- | --- |
| N-01 Lancha patrullera | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | critico | 1 | — | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-01 Lancha patrullera | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/patrol-boat/ampliacion-patrol-boat.png |
| N-02 Lancha torpedera | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | critico | 1 | — | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-02 Lancha torpedera | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/torpedo-boat/ampliacion-torpedo-boat.png |
| N-03 Corbeta | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | critico | 1 | — | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-03 Corbeta | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/corvette/ampliacion-corvette.png |
| N-04 Submarino | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | critico | 1 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/submarine/ampliacion-submarine.png |
| N-04 Submarino | preparando | 3 | — | ui/piloto/sprites/enemies/naval/submarine/ampliacion-transiciones.png |
| N-04 Submarino | preparandoInmersion | 3 | 8 | ui/piloto/sprites/enemies/naval/submarine/ampliacion-transiciones.png |
| N-05 Destructor | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | critico | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | hundimiento | 4 | 24 | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-05 Destructor | derecha | 1 | — | ui/piloto/sprites/enemies/naval/destroyer/ampliacion-destroyer.png |
| N-06 Crucero blindado | impactoBabor | 1 | — | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | impactoEstribor | 1 | — | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | impactoCentro | 1 | — | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | critico | 1 | — | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | propulsion | 3 | 9 | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| N-06 Crucero blindado | hundimiento | 5 | 24 | ui/piloto/sprites/enemies/naval/cruiser/ampliacion-cruiser.png |
| Efectos marítimos | estela | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |
| Efectos marítimos | espuma | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |
| Efectos marítimos | burbujas | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |
| Efectos marítimos | ondas | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |
| Efectos marítimos | restos | 1 | — | ui/piloto/sprites/enemies/naval/effects/ampliacion-efectos.png |

Las coordenadas, anclas y firmas de los 83 recortes nuevos están en maritime-animations.json.
