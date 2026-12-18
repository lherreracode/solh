// Animaciones de la interfaz (etapa 16). Los movimientos son cortos y se desactivan con prefers-reduced-motion
// o con la opción del jugador; ninguna animación gobierna la lógica del juego.
export function prefiereReducidos() {
  try { return !!globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches; } catch { return false; }
}

/** Interpolación suave usada por las barras y los indicadores del HUD. */
export const suave = t => t * t * (3 - 2 * t);

/** Transición entre pantallas: marca la salida, espera una trama y resuelve. Sin temporizadores si hay movimiento reducido. */
export function transicion(saliente, entrante, { reducidos = false, duracion = 180 } = {}) {
  if (!saliente || reducidos || !saliente.animate) return Promise.resolve();
  saliente.dataset.saliendo = 'true';
  try {
    const a = saliente.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateY(-6px)' }], { duration: duracion, easing: 'ease-out' });
    return a.finished.catch(() => {}).then(() => { delete saliente.dataset.saliendo; });
  } catch {
    delete saliente.dataset.saliendo;
    return Promise.resolve();
  }
}

/** Destello breve del HUD: una sola iteración, nunca bucle infinito. */
export function pulso(nodo, { reducidos = false } = {}) {
  if (reducidos || !nodo?.animate) return;
  try { nodo.animate([{ opacity: 1 }, { opacity: .45 }, { opacity: 1 }], { duration: 280, iterations: 1 }); } catch { /* sin WAAPI */ }
}

/** Genera valores para una barra que sube gradualmente; la lógica real ya está calculada de antemano. */
export function *progresoAnimado(desde, hasta, pasos = 12) {
  if (pasos <= 1) { yield hasta; return; }
  for (let i = 0; i <= pasos; i++) yield desde + (hasta - desde) * suave(i / pasos);
}
