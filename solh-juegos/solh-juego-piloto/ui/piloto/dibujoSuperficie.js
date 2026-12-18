// LH Piloto: dibujo de los enemigos terrestres y marítimos (etapa 5) en el modo mejorado. Lo usa dibujo.js, que le pasa sus ayudantes.
// Capas, de abajo hacia arriba: estela y ondas (agua) o polvo (tierra), sombra, cuerpo (hoja de la lámina o procedural cacheado), torretas que giran
// por separado (solo en los modelos procedurales: en la lámina vienen pegadas al cuerpo y no se dibujan dos veces), fogonazo, aviso, daño.
// Nada de esto toca la simulación: las cajas de choque son las de superficie.js.
import { DURACION_HUNDIMIENTO, ESTADOS_SUBMARINO, SUPERFICIE, submarinoVulnerable } from './superficie.js';
import { estadoDano } from './bombarderos.js';
import { cuadroDe } from './animacion.js';
import { dibujarAnclado } from './sprites.js';
import { circulo as circuloArte } from './arte.js';
import { AVISO } from './mundo.js';

/**
 * Selección visual de superficie. Los tiempos y la vulnerabilidad del
 * submarino los sigue gobernando la simulación.
 */
export function fotogramaSuperficie(e, animaciones, impacto = null) {
  const A = animaciones, sub = e.sub?.estado;
  if (sub === 'atacando' && e.sub.t >= ESTADOS_SUBMARINO.atacando.dura - 24 && A.preparandoInmersion) {
    const t = e.sub.t - (ESTADOS_SUBMARINO.atacando.dura - 24);
    return { anim: 'preparandoInmersion', cuadro: cuadroDe(A.preparandoInmersion, t), espejo: false };
  }
  if (sub && A[sub] && ESTADOS_SUBMARINO[sub]) {
    const cuadros = A[sub].usar;
    const fase = e.sub.t / ESTADOS_SUBMARINO[sub].dura;
    const indice = Math.min(cuadros.length - 1, Math.floor(fase * cuadros.length));
    return { anim: sub, cuadro: cuadros[indice], espejo: false };
  }
  if (impacto) {
    const dx = impacto.x - e.x, limite = e.w / 6;
    const anim = dx < -limite ? 'impactoBabor' : dx > limite ? 'impactoEstribor' : 'impactoCentro';
    if (A[anim]) return { anim, cuadro: A[anim].usar[0], espejo: false };
  }
  const est = estadoDano(e.hp, e.hpMax);
  const tiempoCritico = e.t % 120;
  if (est === 3 && A.propulsion && tiempoCritico < 27) return { anim: 'propulsion', cuadro: cuadroDe(A.propulsion, tiempoCritico), espejo: false };
  if (est === 3 && A.critico && tiempoCritico >= 27 && tiempoCritico < 45) return { anim: 'critico', cuadro: A.critico.usar[0], espejo: false };
  if (est >= 2 && A.dano) return { anim: 'dano', cuadro: (est === 3 ? A.dano.usar.at(-1) : A.dano.usar[0]), espejo: false };
  if (e.disparoT > 3 && A.disparo) return { anim: 'disparo', cuadro: A.disparo.usar[0], espejo: false };
  if (e.sup.categoria === 'agua') {
    const deriva = e.x - (e.px ?? e.x);
    if (Math.abs(deriva) > 0.10) {
      const direccion = deriva > 0 ? 'derecha' : 'izquierda';
      if (A[direccion]) return { anim: direccion, cuadro: cuadroDe(A[direccion], e.t), espejo: false };
      // La hoja histórica del destructor contiene tres giros a babor.
      if (A.giro) return { anim: 'giro', cuadro: A.giro.usar[Math.min(A.giro.usar.length - 1, Math.floor(Math.abs(deriva)*4))], espejo: deriva > 0 };
    }
  }
  return { anim: 'normal', cuadro: e.andando || e.sup.categoria === 'agua' ? cuadroDe(A.normal, e.t) : 0, espejo: false };
}

/** Paletas de los modelos procedurales. */
const COLOR = {
  lancha: { base: '#8d97a0', borde: '#16161c', claro: '#b8c1c8', cubierta: '#5a636b', torreta: '#3c434a' },
  bateria: { base: '#4a5a3a', borde: '#2a3320', claro: '#7a8a5a', torreta: '#6b737b' },
  bunker: { base: '#9a948a', borde: '#55504a', claro: '#c2bcb0', metal: '#5d646c' },
  bateriaDoble: { base: '#5b6470', borde: '#2e333a', claro: '#8d96a2', franja: '#e0b23a', torreta: '#7a838e' },
  torpedera: { base: '#1f3354', borde: '#0d1626', claro: '#3c5a86', cubierta: '#2b4670' },
  corbeta: { base: '#7c8792', borde: '#3a4048', claro: '#a8b2bc', cubierta: '#68727c', torreta: '#566069' },
  submarino: { base: '#2b2f35', borde: '#0f1114', claro: '#5a626c', cubierta: '#3b4149', torreta: '#4a525b' },
  crucero: { base: '#3d434b', borde: '#16191d', claro: '#6b737d', cubierta: '#4b525b', rojo: '#b8342c', torreta: '#5a626c' },
};

export function crearDibujoSuperficie({ ctx, E, D, ix, iy, pixeles, logico, sombraDe, blancoDe, P, hojas = {} }) {
  const cuerpos = new Map();
  const oscuros = new WeakMap();

  /** Lienzo nuevo de w×h lógicos (a escala E). */
  function lienzo(w, h) { const c = document.createElement('canvas'); c.width = Math.ceil(w * E); c.height = Math.ceil(h * E); return c; }
  function rect(g, x, y, w, h, color) { g.fillStyle = color; g.fillRect(Math.round(x * E), Math.round(y * E), Math.max(1, Math.round(w * E)), Math.max(1, Math.round(h * E))); }

  /** Casco de barco con la proa hacia abajo (el barco avanza hacia el jugador): fila por fila, con borde, cubierta y brillo. */
  function casco(g, w, h, c, { proa = 0.28, popa = 0.08 } = {}) {
    const cx = w / 2;
    for (let y = 0; y < h; y += 0.5) {
      const k = y / h, ancho = k > 1 - proa ? w * Math.sqrt((1 - k) / proa) : k < popa ? w * (0.75 + 0.25 * (k / popa)) : w;
      rect(g, cx - ancho / 2 - 0.5, y, ancho + 1, 0.5, c.borde);
      rect(g, cx - ancho / 2, y, ancho, 0.5, c.base);
      rect(g, cx - ancho / 2, y, Math.max(0.5, ancho * 0.18), 0.5, c.claro);
    }
  }

  /** Cuerpo procedural de cada modelo (sin torretas: esas giran aparte). Se arma una sola vez y se reutiliza. */
  function cuerpo(tipo) {
    if (cuerpos.has(tipo)) return cuerpos.get(tipo);
    const S = SUPERFICIE[tipo], c = COLOR[tipo], m = 2, L = lienzo(S.w + m * 2, S.h + m * 2), g = L.getContext('2d');
    g.translate(m * E, m * E);
    const { w, h } = S;
    if (tipo === 'lancha') {
      casco(g, w, h, c, { proa: 0.3 });
      rect(g, w / 2 - 2, h * 0.55, 4, 5, c.cubierta); rect(g, w / 2 - 1.5, h * 0.55, 3, 1, '#8fd3ff');
    } else if (tipo === 'bateria') {
      for (let r = 5.6; r > 0; r -= 0.5) circuloArte(g, (w / 2) * E, (h / 2) * E, r * E, r > 5.1 ? c.borde : r > 4.2 ? c.base : r > 3.6 ? c.claro : c.base);
      for (let i = 0; i < 8; i++) { const a = (i / 8) * Math.PI * 2; rect(g, w / 2 + Math.cos(a) * 4.6 - 0.4, h / 2 + Math.sin(a) * 4.6 - 0.4, 0.8, 0.8, c.borde); }
    } else if (tipo === 'bunker') {
      rect(g, -0.5, -0.5, w + 1, h + 1, c.borde); rect(g, 0, 0, w, h, c.base); rect(g, 0, 0, w, 1.2, c.claro);
      for (let i = 0; i < 4; i++) rect(g, 1 + i * 4.8, 3, 4, 3, i % 2 ? '#8a847a' : '#a39d92'); // placas de hormigón
      rect(g, 2, 8, w - 4, 3, c.metal); rect(g, 2, 8, w - 4, 0.6, '#8e959d'); // blindaje metálico
      for (const dx of [-6, 0, 6]) { rect(g, w / 2 + dx - 1.5, h - 3.6, 3, 1.4, '#1a1a1c'); rect(g, w / 2 + dx - 0.5, h - 2.6, 1, 3, '#3a3f45'); } // troneras y cañones
    } else if (tipo === 'bateriaDoble') {
      rect(g, -0.5, -0.5, w + 1, h + 1, c.borde); rect(g, 0, 0, w, h, c.base); rect(g, 0, 0, w, 1, c.claro);
      for (let i = 0; i < w; i += 2) rect(g, i, h - 1.2, 1, 1.2, i % 4 ? '#222' : c.franja); // franja de peligro
      for (const dx of [-5, 5]) circuloArte(g, (w / 2 + dx) * E, (h / 2) * E, 3.6 * E, '#3c434a');
    } else if (tipo === 'torpedera') {
      casco(g, w, h, c, { proa: 0.35 });
      rect(g, w / 2 - 1.2, h * 0.25, 2.4, 4, c.cubierta); rect(g, w / 2 - 0.8, h * 0.28, 1.6, 0.8, '#8fd3ff');
      for (const dx of [-1, 1]) rect(g, w / 2 + dx * 3.2 - 0.5, h * 0.4, 1, 5, '#0b1220'); // tubos lanzatorpedos laterales
    } else if (tipo === 'corbeta') {
      casco(g, w, h, c);
      rect(g, w / 2 - 2.5, h * 0.36, 5, 7, c.cubierta); rect(g, w / 2 - 2, h * 0.38, 4, 1, '#8fd3ff'); rect(g, w / 2 - 0.5, h * 0.3, 1, 2, '#2a2f35'); // puente y mástil
    } else if (tipo === 'submarino') {
      for (let y = 0; y < h; y += 0.5) { const k = y / h, a = w * Math.sin(Math.PI * Math.min(1, k * 1.05)) ** 0.6; rect(g, w / 2 - a / 2 - 0.4, y, a + 0.8, 0.5, c.borde); rect(g, w / 2 - a / 2, y, a, 0.5, c.base); rect(g, w / 2 - a / 2, y, a * 0.2, 0.5, c.claro); }
      rect(g, w / 2 - 1.6, h * 0.36, 3.2, 6, c.cubierta); rect(g, w / 2 - 1.6, h * 0.36, 3.2, 0.8, c.claro); // torre de mando
    } else if (tipo === 'crucero') {
      casco(g, w, h, c, { proa: 0.22 });
      for (let y = 4; y < h - 8; y += 6) rect(g, 1.5, y, w - 3, 0.6, c.rojo); // detalles rojos
      rect(g, w / 2 - 3.5, h * 0.42, 7, 8, c.cubierta); rect(g, w / 2 - 3, h * 0.44, 6, 1, '#8fd3ff'); rect(g, w / 2 - 1, h * 0.36, 2, 3, '#22262b');
    }
    cuerpos.set(tipo, L);
    return L;
  }

  function oscuroDe(c) {
    let o = oscuros.get(c);
    if (!o) {
      o = document.createElement('canvas'); o.width = c.width; o.height = c.height;
      const g = o.getContext('2d'); g.drawImage(c, 0, 0); g.globalCompositeOperation = 'source-atop'; g.fillStyle = 'rgba(28, 22, 18, 0.72)'; g.fillRect(0, 0, o.width, o.height);
      oscuros.set(c, o);
    }
    return o;
  }

  /** Torreta procedural: base redonda y uno o dos cañones hacia su ángulo, con retroceso y fogonazo al disparar. */
  function torreta(x, y, T, ang, color, disparoT) {
    const retro = disparoT > 3 ? 1.2 : 0, r = T.canones === 2 ? 2.3 : 1.7;
    const cs = Math.cos(ang), sn = Math.sin(ang);
    for (const lado of T.canones === 2 ? [-0.8, 0.8] : [0]) {
      for (let d = r * 0.6; d < T.largo - retro; d += 0.5) {
        const px = x + cs * d - sn * lado, py = y + sn * d + cs * lado;
        ctx.fillStyle = '#16181c'; ctx.fillRect(D(px) - E / 2 - 1, D(py) - E / 2 - 1, E + 2, E + 2);
      }
      for (let d = r * 0.6; d < T.largo - retro; d += 0.5) {
        const px = x + cs * d - sn * lado, py = y + sn * d + cs * lado;
        ctx.fillStyle = '#5b636c'; ctx.fillRect(D(px) - E / 2, D(py) - E / 2, E, E);
      }
    }
    circuloArte(ctx, D(x), D(y), (r + 0.5) * E, '#16181c');
    circuloArte(ctx, D(x), D(y), r * E, color);
    circuloArte(ctx, D(x - 0.5), D(y - 0.5), r * 0.45 * E, '#a7b0ba');
    if (disparoT > 3) circuloArte(ctx, D(x + cs * (T.largo + 1)), D(y + sn * (T.largo + 1)), 1.6 * E, disparoT % 2 ? '#fff3a0' : '#ffb13a');
  }

  function efectoMaritimo(anim, x, y, escala, alfa, rotacion = 0, espejo = false) {
    const hoja = hojas.efectosMaritimos;
    if (!hoja?.def.animaciones[anim]) return false;
    const lz = hoja.lienzo(anim, 0);
    dibujarAnclado(ctx, lz, x * E, y * E, { escala: espejo ? -escala : escala, escalaY: escala, alfa, rotacion });
    return true;
  }

  /** Espuma independiente del casco. La estela sigue el desplazamiento en el agua. */
  function estela(e, j, x, y, alfa) {
    const S = e.sup, t = e.t;
    const dx = e.x - (e.px ?? e.x);
    const dy = e.y - (e.py ?? e.y) - (j.scroll - (j.scrollPrev ?? j.scroll));
    const vel = Math.min(0.8, Math.hypot(dx, dy));
    // El casco mira hacia abajo. La estela acompaña la deriva sin hacer aparecer espuma en la proa.
    const deriva = Math.max(-0.75, Math.min(0.75, dx * 1.8));
    const largo = 6 + vel * 32;
    const popa = y - S.h / 2;
    if (efectoMaritimo('estela', x - deriva * largo * .32, popa - largo * .30,
                        largo * E / 50, (0.18 + vel * .45) * alfa, -deriva * .35)) {
      for (const lado of [-1, 1]) {
        efectoMaritimo('espuma', x + lado * S.w * .48, y + S.h * .36,
                       Math.max(.16, S.w * E / 52), (.16 + vel * .38) * alfa, 0, lado > 0);
      }
      return;
    }
    ctx.fillStyle = '#ebf6ff';
    ctx.globalAlpha = (0.16 + vel * 0.48) * alfa;
    for (let i = 1; i < largo; i += 1.5) {
      if ((i + t * (0.12 + vel * 0.3)) % 3 >= 1.6) continue;
      const ab = S.w * 0.35 + i * 0.46, cx = x - i * deriva;
      ctx.fillRect(D(cx - ab), D(popa - i), E, E);
      ctx.fillRect(D(cx + ab) - E, D(popa - i), E, E);
    }
    for (const lado of [-1, 1]) {
      ctx.globalAlpha = (0.14 + vel * 0.5 + lado * deriva * 0.12) * alfa;
      for (let i = 0; i < 4; i++) {
        const yy = y + S.h / 2 - i * 1.2 + ((t >> 3) % 2) * 0.5;
        ctx.fillRect(D(x + lado * (S.w * 0.45 + i * 0.3)) - (lado > 0 ? E : 0), D(yy), E, E);
      }
    }
    ctx.globalAlpha = 1;
  }

  /** Daño visible por % de vida (solo dibujo): marcas leves, humo intermitente, humo intenso con fuego y chispas. */
  function dano(e, x, y) {
    const est = estadoDano(e.hp, e.hpMax);
    if (est >= 1) { ctx.fillStyle = 'rgba(25, 18, 12, 0.7)'; for (let i = 0; i < est + 1; i++) { const dx = ((i * 37) % 7) - 3, dy = ((i * 53) % Math.max(3, e.h - 4)) - e.h / 2 + 2; ctx.fillRect(D(x + dx), D(y + dy), 2 * E, E); } }
    if (!P) return;
    if (est === 2 && e.t % 12 === 0) P.humo(x, y - 2, 1);
    if (est === 3) {
      if (e.t % 4 === 0) P.humo(x + ((e.t >> 2) % 3) - 1, y - 2, 2);
      if (e.t % 16 === 0) P.fragmentos(x, y, 2);
      if (e.t % 6 === 0) P.fuego(x, y - 2, 1, false); // fuego sobre el vehículo o la embarcación en estado crítico
      circuloArte(ctx, D(x + 1), D(y - 1), (1.2 + ((e.t >> 2) % 2) * 0.6) * E, (e.t >> 2) % 2 ? '#ffb13a' : '#ff6a2a');
    }
  }

  /** Destello breve y localizado sobre el casco; es solo visual y no interviene en el impacto ni en la colisión. */
  function chispaImpacto(m) {
    const x = D(m.x), y = D(m.y), paso = Math.max(0, Math.min(4, m.t ?? 0));
    const brazo = (3 + (paso & 1)) * E;
    ctx.save();
    ctx.globalAlpha = 1 - paso * 0.13;
    ctx.fillStyle = '#ff8b36';
    ctx.fillRect(x - brazo, y - E, E, E);
    ctx.fillRect(x + brazo, y - E, E, E);
    ctx.fillRect(x - E, y - brazo, E, E);
    ctx.fillRect(x - E, y + brazo, E, E);
    ctx.fillStyle = '#fff4bd';
    ctx.fillRect(x - E, y - E, 2 * E, 2 * E);
    ctx.restore();
  }

  /** Llama y humo en la popa cuando se muestra la pose de propulsión averiada; el movimiento real no cambia. */
  function motorAveriado(e, x, y) {
    const cx = D(x), popa = D(y - e.sup.h / 2 + 1), fase = e.t >> 2;
    const deriva = (fase % 3) - 1;
    ctx.save();
    ctx.fillStyle = '#ff522e';
    ctx.fillRect(cx - E, popa - E, 2 * E, 3 * E);
    ctx.fillStyle = '#ffd05a';
    ctx.fillRect(cx, popa - (2 + (fase & 1)) * E, E, 2 * E);
    ctx.globalAlpha = 0.8;
    ctx.fillStyle = '#8993a0';
    ctx.fillRect(cx + deriva * E, popa - (5 + (fase % 2)) * E, E, 2 * E);
    ctx.restore();
  }

  /** Aviso de ataque fuerte: los puntos de disparo se iluminan y crecen hasta que sale el ataque. */
  function aviso(e, x, y) {
    if (!(e.aviso > 0)) return;
    const k = 1 - e.aviso / AVISO, puntos = e.sup.puntosDisparo ?? [];
    for (const p of puntos) circuloArte(ctx, D(x + p.dx), D(y + p.dy), (1 + k * 2) * E, (e.aviso >> 2) % 2 ? '#ff5a3a' : '#ffd84a');
  }

  /** Submarino sumergido o preparándose: sombra oscura bajo el agua y, antes de emerger, burbujas y ondas (advertencia). */
  function submarinoBajoAgua(e, x, y) {
    const s = e.sub;
    ctx.globalAlpha = s.estado === 'sumergido' ? 0.18 : 0.3;
    ctx.fillStyle = '#06121e';
    for (let dy = -e.h / 2; dy < e.h / 2; dy += 1) { const k = (dy + e.h / 2) / e.h, a = e.w * Math.sin(Math.PI * k) ** 0.6; ctx.fillRect(D(x - a / 2), D(y + dy), Math.max(1, D(a)), E); }
    ctx.globalAlpha = 1;
    if (s.estado === 'preparando') {
      const k = s.t / ESTADOS_SUBMARINO.preparando.dura;
      if (efectoMaritimo('ondas', x, y, .35 + k * .33, .22 + k * .38)) {
        efectoMaritimo('burbujas', x, y - k * 3, .25, .30 + k * .48);
        return;
      }
      ctx.strokeStyle = `rgba(220, 240, 255, ${0.25 + k * 0.45})`; ctx.lineWidth = Math.max(1, E / 2);
      for (let i = 0; i < 2; i++) { const r = ((s.t * 0.25 + i * 5) % 10) + 3; ctx.beginPath(); ctx.ellipse(D(x), D(y), r * E * 0.8, r * E * 1.4, 0, 0, Math.PI * 2); ctx.stroke(); }
      ctx.fillStyle = 'rgba(240, 250, 255, 0.85)';
      for (let i = 0; i < 3 + k * 6; i++) { const bx = x + Math.sin(i * 2.3 + s.t * 0.1) * e.w * 0.6, by = y + ((i * 7 + s.t * 0.4) % e.h) - e.h / 2; ctx.fillRect(D(bx), D(by), E, E); }
    }
  }

  /** Un enemigo de superficie vivo. */
  function enemigo(e, j) {
    const S = e.sup, x = ix(e), y = iy(e), hoja = S.hoja ? hojas[S.hoja] : null, naval = S.categoria === 'agua';
    pixeles();
    if (e.sub && !['emergiendo', 'superficie', 'atacando', 'sumergiendose'].includes(e.sub.estado)) {
      submarinoBajoAgua(e, x, y);
      if (e.sub.estado === 'preparando' && hoja?.def.animaciones.preparando) {
        const f = fotogramaSuperficie(e, hoja.def.animaciones);
        dibujarAnclado(ctx, hoja.lienzo(f.anim, f.cuadro), x * E, y * E, { alfa: .60 });
      }
      logico();
      return;
    }
    const bob = naval ? Math.sin(e.t * 0.06 + e.x) * 0.35 : 0; // oscilación suave, solo visual
    // La espuma desaparece a medida que el submarino baja, junto con el casco.
    let alfa = 1;
    if (e.sub?.estado === 'emergiendo') alfa = 0.35 + 0.65 * (e.sub.t / ESTADOS_SUBMARINO.emergiendo.dura);
    if (e.sub?.estado === 'sumergiendose') alfa = 1 - 0.65 * (e.sub.t / ESTADOS_SUBMARINO.sumergiendose.dura);
    if (naval) estela(e, j, x, y, alfa);
    else if (P && j.mapa.tema.id === 'desierto' && e.andando && e.t % 14 === 0) P.humo(x - Math.cos(e.rumbo) * S.h * 0.4, y - Math.sin(e.rumbo) * S.h * 0.4, 1); // polvo de las orugas
    const rot = S.movimiento.tipo === 'oruga' ? e.rumbo - Math.PI / 2 : 0;
    let lz, espejo = false, usarDestello = e.flash > 0, impacto = null, animActual = 'normal';
    if (hoja) {
      impacto = usarDestello && naval ? j.impactos?.findLast(m => m.entidad === e && m.t <= 4) : null;
      const elegido = fotogramaSuperficie(e, hoja.def.animaciones, impacto);
      animActual = elegido.anim;
      if (elegido.anim.startsWith('impacto')) usarDestello = false;
      lz = hoja.lienzo(elegido.anim, elegido.cuadro);
      espejo = elegido.espejo;
    } else lz = cuerpo(e.tipo);
    const escala = espejo ? -1 : 1;
    const sombra = naval ? 1.5 : 2.5;
    dibujarAnclado(ctx, sombraDe(lz), (x + sombra) * E, (y + sombra + bob) * E, { rotacion: rot, alfa: 0.6 * alfa, escala, escalaY: 1 });
    // De noche, un borde claro tenue para que los cascos oscuros se distingan del agua.
    if (j.mapa.tema.noche) for (const [dx, dy] of [[-1, 0], [1, 0], [0, -1], [0, 1]]) dibujarAnclado(ctx, blancoDe(lz), x * E + dx, (y + bob) * E + dy, { rotacion: rot, alfa: 0.3 * alfa, escala, escalaY: 1 });
    dibujarAnclado(ctx, usarDestello ? blancoDe(lz) : lz, x * E, (y + bob) * E, { rotacion: rot, alfa, escala, escalaY: 1 });
    if (!hoja) S.torretas.forEach((T, i) => torreta(x + T.dx, y + T.dy + bob, T, e.angs[i], COLOR[e.tipo]?.torreta ?? '#6b737b', e.disparoT));
    else if (e.disparoT > 3 && S.torretas.length) { const T = S.torretas[0], a = e.angs[0]; circuloArte(ctx, D(x + T.dx + Math.cos(a) * T.largo), D(y + T.dy + Math.sin(a) * T.largo), 1.6 * E, '#fff3a0'); }
    aviso(e, x, y + bob);
    dano(e, x, y + bob);
    if (impacto) chispaImpacto(impacto);
    if (naval && animActual === 'propulsion') motorAveriado(e, x, y + bob);
    logico();
  }

  /** Restos: la destrucción de la lámina (si hay), después el casco quemado (tierra) o el barco que se hunde con burbujas (agua). */
  function resto(r) {
    const S = SUPERFICIE[r.tipo], x = ix(r), y = iy(r), hoja = S.hoja ? hojas[S.hoja] : null;
    pixeles();
    let lz = hoja ? hoja.lienzo('normal', 0) : cuerpo(r.tipo);
    const rot = S.movimiento.tipo === 'oruga' ? (r.rumbo ?? Math.PI / 2) - Math.PI / 2 : 0;
    if (r.naval) {
      const k = Math.min(1, r.t / DURACION_HUNDIMIENTO);
      const hundimiento = hoja?.def.animaciones.hundimiento;
      if (hundimiento && r.t >= 30) {
        const cuadro = cuadroDe(hundimiento, r.t - 30);
        dibujarAnclado(ctx, hoja.lienzo('hundimiento', cuadro), x * E, y * E, { alfa: 1 - k * .55 });
        efectoMaritimo('ondas', x, y - 2, .55 + k * .45, .42 * (1 - k));
        efectoMaritimo('burbujas', x - 2, y - k * 4, .28, .55 * (1 - k));
        efectoMaritimo('restos', x + k * 6, y + 6, .55, .56 * (1 - k));
      } else {
        dibujarAnclado(ctx, oscuroDe(lz), x * E, (y + k * 3) * E, { alfa: 1 - k, escala: 1 - k * 0.25 });
      }
      if (P && r.t % 5 === 0 && r.t < 140) P.humo(x + ((r.t >> 3) % 3) - 1, y, 1);
      // Hundimiento: burbujas y ondas (solo en el agua: los restos navales siempre lo están).
      if (P && r.t % 9 === 0 && r.t < DURACION_HUNDIMIENTO) P.emitir('burbujas', x, y, { cantidad: 2 });
      if (P && r.t === 2) P.emitir('ondasAgua', x, y, { cantidad: 2 });
      ctx.fillStyle = 'rgba(240, 250, 255, 0.8)';
      for (let i = 0; i < 4; i++) ctx.fillRect(D(x + Math.sin(i * 1.7 + r.t * 0.15) * S.w * 0.5), D(y + ((i * 9 + r.t * 0.3) % S.h) - S.h / 2), E, E);
    } else {
      dibujarAnclado(ctx, oscuroDe(lz), x * E, y * E, { rotacion: rot });
      if (P && r.t % 20 === 0) P.emitir('humoSuelo', x, y - 1, { cantidad: 1 });
      // Fuego residual de la estructura destruida: se apaga al rato (y se va con el escenario: nunca queda fuera de pantalla).
      if (P && r.t % 10 === 0 && r.t < 150) P.fuego(x + ((r.t >> 4) % 3) - 1, y - 1, 1, true);
    }
    const destruccion = hoja?.def.animaciones.destruccion;
    if (destruccion && r.t < 30) {
      const k = Math.floor(r.t / (destruccion.pasosPorCuadro ?? 10));
      if (k < destruccion.usar.length) dibujarAnclado(ctx, hoja.lienzo('destruccion', destruccion.usar[k]), x * E, y * E, { escala: r.naval ? 1 : 1.3 });
    }
    logico();
  }

  return { enemigo, resto, vulnerable: submarinoVulnerable };
}
