// LH Piloto: elige el estado gráfico de una aeronave a partir del estado de la simulación (sin DOM: se prueba en Node).
// Todo depende del tiempo de la simulación, así las animaciones se detienen en pausa.

/** Cuadro de una animación de la hoja (índice dentro de `usar`) en el paso `t`; las de una sola vez se quedan en el último. */
export function cuadroDe(anim, t) {
  const usar = anim.usar ?? Array.from({ length: anim.cuadros }, (_, i) => i);
  if (!usar.length) return null;
  const i = Math.floor(t / (anim.pasosPorCuadro ?? 4));
  return usar[anim.ciclo === false ? Math.min(usar.length - 1, i) : i % usar.length];
}

/**
 * Estado gráfico del avión del jugador. `inclinacion` (−1…1, suavizada por el dibujo), `vy` (pasos en y, negativo = sube), `t` (paso de la simulación).
 * Devuelve { anim, cuadro, rotacion, oculto }: `rotacion` en radianes (inclinación leve, que la hoja no trae); `oculto` si no hay que dibujarlo.
 */
export function estadoAvion(def, { muerto, rizo, inclinacion, vy, t, fuego = false, habilidad = false, inv = 0, tReaparicion = t }, { respawn, duracionRizo }) {
  const A = def.animaciones;
  if (muerto > 0) {
    // Derribo: primero el daño (humo y fuego), después la destrucción; al terminar, nada hasta reaparecer.
    const pasado = respawn - muerto, dano = A.dano, pasosDano = (dano.usar?.length ?? 0) * (dano.pasosPorCuadro ?? 4);
    if (pasado < pasosDano) return { anim: 'dano', cuadro: cuadroDe(dano, pasado), rotacion: 0 };
    const d = A.destruccion, k = Math.floor((pasado - pasosDano) / (d.pasosPorCuadro ?? 6));
    if (k < (d.usar?.length ?? 0)) return { anim: 'destruccion', cuadro: d.usar[k], rotacion: 0 };
    return { oculto: true };
  }
  if (rizo > 0) {
    const usar = A.rizo.usar, fase = 1 - rizo / duracionRizo;
    return { anim: 'rizo', cuadro: usar[Math.min(usar.length - 1, Math.floor(fase * usar.length))], rotacion: 0 };
  }
  // Etapa 15: estados propios de cada aeronave. Si la hoja no trae esos cuadros, se sigue con la animación anterior (sin inventar fotogramas).
  if (habilidad && A.habilidad?.usar?.length) return { anim: 'habilidad', cuadro: cuadroDe(A.habilidad, t), rotacion: 0 };
  if (fuego && A.disparo?.usar?.length) return { anim: 'disparo', cuadro: cuadroDe(A.disparo, t), rotacion: 0 };
  if (inv > 0 && A.reaparicion?.usar?.length) return { anim: 'reaparicion', cuadro: cuadroDe(A.reaparicion, tReaparicion), rotacion: 0 };
  const a = Math.abs(inclinacion);
  if (a >= 0.55) {
    const anim = inclinacion < 0 ? 'izquierda' : 'derecha';
    if (A[anim]?.usar?.length) return { anim, cuadro: cuadroDe(A[anim], t), rotacion: 0 };
  }
  // Inclinación leve: la hoja no trae cuadros; se rota el cuadro de vuelo hasta 14° (izquierda = antihorario).
  const rotacion = a >= 0.12 ? Math.sign(inclinacion) * Math.min(1, (a - 0.12) / 0.43) * 0.245 : 0;
  if (vy < -0.5 && !rotacion && A.ascenso?.usar?.length) return { anim: 'ascenso', cuadro: cuadroDe(A.ascenso, t), rotacion: 0 };
  if (vy > 0.5 && !rotacion && A.descenso?.usar?.length) return { anim: 'descenso', cuadro: cuadroDe(A.descenso, t), rotacion: 0 };
  return { anim: 'normal', cuadro: cuadroDe(A.normal, t), rotacion };
}
