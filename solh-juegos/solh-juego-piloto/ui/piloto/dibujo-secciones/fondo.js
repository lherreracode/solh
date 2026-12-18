// Dibujo — fondo: terreno por tramos, mar y capas de cielo.
// Lo que esta sección necesita de la ventana (estado, nodos y lo que definen las otras secciones) llega en `CTXP`.
import { ALTO, ANCHO, CELDA } from '../constantes.js';
import { TRAMO, avanzarTramo, baldosaOlas, estatico, hash, tramoClasico, tramoMejorado } from '../dibujo.js';
import { C, altoMapa, generarNivel, tormenta } from '../niveles.js';

export function crearFondo(CTXP) {
  // ---------------------------------------------------------------- fondo

  function terrenoDe(mapa) {
    let te = CTXP.terrenos.get(mapa.n);
    if (!te) { te = { mapa, tramos: new Map() }; CTXP.terrenos.set(mapa.n, te); }
    for (const n of CTXP.terrenos.keys()) if (n !== mapa.n && n !== mapa.n + 1 && CTXP.terrenos.size > 2) CTXP.terrenos.delete(n);
    return te;
  }
  function tramo(mapa, k, sincronico) {
    const terreno = terrenoDe(mapa);
    let t = terreno.tramos.get(k);
    if (!t) { t = CTXP.mejorado ? tramoMejorado(k, CTXP.E) : tramoClasico(mapa, k); terreno.tramos.set(k, t); }
    if (!t.listo && sincronico) avanzarTramo(mapa, t, TRAMO * CTXP.E);
    return t;
  }
  function fondo(mapa, scroll, t) {
    const arriba = altoMapa(mapa) - ALTO - scroll;
    const k0 = Math.floor(arriba / TRAMO), k1 = Math.floor((arriba + ALTO - 0.01) / TRAMO);
    if (CTXP.mejorado && !(CTXP.ES && CTXP.ES.fondo(mapa, scroll, t))) mar(mapa, scroll, t);
    for (let k = k0; k <= k1; k++) {
      if (k < 0) continue;
      const tr = tramo(mapa, k, true);
      CTXP.pixeles();
      CTXP.ctx.drawImage(tr.canvas, 0, Math.round((k * TRAMO - arriba) * CTXP.E));
    }
    // El tramo que viene (más arriba) se prepara de a franjas; se descartan los que ya pasaron.
    if (k0 - 1 >= 0) { const sig = tramo(mapa, k0 - 1, false); if (!sig.listo) avanzarTramo(mapa, sig, CTXP.mejorado ? 24 : TRAMO); }
    const terreno = terrenoDe(mapa);
    for (const k of terreno.tramos.keys()) if (k > k1 + 1) terreno.tramos.delete(k);
    CTXP.logico();
    if (!CTXP.mejorado) { // brillos del agua del modo clásico
      CTXP.ctx.fillStyle = mapa.tema.brillo;
      const bloque = Math.floor(t / 26), f0 = Math.floor(arriba / CELDA);
      for (let f = f0; f < f0 + ALTO / CELDA + 1; f++) {
        if (hash(f, bloque) > 0.55) continue;
        const col = Math.floor(hash(f + 3, bloque) * mapa.columnas);
        const clase = mapa.celdas[f * mapa.columnas + col];
        if (clase === C.HONDO || clase === C.BAJO) CTXP.ctx.fillRect(col * CELDA, Math.round(f * CELDA - arriba), 3, 1);
      }
    }
  }
  /**
   * Prepara de a franjas el terreno del comienzo del nivel `n` (lo que se ve con scroll 0), para que el primer cuadro del nivel no tenga que dibujarlo
   * entero. Se llama en cada cuadro del cartel de «nivel completo» y de la pantalla de título. `filas`: presupuesto de filas de píxeles por llamada.
   */
  function precargar(n, filas = 32) {
    if (!n || n > 20) return;
    const te = CTXP.terrenos.get(n) ?? (CTXP.terrenos.set(n, { mapa: generarNivel(n), tramos: new Map() }), CTXP.terrenos.get(n));
    const arriba = altoMapa(te.mapa) - ALTO;
    for (let k = Math.floor(arriba / TRAMO); k <= Math.floor((arriba + ALTO - 0.01) / TRAMO); k++) {
      const t = tramo(te.mapa, k, false);
      if (!t.listo) { avanzarTramo(te.mapa, t, CTXP.mejorado ? filas : TRAMO); return; }
    }
  }
  /** Mar del modo mejorado: color hondo y dos capas de oleaje que se desplazan con el terreno y derivan a distinta velocidad. */
  function mar(mapa, scroll, t) {
    if (!CTXP.olas || CTXP.olas.tema !== mapa.tema) {
      CTXP.olas = { tema: mapa.tema, a: CTXP.ctx.createPattern(estatico(`olas:a:${mapa.tema.brillo}:${CTXP.E}`, () => baldosaOlas(mapa.tema.brillo, CTXP.E, 3, 26)), 'repeat'), b: CTXP.ctx.createPattern(estatico(`olas:b:${CTXP.E}`, () => baldosaOlas('rgba(255,255,255,0.5)', CTXP.E, 11, 14)), 'repeat') };
    }
    CTXP.pixeles();
    CTXP.ctx.fillStyle = mapa.tema.colores[0][0];
    CTXP.ctx.fillRect(0, 0, ANCHO * CTXP.E, ALTO * CTXP.E);
    for (const [patron, dx, dy, alfa] of [[CTXP.olas.a, t * 0.12, t * 0.05, 0.55], [CTXP.olas.b, -t * 0.08, t * 0.14, 0.35]]) {
      CTXP.ctx.save();
      CTXP.ctx.globalAlpha = alfa;
      CTXP.ctx.translate(Math.round(dx * CTXP.E) % (96 * CTXP.E), Math.round((scroll + dy) * CTXP.E) % (96 * CTXP.E));
      CTXP.ctx.fillStyle = patron;
      CTXP.ctx.fillRect(-96 * CTXP.E, -96 * CTXP.E, (ANCHO + 192) * CTXP.E, (ALTO + 192) * CTXP.E);
      CTXP.ctx.restore();
    }
  }

  // ---------------------------------------------------------------- cielo

  const posNube = (k, sc) => {
    const y = ((k * 157 + sc * 1.7) % (ALTO + 120)) - 60;
    return [hash(k, Math.floor((k * 157 + sc * 1.7) / (ALTO + 120))) * (ANCHO - 40) - 12, y];
  };
  function sombrasDeNubes(j, sc) {
    if (j.mapa.tema.noche) return;
    CTXP.pixeles();
    for (let k = 0; k < 3; k++) {
      const [x, y] = posNube(k, sc);
      CTXP.ctx.globalAlpha = 0.22;
      CTXP.ctx.drawImage(CTXP.sombraDe(CTXP.NUBES[k]), Math.round((x + 26) * CTXP.E), Math.round((y + 44) * CTXP.E));
    }
    CTXP.ctx.globalAlpha = 1;
    CTXP.logico();
  }
  function capasDeCielo(j, sc) {
    for (let k = 0; k < 3; k++) {
      const [x, y] = posNube(k, sc);
      CTXP.ctx.globalAlpha = j.mapa.tema.noche ? 0.25 : CTXP.mejorado ? 0.72 : 0.5;
      if (CTXP.mejorado) { CTXP.pixeles(); CTXP.ctx.drawImage(CTXP.NUBES[k], Math.round(x * CTXP.E), Math.round(y * CTXP.E)); CTXP.logico(); }
      else CTXP.ctx.drawImage(CTXP.NUBES[k], Math.round(x), Math.round(y));
    }
    CTXP.ctx.globalAlpha = 1;
    if (j.mapa.tema.noche) { CTXP.ctx.fillStyle = 'rgba(5, 10, 40, 0.32)'; CTXP.ctx.fillRect(0, 0, ANCHO, ALTO); }
    if (tormenta(j.nivel)) {
      // Lluvia en diagonal, tenue y azulada: no se confunde con las balas (verticales y amarillas).
      CTXP.ctx.fillStyle = 'rgba(150, 175, 230, 0.28)';
      for (let i = 0; i < 46; i++) {
        const x = Math.round((hash(i, 1) * ANCHO + j.t * 2) % ANCHO), y = Math.round((hash(i, 2) * ALTO + j.t * 5) % ALTO);
        CTXP.ctx.fillRect(x, y, 1, 1); CTXP.ctx.fillRect(x - 1, y + 2, 1, 1); CTXP.ctx.fillRect(x - 2, y + 4, 1, 1);
      }
      if (j.t % 420 < 5 || (j.t % 420 > 9 && j.t % 420 < 12)) { CTXP.ctx.fillStyle = 'rgba(255,255,255,0.45)'; CTXP.ctx.fillRect(0, 0, ANCHO, ALTO); }
    }
  }

  return { capasDeCielo, fondo, mar, posNube, precargar, sombrasDeNubes, terrenoDe, tramo };
}
