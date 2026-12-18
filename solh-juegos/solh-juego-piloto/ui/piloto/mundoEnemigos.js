// mundo: parte de mundo.js (ver ese archivo). Comparte funciones con él por import/export.
import { ALTO, ANCHO, VEL_SCROLL } from './constantes.js';
import { ESTADOS_SUBMARINO, TOPE_BALAS_SUPERFICIE, cabe } from './superficie.js';
import { emitirEnemigo } from './proyectiles.js';
import { AVISO, AVISO_EMBOSCADA, vivo } from './mundo.js';

// ---------------------------------------------------------------- movimiento

export function mover(e, j, avanza) {
  if (e.sup) { movimientoSuperficie(e, j, avanza); return; }
  if (e.def) { movimientoBombardero(e); return; }
  const d = j.dif, t = e.t;
  switch (e.ruta) {
    case 'recta':
      e.y += 1.1 * d.vel;
      e.x = e.x0 + Math.sin(t * 0.045 + e.fase) * 16;
      break;
    case 'picada': // baja rápido, frena y vuelve a subir hacia un costado
      if (e.vy === undefined) e.vy = 1.8 * d.vel;
      if (t > e.giro) { e.vy = Math.max(-1.8 * d.vel, e.vy - 0.06); e.x += e.lado * 0.8; }
      e.y += e.vy;
      break;
    case 'lateral':
      e.x += e.lado * 1.4 * d.vel;
      e.y = e.y0 + t * 0.35 + Math.sin(t * 0.05) * 10;
      break;
    case 'bucle': { // baja, da una vuelta completa y sigue bajando
      const v = 1.4 * d.vel, r = 30;
      if (!e.etapa) { e.y += v; if (e.y >= e.yb) { e.etapa = 1; e.ang = 0; e.cx = e.x + e.lado * r; e.cy = e.y; } }
      else if (e.etapa === 1) {
        e.ang += v / r;
        e.x = e.cx - e.lado * r * Math.cos(e.ang);
        e.y = e.cy - r * Math.sin(e.ang);
        if (e.ang >= Math.PI * 2) e.etapa = 2;
      } else e.y += v;
      break;
    }
    case 'zigzag':
      e.y += 0.9 * d.vel;
      e.x = e.x0 + (2 * Math.abs(((t * 0.012 + e.fase) % 2) - 1) - 1) * 40;
      break;
    case 'lento': // bombardero: entra, se queda un rato cruzando de lado a lado y se va por abajo
      if (e.y < e.yObjetivo && t < e.permanencia) e.y += 0.45;
      else if (t < e.permanencia) e.x = e.x0 + Math.sin((t - 60) * 0.01) * 40;
      else e.y += 0.55;
      break;
    case 'rapida': // interceptor: cruza rápido de costado, picando un poco
      e.x += e.lado * 2.4 * d.vel;
      e.y = e.y0 + t * 0.5;
      break;
    case 'diagonal': // caza de ataque: atraviesa en diagonal (las dos mitades se cruzan)
      e.x += e.lado * 1.25 * d.vel;
      e.y += 1.15 * d.vel;
      break;
    case 'emboscada': // caza nocturno: tras el aviso, entra de costado y se va en curva
      if (e.aviso > 0) { e.aviso--; break; }
      e.x += e.lado * 2 * d.vel;
      e.y += Math.max(0, (e.t - AVISO_EMBOSCADA - 40) * 0.02);
      break;
    case 'elite': { // baja, recorre la pantalla de lado a lado cambiando de rumbo y esquiva (limitado) las balas que se le acercan
      if (e.dir === undefined) { e.dir = e.lado || 1; e.esquivaT = 0; }
      if (e.y < e.yb && e.t < 600) e.y += 1.2 * d.vel;
      else if (e.t < 600) {
        if (e.t % 70 === 0) e.dir = -e.dir;
        if (e.esquivaT > 0) e.esquivaT--;
        else if (j.balas.some(b => Math.abs(b.x - e.x) < 7 && b.y > e.y && b.y - e.y < 40)) { e.dir = e.x < ANCHO / 2 ? 1 : -1; e.esquivaT = 60; e.esquiva = 12; }
        e.x = Math.max(16, Math.min(ANCHO - 16, e.x + e.dir * (e.esquiva > 0 ? 2.2 : 0.9) * d.vel));
        if (e.esquiva > 0) e.esquiva--;
      } else e.y += 1.3 * d.vel;
      break;
    }
    case 'experimental': // lazos amplios en la mitad de arriba; después se retira
      if (e.t < 560) {
        e.x = e.x0 + Math.sin(e.t * 0.017) * 70;
        e.y = Math.min(e.t * 0.8, 70 + Math.sin(e.t * 0.034) * 30) + (e.t < 90 ? -14 + e.t * 0.2 : 0);
      } else e.y += 1.4 * d.vel;
      break;
    case 'superficie':
      if (avanza) e.y += VEL_SCROLL;
      e.x += e.vx;
      break;
  }
}

/**
 * Patrones de movimiento de bombarderos (los elige cada modelo en bombarderos.js): cruce (entra, se queda cruzando de lado a lado y se retira por abajo),
 * diagonal, fantasma (entrada lateral con cambios de rumbo y retirada vertical) y posiciones (se mueve entre posiciones fijas de la pantalla).
 */
function movimientoBombardero(e) {
  const M = e.def.movimiento, t = e.t;
  if (e.muriendo) { e.y += 0.2; return; } // destruyéndose: se hunde despacio, sin atacar ni chocar
  switch (M.tipo) {
    case 'cruce':
      if (e.y < e.yObjetivo && t < e.permanencia) e.y += M.vy;
      else if (t < e.permanencia) e.x = e.x0 + Math.sin((t - 60) * M.w) * M.amplitud;
      else e.y += M.retiro;
      break;
    case 'diagonal':
      e.x += e.lado * M.vx;
      e.y += e.y < 150 ? M.vy : M.vy * 1.5;
      break;
    case 'fantasma':
      if (e.dir === undefined) e.dir = e.lado;
      if (t > 0 && t % M.cambio === 0) e.dir = -e.dir;
      e.x += e.dir * M.vx;
      if (t > 60) e.x = Math.max(26, Math.min(ANCHO - 26, e.x));
      e.y += t < 420 ? M.vy * 0.35 : M.vy * 1.8;
      break;
    case 'posiciones': {
      const objetivo = ANCHO * M.posiciones[Math.floor(t / M.cada) % M.posiciones.length];
      if (e.y < e.yObjetivo && t < e.permanencia) e.y += M.vy;
      else if (t < e.permanencia) e.x += (objetivo - e.x) * 0.02;
      else e.y += M.retiro;
      break;
    }
  }
}

/** Mueve si la huella sigue sobre una superficie compatible; si no, se queda (y devuelve false). */
function moverSobre(e, j, dx, dy) {
  if (!dx && !dy) return true;
  if (!cabe(j, e.sup, e.x + dx, e.y + dy)) return false;
  e.x += dx; e.y += dy;
  return true;
}

/**
 * Superficie: todos avanzan con el scroll (coordenadas del mundo) y suman su propio movimiento sin salir de su superficie.
 * Patrones: fijo, deriva (lancha original), oruga (tanques: avanzan por su rumbo y giran 90° si el terreno no sigue), diagonal (torpedera: rebota
 * en la costa), navega (barcos grandes: avanzan despacio hacia abajo) y submarino (navega y emerge/se sumerge con su máquina de estados).
 */
function movimientoSuperficie(e, j, avanza) {
  if (avanza && !e.recienCreado) e.y += VEL_SCROLL;
  e.recienCreado = false;
  const M = e.sup.movimiento;
  if (e.y < -e.h) return; // todavía fuera de la pantalla: el terreno de arriba no está cargado en la simulación del jugador
  switch (M.tipo) {
    case 'deriva': moverSobre(e, j, e.vx, 0) || (e.vx = -e.vx); break;
    case 'oruga': {
      e.andando = moverSobre(e, j, Math.cos(e.rumbo) * M.vel, Math.sin(e.rumbo) * M.vel);
      // Bloqueado (o cada tanto): prueba girar 90° hacia un lado y después hacia el otro; los de convoy siguen de costado.
      if (!e.andando || (!e.convoy && e.t % 240 === 120)) {
        const opciones = [e.rumbo + Math.PI / 2, e.rumbo - Math.PI / 2, e.rumbo + Math.PI].map(r => Math.round(r / (Math.PI / 2)) * (Math.PI / 2));
        e.rumbo = opciones.find(r => cabe(j, e.sup, e.x + Math.cos(r) * 4, e.y + Math.sin(r) * 4)) ?? e.rumbo;
      }
      break;
    }
    case 'diagonal':
      if (!moverSobre(e, j, e.vx, e.vy)) { e.vx = -e.vx; moverSobre(e, j, e.vx, e.vy) || (e.vy = 0); }
      break;
    case 'navega': moverSobre(e, j, 0, M.vel); break;
    case 'submarino': {
      moverSobre(e, j, 0, M.vel);
      const s = e.sub;
      if (++s.t >= ESTADOS_SUBMARINO[s.estado].dura) { s.estado = ESTADOS_SUBMARINO[s.estado].sigue; s.t = 0; }
      break;
    }
  }
}

export function fuera(e) {
  if (e.sup) return e.y > ALTO + e.h / 2 + 12 || e.x < -40 || e.x > ANCHO + 40;
  if (e.muriendo) return false; // se quita al terminar su secuencia de destrucción
  if (e.ruta === 'emboscada' && e.aviso > 0) return false;
  return e.y > ALTO + 40 || e.x < -50 || e.x > ANCHO + 50 || (e.y < -60 && e.t > 60);
}

// ---------------------------------------------------------------- disparos

/** Una bala enemiga de la campaña: siempre la circular de la 1.0 (misma caja y movimiento); `aspecto` solo cambia cómo se dibuja. */
export function bala(j, x, y, ang, vel, aspecto = null) { emitirEnemigo(j, x, y, ang, vel, 'circular', aspecto); }
/** Con camuflaje activo los ataques apuntados pierden la referencia y salen rectos; las balas ya lanzadas no cambian. */
export const anguloAl = (j, x, y) => j.jugador?.camuflaje > 0 ? Math.PI / 2 : Math.atan2(j.jugador.y - y, j.jugador.x - x);
/** Abanico de la 1.0 (la misma fórmula que el patrón `abanico` de armas.js). */
export function abanico(j, x, y, centro, n, apertura, vel, aspecto = null) {
  for (let i = 0; i < n; i++) bala(j, x, y, centro + (n === 1 ? 0 : (i / (n - 1) - 0.5) * apertura), vel, aspecto);
}

/**
 * Ataques de bombarderos, generados siempre desde puntos de anclaje del modelo (dentro del sprite): cada ataque avisa AVISO pasos antes (el dibujo
 * ilumina los puntos de disparo) y apunta al jugador al disparar. Patrones: abanico3 (clásico), rafagaDoble, alternado, abanico5, intermitente, combinado.
 */
function anclaje(e, nombre) { const a = e.def.puntosDisparo[nombre]; return { x: e.x + a.dx, y: e.y + a.dy }; }
function disparoRonda(e, j) {
  for (const nombre of e.rondaPuntos) { const p = anclaje(e, nombre); bala(j, p.x, p.y, anguloAl(j, p.x, p.y), j.dif.bala * 1.05); }
}
function iniciarAtaque(e, j) {
  const A = e.def.ataque.tipo, nariz = e.def.puntosDisparo.nariz;
  e.ciclos++;
  if (A === 'abanico5') { const p = anclaje(e, 'nariz'); abanico(j, p.x, p.y, anguloAl(j, p.x, p.y), 5, 1.0, j.dif.bala); }
  else if (A === 'rafagaDoble') { e.rondaPuntos = ['izq', 'der']; e.rondas = 2; e.rondaT = 1; }
  else if (A === 'alternado') { e.alt = !e.alt; const p = anclaje(e, e.alt ? 'izq' : 'der'); abanico(j, p.x, p.y, anguloAl(j, p.x, p.y), 2, 0.3, j.dif.bala * 1.05); }
  else if (A === 'intermitente') { // ataca en ciclos alternados: un ciclo dispara y el siguiente descansa
    if (e.ciclos % 2) for (const n of ['izq', 'der']) { const p = anclaje(e, n); abanico(j, p.x, p.y, anguloAl(j, p.x, p.y), 3, 0.4, j.dif.bala); }
  } else if (A === 'combinado') { // patrones combinados desde distintas posiciones: ala izquierda, ala derecha y abanico desde la nariz
    const k = e.ciclos % 3;
    if (k === 0) { e.rondaPuntos = ['izq']; e.rondas = 3; e.rondaT = 1; }
    else if (k === 1) { e.rondaPuntos = ['der']; e.rondas = 3; e.rondaT = 1; }
    else { const p = anclaje(e, 'nariz'); abanico(j, p.x, p.y, anguloAl(j, p.x, p.y), 5, 1.1, j.dif.bala); }
  } else if (nariz) abanico(j, e.x + nariz.dx, e.y + nariz.dy, anguloAl(j, e.x, e.y), 3, 0.5, j.dif.bala);
}
function atacarBombardero(e, j) {
  if (e.rondas > 0 && --e.rondaT <= 0) { e.rondas--; e.rondaT = 7; if (vivo(j)) disparoRonda(e, j); }
  if (e.aviso > 0) {
    if (--e.aviso === 0) { if (vivo(j)) iniciarAtaque(e, j); e.fuegoT = Math.max(AVISO + 40, j.dif.cadencia * (0.7 + j.rng() * 0.6) * (e.def.ataque.ciclo ?? 1)); }
    return;
  }
  if (--e.fuegoT > 0) return;
  if (!vivo(j) || e.y < 6 || e.y > ALTO * 0.72) { e.fuegoT = 20; return; } // espera a estar en pantalla y con el jugador vivo
  e.aviso = AVISO; // señal visual antes del ataque
}

/** Boca de un cañón de una torreta: la punta, según el ángulo actual de la torreta (y separada de lado si tiene dos cañones). */
function bocaDe(e, i, lado = 0) {
  const T = e.sup.torretas[i], a = e.angs[i];
  return { x: e.x + T.dx + Math.cos(a) * T.largo - Math.sin(a) * lado * 1.6, y: e.y + T.dy + Math.sin(a) * T.largo + Math.cos(a) * lado * 1.6, ang: a };
}
/** ¿Esta torreta apunta al jugador? (solo dispara si apunta: no hay balas que salgan para otro lado). */
const apunta = (e, i, j) => { const T = e.sup.torretas[i]; let d = anguloAl(j, e.x + T.dx, e.y + T.dy) - e.angs[i]; d = Math.atan2(Math.sin(d), Math.cos(d)); return Math.abs(d) < 0.3; };

/**
 * Ataques de superficie (los patrones de siempre: individual, doble, abanico, ráfagas, alternado y con aviso). Las torretas giran hacia el jugador a su
 * velocidad; cada ataque sale de la boca de una torreta o de un punto de disparo del modelo. No disparan fuera de la pantalla ni con la pantalla cargada.
 */
function atacarSuperficie(e, j) {
  const S = e.sup;
  for (const [i, T] of S.torretas.entries()) {
    let d = anguloAl(j, e.x + T.dx, e.y + T.dy) - e.angs[i];
    d = Math.atan2(Math.sin(d), Math.cos(d));
    e.angs[i] += Math.max(-T.giro, Math.min(T.giro, d));
  }
  if (e.disparoT) e.disparoT--;
  if (S.ataque.tipo === 'submarino' && e.sub.estado !== 'atacando') { e.aviso = 0; return; }
  if (e.rondas > 0 && --e.rondaT <= 0) { // ráfagas en curso
    e.rondas--; e.rondaT = 8;
    if (vivo(j) && apunta(e, e.rondaTorreta, j)) { const b = bocaDe(e, e.rondaTorreta); bala(j, b.x, b.y, b.ang, j.dif.bala); e.disparoT = 6; }
  }
  if (!vivo(j) || e.y < 8 || e.y > ALTO * 0.78 || j.balasEnemigas.length >= TOPE_BALAS_SUPERFICIE) return;
  if (e.aviso > 0) { if (--e.aviso === 0) dispararAviso(e, j); return; }
  if (--e.fuegoT > 0) return;
  e.fuegoT = j.dif.cadencia * (0.8 + j.rng() * 0.5) * (S.ataque.ciclo ?? 1);
  e.ciclos++;
  const A = S.ataque.tipo;
  if (A === 'misiles' || A === 'abanico') { e.aviso = AVISO; return; } // ataques fuertes: con advertencia visual previa
  if (A === 'individual' || A === 'submarino') {
    if (j.rng() > j.dif.punteria || !apunta(e, 0, j)) return;
    const b = bocaDe(e, 0); bala(j, b.x, b.y, b.ang, j.dif.bala); e.disparoT = 6;
  } else if (A === 'doble') {
    // Disparo doble: dos balas paralelas de un cañón doble, o una de cada torreta (corbeta).
    if (S.torretas[0].canones === 2) { if (apunta(e, 0, j)) for (const l of [-1, 1]) { const b = bocaDe(e, 0, l); bala(j, b.x, b.y, b.ang, j.dif.bala); } }
    else S.torretas.forEach((_, i) => { if (apunta(e, i, j)) { const b = bocaDe(e, i); bala(j, b.x, b.y, b.ang, j.dif.bala); } });
    e.disparoT = 6;
  } else if (A === 'alternado') {
    e.alt = !e.alt;
    if (S.torretas.length) { const i = e.alt ? 0 : 1; e.rondaTorreta = i; e.rondas = 2; e.rondaT = 1; } // batería doble: ráfaga corta de una torreta y después de la otra
    else { const p = S.puntosDisparo[e.alt ? 0 : 1]; bala(j, e.x + p.dx, e.y + p.dy, anguloAl(j, e.x + p.dx, e.y + p.dy), j.dif.bala); e.disparoT = 6; } // torpedera: banda y banda
  } else if (A === 'rafagas') { e.rondaTorreta = e.ciclos % S.torretas.length; e.rondas = 2; e.rondaT = 1; }
  else if (A === 'combinado') {
    const k = e.ciclos % 3;
    if (k === 0) S.torretas.forEach((_, i) => { if (apunta(e, i, j)) { const b = bocaDe(e, i); bala(j, b.x, b.y, b.ang, j.dif.bala); } });
    else if (k === 1) e.aviso = AVISO; // abanico de 5 desde la proa, con aviso
    else { e.rondaTorreta = 0; e.rondas = 3; e.rondaT = 1; }
    e.disparoT = 6;
  }
}
function dispararAviso(e, j) {
  const S = e.sup, A = S.ataque.tipo;
  if (A === 'misiles') for (const p of S.puntosDisparo) emitirEnemigo(j, e.x + p.dx, e.y + p.dy, anguloAl(j, e.x + p.dx, e.y + p.dy), j.dif.bala * 0.7, 'misilEnemigo');
  else if (A === 'abanico') for (const p of S.puntosDisparo) abanico(j, e.x + p.dx, e.y + p.dy, anguloAl(j, e.x + p.dx, e.y + p.dy), 1, 0, j.dif.bala);
  else { const p = S.puntosDisparo[0]; abanico(j, e.x + p.dx, e.y + p.dy, anguloAl(j, e.x + p.dx, e.y + p.dy), 5, 1.0, j.dif.bala); }
  e.disparoT = 8;
}

export function dispararEnemigo(e, j) {
  if (e.sup) { atacarSuperficie(e, j); return; }
  if (e.muriendo || (e.def && e.hp <= 0)) return; // destruyéndose: sin ataques
  if (e.def && e.tipo !== 'bombardero') { atacarBombardero(e, j); return; }
  if (e.aviso > 0 && e.ruta === 'emboscada') return; // escondido hasta terminar el aviso
  // Ráfagas en curso (interceptor, élite): una bala cada 6 pasos.
  if (e.rafaga > 0 && --e.rafagaT <= 0) { e.rafaga--; e.rafagaT = 6; if (vivo(j)) bala(j, e.x, e.y + 4, anguloAl(j, e.x, e.y), j.dif.bala * 1.1, 'rapida'); }
  // Experimental: anillo de balas, con aviso previo (el núcleo se ilumina).
  if (e.tipo === 'experimental' && e.t > 120 && e.t < 560) {
    if (e.t % 150 === 150 - AVISO) e.aviso = AVISO;
    if (e.aviso > 0 && --e.aviso === 0 && vivo(j)) for (let i = 0; i < 10; i++) bala(j, e.x, e.y, (i / 10) * Math.PI * 2 + e.t * 0.1, j.dif.bala * 0.8, 'energia');
  }
  if (--e.fuegoT > 0) return;
  const bombardero = e.tipo === 'bombardero';
  e.fuegoT = j.dif.cadencia * (0.7 + j.rng() * 0.6) * (bombardero ? 0.55 : 1);
  if (!vivo(j) || e.y < 6 || e.y > ALTO * 0.72) return;
  if (!bombardero && j.rng() > j.dif.punteria) return;
  const ang = anguloAl(j, e.x, e.y);
  if (bombardero) abanico(j, e.x + e.def.puntosDisparo.nariz.dx, e.y + e.def.puntosDisparo.nariz.dy, ang, 3, 0.5, j.dif.bala);
  else if (e.tipo === 'pesado') abanico(j, e.x, e.y + 5, ang, 2, 0.18, j.dif.bala);
  else if (e.tipo === 'ataque') abanico(j, e.x, e.y + 5, ang, 3, 0.45, j.dif.bala);
  else if (e.tipo === 'interceptor') { e.rafaga = 2; e.rafagaT = 1; }
  else if (e.tipo === 'elite') { e.rafaga = 3; e.rafagaT = 1; }
  else bala(j, e.x, e.y + 4, ang, j.dif.bala);
}