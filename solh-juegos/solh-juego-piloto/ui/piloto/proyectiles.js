// LH Piloto: el sistema central de proyectiles (etapa 6). Una sola lógica para los disparos del jugador, las escoltas, los cazas, los bombarderos,
// los vehículos, los barcos y los jefes: creación (con pool de objetos), movimiento, vida, guiado, fragmentación, haces láser, patrones que duran
// varios pasos, choques (con barrido y penetración) y efectos de impacto. Las definiciones salen de armas.js; este módulo no conoce armas concretas.
//
// Compatibilidad: los proyectiles de la versión 1.0 (ametralladora del jugador, bala circular y misil enemigos) se mueven, chocan y desaparecen
// exactamente igual que antes (mismas cajas, mismo orden de choque, mismos límites de pantalla). `pruebas/huella.mjs` lo comprueba paso a paso.
import { ANCHO, ALTO } from './constantes.js';
import { PROYECTILES, ARMAS, PATRONES, claseDeBlanco } from './armas.js';
import { gruposConEfectos, modsNeutros } from './premios.js';
const MODS_NEUTROS = modsNeutros();

const POOL_MAX = 2000;
const IMPACTO_PASOS = 8;
/** Rejilla de columnas para no comparar cada proyectil con todos los enemigos cuando hay muchos (mismo resultado que recorrer la lista). */
const COL = 16, MARGEN = 64, NCOL = Math.ceil((ANCHO + MARGEN * 2) / COL);
const choca = (a, b) => Math.abs(a.x - b.x) * 2 < (a.w + b.w) && Math.abs(a.y - b.y) * 2 < (a.h + b.h);
const defDe = (b, aliado) => PROYECTILES[b.tipo] ?? PROYECTILES[aliado ? 'ametralladora' : 'circular'];

/** Estado del sistema (vive en `juego.proy`; no es parte de la partida: no cambia la simulación). */
export function crearSistema() {
  return { pool: [], impactosPool: [], programas: [], cols: Array.from({ length: NCOL }, () => []), caja: { x: 0, y: 0, w: 0, h: 0 }, nImpactos: 0, creados: 0, reciclados: 0 };
}

// ---------------------------------------------------------------- creación y reciclado

/** Un proyectil del pool (o nuevo si el pool está vacío), con todos sus campos inicializados (forma fija: el motor de JS lo agradece). */
function tomar(S) {
  const b = S.pool.pop();
  if (b) { S.reciclados++; return b; }
  S.creados++;
  return { tipo: '', aspecto: null, x: 0, y: 0, px: 0, py: 0, vx: 0, vy: 0, t: 0, vida: 0, dano: 1, w: 0, h: 0, penetra: 0, golpeados: [], vivo: true, estado: '', objetivo: null, hp: 0, misil: false, sigue: null, dx: 0, dy: 0, toques: null, pasoT: 0 };
}
function soltar(S, b) {
  b.vivo = false; b.objetivo = null; b.sigue = null; b.golpeados.length = 0; b.toques?.clear();
  if (S.pool.length < POOL_MAX) S.pool.push(b);
}

/** Crea un proyectil del tipo `tipo` en `lista` (j.balas o j.balasEnemigas). */
export function nuevaBala(j, lista, tipo, x, y, vx, vy) {
  const D = PROYECTILES[tipo], b = tomar(j.proy);
  b.tipo = tipo; b.aspecto = null; b.x = x; b.y = y; b.px = x; b.py = y; b.vx = vx; b.vy = vy; b.t = 0; b.vida = D.vida; b.dano = D.dano;
  b.w = D.crece ? D.crece.de : D.caja.w; b.h = D.caja.h; b.penetra = D.penetra; b.vivo = true; b.estado = D.haz ? 'carga' : 'vuelo';
  b.objetivo = null; b.hp = D.hp ?? 0; b.misil = tipo === 'misilEnemigo'; b.sigue = null; b.dx = 0; b.dy = 0; b.pasoT = 0;
  if (D.haz) { b.toques ??= new Map(); b.toques.clear(); }
  lista.push(b);
  return b;
}

/** Un proyectil enemigo con ángulo y velocidad (la fórmula de la 1.0: vx = cos·v, vy = sin·v). Respeta el tope de proyectiles enemigos. */
export function emitirEnemigo(j, x, y, ang, vel, tipo = 'circular', aspecto = null) {
  if (j.balasEnemigas.length >= j.armas.maxBalasEnemigas) return null;
  const b = nuevaBala(j, j.balasEnemigas, tipo, x, y, Math.cos(ang) * vel, Math.sin(ang) * vel);
  b.aspecto = aspecto;
  if (PROYECTILES[tipo].haz) b.vida = PROYECTILES[tipo].haz.carga + PROYECTILES[tipo].haz.activo;
  return b;
}

/** Vacía una lista de proyectiles devolviéndolos al pool. */
export function vaciar(j, lista) {
  for (const b of lista) if (b.golpeados) soltar(j.proy, b);
  lista.length = 0;
}
/** Quita de la lista los que ya no están vivos, sin cambiar el orden de los demás (y sin crear una lista nueva). */
function compactar(S, lista) {
  let k = 0;
  for (let i = 0; i < lista.length; i++) {
    const b = lista[i];
    if (b.vivo !== false) lista[k++] = b;
    else if (b.golpeados) soltar(S, b);
  }
  lista.length = k;
}

// ---------------------------------------------------------------- disparos del jugador

/**
 * Dispara las armas del jugador según su nivel de potencia (o el arma forzada en desarrollo) y la superarma. Devuelve true si salió el disparo
 * principal (con él disparan las escoltas y suena el disparo). Se llama después de descontar `p.fuegoT`.
 */
export function dispararJugador(j, p, entrada) {
  const S = j.proy;
  if (p.recargaHaz) p.recargaHaz--;
  // Superarma (desarrollo): se activa con `especial` si hay cargas; dispara sola mientras dura.
  if (j.armas.superarma && entrada.especial && !p.super && j.cargasSuper > 0 && !p.rizo) {
    j.cargasSuper--; p.super = ARMAS.superarma.duracion; p.superT = 0; j.eventos.push('arma:superarma'); j.eventos.push('superarma');
  }
  if (p.super) {
    p.super--;
    if (!p.rizo && --p.superT <= 0) { p.superT = ARMAS.superarma.cadencia; tirar(j, p, ARMAS.superarma, ARMAS.superarma.bocas); }
  }
  // Etapa 8: con efectos activos (láser, misiles, potencia máxima) los grupos cambian; sin efectos, los mismos de siempre (gruposDe).
  // Etapa 15: el cañón de plasma de Omega sustituye al armamento mientras dura; es un grupo más, no un bucle nuevo.
  const grupos = p.plasma > 0
    ? [{ arma: 'plasma', bocas: [{ dx: -5, dy: -8, ang: -0.1 }, { dx: 0, dy: -8, ang: 0 }, { dx: 5, dy: -8, ang: 0.1 }], cadencia: 6 }]
    : gruposConEfectos(j.armas, j.potencia, j.mods ?? MODS_NEUTROS);
  let principal = false;
  for (let i = 0; i < grupos.length; i++) {
    const g = grupos[i], A = ARMAS[g.arma];
    if (i === 0) {
      if (!entrada.fuego || p.fuegoT > 0 || p.rizo) continue;
      if (A.especial === 'haz') {
        if (p.haz || p.recargaHaz) continue;
        const bo = (g.bocas ?? A.bocas)[0], b = nuevaBala(j, j.balas, A.proyectil, p.x + bo.dx, p.y + bo.dy, 0, 0);
        b.dx = bo.dx; b.dy = bo.dy; b.sigue = p; b.vida = PROYECTILES[A.proyectil].haz.carga + A.duracion; b.dano = A.dano;
        p.haz = b;
      } else tirar(j, p, A, g.bocas ?? A.bocas);
      // Disparo rápido: el intervalo se divide por el factor y el resto (fuegoT en (−1, 0]) se arrastra; sin efecto, el mismo entero de siempre.
      // `p.cadencia` y `p.impulso` son del avión (etapa 15); en Classic valen 1 y 0, así que la cuenta es idéntica a la 1.0.
      const cad = (j.mods?.cadencia ?? 1) * (p.cadencia ?? 1) * (p.impulso ? 1.6 : 1);
      p.fuegoT = cad === 1 ? g.cadencia ?? A.cadencia : Math.max(-1, p.fuegoT) + (g.cadencia ?? A.cadencia) / cad;
      principal = true;
      if (A.sonido !== 'disparo') j.eventos.push('arma:' + A.sonido);
    } else {
      // Grupos secundarios (misiles del nivel máximo): contador propio; disparan mientras se mantenga el botón.
      p.armasT ??= [];
      if (p.armasT[i]) p.armasT[i]--;
      if (!entrada.fuego || p.rizo || p.armasT[i]) continue;
      tirar(j, p, A, g.bocas ?? A.bocas);
      p.armasT[i] = g.cadencia ?? A.cadencia;
      if (A.sonido !== 'disparo') j.eventos.push('arma:' + A.sonido);
    }
  }
  return principal;
}
/** Un proyectil por boca: sale de (x + dx, y + dy) con el ángulo de la boca (0 = hacia arriba). Igual que la 1.0: vx = sin·v, vy = −cos·v. */
function tirar(j, p, A, bocas) {
  for (const bo of bocas) {
    const b = nuevaBala(j, j.balas, A.proyectil, p.x + bo.dx, p.y + bo.dy, Math.sin(bo.ang) * A.vel, -Math.cos(bo.ang) * A.vel);
    b.dano = A.dano * (p.dano ?? 1);
    if (p.plasma > 0) b.danoJefe = A.danoJefe ?? 2; // limita el plasma de Omega contra jefes
  }
}
/** Disparo de una escolta: la ametralladora de siempre, desde su lugar. */
export function disparoEscolta(j, e) { nuevaBala(j, j.balas, 'ametralladora', e.x, e.y - 6, 0, -5); }

// ---------------------------------------------------------------- patrones enemigos

const anguloAl = (j, x, y) => Math.atan2(j.jugador.y - y, j.jugador.x - x);
/**
 * Lanza un patrón de PATRONES desde `origen`. Los inmediatos emiten ya; los programas (ráfaga, espiral, alternado, secuencial, coordinado) siguen
 * en los pasos siguientes (`actualizarProgramas`). `opciones.ang` por omisión: hacia el jugador.
 */
export function lanzarPatron(j, nombre, origen, opciones = {}) {
  const o = { x: origen.x, y: origen.y }, op = { ang: anguloAl(j, o.x, o.y), ...opciones };
  const emitir = (x, y, ang, vel, tipo) => emitirEnemigo(j, x, y, ang, vel, tipo);
  const r = PATRONES[nombre](o, op, emitir);
  if (r && r.pasos) j.proy.programas.push({ prog: r, o, k: 0, espera: 0 });
  return r;
}
/** Avanza los patrones de varios pasos. Solo emiten si el jugador está vivo (como los ataques de la campaña). */
export function actualizarProgramas(j, vivo) {
  const P = j.proy.programas;
  let k = 0;
  for (let i = 0; i < P.length; i++) {
    const pr = P[i];
    if (--pr.espera <= 0) {
      if (vivo) {
        const c = { ang: anguloAl(j, pr.o.x, pr.o.y), emitir: (x, y, ang, vel, tipo) => emitirEnemigo(j, x, y, ang, vel, tipo), apuntar: (x, y) => anguloAl(j, x, y) };
        pr.prog.paso(pr.k, c);
      }
      pr.k++; pr.espera = pr.prog.cada;
    }
    if (pr.k < pr.prog.pasos) P[k++] = pr;
  }
  P.length = k;
}

// ---------------------------------------------------------------- movimiento

const normal = a => Math.atan2(Math.sin(a), Math.cos(a));
/** Gira la velocidad de `b` hacia (tx, ty) como mucho `giro` radianes, con rapidez `v`. */
function girarHacia(b, tx, ty, giro, v) {
  const a = Math.atan2(b.vy, b.vx), d = normal(Math.atan2(ty - b.y, tx - b.x) - a), n = a + Math.max(-giro, Math.min(giro, d));
  b.vx = Math.cos(n) * v; b.vy = Math.sin(n) * v;
  return Math.abs(d);
}
/**
 * Blanco de un misil aliado: el enemigo vulnerable más cercano por delante, con preferencia por los que no persigue otro misil (así una salida de
 * dos misiles se reparte). Empate: el primero de la lista. Determinista.
 */
const perseguidoPor = (j, e) => { let n = 0; for (const x of j.balas) if (x.objetivo === e) n++; return n; };
function buscarBlanco(j, b, vulnerable) {
  let mejor = null, md = Infinity;
  for (const e of j.enemigos) {
    if (e.hp <= 0 || e.y < 0 || e.y > b.y + 24 || !vulnerable(e)) continue;
    const d = Math.abs(e.x - b.x) * 1.5 + (b.y - e.y) + perseguidoPor(j, e) * 120;
    if (d < md) { md = d; mejor = e; }
  }
  if (j.jefe && !j.jefe.muriendo && j.jefe.y > 0 && j.jefe.y < b.y + 24) { const d = Math.abs(j.jefe.x - b.x) * 1.5 + (b.y - j.jefe.y); if (d < md) mejor = j.jefe; }
  return mejor;
}

/**
 * Mueve todos los proyectiles un paso y quita los que salen de la pantalla o terminan su vida. Los de la 1.0 solo suman su velocidad.
 * `vulnerable(e)`: si un enemigo puede recibir disparos (para elegir blancos).
 */
export function moverProyectiles(j, vulnerable) {
  const S = j.proy;
  for (let i = 0, n = j.balas.length; i < n; i++) {
    const b = j.balas[i], D = PROYECTILES[b.tipo];
    if (D && D !== PROYECTILES.ametralladora) moverEspecial(j, b, D, true, vulnerable);
    else { b.x += b.vx; b.y += b.vy; }
    if (b.vivo !== false && !(D?.haz) && !(b.y > -10 && b.x > -10 && b.x < ANCHO + 10)) b.vivo = false;
  }
  compactar(S, j.balas);
  const lento = j.mods?.lento ?? 1;
  for (let i = 0, n = j.balasEnemigas.length; i < n; i++) {
    const b = j.balasEnemigas[i], D = PROYECTILES[b.tipo];
    if (D && D !== PROYECTILES.circular && D !== PROYECTILES.misilEnemigo) moverEspecial(j, b, D, false, vulnerable);
    else if (lento === 1) { b.x += b.vx; b.y += b.vy; }
    else { b.x += b.vx * lento; b.y += b.vy * lento; } // tiempo lento (etapa 8)
    if (b.vivo !== false && !(D?.haz) && !(b.y > -10 && b.y < ALTO + 10 && b.x > -10 && b.x < ANCHO + 10)) b.vivo = false;
  }
  compactar(S, j.balasEnemigas);
}

function moverEspecial(j, b, D, aliado, vulnerable) {
  b.t++;
  if (b.vida && b.t >= b.vida) { if (aliado && b.sigue?.haz === b) { b.sigue.haz = null; b.sigue.recargaHaz = ARMAS.laser.recarga; } b.vivo = false; return; }
  if (D.haz) {
    // Haz: sigue a quien lo dispara (jugador o enemigo); si este desaparece, el haz se apaga (aliado) o queda fijo (enemigo).
    if (b.sigue) {
      const s = b.sigue;
      if (aliado && (s.muerto || s.rizo)) { s.haz = null; s.recargaHaz = ARMAS.laser.recarga; b.vivo = false; return; }
      if (!aliado && (s.hp <= 0 || s.muriendo)) b.sigue = null;
      else { b.x = s.x + b.dx; b.y = s.y + b.dy; }
    }
    b.estado = b.t < D.haz.carga ? 'carga' : 'activo';
    return;
  }
  if (D.aceleracion) {
    const v = Math.hypot(b.vx, b.vy), n = Math.min(D.velMax, v + D.aceleracion);
    if (v > 0) { b.vx *= n / v; b.vy *= n / v; }
  }
  if (D.guiado && b.t <= D.guiado.sigue) {
    const v = Math.hypot(b.vx, b.vy);
    if (aliado) {
      if (b.objetivo && (b.objetivo.hp <= 0 || b.objetivo.muriendo || b.objetivo.y > b.y + 24 || !j.enemigos.includes(b.objetivo) && b.objetivo !== j.jefe)) b.objetivo = null;
      if (!b.objetivo && --b.pasoT <= 0) { b.objetivo = buscarBlanco(j, b, vulnerable); b.pasoT = D.guiado.busca; }
      if (b.objetivo) girarHacia(b, b.objetivo.x, b.objetivo.y, D.guiado.giro, v);
    } else if (b.estado !== 'perdido') {
      // Perseguidor enemigo: gira despacio hacia el jugador; pierde el blanco si el jugador hace el rizo, si lo pasó de largo o al terminar su tiempo.
      const p = j.jugador;
      if (p.muerto || p.rizo || b.y > p.y + 6) b.estado = 'perdido';
      else girarHacia(b, p.x, p.y, D.guiado.giro, v);
    }
  }
  if (D.crece) b.w = D.crece.de + (D.crece.a - D.crece.de) * Math.min(1, b.t / D.crece.en);
  if (D.forma === 'mina') b.vx = Math.sin(b.t * 0.05) * 0.25; // vaivén suave mientras baja
  if (aliado || (j.mods?.lento ?? 1) === 1) { b.x += b.vx; b.y += b.vy; }
  else { b.x += b.vx * j.mods.lento; b.y += b.vy * j.mods.lento; } // tiempo lento (etapa 8)
  if (D.fragmenta && b.t >= D.fragmenta.en) {
    const F = D.fragmenta;
    for (let k = 0; k < F.n; k++) emitirEnemigo(j, b.x, b.y, (k / F.n) * Math.PI * 2 + Math.PI / F.n, F.vel, F.tipo);
    impacto(j, b.x, b.y, 'pesado', 'aire');
    b.vivo = false;
  }
}

// ---------------------------------------------------------------- choques

function impacto(j, x, y, tipo, blanco, entidad = null) {
  const S = j.proy, m = S.impactosPool.pop() ?? {};
  m.x = x; m.y = y; m.entidad = entidad; m.tipo = tipo; m.blanco = blanco; m.t = 0; m.n = ++S.nImpactos; // `n`: número de impacto (el dibujo sabe cuáles ya vio)
  j.impactos.push(m);
}
/** Avanza y quita los impactos viejos (son solo para el dibujo, como las explosiones). */
export function avanzarImpactos(j) {
  const L = j.impactos, S = j.proy;
  let k = 0;
  for (let i = 0; i < L.length; i++) { const m = L[i]; if (++m.t <= IMPACTO_PASOS) L[k++] = m; else { m.entidad = null; S.impactosPool.push(m); } }
  L.length = k;
}

/** Caja de choque de `b` en este paso. Con barrido, cubre todo el segmento recorrido (de la posición anterior a la actual). */
function cajaDe(S, b, D) {
  const c = S.caja, w = b.w || D.caja.w, h = b.h || D.caja.h;
  if (D.barrido) {
    const px = b.px ?? b.x, py = b.py ?? b.y;
    c.x = (px + b.x) / 2; c.y = (py + b.y) / 2; c.w = w + Math.abs(b.x - px); c.h = h + Math.abs(b.y - py);
  } else { c.x = b.x; c.y = b.y; c.w = w; c.h = h; }
  return c;
}
/** Caja de un haz: una columna desde su boca hasta el borde (arriba el del jugador, abajo el enemigo). */
function cajaHaz(S, b, D, aliado) {
  const c = S.caja, y0 = aliado ? -4 : b.y, y1 = aliado ? b.y : ALTO + 4;
  c.x = b.x; c.y = (y0 + y1) / 2; c.w = D.haz.ancho; c.h = Math.max(1, y1 - y0);
  return c;
}

function armarRejilla(S, enemigos, apto) {
  for (const c of S.cols) c.length = 0;
  for (let i = 0; i < enemigos.length; i++) {
    const e = enemigos[i];
    if (!apto(e)) continue;
    const c0 = Math.max(0, Math.floor((e.x - e.w / 2 + MARGEN) / COL)), c1 = Math.min(NCOL - 1, Math.floor((e.x + e.w / 2 + MARGEN) / COL));
    for (let c = c0; c <= c1; c++) S.cols[c].push(i);
  }
}
/** El primer enemigo de la lista (menor índice) que choca con la caja, sin repetir los ya golpeados por este proyectil. */
function primeroQueChoca(S, enemigos, caja, b, usarRejilla, apto) {
  if (!usarRejilla) {
    for (const e of enemigos) if (e.hp > 0 && apto(e) && choca(caja, e) && !(b.golpeados?.length && b.golpeados.includes(e))) return e;
    return null;
  }
  const c0 = Math.max(0, Math.floor((caja.x - caja.w / 2 + MARGEN) / COL)), c1 = Math.min(NCOL - 1, Math.floor((caja.x + caja.w / 2 + MARGEN) / COL));
  let mejor = Infinity;
  for (let c = c0; c <= c1; c++) {
    for (const i of S.cols[c]) {
      if (i >= mejor) break;
      const e = enemigos[i];
      if (e.hp > 0 && choca(caja, e) && !(b.golpeados?.length && b.golpeados.includes(e))) { mejor = i; break; }
    }
  }
  return mejor === Infinity ? null : enemigos[mejor];
}

/**
 * Disparos del jugador contra enemigos, jefe y proyectiles enemigos destructibles (minas, perseguidores). `apto(e)`: si el enemigo puede recibir
 * disparos ahora; `golpearJefe(caja, dano)`: daña al jefe si la caja lo toca. Cada proyectil pega una vez por blanco; los que penetran siguen.
 */
export function chocarAliados(j, apto, golpearJefe) {
  const S = j.proy, E = j.enemigos;
  const usarRejilla = j.balas.length * E.length > 256;
  if (usarRejilla) armarRejilla(S, E, apto);
  let destructibles = false;
  for (const x of j.balasEnemigas) if (x.hp > 0) { destructibles = true; break; }
  for (const b of j.balas) {
    if (b.vivo === false) continue;
    const D = defDe(b, true);
    if (D.haz) { if (b.estado === 'activo') tocarHaz(j, b, D, apto, golpearJefe); continue; }
    const caja = cajaDe(S, b, D);
    const e = primeroQueChoca(S, E, caja, b, usarRejilla, apto);
    if (e) {
      e.hp -= b.dano ?? 1; e.flash = 4;
      impacto(j, b.x, b.y, D.impacto, claseDeBlanco(e), e.sup?.categoria === 'agua' ? e : null);
      if ((b.golpeados?.length ?? 0) < (b.penetra ?? 0)) b.golpeados.push(e); else { b.vivo = false; continue; }
    }
    if (!(b.golpeados?.length && j.jefe && b.golpeados.includes(j.jefe)) && golpearJefe(caja, b.danoJefe ?? b.dano ?? 1)) {
      impacto(j, b.x, b.y, D.impacto, 'jefe');
      if ((b.golpeados?.length ?? 0) < (b.penetra ?? 0)) b.golpeados.push(j.jefe); else { b.vivo = false; continue; }
    }
    if (destructibles) for (const x of j.balasEnemigas) {
      if (x.hp > 0 && x.vivo !== false && choca(caja, { x: x.x, y: x.y, w: x.w, h: x.h })) {
        if (--x.hp <= 0) { x.vivo = false; impacto(j, x.x, x.y, 'pesado', 'aire'); j.eventos.push('proyectilDestruido'); }
        b.vivo = false; break;
      }
    }
  }
  compactar(S, j.balas);
  compactar(S, j.balasEnemigas);
}
/** Un haz activo toca a cada blanco de su columna una vez cada `toque` pasos (daño por tiempo de simulación, no por cuadros dibujados). */
function tocarHaz(j, b, D, apto, golpearJefe) {
  const caja = cajaHaz(j.proy, b, D, true);
  for (const e of j.enemigos) {
    if (e.hp <= 0 || !apto(e) || !choca(caja, e)) continue;
    const u = b.toques.get(e);
    if (u !== undefined && b.t - u < D.haz.toque) continue;
    b.toques.set(e, b.t);
    e.hp -= b.dano; e.flash = 4;
    impacto(j, e.x, e.y + e.h / 2, 'laser', claseDeBlanco(e), e.sup?.categoria === 'agua' ? e : null);
  }
  const J = j.jefe;
  if (J) {
    const u = b.toques.get(J);
    if (!(u !== undefined && b.t - u < D.haz.toque)) {
      // Contra el jefe, la caja del haz solo llega hasta su borde de abajo (los componentes que toque reciben el daño primero).
      if (golpearJefe(caja, b.dano)) { b.toques.set(J, b.t); impacto(j, b.x, J.y + J.h / 2, 'laser', 'jefe'); }
    }
  }
}

/**
 * Proyectiles enemigos contra el jugador y sus escoltas, con las reglas de la 1.0: si toca al jugador y este puede recibir daño, pierde la vida (y
 * se vacían las balas); si no (invulnerable o rizo), la bala sigue. Una bala que toca una escolta la derriba y desaparece (no en el rizo).
 * Los haces enemigos solo dañan cuando están activos, y no desaparecen al tocar.
 */
export function chocarEnemigos(j, golpearJugador, derribarEscolta) {
  const S = j.proy, p = j.jugador, yo = { x: p.x, y: p.y, w: 4, h: 4 };
  for (let i = 0; i < j.balasEnemigas.length; i++) {
    const b = j.balasEnemigas[i];
    if (b.vivo === false) continue;
    const D = defDe(b, false);
    if (D.haz && b.estado !== 'activo') continue;
    const caja = D.haz ? cajaHaz(S, b, D, false) : cajaDe(S, b, D);
    if (choca(caja, yo)) { if (golpearJugador(b)) break; continue; }
    for (const e of j.escoltas) {
      if (e.estado === 'destruida') continue;
      if (!p.rizo && choca(caja, e)) { derribarEscolta(e); if (!D.haz) b.vivo = false; break; }
    }
  }
  compactar(S, j.balasEnemigas);
}

/** Cuenta lo que hay en vuelo (herramientas y pruebas de rendimiento). */
export function contar(j) {
  return { aliados: j.balas.length, enemigos: j.balasEnemigas.length, programas: j.proy.programas.length, impactos: j.impactos.length, pool: j.proy.pool.length, creados: j.proy.creados, reciclados: j.proy.reciclados };
}
