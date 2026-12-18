// Dibujo — enemigos aéreos, bombarderos, minijefes y jefes.
// Lo que esta sección necesita de la ventana (estado, nodos y lo que definen las otras secciones) llega en `CTXP`.
import { cuadroDe } from '../animacion.js';
import { circulo as circuloArte } from '../arte.js';
import { esBombardero, estadoDano } from '../bombarderos.js';
import { ANCHO } from '../constantes.js';
import { circulo } from '../dibujo.js';
import { ESTADOS_JEFE } from '../jefes.js';
import { ESTADOS as ESTADOS_VISUALES } from '../minijefes.js';
import { AVISO } from '../mundo.js';
import { HOJA_DE, dibujarAnclado } from '../sprites.js';

export function crearEnemigos(CTXP) {
  function marcaDeAviso(e, j) {
    if (Math.floor(j.t / 5) % 2) return;
    const lado = e.lado > 0 ? 1 : -1, y = CTXP.D(e.y), x0 = lado > 0 ? 0 : ANCHO * CTXP.E;
    CTXP.ctx.fillStyle = '#2a1f00';
    for (let i = 0; i < 7; i++) CTXP.ctx.fillRect(x0 + lado * i * 2 * CTXP.E - (lado < 0 ? 2 * CTXP.E : 0) - 1, y - (7 - i) * CTXP.E - 1, 2 * CTXP.E + 2, (7 - i) * 2 * CTXP.E + 2);
    CTXP.ctx.fillStyle = '#ffe27a';
    for (let i = 0; i < 7; i++) CTXP.ctx.fillRect(x0 + lado * i * 2 * CTXP.E - (lado < 0 ? 2 * CTXP.E : 0), y - (7 - i) * CTXP.E, 2 * CTXP.E, (7 - i) * 2 * CTXP.E);
  }

  /** Caza con hoja: vuelo, giro a cada lado y daño crítico con poca vida. */
  function cazaHoja(e, hoja, j) {
    const x = CTXP.ix(e), y = CTXP.iy(e), A2 = hoja.def.animaciones;
    const giro = e.x - (e.px ?? e.x);
    let anim = giro > 0.35 ? 'derecha' : giro < -0.35 ? 'izquierda' : 'normal';
    if (e.hpMax > 1 && e.hp <= Math.ceil(e.hpMax / 3) && A2.dano) anim = 'dano';
    const lz = hoja.lienzo(anim, cuadroDe(A2[anim], e.t));
    CTXP.pixeles();
    dibujarAnclado(CTXP.ctx, CTXP.sombraDe(lz), (x + 7) * CTXP.E, (y + 11) * CTXP.E, {});
    dibujarAnclado(CTXP.ctx, e.flash > 0 ? CTXP.blancoDe(lz) : lz, x * CTXP.E, y * CTXP.E, {});
    // Experimental: el núcleo se ilumina mientras carga el anillo de balas (aviso).
    if (e.tipo === 'experimental' && e.aviso > 0) circuloArte(CTXP.ctx, CTXP.D(x), CTXP.D(y), (2 + (1 - e.aviso / 24) * 3) * CTXP.E, (e.aviso >> 2) % 2 ? '#ffffff' : '#c58bff');
    CTXP.logico();
  }

  /** Bombardero: sprite de su hoja (o procedural si el modelo no está en la lámina), estados de daño visibles, aviso de ataque y secuencia de destrucción. */
  function bombarderoDibujo(e, j) {
    const B = e.def, x = CTXP.ix(e), y = CTXP.iy(e), hoja = B.hoja ? CTXP.HB[B.hoja] : null, est = estadoDano(e.hp, e.hpMax);
    const giro = e.x - (e.px ?? e.x), lado = giro > 0.25 ? 1 : giro < -0.25 ? -1 : 0;
    let lz = null, rotacion = 0;
    const alfa = e.muriendo ? Math.max(0, 1 - e.muriendo / 45) : 1;
    if (hoja) {
      const A2 = hoja.def.animaciones;
      const giro = lado > 0 ? 'derecha' : lado < 0 ? 'izquierda' : 'normal';
      let anim = A2[giro] ? giro : 'normal', cuadro = cuadroDe(A2[anim], e.t);
      if (A2.dano && (e.muriendo || est === 3 || (est === 2 && e.t % 60 < 36))) {
        anim = 'dano';
        cuadro = e.muriendo || est === 3 ? A2.dano.usar.at(-1) : A2.dano.usar[0];
      } else if (A2.ataque && e.aviso > 0 && !e.muriendo) {
        anim = 'ataque';
        cuadro = cuadroDe(A2.ataque, e.t);
      }
      rotacion = CTXP.reducidos || A2[giro] ? 0 : -lado * 0.11;
      lz = hoja.lienzo(anim, cuadro);
    } else if (CTXP.A[e.tipo]) lz = CTXP.A[e.tipo][-lado] ?? CTXP.A[e.tipo][0];
    CTXP.pixeles();
    if (lz) {
      // La hoja y el arte procedural ya vienen a la escala del modo mejorado: se dibujan a su tamaño.
      const escala = hoja ? 1 : (B.ancho * CTXP.E) / lz.width; // el procedural se genera en otras unidades: se lleva al ancho declarado del modelo
      if (!e.muriendo || alfa > 0) {
        dibujarAnclado(CTXP.ctx, CTXP.sombraDe(lz), (x + 12) * CTXP.E, (y + 18) * CTXP.E, { alfa: 0.9 * alfa, escala, rotacion });
        dibujarAnclado(CTXP.ctx, e.flash > 0 ? CTXP.blancoDe(lz) : lz, x * CTXP.E, y * CTXP.E, { alfa, escala, rotacion });
      }
      // Daño leve en adelante: marcas de quemado sobre los motores (más motores marcados cuanto más daño).
      if (est >= 1 && !e.muriendo) {
        CTXP.ctx.fillStyle = 'rgba(30,20,15,0.7)';
        B.motores.slice(0, est + 1).forEach((m, i) => { const mx = CTXP.D(x + m.dx + (i % 2 ? 1 : -1)), my = CTXP.D(y + m.dy - 2); CTXP.ctx.fillRect(mx, my, 2 * CTXP.E, CTXP.E); CTXP.ctx.fillRect(mx + CTXP.E, my + CTXP.E, CTXP.E, CTXP.E); });
      }
      if (!hoja && !e.muriendo) for (const m of B.motores) CTXP.helice(x + m.dx, y + m.dy + 4, 0.8, e.t);
    }
    // Destrucción: cuadros de explosión de la hoja sobre el bombardero que se hunde (el resto lo ponen las explosiones sucesivas de la simulación).
    const destruccion = hoja?.def.animaciones.destruccion;
    if (e.muriendo && destruccion) {
      const k = Math.floor(e.muriendo / (destruccion.pasosPorCuadro ?? 13));
      if (k < destruccion.usar.length) dibujarAnclado(CTXP.ctx, hoja.lienzo('destruccion', destruccion.usar[k]), x * CTXP.E, y * CTXP.E, { escala: destruccion.escala ?? 1.9 });
    }
    // Aviso de ataque: los puntos de disparo se iluminan y crecen hasta que sale el ataque.
    if (e.aviso > 0 && !e.muriendo) {
      const k = 1 - e.aviso / AVISO;
      for (const p of Object.values(B.puntosDisparo)) circuloArte(CTXP.ctx, CTXP.D(x + p.dx), CTXP.D(y + p.dy), (1.2 + k * 2.4) * CTXP.E, (e.aviso >> 2) % 2 ? '#ff5a3a' : '#ffd84a');
    }
    CTXP.logico();
    // Humo, chispas y fuego según el daño (solo visual: no cambia la resistencia ni el comportamiento).
    if (CTXP.P && !e.muriendo) {
      const m = B.motores[(e.t >> 3) % B.motores.length];
      if (est === 1 && e.t % 50 === 0) CTXP.P.fragmentos(x + m.dx, y + m.dy, 2);
      else if (est === 2 && e.t % 8 === 0) CTXP.P.humo(x + m.dx, y + m.dy + 3, 1);
      else if (est === 3) { if (e.t % 3 === 0) CTXP.P.humo(x + m.dx, y + m.dy + 3, 2); if (e.t % 14 === 0) CTXP.P.fragmentos(x + m.dx, y + m.dy, 3); }
    }
  }

  /** Marca discreta de entrada de un bombardero: una flecha pequeña y parpadeante en el borde por donde va a aparecer (no tapa la vista). */
  function avisosDeEntrada(j) {
    for (const a of j.avisos) {
      if (Math.floor(j.t / 8) % 2) continue;
      const k = 1 - a.t / 70, grande = 5 + Math.round(k * 2);
      CTXP.ctx.fillStyle = '#2a1f00';
      for (let i = 0; i < grande; i++) {
        const ancho = (grande - i) * 2 - 1;
        if (!a.lado) { CTXP.ctx.fillRect(a.x - ancho / 2 - 1, a.y + i, ancho + 2, 1); } else CTXP.ctx.fillRect(a.lado > 0 ? 1 + i : ANCHO - 2 - i, a.y - ancho / 2 - 1, 1, ancho + 2);
      }
      CTXP.ctx.fillStyle = '#ffd84a';
      for (let i = 0; i < grande - 1; i++) {
        const ancho = (grande - i) * 2 - 3;
        if (!a.lado) CTXP.ctx.fillRect(a.x - ancho / 2, a.y + i, ancho, 1); else CTXP.ctx.fillRect(a.lado > 0 ? 2 + i : ANCHO - 3 - i, a.y - ancho / 2, 1, ancho);
      }
    }
  }

  function enemigoAire(e, j) {
    if (e.def && e.tipo !== 'bombardero') { if (CTXP.mejorado) { bombarderoDibujo(e, j); return; } }
    else if (e.def && CTXP.mejorado && CTXP.HB.classic) { bombarderoDibujo(e, j); return; }
    if (e.ruta === 'emboscada' && e.aviso > 0) { CTXP.pixeles(); marcaDeAviso(e, j); CTXP.logico(); return; }
    const hoja = CTXP.mejorado ? CTXP.HC[HOJA_DE[e.tipo]] : null;
    if (hoja) { cazaHoja(e, hoja, j); return; }
    const x = CTXP.ix(e), y = CTXP.iy(e);
    if (CTXP.mejorado && CTXP.A[e.tipo]) {
      const giro = e.x - (e.px ?? e.x), k = giro > 0.35 ? 1 : giro < -0.35 ? -1 : 0;
      const spr = CTXP.A[e.tipo][-k]; // nariz hacia abajo: la inclinación hacia la derecha de la pantalla es hacia su izquierda
      CTXP.pixeles();
      CTXP.ctx.drawImage(CTXP.sombraDe(spr), Math.round((x + 7) * CTXP.E - spr.width / 2), Math.round((y + 11) * CTXP.E - spr.height / 2));
      CTXP.centrado(e.flash > 0 ? CTXP.blancoDe(spr) : spr, x, y);
      CTXP.helice(x, y + 6.2 * (e.tipo === 'pesado' ? 1.25 : 1), e.tipo === 'pesado' ? 0.9 : 0.75, e.t);
      CTXP.logico();
      return;
    }
    // Modo clásico: los tipos que no existían en la 1.0 usan el sprite más parecido.
    CTXP.conSombra(CTXP.S[e.tipo] ?? (esBombardero(e.tipo) ? CTXP.S.bombardero : CTXP.S.caza), x, y, { flash: e.flash > 0, alfa: e.muriendo ? Math.max(0.2, 1 - e.muriendo / 70) : 1 }, esBombardero(e.tipo) ? 1.4 : 1);
  }

  function minijefe(b, j) {
    const x = CTXP.ix(b), y = CTXP.iy(b);
    if (!CTXP.mejorado) {
      CTXP.ctx.drawImage(CTXP.mjSombra, Math.round(x - CTXP.minijefeClasico.width / 2 + 10), Math.round(y - CTXP.minijefeClasico.height / 2 + 16));
      CTXP.ctx.drawImage(b.flash % 2 ? CTXP.mjBlanco : CTXP.minijefeClasico, Math.round(x - CTXP.minijefeClasico.width / 2), Math.round(y - CTXP.minijefeClasico.height / 2));
      for (const c of b.componentes) if (c.hp <= 0) circulo(CTXP.ctx, x + c.dx, y + c.dy, 3, '#2a2a2a');
      if (b.aviso) circulo(CTXP.ctx, x, y + 14, 1 + ((b.t >> 2) % 2) * 2, '#ff5a3a');
      return;
    }
    const spr = CTXP.A.bombarderoPesado;
    CTXP.pixeles();
    CTXP.ctx.drawImage(CTXP.sombraDe(spr), Math.round((x + 12) * CTXP.E - spr.width / 2), Math.round((y + 20) * CTXP.E - spr.height / 2));
    CTXP.centrado(b.flash % 2 ? CTXP.blancoDe(spr) : spr, x, y);
    for (const c of b.componentes) {
      const cx = CTXP.D(x + c.dx), cy = CTXP.D(y + c.dy);
      if (c.hp <= 0) {
        circuloArte(CTXP.ctx, cx, cy, 3.4 * CTXP.E, '#1d1d20');
        circuloArte(CTXP.ctx, cx - CTXP.E, cy - CTXP.E, 1.6 * CTXP.E, '#3a2a22');
        if (j.t % 3 === 0 && CTXP.P) CTXP.P.humo(x + c.dx, y + c.dy + 3, 1);
      } else {
        if (c.flash) circuloArte(CTXP.ctx, cx, cy, 3.6 * CTXP.E, '#ffffff');
        CTXP.helice(x + c.dx, y + c.dy + 4.5, 1.25, j.t);
        if (c.hp < c.hpMax / 2 && j.t % 5 === 0 && CTXP.P) CTXP.P.humo(x + c.dx, y + c.dy + 3, 1);
      }
    }
    if (b.aviso) { // aviso del abanico: la nariz se carga (más grande y brillante a medida que se acerca el disparo)
      const k = 1 - b.aviso / 24;
      circuloArte(CTXP.ctx, CTXP.D(x), CTXP.D(y + 17), (1.5 + k * 3) * CTXP.E, (b.aviso >> 2) % 2 ? '#ff5a3a' : '#ffd84a');
    }
    CTXP.logico();
  }

  /** Etapa 13: dibuja un minijefe experimental desde su PNG por estado (la transparencia es real; sin hoja, usa el arte del bombardero pesado). */
  function minijefe13(b, j) {
    const x = CTXP.ix(b), y = CTXP.iy(b), M = b.def13;
    const hoja = CTXP.HM[b.id];
    if (!hoja) { minijefe(b, j); return; }
    CTXP.logico();
    const estado = ESTADOS_VISUALES.includes(b.estado) ? b.estado : 'combate';
    const anim = hoja.def.animaciones?.[estado] ?? { cuadros: 1, pasosPorCuadro: 8 };
    const cuadro = anim.cuadros > 1 ? Math.floor(j.t / (anim.pasosPorCuadro ?? 8)) % anim.cuadros : 0;
    const lienzo = hoja.lienzo(estado, cuadro);
    const alfa = b.estado === 'eliminacion' ? 0.65 : 1;
    dibujarAnclado(CTXP.ctx, b.flash % 2 ? CTXP.blancoDe(lienzo) : lienzo, x, y, {
      escala: 0.5, ancla: hoja.def.ancla ?? [lienzo.width / 2, lienzo.height / 2], alfa,
    });
    // Componentes destructibles: usan las piezas compartidas si cargaron; sin ellas, un recuadro procedural.
    for (const c of b.componentes ?? []) {
      const cx = x + c.dx, cy = y + c.dy;
      if (c.hp <= 0) {
        CTXP.ctx.strokeStyle = '#3a2a22'; CTXP.ctx.lineWidth = 1;
        CTXP.ctx.beginPath(); CTXP.ctx.moveTo(cx - c.w / 2, cy - c.h / 2); CTXP.ctx.lineTo(cx + c.w / 2, cy + c.h / 2);
        CTXP.ctx.moveTo(cx + c.w / 2, cy - c.h / 2); CTXP.ctx.lineTo(cx - c.w / 2, cy + c.h / 2); CTXP.ctx.stroke();
      } else if (CTXP.HMC) {
        const pieza = CTXP.HMC.lienzo(c.sprite ?? 'components', c.flash ? 1 : 0);
        dibujarAnclado(CTXP.ctx, pieza, cx, cy, { escala: c.w / pieza.width, ancla: [pieza.width / 2, pieza.height / 2] });
      } else {
        CTXP.ctx.fillStyle = c.flash ? '#ffffff' : '#6e7a86';
        CTXP.ctx.fillRect(Math.round(cx - c.w / 2), Math.round(cy - c.h / 2), c.w, c.h);
      }
    }
    // Aviso de ataque grande y fase actual (indicadores de juego, no parte del sprite).
    if (b.aviso) {
      const k = 1 - b.aviso / (M.aviso || 24);
      const r = 1.5 + k * 3;
      CTXP.ctx.fillStyle = (b.aviso >> 2) % 2 ? '#ff5a3a' : '#ffd84a';
      CTXP.ctx.beginPath(); CTXP.ctx.arc(Math.round(x), Math.round(y + (M.anclas?.nariz?.[1] ?? 12)), r, 0, Math.PI * 2); CTXP.ctx.fill();
    }
    if (b.fase > 0 && b.estado !== 'eliminacion') {
      for (let i = 0; i < M.fases.length; i++) {
        CTXP.ctx.fillStyle = i <= b.fase ? '#ffd45a' : 'rgba(255,255,255,0.25)';
        CTXP.ctx.fillRect(Math.round(x - M.fases.length * 2 + i * 4), Math.round(y - M.h / 2 - 8), 3, 2);
      }
    }
    CTXP.logico();
  }

  function piezaPoseidon(c, b, x, y, t) {
    const g = CTXP.ctx;
    const cx = Math.round(x + c.dx), cy = Math.round(y + c.dy);
    const bordeX = Math.floor(c.w / 2), bordeY = Math.floor(c.h / 2);
    g.fillStyle = '#111e29';
    g.fillRect(cx - bordeX, cy - bordeY + 1, c.w, c.h - 2);
    g.fillRect(cx - bordeX + 1, cy - bordeY, c.w - 2, c.h);
    if (c.hp <= 0) {
      g.fillStyle = '#080f17';
      g.fillRect(cx - bordeX + 2, cy - bordeY + 2, c.w - 4, c.h - 4);
      g.fillStyle = '#93624b';
      g.fillRect(cx - bordeX + 2, cy + 1, 3, 2);
      g.fillRect(cx + bordeX - 4, cy - 3, 2, 2);
      return;
    }

    const brillo = c.flash ? '#f8fcff' : '#a4c7d5';
    g.fillStyle = c.flash ? '#deeff6' : '#526f80';
    g.fillRect(cx - bordeX + 1, cy - bordeY + 2, c.w - 2, c.h - 4);
    if (c.sprite === 'engines') {
      g.fillStyle = '#253949';
      g.fillRect(cx - 5, cy - 1, 10, 3);
      g.fillStyle = brillo;
      for (const dx of [-4, 0, 4]) g.fillRect(cx + dx - 1, cy - 2, 2, 4);
      return;
    }
    if (c.sprite === 'core') {
      const expuesto = b.fase >= b.def14.puntosDebiles[0].desdeFase;
      const apertura = expuesto ? 5 : b.fase === 1 ? 2 : 0;
      g.fillStyle = '#0b1624';
      g.fillRect(cx - apertura, cy - 4, apertura * 2, 8);
      if (expuesto) {
        g.fillStyle = CTXP.reducidos || (t >> 3) % 2 ? '#ffb55c' : '#ffd48b';
        g.fillRect(cx - 3, cy - 3, 6, 6);
        g.fillStyle = '#fff0c5';
        g.fillRect(cx - 1, cy - 1, 2, 2);
      }
      g.fillStyle = brillo;
      g.fillRect(cx - bordeX + 1, cy - 4, bordeX - 1 - apertura, 7);
      g.fillRect(cx + apertura, cy - 4, bordeX - 1 - apertura, 7);
      if (c.blindaje > 0) {
        g.fillStyle = '#6592a4';
        g.fillRect(cx - 4, cy - 5, 8, 1);
        g.fillRect(cx - 4, cy + 4, 8, 1);
      }
      return;
    }
    const principal = c.id === 'canionPrincipal';
    if (principal && (b.estado === 'transformacion' || b.transformado === 1)) {
      // La caja de impacto sigue siendo la pieza original; solo se alarga el cañón visible.
      const progreso = b.estado === 'transformacion'
        ? Math.max(0, Math.min(1, b.estadoT / (b.def14.transformaciones[b.fase]?.duracion ?? 48))) : 1;
      const extension = 8 + Math.round(14 * progreso);
      g.fillStyle = '#172b39';
      g.fillRect(cx - 5, cy - 4, 10, extension);
      g.fillStyle = c.flash ? '#f8fcff' : '#789cad';
      g.fillRect(cx - 3, cy - 3, 6, extension - 4);
      g.fillStyle = '#a4c7d5';
      g.fillRect(cx - 1, cy - 2, 2, extension - 7);
      g.fillStyle = '#253949';
      g.fillRect(cx - 6, cy + extension - 9, 12, 3);
      g.fillStyle = (t >> 3) % 2 ? '#ffb55c' : '#ffd48b';
      g.fillRect(cx - 3, cy + extension - 5, 6, 2);
      return;
    }
    const boca = principal ? 3 : 2;
    g.fillStyle = '#223644';
    g.fillRect(cx - boca - 1, cy - 2, boca * 2 + 2, principal ? 11 : 8);
    g.fillStyle = brillo;
    g.fillRect(cx - boca, cy - 1, boca * 2, principal ? 8 : 6);
    g.fillStyle = '#182831';
    g.fillRect(cx - boca + 1, cy + (principal ? 5 : 3), boca * 2 - 2, 2);
  }

  /** Etapa 14: dibuja un jefe principal desde su PNG por estado; encima van componentes vivos, puntos débiles y escudo, que cambian cada paso. */
  function jefe14(b, j) {
    const x = CTXP.ix(b), y = CTXP.iy(b), M = b.def14;
    const hoja = CTXP.HJ[b.id];
    if (b.estado === 'esperando') return;
    if (!hoja) { const J = CTXP.jefes[b.variante] ?? CTXP.jefes[1]; if (J) CTXP.dibujar(J, x, y, { flash: b.flash > 0 }); return; }
    CTXP.logico();
    const estado = ESTADOS_JEFE.includes(b.estado) ? b.estado : 'combate';
    const anim = hoja.def.animaciones?.[estado] ?? { cuadros: 1, pasosPorCuadro: 8 };
    const cuadro = anim.cuadros > 1 ? Math.floor(j.t / (anim.pasosPorCuadro ?? 8)) % anim.cuadros : 0;
    const lienzo = hoja.lienzo(estado, cuadro);
    const alfa = b.estado === 'eliminacion' ? 0.65 : 1;
    const escala = 0.5 * (b.w / M.w); // la hoja se dibuja a 112 px lógicos; la transformación agranda la caja y el sprite
    dibujarAnclado(CTXP.ctx, b.flash % 2 ? CTXP.blancoDe(lienzo) : lienzo, x, y, {
      escala, ancla: hoja.def.ancla ?? [lienzo.width / 2, lienzo.height / 2], alfa,
    });
    const poseidon = b.id === 'b01-poseidon';
    const mostrarPiezasPoseidon = poseidon && !['destruccion', 'recompensa', 'finalizacionNivel', 'eliminacion'].includes(estado);
    // Capas dinámicas: núcleo encendido cuando hay puntos débiles activos, daños con poca vida y escudo en sus ventanas.
    const capa = (nombre, c) => {
      const A = hoja.def.animaciones?.['capa' + nombre];
      if (!A) return;
      const k = A.cuadros > 1 ? Math.floor(j.t / (A.pasosPorCuadro ?? 8)) % A.cuadros : 0;
      dibujarAnclado(CTXP.ctx, hoja.lienzo('capa' + nombre, k), x, y, { escala, ancla: hoja.def.ancla ?? [112, 112], alfa: c ?? 1 });
    };
    if (!poseidon && b.fase > 0 && ['combate', 'danoCritico', 'transformacion'].includes(b.estado)) capa('Nucleo', 0.75);
    if (b.hp / b.hpMax < 0.45 && b.estado !== 'eliminacion') capa('Danos', 0.8);
    const S = M.escudo, e = b.escudo;
    if (S && e && b.fase >= S.desdeFase && b.fase <= S.hastaFase) {
      if (e.activo) capa('Escudo', 0.85);
      else if (e.t >= S.periodo - 30) capa('Escudo', 0.25 + 0.25 * ((j.t >> 2) % 2));
    }
    // Piezas compartidas (o recuadros): muestran retroceso, blindaje roto y componentes que aún no han aparecido.
    for (const c of b.componentes) {
      if (!c.visible) continue;
      if (poseidon) {
        if (mostrarPiezasPoseidon) piezaPoseidon(c, b, x, y, j.t);
        continue;
      }
      const cx = x + c.dx, cy = y + c.dy;
      if (c.hp <= 0) {
        CTXP.ctx.strokeStyle = '#3a2a22'; CTXP.ctx.lineWidth = 1;
        CTXP.ctx.beginPath(); CTXP.ctx.moveTo(cx - c.w / 2, cy - c.h / 2); CTXP.ctx.lineTo(cx + c.w / 2, cy + c.h / 2);
        CTXP.ctx.moveTo(cx + c.w / 2, cy - c.h / 2); CTXP.ctx.lineTo(cx - c.w / 2, cy + c.h / 2); CTXP.ctx.stroke();
      } else if (CTXP.HJC) {
        const pieza = CTXP.HJC.lienzo(c.sprite ?? 'components', c.flash ? 1 : 0);
        dibujarAnclado(CTXP.ctx, pieza, cx, cy, { escala: c.w / pieza.width, ancla: [pieza.width / 2, pieza.height / 2] });
        if (c.blindaje > 0) {
          CTXP.ctx.strokeStyle = '#d8f4ff'; CTXP.ctx.lineWidth = 1;
          CTXP.ctx.strokeRect(Math.round(cx - c.w / 2), Math.round(cy - c.h / 2), c.w, c.h);
        }
      } else {
        CTXP.ctx.fillStyle = c.flash ? '#ffffff' : '#6e7a86';
        CTXP.ctx.fillRect(Math.round(cx - c.w / 2), Math.round(cy - c.h / 2), c.w, c.h);
      }
    }
    // Aviso de patrón grande y contador de fases (información de juego, no parte del sprite).
    if (b.aviso) {
      const k = 1 - b.aviso / (M.aviso || 24), r = 1.5 + k * 3;
      CTXP.ctx.fillStyle = (b.aviso >> 2) % 2 ? '#ff5a3a' : '#ffd84a';
      CTXP.ctx.beginPath(); CTXP.ctx.arc(Math.round(x), Math.round(y + (M.anclas?.nariz?.[1] ?? 12)), r, 0, Math.PI * 2); CTXP.ctx.fill();
    }
    if (b.fase > 0 && b.estado !== 'eliminacion') {
      for (let i = 0; i < M.fases.length; i++) {
        CTXP.ctx.fillStyle = i <= b.fase ? '#ffd45a' : 'rgba(255,255,255,0.25)';
        CTXP.ctx.fillRect(Math.round(x - M.fases.length * 2 + i * 4), Math.round(y - b.h / 2 - 8), 3, 2);
      }
    }
    if (e?.activo) {
      CTXP.ctx.strokeStyle = '#8fe8ff'; CTXP.ctx.lineWidth = 1;
      CTXP.ctx.beginPath(); CTXP.ctx.ellipse(Math.round(x), Math.round(y), b.w / 2 + 3, b.h / 2 + 3, 0, 0, Math.PI * 2); CTXP.ctx.stroke();
    }
    CTXP.logico();
  }

  return { avisosDeEntrada, bombarderoDibujo, cazaHoja, enemigoAire, jefe14, marcaDeAviso, minijefe, minijefe13 };
}
