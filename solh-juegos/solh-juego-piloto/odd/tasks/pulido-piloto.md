# Pulido de LH Piloto
Rama: `feat/pulido-piloto` · Entrega: `ask-on-risk` · Pruebas: `node --test pruebas/*.test.js`.
Previsión: ~350 líneas de código, pruebas y documentación, más recursos binarios.

## Specs
- S1–S3 — «sustituir los fondos provisionales de los niveles 6 y 10, mejorar los sprites pendientes y reemplazar los bucles de audio de prueba.»

- S4 — «termina todo el punto 3»: cerrar los recursos visuales que siguen provisionales y producir/mezclar la música y los efectos restantes, preservando la simulación y sin publicar.

## Tasks
- T1 · S1 (fondos) · inline · commit `2f66818`; RED y GREEN observados; revisión visual en SOLH pendiente.
- T2 · S2 (sprites) · parcial; fichas en `dbce2da`; Poseidón en `0f6e0dc`; daño crítico de Coloso, Anubis y Omega en `84d5b74`; minijefes regenerados; verificación estructural independiente aprobada, prueba visual en SOLH pendiente.
- T3 · S3 (audio) · commit `c409506`; escucha en SOLH pendiente.

- T4 · S4 · delegado · parcial: atlas de burbujas integrado; faltan cinco hojas de efectos y arte definitivo donde aún se usan reservas.
- T5 · S4 · delegado · producción y pruebas técnicas completadas; escucha humana en SOLH pendiente.

## Log
- L1: hace el punto 4
- Las correcciones previas del nivel 1 y el HUD quedaron sin commit; no se incorporarán a los commits de este pulido.
- Engram no está disponible; espejo pendiente.
- T1: los dos PNG de 480×640 son texturas cenitales, sin entidades pintadas. El render conserva el gradiente de reserva y el oleaje suave. Las dos pruebas enfocadas pasaron. El commit quedó bloqueado porque Git no tiene identidad de autor configurada.
- T2: ImageGen produjo las dos fichas nuevas; PNG de 32×32 con alfa, reserva procedural conservada y carga comprobada de las 16 hojas y la recogida. No hay validación en el visor.
- L2: «si» — autorizado el modelo alternativo para las dos unidades independientes. La comprobación en el visor aislado sigue impedida por XWayland: `/tmp/.X11-unix not owned by root or us`.
- T3: 14 WAV sintéticos periódicos nuevos. Pruebas de unión, diferencias entre sonidos, conservación de efectos puntuales y ciclo de vida: pasan; falta escucha humana.
- T2: Poseidón abre las placas y el cañón se despliega por separado. La comprobación independiente detectó un cañón fantasma tras destruirlo; se corrigió y verificó con una prueba de composición. Pasaron los 14 archivos de pruebas. El generador Python requiere Pillow, no disponible aquí; los PNG equivalentes se comprobaron por píxeles.
- L3: «segui» — pulir los tres jefes principales restantes y las cuatro familias de minijefes en superficies disjuntas.
- T2: 16 minijefes × 10 estados renovados. Se preservan dimensiones, anclas, definiciones y centros de los 82 componentes. La regeneración es determinista y las pruebas de los 14 archivos pasan. Falta revisión en el visor real.
- L4: «termina todo el punto 3». El audio y el arte restante tienen superficies independientes. Espejo Engram pendiente.
- T4: animación de burbujas con alfa real integrada en la explosión submarina; prueba enfocada aprobada. Se rechazaron cinco hojas por halos, transparencia o desenfoque.
- T5: 15 pistas y 66 efectos producidos; 14 bucles conservados. La verificación independiente detectó saltos de fase; se corrigieron y la comprobación enfocada e independiente pasó. Falta escuchar y ajustar en SOLH.
