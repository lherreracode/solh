// Dibujo — cinemática de jefe y efectos del jugador.
// Lo que esta sección necesita de la ventana (estado, nodos y lo que definen las otras secciones) llega en `CTXP`.

export function crearEfectosJugador(CTXP) {
  // ---------------------------------------------------------------- efectos (etapa 7)

  /** Destrucción de un jefe o minijefe: la simulación hace su secuencia (explosiones cada 6 pasos); el dibujo agrega intensidad creciente. */
  function cinematicaJefe(j) {
    const b = j.jefe;
    const S14 = b.def14?.destruccion;
    const total = S14 ? S14.pasos.length * S14.duracion : 130;
    const k = Math.min(1, b.muriendo / total);
    if (b.muriendo === 1) { CTXP.P.luz(b.x, b.y, 50, 'blanca', 12, 1); CTXP.P.sacudir(1.5); }
    if (S14) {
      // Etapa 14: la secuencia declarada por el jefe marca el ritmo de la cinemática; el color recuerda su capítulo.
      const color = { mar: 'azul', desierto: 'dorada', noche: 'blanca' }[b.def14.capitulo] ?? 'fuego';
      if (b.estado === 'destruccion' && b.estadoT % S14.duracion === 0) {
        CTXP.P.luz(b.x, b.y, 26 + k * 46, color, 10, 0.5 + k * 0.5);
        CTXP.P.sacudir(0.8 + k * 1.6);
      }
      if (b.estado === 'recompensa' && b.estadoT === 1) CTXP.P.emitir('estrellas', b.x, b.y, { cantidad: 8 + Math.round(k * 6) });
      return;
    }
    // Componentes que quedaban: se desprenden y estallan en orden.
    (b.componentes ?? []).forEach((c, i) => { if (b.muriendo === 12 + i * 16) { CTXP.P.explotar('mediana', b.x + c.dx, b.y + c.dy); CTXP.P.emitir('alas', b.x + c.dx, b.y + c.dy); } });
    if (b.muriendo % 4 === 0) { CTXP.P.emitir('fuego', b.x + (((b.muriendo * 37) % 21) - 10) * (b.w / 20), b.y + (((b.muriendo * 53) % 13) - 6), { cantidad: 1 + Math.round(k * 3) }); CTXP.P.emitir('humoNegro', b.x, b.y, { cantidad: 1 }); }
    if (b.muriendo % 10 === 0) { CTXP.P.luz(b.x, b.y, 30 + k * 40, 'fuego', 10, 0.5 + k * 0.5); CTXP.P.sacudir(0.6 + k * 2); }
  }
  /** Efectos del jugador: escudo y destello de reaparición, rizo, recogida de premios y activación de la superarma. */
  function efectosDelJugador(j) {
    const p = j.jugador;
    if (CTXP.antes.muerto && !p.muerto && p.inv) { CTXP.P.emitir('ondaAzul', p.x, p.y, { escala: 0.7 }); CTXP.P.emitir('brillos', p.x, p.y, { cantidad: 3 }); CTXP.P.luz(p.x, p.y, 24, 'azul', 16, 0.7); }
    if (j.eventos.includes('rizo')) { CTXP.P.emitir('anillo', p.x, p.y, { colores: ['#ffffff'], escala: 1.3 }); }
    if (p.rizo && p.rizo % 6 === 0) CTXP.P.emitir('brillos', p.x, p.y + 6, { cantidad: 1, escala: 0.8 });
    if (j.eventos.includes('premio')) CTXP.P.emitir('estrellas', p.x, p.y); // el resto de la recogida (según el premio) lo hace dibujoPremios.js
    if (j.eventos.includes('superarma')) { CTXP.P.emitir('ondaExpansiva', p.x, p.y, { escala: 1.6 }); CTXP.P.luz(p.x, p.y, 60, 'dorada', 24, 1); CTXP.P.sacudir(1.5); }
    if (j.eventos.includes('jefeDerrotado') && j.jefe) CTXP.P.luz(j.jefe.x, j.jefe.y, 70, 'blanca', 16, 1);
    // Etapa 15: las habilidades solo graphically señalan lo que ya pasó en la simulación; no cambian colisiones ni recompensas.
    const hab = j.eventos.find(x => x.startsWith('avion:habilidad:'));
    if (hab) {
      CTXP.P.emitir('anillo', p.x, p.y, { escala: 1.5 });
      const color = { descarga: 'azul', camuflaje: 'violeta', aceleracion: 'verde', renacimiento: 'dorada', plasma: 'roja' }[hab.split(':')[2]] ?? 'blanca';
      CTXP.P.luz(p.x, p.y, 40, color, 18, 0.9);
    }
    if (j.eventos.includes('avion:descarga')) CTXP.P.emitir('ondaAzul', p.x, p.y, { escala: 1.2 });
    if (j.eventos.includes('avion:escudo')) { CTXP.P.emitir('anillo', p.x, p.y, { colores: ['#8fe8ff'], escala: 0.9 }); CTXP.P.luz(p.x, p.y, 26, 'azul', 12, 0.8); }
    if (j.eventos.includes('avion:recarga')) CTXP.P.emitir('brillos', p.x, p.y, { cantidad: 2 });
    CTXP.antes.muerto = p.muerto;
  }

  /**
   * Un cuadro de la partida. `alfa`: fracción del paso transcurrida (interpolación); `pasos`: pasos de simulación desde el cuadro anterior (para las
   * partículas; 0 en pausa). `record`: el mejor puntaje guardado; `pausa`: muestra el aviso.
   */

  return { cinematicaJefe, efectosDelJugador };
}
