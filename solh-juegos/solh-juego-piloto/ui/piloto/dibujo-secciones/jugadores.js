// Dibujo — el avión del jugador y las escoltas.
// Lo que esta sección necesita de la ventana (estado, nodos y lo que definen las otras secciones) llega en `CTXP`.
import { conContorno } from '../arte.js';
import { cuadroDe, estadoAvion } from '../animacion.js';
import { DURACION_RIZO, RESPAWN } from '../mundo.js';
import { dibujarAnclado } from '../sprites.js';

export function crearJugadores(CTXP) {
  // El reloj de reaparición empieza cuando el jugador gana invulnerabilidad.
  let partidaAnterior = null, ultimoPaso = -1, invAnterior = 0, inicioReaparicion = 0;


  /** El avión de LH con la hoja de sprites (etapa 1) y sus efectos. */
  function jugadorHoja(j) {
    const p = j.jugador, x = CTXP.ix(p), y0 = CTXP.iy(p);
    if (j !== partidaAnterior || j.t < ultimoPaso || p.inv > invAnterior) inicioReaparicion = j.t;
    partidaAnterior = j;
    ultimoPaso = j.t;
    invAnterior = p.inv;
    // `depurarAnim` solo lo fija el laboratorio de desarrollo; en partida es undefined y no cambia nada.
    const forzada = j.depurarAnim && CTXP.H.def.animaciones[j.depurarAnim]?.usar?.length
      ? { anim: j.depurarAnim, cuadro: cuadroDe(CTXP.H.def.animaciones[j.depurarAnim], j.t), rotacion: 0 } : null;
    const e = forzada ?? estadoAvion(CTXP.H.def, {
      muerto: p.muerto, rizo: p.rizo, inclinacion: CTXP.inclinacion, vy: p.y - (p.py ?? p.y), t: j.t,
      habilidad: !!(p.escudoHab || p.camuflaje || p.impulso || p.plasma), inv: p.inv ?? 0, tReaparicion: j.t - inicioReaparicion,
    }, { respawn: RESPAWN, duracionRizo: DURACION_RIZO });
    if (e.oculto) return;
    const lz = CTXP.H.lienzo(e.anim, e.cuadro);
    // Al ser derribado, el avión cae un poco mientras se incendia.
    // Retroceso del cañón: solo visual (medio píxel lógico, un par de cuadros); la posición de la simulación no cambia.
    const y = y0 + (p.muerto ? Math.min(RESPAWN - p.muerto, 14) * 0.35 : 0) + (CTXP.DP.retroceso ? 0.5 : 0);
    if (j.t !== CTXP.rastroT) { CTXP.rastroT = j.t; CTXP.rastro.unshift([p.x, p.y]); CTXP.rastro.length = Math.min(CTXP.rastro.length, 5); }
    CTXP.pixeles();
    const esc = p.rizo ? 1 + 0.55 * Math.sin((1 - p.rizo / DURACION_RIZO) * Math.PI) : 1;
    if (!p.muerto && !p.rizo) {
      // Estela: si se mueve rápido, dos copias tenues donde estuvo.
      const [ax, ay] = CTXP.rastro[3] ?? [p.x, p.y];
      if (Math.hypot(p.x - ax, p.y - ay) > 3) for (const [k, alfa] of [[3, 0.14], [2, 0.22]]) {
        const [rx, ry] = CTXP.rastro[k] ?? [p.x, p.y];
        dibujarAnclado(CTXP.ctx, lz, rx * CTXP.E, ry * CTXP.E, { rotacion: e.rotacion, alfa });
      }
    }
    if (p.rizo) for (const [k, alfa] of [[0.85, 0.18], [0.93, 0.3]]) dibujarAnclado(CTXP.ctx, lz, x * CTXP.E, (y + (1 - k) * 18) * CTXP.E, { escala: esc * k, alfa }); // efecto de profundidad
    dibujarAnclado(CTXP.ctx, p.muerto ? lz : conContorno(lz, 1), x * CTXP.E, y * CTXP.E, { escala: esc, rotacion: e.rotacion });
    // Invulnerable (al reaparecer): destello blanco intermitente en lugar de desaparecer, y el escudo celeste de la lámina de efectos alrededor.
    if (p.inv && !p.rizo && !p.muerto && Math.floor(j.t / 4) % 2) dibujarAnclado(CTXP.ctx, CTXP.blancoDe(lz), x * CTXP.E, y * CTXP.E, { rotacion: e.rotacion, alfa: CTXP.reducidos ? 0.2 : 0.38 });
    const HF = CTXP.hojas.efectos;
    if (HF && p.inv && !p.rizo && !p.muerto) { const A2 = HF.def.animaciones.escudo; dibujarAnclado(CTXP.ctx, HF.lienzo('escudo', Math.floor(j.t / A2.pasosPorCuadro) % A2.cuadros), x * CTXP.E, y * CTXP.E, { escala: 0.8, alfa: Math.min(0.6, p.inv / 40) }); }
    if (!p.muerto && !p.rizo) {
      // Draw muzzle flashes separately so the flight pose and outline stay unchanged.
      CTXP.DP.fogonazos(j, x, y);
      // Reflejo en la cabina, cada tanto.
      if ((e.anim === 'normal' || e.anim === 'ascenso') && j.t % 150 < 8) {
        const k = j.t % 150, cx = CTXP.D(x - 1) + Math.round(e.rotacion * 6), cy = CTXP.D(y - 3);
        CTXP.ctx.fillStyle = 'rgba(255,255,255,0.85)';
        CTXP.ctx.fillRect(cx - 2 + (k >> 1), cy - 2 + (k >> 1), Math.max(1, CTXP.E >> 1), Math.max(1, CTXP.E >> 1));
        CTXP.ctx.fillRect(cx - 1 + (k >> 1), cy - 1 + (k >> 1), Math.max(1, CTXP.E >> 1), Math.max(1, CTXP.E >> 1));
      }
      // Con la última vida, el avión humea.
      if (j.vidas === 1 && CTXP.P && j.t % 7 === 0) CTXP.P.humo(x + 3, y + 5, 1);
    }
    CTXP.logico();
  }

  // ---------------------------------------------------------------- escoltas (etapa 2)

  function escoltas(j) {
    const p = j.jugador;
    for (const id of CTXP.visEscoltas.keys()) if (!j.escoltas.some(e => e.id === id)) CTXP.visEscoltas.delete(id);
    for (const e of j.escoltas) {
      const lx = CTXP.ix(e), ly = CTXP.iy(e);
      let v = CTXP.visEscoltas.get(e.id);
      if (!v) CTXP.visEscoltas.set(e.id, (v = { x: lx, y: ly }));
      if (CTXP.pasosCuadro) { v.x += (lx - v.x) * 0.5; v.y += (ly - v.y) * 0.5; }
      v.x = Math.max(lx - 1, Math.min(lx + 1, v.x)); v.y = Math.max(ly - 1, Math.min(ly + 1, v.y));
      let x = v.x, y = v.y + (e.estado === 'formacion' ? Math.sin((j.t + e.id * 23) * 0.07) * 0.6 : 0), alfa = 1;
      if (e.estado !== 'destruida' && p.rizo) { // rizo del jugador: se abren un poco y quedan translúcidas (no reciben balazos); después vuelven a su lugar
        x += e.lado * 6 * Math.sin((1 - p.rizo / DURACION_RIZO) * Math.PI);
        alfa = 0.55;
      }
      if (e.estado === 'entrando') alfa = Math.min(alfa, e.t / 10);
      if (CTXP.HE) { escoltaHoja(j, e, x, y, alfa); continue; }
      if (e.estado === 'destruida') continue; // sin hoja: la explosión la dibujan las partículas
      if (CTXP.mejorado) {
        const es = CTXP.A.escolta[Math.sign(Math.round(CTXP.inclinacion))];
        CTXP.pixeles();
        CTXP.ctx.globalAlpha = alfa;
        CTXP.ctx.drawImage(CTXP.sombraDe(es), Math.round((x + 5) * CTXP.E - es.width / 2), Math.round((y + 8) * CTXP.E - es.height / 2));
        CTXP.centrado(es, x, y, alfa);
        helice(x, y - 5.2, 0.7, j.t);
        CTXP.ctx.globalAlpha = 1;
        CTXP.logico();
      } else CTXP.conSombra(CTXP.S.escolta, x, y, { alfa }, 0.8);
    }
  }
  function escoltaHoja(j, e, x, y, alfa) {
    const A2 = CTXP.HE.def.animaciones;
    let anim, cuadro, rot = 0;
    if (e.estado === 'destruida') {
      if (e.t < 12) { anim = 'dano'; cuadro = cuadroDe(A2.dano, e.t); }
      else { const k = Math.floor((e.t - 12) / (A2.destruccion.pasosPorCuadro ?? 5)); if (k >= A2.destruccion.usar.length) return; anim = 'destruccion'; cuadro = A2.destruccion.usar[k]; }
    } else if (e.estado === 'entrando') { anim = 'ascenso'; cuadro = cuadroDe(A2.ascenso, j.t + e.id); }
    else {
      const a = Math.abs(CTXP.inclinacion);
      if (a >= 0.55) { anim = CTXP.inclinacion < 0 ? 'izquierda' : 'derecha'; cuadro = cuadroDe(A2[anim], j.t + e.id); }
      else {
        rot = a >= 0.12 ? Math.sign(CTXP.inclinacion) * Math.min(1, (a - 0.12) / 0.43) * 0.245 : 0;
        anim = CTXP.fogonazo > 0 && !j.jugador.rizo ? 'disparo' : 'normal';
        cuadro = cuadroDe(A2[anim], j.t + e.id);
      }
    }
    const lz = CTXP.HE.lienzo(anim, cuadro);
    CTXP.pixeles();
    if (anim !== 'destruccion') dibujarAnclado(CTXP.ctx, CTXP.sombraDe(lz), (x + 5) * CTXP.E, (y + 8) * CTXP.E, { rotacion: rot, alfa });
    if (e.estado === 'entrando') for (const [dy, a] of [[8, 0.12], [4, 0.2]]) dibujarAnclado(CTXP.ctx, lz, x * CTXP.E, (y + dy) * CTXP.E, { alfa: a * alfa }); // estela al entrar
    dibujarAnclado(CTXP.ctx, lz, x * CTXP.E, y * CTXP.E, { rotacion: rot, alfa });
    if (e.estado === 'destruida' && e.t < 3) dibujarAnclado(CTXP.ctx, CTXP.blancoDe(lz), x * CTXP.E, y * CTXP.E, { alfa: 0.8 }); // destello del impacto
    else if (e.estado !== 'destruida' && (j.t + e.id * 40) % 170 < 6) { // reflejo de cabina
      const k = (j.t + e.id * 40) % 170;
      CTXP.ctx.fillStyle = 'rgba(255,255,255,0.85)';
      CTXP.ctx.fillRect(CTXP.D(x) - 1 + (k >> 1), CTXP.D(y - 2) - 1 + (k >> 1), 1, 1);
    }
    CTXP.logico();
  }

  function jugador(j) {
    const p = j.jugador;
    escoltas(j);
    if (CTXP.H) return jugadorHoja(j);
    if (p.muerto) return;
    if (p.inv && !p.rizo && Math.floor(j.t / 4) % 2) return;
    const x = CTXP.ix(p), y = CTXP.iy(p);
    if (!CTXP.mejorado) return jugadorClasico(j, x, y);
    const k = Math.max(-2, Math.min(2, Math.round(CTXP.inclinacion * 2)));
    const spr = CTXP.A.lh[p.rizo ? 0 : k];
    if (p.rizo) {
      // Rizo: sube (crece), se da vuelta y baja.
      const fase = 1 - p.rizo / DURACION_RIZO, esc = 1 + 0.7 * Math.sin(fase * Math.PI), voltea = Math.cos(fase * Math.PI * 2);
      CTXP.pixeles();
      CTXP.ctx.save();
      CTXP.ctx.translate(Math.round(x * CTXP.E), Math.round(y * CTXP.E));
      CTXP.ctx.scale(esc, esc * (Math.abs(voltea) < 0.15 ? 0.15 * Math.sign(voltea || 1) : voltea));
      const borde = conContorno(spr, 1);
      CTXP.ctx.drawImage(borde, -borde.width / 2, -borde.height / 2);
      if (voltea < 0) CTXP.ctx.drawImage(CTXP.blancoDe(spr), -spr.width / 2, -spr.height / 2);
      if (voltea < 0) { CTXP.ctx.globalAlpha = 0.7; CTXP.ctx.drawImage(spr, -spr.width / 2, -spr.height / 2); CTXP.ctx.globalAlpha = 1; }
      CTXP.ctx.restore();
      CTXP.logico();
      return;
    }
    CTXP.pixeles();
    CTXP.centrado(conContorno(spr, 1), x, y);
    helice(x, y - 8.6, 1, j.t);
    if (CTXP.fogonazo > 0) for (const dx of [-4.5, 4.5]) {
      const fx = CTXP.D(x + dx * (1 - 0.3 * Math.abs(CTXP.inclinacion))), fy = CTXP.D(y - 5);
      CTXP.ctx.fillStyle = '#fff6c0'; CTXP.ctx.fillRect(fx - CTXP.E, fy - 2 * CTXP.E, 2 * CTXP.E, 3 * CTXP.E);
      CTXP.ctx.fillStyle = '#ffb030'; CTXP.ctx.fillRect(fx - CTXP.E - 1, fy - 3 * CTXP.E, 2 * CTXP.E + 2, CTXP.E);
    }
    CTXP.logico();
  }
  /** Hélice vista desde arriba: disco translúcido y dos palas que giran. */
  function helice(x, y, tam, t) {
    const cx = CTXP.D(x), cy = CTXP.D(y), r = Math.round(3.2 * tam * CTXP.E);
    CTXP.ctx.fillStyle = 'rgba(210, 215, 225, 0.35)';
    CTXP.ctx.fillRect(cx - r, cy - Math.max(1, CTXP.E >> 1), r * 2, Math.max(1, CTXP.E));
    CTXP.ctx.fillStyle = '#c8ccd4';
    const ang = (t % 4) / 4;
    const w = Math.round(r * Math.abs(Math.cos(ang * Math.PI)));
    CTXP.ctx.fillRect(cx - w, cy - (CTXP.E >> 1), w * 2, Math.max(1, CTXP.E >> 1));
    CTXP.ctx.fillStyle = '#2c2f38';
    CTXP.ctx.fillRect(cx - (CTXP.E >> 1), cy - (CTXP.E >> 1), Math.max(1, CTXP.E), Math.max(1, CTXP.E));
  }
  function jugadorClasico(j, x, y) {
    const p = j.jugador;
    const helic = Math.floor(j.t / 2) % 2;
    if (p.rizo) {
      const fase = 1 - p.rizo / DURACION_RIZO;
      const esc = 1 + 0.7 * Math.sin(fase * Math.PI), voltea = Math.cos(fase * Math.PI * 2);
      CTXP.ctx.save();
      CTXP.ctx.translate(Math.round(x), Math.round(y));
      CTXP.ctx.scale(esc, esc * (Math.abs(voltea) < 0.15 ? 0.15 * Math.sign(voltea || 1) : voltea));
      CTXP.ctx.drawImage(CTXP.S.avion.l, -7, -6);
      CTXP.ctx.restore();
      return;
    }
    CTXP.dibujar(CTXP.S.avion, x, y);
    CTXP.ctx.fillStyle = '#c8c8c8';
    CTXP.ctx.fillRect(Math.round(x) - (helic ? 3 : 1), Math.round(y) - 8, helic ? 7 : 3, 1);
  }

  /** Enemigo en el aire: arte nuevo (con inclinación según hacia dónde va) si lo tiene; si no, el sprite clásico. */
  /** Marca de aviso en el borde de la pantalla: un triángulo que parpadea hacia donde va a entrar un caza (emboscada nocturna). */

  return { escoltaHoja, escoltas, helice, jugador, jugadorClasico, jugadorHoja };
}
