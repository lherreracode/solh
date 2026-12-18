// LH Piloto: dibuja el estado del juego. No cambia el estado: solo lo lee.
// Dos modos gráficos sobre la misma simulación (240×320 lógicos): «clásico» (escala 1, el aspecto de la versión 1.0) y «mejorado» (escala 2, 480×640,
// con arte nuevo a doble resolución, mar animado, terreno suave, partículas y más capas). Ver ARCHITECTURE.md.
import { ANCHO, ALTO, CELDA } from './constantes.js';
import { C, generarNivel, altoMapa, NOMBRES, claseEn } from './niveles.js';
import { DURACION_RIZO, RESPAWN } from './mundo.js';
import { estadoAvion } from './animacion.js';
import { dibujarAnclado, HOJA_DE } from './sprites.js';
import { esBombardero } from './bombarderos.js';
import { sprite, sombra, blanco, texto, AVION, PALETA_AVION, ESCOLTA, CAZA, PALETA_CAZA, PALETA_ROJO, PESADO, PALETA_PESADO, LANCHA, PALETA_LANCHA, BATERIA, PALETA_BATERIA, bombardero, jefe } from './pixel.js';
import { crearArte, silueta, destello, avion, invertido, BOMBARDERO_PESADO, circulo as circuloArte } from './arte.js';
import { crearEfectos } from './efectos.js';
import { TIPOS } from './mundo.js';
import { SUPERFICIE } from './superficie.js';
import { MINIJEFES13 } from './minijefes.js';

import { crearDibujoSuperficie } from './dibujoSuperficie.js';
import { crearDibujoPremios } from './dibujoPremios.js';
import { crearDibujoProyectiles } from './dibujoProyectiles.js';
import { crearEscenarios } from './escenarios.js';
import { crearFondo } from './dibujo-secciones/fondo.js';
import { crearJugadores } from './dibujo-secciones/jugadores.js';
import { crearEnemigos } from './dibujo-secciones/enemigos.js';
import { crearInterfaz } from './dibujo-secciones/interfaz.js';
import { crearEfectosJugador } from './dibujo-secciones/efectos.js';
/** Estados del submarino en los que se ve en la superficie. */
const DS_VISIBLE = ['emergiendo', 'superficie', 'atacando', 'sumergiendose'];

/** Número con ceros a la izquierda. */
export const ceros = (n, d) => String(Math.max(0, Math.floor(n))).padStart(d, '0');
/** Hash entero → [0, 1): pseudoaleatorio fijo por posición. */
export const hash = (a, b = 0) => { let h = (a * 374761393 + b * 668265263) | 0; h = (h ^ (h >>> 13)) * 1274126177; return ((h ^ (h >>> 16)) >>> 0) / 4294967296; };
const hexRgb = h => [parseInt(h.slice(1, 3), 16), parseInt(h.slice(3, 5), 16), parseInt(h.slice(5, 7), 16)];
/** Alto de un tramo de terreno, en píxeles lógicos (el mapa se dibuja por tramos y se guardan los cercanos). */
export const TRAMO = 320;

export function circulo(ctx, cx, cy, r, color) {
  ctx.fillStyle = color;
  for (let dy = -r; dy <= r; dy++) {
    const w = Math.round(Math.sqrt(r * r - dy * dy));
    ctx.fillRect(Math.round(cx - w), Math.round(cy + dy), w * 2 + 1, 1);
  }
}

// ---------------------------------------------------------------- terreno por tramos

/** Tramo `k` del mapa en el modo clásico: celdas de 4 px con dos tonos y detalles (árboles, piedras, espuma). Barato: se hace de una vez. */
export function tramoClasico(mapa, k) {
  const c = document.createElement('canvas');
  c.width = ANCHO; c.height = TRAMO;
  const ctx = c.getContext('2d');
  const { colores } = mapa.tema;
  const f0 = (k * TRAMO) / CELDA, f1 = Math.min(mapa.filas, f0 + TRAMO / CELDA);
  for (let f = f0; f < f1; f++) {
    for (let col = 0; col < mapa.columnas; col++) {
      const clase = mapa.celdas[f * mapa.columnas + col], y = (f - f0) * CELDA;
      ctx.fillStyle = colores[clase][hash(col, f) < 0.5 ? 0 : 1];
      ctx.fillRect(col * CELDA, y, CELDA, CELDA);
      const h = hash(col + 99, f + 7);
      if (clase === C.DENSO && h < 0.35) { ctx.fillStyle = 'rgba(0,0,0,0.22)'; ctx.fillRect(col * CELDA + 1, y + 1, 2, 2); }
      else if (clase === C.TIERRA && h < 0.08) { ctx.fillStyle = 'rgba(255,255,255,0.12)'; ctx.fillRect(col * CELDA + 1, y + 2, 1, 1); }
      else if (clase === C.ARENA && h < 0.1) { ctx.fillStyle = 'rgba(120,90,40,0.25)'; ctx.fillRect(col * CELDA + 2, y + 1, 1, 1); }
      if (clase === C.BAJO && f > 0 && mapa.celdas[(f - 1) * mapa.columnas + col] === C.ARENA) { ctx.fillStyle = 'rgba(255,255,255,0.35)'; ctx.fillRect(col * CELDA, y, CELDA, 1); }
    }
  }
  return { canvas: c, listo: true };
}

/**
 * Tramo `k` en el modo mejorado, píxel por píxel a escala `E`: la altura se interpola entre celdas (costas suaves), el relieve se ilumina desde arriba a la
 * izquierda, la selva tiene copas, el desierto dunas, y el agua es transparente (debajo se ve el mar animado). Se calcula de a franjas para no trabar un cuadro.
 */
export function tramoMejorado(k, E) {
  const W = ANCHO * E, H = TRAMO * E;
  const c = document.createElement('canvas');
  c.width = W; c.height = H;
  return { canvas: c, img: c.getContext('2d').createImageData(W, H), fila: 0, listo: false, k, E };
}
export function avanzarTramo(mapa, t, filas) {
  const { E, k, img } = t, W = ANCHO * E, H = TRAMO * E, px = img.data;
  const { colores, umbrales: [u0, u1, u2, u3], id } = mapa.tema;
  const col = colores.map(par => hexRgb(par[0]));
  const { columnas, filas: nf, alturas } = mapa;
  const arboles = id !== 'desierto', desierto = id === 'desierto';
  const espuma = id === 'noche' ? [115, 158, 186, 155] : [236, 236, 236, 210];
  if (mapa.n === 6) {
    col[1] = [53, 141, 128];
    col[2] = [145, 135, 92];
    col[3] = [45, 108, 68];
    col[4] = [27, 78, 53];
  } else if (mapa.n === 10) {
    col[1] = [66, 100, 93];
    col[2] = [113, 120, 108];
    col[3] = [77, 92, 78];
    col[4] = [38, 65, 49];
  }
  const fin = Math.min(H, t.fila + filas);
  // Altura interpolada con Catmull-Rom (bicúbica): a diferencia de la bilineal, la pendiente es continua entre celdas, así que el sombreado
  // no marca la cuadrícula de 4 px lógicos. `wy`/`dy`: pesos de las cuatro filas vecinas y de su derivada; `wx`/`dx`, los de las columnas.
  const pesos = (u, w, d) => {
    const u2 = u * u, u3 = u2 * u;
    w[0] = (-u3 + 2 * u2 - u) / 2; w[1] = (3 * u3 - 5 * u2 + 2) / 2; w[2] = (-3 * u3 + 4 * u2 + u) / 2; w[3] = (u3 - u2) / 2;
    d[0] = (-3 * u2 + 4 * u - 1) / 2; d[1] = (9 * u2 - 10 * u) / 2; d[2] = (-9 * u2 + 8 * u + 1) / 2; d[3] = (3 * u2 - 2 * u) / 2;
  };
  const wy = [0, 0, 0, 0], dy = [0, 0, 0, 0], wx = [0, 0, 0, 0], dx = [0, 0, 0, 0], filaDe = [0, 0, 0, 0];
  // Los pesos de las columnas solo dependen de X: se calculan una vez por llamada.
  const WX = new Float32Array(W * 4), DX = new Float32Array(W * 4), CX = new Int32Array(W * 4);
  for (let X = 0; X < W; X++) {
    const fx = Math.max(0, Math.min(columnas - 1.001, (X + 0.5) / E / CELDA - 0.5)), x0 = fx | 0;
    pesos(fx - x0, wx, dx);
    for (let q = 0; q < 4; q++) { WX[X * 4 + q] = wx[q]; DX[X * 4 + q] = dx[q]; CX[X * 4 + q] = Math.max(0, Math.min(columnas - 1, x0 - 1 + q)); }
  }
  for (let Y = t.fila; Y < fin; Y++) {
    const ly = k * TRAMO + (Y + 0.5) / E;
    const fy = Math.max(0, Math.min(nf - 1.001, ly / CELDA - 0.5)), y0 = fy | 0;
    pesos(fy - y0, wy, dy);
    for (let j = 0; j < 4; j++) filaDe[j] = Math.max(0, Math.min(nf - 1, y0 - 1 + j)) * columnas;
    for (let X = 0; X < W; X++) {
      const lx = (X + 0.5) / E, i = (Y * W + X) * 4;
      const q = X * 4, c0 = CX[q], c1 = CX[q + 1], c2 = CX[q + 2], c3 = CX[q + 3];
      const w0 = WX[q], w1 = WX[q + 1], w2 = WX[q + 2], w3 = WX[q + 3], d0 = DX[q], d1 = DX[q + 1], d2 = DX[q + 2], d3 = DX[q + 3];
      let hs = 0, hy = 0;
      for (let j = 0; j < 4; j++) {
        const f = filaDe[j], r = w0 * alturas[f + c0] + w1 * alturas[f + c1] + w2 * alturas[f + c2] + w3 * alturas[f + c3];
        hs += wy[j] * r; hy += dy[j] * r;
      }
      const h = hs + (hash(X, Y + k * H) - 0.5) * 0.012;
      if (h < u0) { px[i + 3] = 0; continue; }
      if (h < u1) {
        if (h > u1 - 0.006) { px.set(espuma, i); continue; } // espuma en la orilla
        const [r, g, b] = col[1];
        px[i] = r; px[i + 1] = g; px[i + 2] = b; px[i + 3] = 40 + 150 * ((h - u0) / (u1 - u0));
        continue;
      }
      // La pendiente en X solo hace falta en tierra (el agua no se ilumina).
      let hx = 0;
      for (let j = 0; j < 4; j++) { const f = filaDe[j]; hx += wy[j] * (d0 * alturas[f + c0] + d1 * alturas[f + c1] + d2 * alturas[f + c2] + d3 * alturas[f + c3]); }
      const gx = hx / CELDA, gy = hy / CELDA;
      let m = Math.max(0.72, Math.min(1.28, 1 - (gx + gy) * 18));
      const base = h < u2 ? col[2] : h < u3 ? col[3] : col[4];
      if (h >= u3 && arboles) { // copas de árboles: una mata redonda por celda de 3,2 px, iluminada arriba a la izquierda
        const gxc = Math.floor(lx / 3.2), gyc = Math.floor(ly / 3.2);
        const dx = lx - (gxc + 0.3 + hash(gxc, gyc) * 0.4) * 3.2, dy = ly - (gyc + 0.3 + hash(gyc + 77, gxc) * 0.4) * 3.2, dd = dx * dx + dy * dy;
        m *= dd > 2.4 ? 0.74 : dx + dy < -0.8 ? 1.16 : dx + dy > 0.9 ? 0.86 : 1;
      } else if (desierto && h >= u2) m *= 1 + Math.sin(lx * 0.55 + ly * 0.22 + h * 38) * 0.06; // ondas de las dunas
      else if (h >= u2 && h < u3 && hash(X >> 1, (Y >> 1) + 7) < 0.04) m *= 0.85;
      px[i] = base[0] * m; px[i + 1] = base[1] * m; px[i + 2] = base[2] * m; px[i + 3] = 255;
    }
  }
  t.fila = fin;
  if (fin >= H) { t.canvas.getContext('2d').putImageData(img, 0, 0); t.img = null; t.listo = true; }
}

function nubesClasicas() {
  return [0, 1, 2].map(k => {
    const c = document.createElement('canvas');
    c.width = 64; c.height = 32;
    const ctx = c.getContext('2d');
    for (let i = 0; i < 7; i++) circulo(ctx, 14 + hash(k, i) * 36, 12 + hash(k + 5, i) * 8, 6 + Math.floor(hash(k + 9, i) * 6), 'rgba(255,255,255,1)');
    return c;
  });
}
/** Nubes con volumen para el modo mejorado: base gris azulada, cuerpo blanco y brillo arriba. */
function nubesMejoradas(E) {
  return [0, 1, 2].map(k => {
    const c = document.createElement('canvas');
    c.width = 80 * E; c.height = 40 * E;
    const ctx = c.getContext('2d');
    const bolas = Array.from({ length: 8 }, (_, i) => [16 + hash(k, i) * 48, 15 + hash(k + 5, i) * 12, 6 + hash(k + 9, i) * 8]);
    for (const [x, y, r] of bolas) circuloArte(ctx, x * E, (y + 1.5) * E, r * E, '#b9c8dc');
    for (const [x, y, r] of bolas) circuloArte(ctx, x * E, y * E, r * E * 0.94, '#eef4fb');
    for (const [x, y, r] of bolas) circuloArte(ctx, (x - r * 0.25) * E, (y - r * 0.3) * E, r * E * 0.45, '#ffffff');
    return c;
  });
}
/** Baldosa de oleaje (repetible): crestas cortas claras sobre transparente. */
export function baldosaOlas(color, E, semilla, cantidad) {
  const T = 96 * E, c = document.createElement('canvas');
  c.width = T; c.height = T;
  const ctx = c.getContext('2d');
  for (let i = 0; i < cantidad; i++) {
    const x = Math.floor(hash(semilla, i) * T), y = Math.floor(hash(semilla + 1, i) * T), largo = (3 + Math.floor(hash(semilla + 2, i) * 5)) * E;
    ctx.fillStyle = color;
    ctx.fillRect(x, y, largo, Math.max(1, E >> 1));
    ctx.fillStyle = 'rgba(0, 20, 50, 0.25)';
    ctx.fillRect(x + E, y + Math.max(1, E >> 1), largo - E, Math.max(1, E >> 1));
  }
  return c;
}

/**
 * Qué explosión corresponde (por tamaño y categoría de lo destruido). Chica: cazas ligeros, escoltas, secundarias; mediana: caza pesado, vehículos,
 * lanchas, baterías, componentes; grande: búnker, destructor, crucero; bombardero: los seis bombarderos (compuesta); submarina: el submarino.
 */
export function claseExplosion(x) {
  const e = x.entidad;
  if (x.clase === 'jefeFinal') return 'jefeFinal';
  if (x.clase === 'jefe') return x.grande ? 'grande' : 'mediana';
  if (x.clase === 'componente') return 'mediana';
  if (x.clase === 'secundaria' || x.clase === 'resto' || x.clase === 'escolta') return x.grande ? 'mediana' : 'chica';
  if (x.clase === 'jugador') return 'mediana';
  if (e && esBombardero(e)) return 'bombardero';
  if (e && SUPERFICIE[e]) {
    if (e === 'submarino') return 'submarina';
    return ['bunker', 'destructor', 'crucero'].includes(e) ? 'grande' : 'mediana';
  }
  if (e && TIPOS[e]) return TIPOS[e].w * TIPOS[e].h > 150 ? 'mediana' : 'chica';
  return x.grande ? 'grande' : 'chica';
}

/**
 * Caché de recursos estáticos (etapa 17): los sprites en código, las nubes y el arte por escala se construyen una sola vez
 * y se comparten entre pintores. Son lienzos de solo lectura: dibujar sobre ellos nunca cambia la simulación ni el aspecto.
 */
const RECURSOS_ESTATICOS = new Map();
export const estatico = (clave, crear) => {
  if (!RECURSOS_ESTATICOS.has(clave)) RECURSOS_ESTATICOS.set(clave, crear());
  return RECURSOS_ESTATICOS.get(clave);
};

/**
 * Opciones (etapa 7): `perfil` gráfico ('bajo' | 'medio' | 'alto' | 'ultra'), `vibracion` (vibración de cámara, se puede apagar), `reducidos` (efectos
 * reducidos: sin vibración ni destellos fuertes, para personas sensibles), `maxParticulas` (pruebas de estrés). Ninguna cambia la simulación.
 */
export function crearPintor(ctx, { mascota, escala = 1, perfil = 'medio', medir = false, hojas = {}, altoContraste = false, vibracion = true, reducidos = false, maxParticulas = null, capas = null, avion: avionId = 'lh-classic' } = {}) {
  /** Hoja del avión elegido (etapas 1 y 15): solo en el modo mejorado; sin ella se usa el arte procedural. */
  const H = escala > 1 ? (hojas.aviones?.[avionId] ?? hojas.lh ?? null) : null;
  /** Hoja de las escoltas (etapa 2), también solo en el modo mejorado. */
  const HE = escala > 1 ? hojas.escolta ?? null : null;
  /** Hojas de los cazas enemigos (etapa 3), por clave de modelo, también solo en el modo mejorado. */
  const HC = escala > 1 ? hojas.cazas ?? {} : {};
  /** Hojas de los bombarderos (etapa 4), por clave de modelo. */
  const HB = escala > 1 ? hojas.bombarderos ?? {} : {};
  /** Etapa 13: hojas de los minijefes experimentales y piezas compartidas; si faltan, se usa el arte procedural del bombardero pesado. */
  const HM = hojas.minijefes ?? {};
  const HMC = hojas.componentesMinijefe ?? null;
  /** Etapa 14: hojas de los cuatro jefes experimentales y su atlas compartido; si faltan, se usa el arte clásico del jefe original. */
  const HJ = hojas.jefes14 ?? {};
  const HJC = hojas.componentesJefe ?? null;
  /** Destrucciones de cazas en curso (animación de la hoja): { x, y, t, hoja }. */
  const destrucciones = [];
  /** Posición visual de cada escolta (id → x, y): sigue a la lógica con suavidad, a lo sumo 1 px lógico de diferencia. */
  const visEscoltas = new Map();
  let pasosCuadro = 0;
  /** Últimas posiciones del jugador (una por paso), para la estela. */
  const rastro = [];
  let rastroT = -1;
  // Medición opcional por capa (herramienta de desarrollo: `medir: true`), en milisegundos acumulados.
  const medidas = {};
  let marca = 0;
  const tramoT = nombre => { if (!medir) return; const ahora = performance.now(); if (nombre) { medidas[nombre] = (medidas[nombre] ?? 0) + ahora - marca; medidas[nombre + 'Max'] = Math.max(medidas[nombre + 'Max'] ?? 0, ahora - marca); } marca = ahora; };
  const E = escala, mejorado = E > 1;
  const s = (clave, filas, paleta) => estatico('pixel:' + clave, () => { const l = sprite(filas, paleta); return { l, sombra: sombra(l), blanco: blanco(l) }; });
  const S = {
    avion: s('avion', AVION, PALETA_AVION), escolta: s('escolta', ESCOLTA, PALETA_AVION), caza: s('caza', CAZA, PALETA_CAZA), rojo: s('rojo', CAZA, PALETA_ROJO),
    pesado: s('pesado', PESADO, PALETA_PESADO), lancha: s('lancha', LANCHA, PALETA_LANCHA), bateria: s('bateria', BATERIA, PALETA_BATERIA),
  };
  S.bombardero = estatico('bombarderoPixel', () => { const b = bombardero('#8a8f6a', '#5b5f44'); return { l: b, sombra: sombra(b), blanco: blanco(b) }; });
  const jefes = [null, 1, 2, 3, 4].map(v => v ? estatico('jefePixel:' + v, () => { const l = jefe(v); return { l, sombra: sombra(l), blanco: blanco(l) }; }) : null);
  const NUBES = estatico(mejorado ? 'nubesMejoradas:' + E : 'nubesClasicas', () => mejorado ? nubesMejoradas(E) : nubesClasicas());
  const A = mejorado ? estatico('arte:' + E, () => crearArte(E)) : null;
  // El minijefe del nivel 1 se dibuja con el arte nuevo también en el modo clásico (no existía en la versión 1.0).
  const minijefeClasico = mejorado ? null : estatico('minijefeClasico', () => invertido(avion(BOMBARDERO_PESADO, 1, 0)));
  const mjSombra = minijefeClasico && sombra(minijefeClasico), mjBlanco = minijefeClasico && blanco(minijefeClasico);
  /** Motor de efectos (etapa 7), solo en el modo mejorado; con la hoja de efectos si cargó (si no, todo procedural). */
  const P = mejorado ? crearEfectos(perfil, { hoja: hojas.efectos ?? null, max: maxParticulas, vibracion, reducidos, crearLienzo: (w, h) => { const c = document.createElement('canvas'); c.width = w; c.height = h; return c; } }) : null;
  /** Vibración de cámara de este cuadro (px lógicos): solo mueve el dibujo del mundo; el HUD y los carteles quedan quietos. */
  let ox = 0, oy = 0;
  /** Estado visual del jugador del cuadro anterior (para los efectos de reaparición, premios y rizo). */
  let antes = { muerto: 0, rizo: 0, premios: 0, t: -1 };
  const cache = new WeakMap();
  const deriv = (c, f) => { let m = cache.get(c); if (!m) cache.set(c, (m = {})); return (m[f.name] ??= f(c)); };
  const sombraDe = c => deriv(c, silueta), blancoDe = c => deriv(c, destello);
  const vistas = new WeakSet();
  /** Terreno dibujado por nivel (el actual y el que se precarga): n → { mapa, tramos }. */
  const terrenos = new Map();
  let olas = null, titulo = null, a = 1, inclinacion = 0, fogonazo = 0, ultimoT = -1;

  const D = v => Math.round(v * E);
  const ix = e => (e.px ?? e.x) + (e.x - (e.px ?? e.x)) * a;
  const iy = e => (e.py ?? e.y) + (e.y - (e.py ?? e.y)) * a;
  const logico = () => ctx.setTransform(E, 0, 0, E, ox * E, oy * E);
  const pixeles = () => ctx.setTransform(1, 0, 0, 1, ox * E, oy * E);
  const ES = mejorado ? crearEscenarios({ ctx, E, pixeles, logico, perfil, reducidos, capas, hojas: hojas.escenarios ?? null }) : null;
  /** Enemigos terrestres y marítimos del modo mejorado (etapa 5). */
  const DS = mejorado ? crearDibujoSuperficie({ ctx, E, D, ix, iy, pixeles, logico, sombraDe, blancoDe, P, hojas: hojas.superficie ?? {} }) : null;
  /** Proyectiles y efectos de disparo (etapa 6), en los dos modos gráficos. */
  const DP = crearDibujoProyectiles({ ctx, E, D, ix, iy, pixeles, logico, P, altoContraste });
  /** Premios y efectos temporales (etapa 8): hojas de sprites/powerups/ en el modo mejorado; en el clásico, el dibujo de la 1.0. */
  const DPr = crearDibujoPremios({ ctx, E, ix, iy, pixeles, logico, P, hojas: mejorado ? hojas.premios ?? {} : {}, reducidos });
  /** Lienzo `c` centrado en (x, y) lógicos, a su tamaño real en píxeles (arte del modo mejorado). */
  const centrado = (c, x, y, alfa = 1) => { ctx.globalAlpha = alfa; ctx.drawImage(c, Math.round(x * E - c.width / 2), Math.round(y * E - c.height / 2)); ctx.globalAlpha = 1; };

  // Sprites clásicos (en el modo mejorado se dibujan con la escala lógica: píxeles dobles, solo para lo que todavía no tiene arte nuevo).
  const dibujar = (spr, x, y, { flash = false, alfa = 1 } = {}) => {
    ctx.globalAlpha = alfa;
    ctx.drawImage(flash ? spr.blanco : spr.l, Math.round(x - spr.l.width / 2), Math.round(y - spr.l.height / 2));
    ctx.globalAlpha = 1;
  };
  const conSombra = (spr, x, y, opciones, dist = 1) => {
    ctx.drawImage(spr.sombra, Math.round(x - spr.l.width / 2 + 7 * dist), Math.round(y - spr.l.height / 2 + 11 * dist));
    dibujar(spr, x, y, opciones);
  };

  // Las secciones de dibujo-secciones/ reciben este contexto y le suman lo que definen: así se llaman entre ellas sin depender del orden.
  const CTXP = {
    A, D, DP, E, ES, H, HB, HC, HE, HJ, HJC, HM, HMC, NUBES, P, S, get antes() { return antes; }, blancoDe, centrado, conSombra, ctx,
    dibujar, get fogonazo() { return fogonazo; }, hojas, get inclinacion() { return inclinacion; }, ix, iy, jefes, logico, mascota,
    mejorado, minijefeClasico, mjBlanco, mjSombra, get olas() { return olas; }, set olas(v) { olas = v; },
    get pasosCuadro() { return pasosCuadro; }, pixeles, rastro, get rastroT() { return rastroT; }, set rastroT(v) { rastroT = v; },
    reducidos, sombraDe, terrenos, visEscoltas,
  };
  // Funciones de las secciones que usa esta ventana: se reenvían a CTXP (que las tiene una vez armada cada sección).
  function avisosDeEntrada(...a) { return CTXP.avisosDeEntrada(...a); }
  function capasDeCielo(...a) { return CTXP.capasDeCielo(...a); }
  function cartel(...a) { return CTXP.cartel(...a); }
  function cinematicaJefe(...a) { return CTXP.cinematicaJefe(...a); }
  function efectosDelJugador(...a) { return CTXP.efectosDelJugador(...a); }
  function enemigoAire(...a) { return CTXP.enemigoAire(...a); }
  function escoltas(...a) { return CTXP.escoltas(...a); }
  function explosionClasica(...a) { return CTXP.explosionClasica(...a); }
  function fondo(...a) { return CTXP.fondo(...a); }
  function helice(...a) { return CTXP.helice(...a); }
  function hud(...a) { return CTXP.hud(...a); }
  function jefe14(...a) { return CTXP.jefe14(...a); }
  function jugador(...a) { return CTXP.jugador(...a); }
  function mar(...a) { return CTXP.mar(...a); }
  function minijefe(...a) { return CTXP.minijefe(...a); }
  function minijefe13(...a) { return CTXP.minijefe13(...a); }
  function precargar(...a) { return CTXP.precargar(...a); }
  function sombrasDeNubes(...a) { return CTXP.sombrasDeNubes(...a); }
  function tramo(...a) { return CTXP.tramo(...a); }
  Object.assign(CTXP, crearFondo(CTXP));
  Object.assign(CTXP, crearJugadores(CTXP));
  Object.assign(CTXP, crearEnemigos(CTXP));
  Object.assign(CTXP, crearInterfaz(CTXP));
  // ---------------------------------------------------------------- cuadro

  Object.assign(CTXP, crearEfectosJugador(CTXP));
  function partida(j, { record = 0, pausa = false, alfa = 1, pasos = 1 } = {}) {
    a = pausa ? 1 : Math.max(0, Math.min(1, alfa));
    pasosCuadro = pausa ? 0 : pasos;
    if (j.t !== ultimoT) {
      if (j.eventos.includes('disparo')) fogonazo = 3;
      ultimoT = j.t;
    }
    if (!pausa && pasos) {
      fogonazo = Math.max(0, fogonazo - pasos);
      const vx = j.jugador.x - (j.jugador.px ?? j.jugador.x);
      const manejo = (j.avion15?.manejo ?? 14) / 14; // Classic vale 1: la inclinación sigue igual.
      inclinacion += (Math.max(-1, Math.min(1, vx / 1.7)) * manejo - inclinacion) * Math.min(1, 0.25 * pasos);
    }
    const sc = (j.scrollPrev ?? j.scroll) + (j.scroll - (j.scrollPrev ?? j.scroll)) * a;
    const arriba = altoMapa(j.mapa) - ALTO - j.scroll;
    const nuevoPaso = !pausa && pasos > 0;
    if (P) P.config.bloqueado = !nuevoPaso; // los efectos periódicos (humo, fuego) solo nacen en pasos nuevos: ni en pausa ni dos veces a 120 Hz
    ({ x: ox, y: oy } = P && !pausa ? P.sacudida : { x: 0, y: 0 });
    tramoT();
    if (ox || oy) { ctx.setTransform(1, 0, 0, 1, 0, 0); ctx.fillStyle = '#0a0d14'; ctx.fillRect(0, 0, ANCHO * E, ALTO * E); }
    logico();
    fondo(j.mapa, sc, j.t);
    if (ES) ES.transicion(j);
    tramoT('fondo');
    DP.eventos(j, pausa ? 0 : pasos);
    if (P) {
      DP.impactos(j);
      P.config.bloqueado = false;
      for (const x of j.explosiones) {
        if (vistas.has(x)) continue;
        vistas.add(x);
        const arriba = altoMapa(j.mapa) - ALTO - j.scroll, c = claseEn(j.mapa, x.x, arriba + x.y);
        const terreno = c === C.HONDO || c === C.BAJO ? 'agua' : c === C.ARENA ? 'arena' : c === C.TIERRA || c === C.DENSO ? 'tierra' : null;
        // El derribo del avión de LH y de las escoltas ya lo dibujan sus hojas (daño y destrucción): acá fragmentos, luz y vibración.
        if (H && x.clase === 'jugador') { P.fragmentos(x.x, x.y, 12); P.emitir('alas', x.x, x.y); P.luz(x.x, x.y, 36, 'fuego', 20, 1); P.sacudir(1.6); continue; }
        if (HE && x.clase === 'escolta') { P.fragmentos(x.x, x.y, 7); P.luz(x.x, x.y, 18, 'fuego', 10, 0.7); continue; }
        // Un caza con hoja se destruye con los cuadros de explosión de su lámina; el motor agrega fragmentos, chispas, luz y humo residual.
        if (x.tipo && HC[HOJA_DE[x.tipo]]) {
          destrucciones.push({ x: x.x, y: x.y, t: 0, hoja: HC[HOJA_DE[x.tipo]] });
          P.fragmentos(x.x, x.y, 8); P.luz(x.x, x.y, 20, 'fuego', 12, 0.8); P.emitir('humoGris', x.x, x.y, { cantidad: 2 });
          if (TIPOS[x.tipo].w * TIPOS[x.tipo].h > 150) P.sacudir(1);
          continue;
        }
        P.explotar(claseExplosion(x), x.x, x.y, { terreno, vehiculo: !!SUPERFICIE[x.entidad] && SUPERFICIE[x.entidad].movimiento.tipo !== 'fijo', escala: x.clase === 'jefe' ? 0.8 + x.fase * 0.7 : 1 });
      }
      if (nuevoPaso) efectosDelJugador(j);
      DPr.sucesos(j);
      if (j.jefe?.muriendo && nuevoPaso) cinematicaJefe(j);
      P.config.bloqueado = !nuevoPaso;
      if (!pausa && pasos) P.avanzar(pasos, j.scroll - (j.scrollPrev ?? j.scroll));
      pixeles(); P.dibujar(ctx, E, 'suelo'); logico();
    } else DPr.sucesos(j);
    tramoT('particulasSuelo');
    if (ES) ES.decoraciones(j.mapa, arriba, j.t);
    if (DS) { for (const r of j.restos) DS.resto(r); for (const e of j.enemigos) if (e.sup) DS.enemigo(e, j); }
    else {
      // Modo clásico: los modelos nuevos usan el sprite de 1.0 más parecido (lancha en el agua, batería en tierra); restos como mancha oscura.
      for (const r of j.restos) if (!r.naval || r.t < 60) { ctx.fillStyle = r.naval ? 'rgba(20,30,40,0.5)' : '#2a2420'; ctx.fillRect(Math.round(r.x - r.w / 2), Math.round(r.y - r.h / 2), r.w, r.h); }
      for (const e of j.enemigos) if (e.sup) {
        if (e.sub && !DS_VISIBLE.includes(e.sub.estado)) continue;
        const x = ix(e), y = iy(e), naval = e.sup.categoria === 'agua';
        if (naval) { ctx.fillStyle = 'rgba(255,255,255,0.45)'; ctx.fillRect(Math.round(x) - 1, Math.round(y - e.h / 2) - 5, 3, 5); }
        dibujar(S[e.tipo] ?? (naval ? S.lancha : S.bateria), x, y, { flash: e.flash > 0 });
        ctx.fillStyle = '#16161c';
        for (const [i, T] of e.sup.torretas.entries()) for (let d = 2; d < 8; d++) ctx.fillRect(Math.round(x + T.dx + Math.cos(e.angs[i]) * d), Math.round(y + T.dy + Math.sin(e.angs[i]) * d), 2, 2);
      }
    }
    if (mejorado && !(ES && ES.sombras(j, sc))) sombrasDeNubes(j, sc);
    for (const pr of j.premios) DPr.premio(pr, j);
    for (const e of j.enemigos) if (!e.sup) enemigoAire(e, j);
    if (j.jefe) {
      if (j.jefe.clase === 'minijefe') {
        if (j.jefe.def13) minijefe13(j.jefe, j);
        else minijefe(j.jefe, j);
      } else if (j.jefe.def14) {
        jefe14(j.jefe, j);
      } else {
        const J = jefes[j.jefe.variante], x = ix(j.jefe), y = iy(j.jefe);
        ctx.drawImage(J.sombra, Math.round(x - 40 + 14), Math.round(y - 26 + 22));
        dibujar(J, x, y, { flash: j.jefe.flash > 0 && j.jefe.flash % 2 === 1 });
      }
    }
    jugador(j);
    DPr.jugador(j, nuevoPaso);
    tramoT('aviones');
    if (P) { pixeles(); P.dibujar(ctx, E, 'aire'); logico(); }
    else for (const x of j.explosiones) explosionClasica(x);
    if (destrucciones.length) {
      pixeles();
      for (const d of destrucciones) {
        if (!pausa && pasos) d.t += pasos;
        const A2 = d.hoja.def.animaciones.destruccion, k = Math.floor(d.t / (A2.pasosPorCuadro ?? 5));
        if (k < A2.usar.length) dibujarAnclado(ctx, d.hoja.lienzo('destruccion', A2.usar[k]), d.x * E, d.y * E, { alfa: k >= A2.usar.length - 1 ? 0.6 : 1 });
      }
      logico();
      for (let i = destrucciones.length - 1; i >= 0; i--) { const A2 = destrucciones[i].hoja.def.animaciones.destruccion; if (destrucciones[i].t >= A2.usar.length * (A2.pasosPorCuadro ?? 5)) destrucciones.splice(i, 1); }
    }
    tramoT('particulas');
    DPr.tinte(j);
    DPr.animaciones(pausa ? 0 : pasos);
    DPr.destellos(pausa ? 0 : pasos);
    tramoT('premios');
    // Etapa 12: lluvia, rayos, reflectores e iluminación van antes de los proyectiles para no ocultarlos.
    if (ES) ES.clima(j, sc);
    const cieloEscenario = ES ? ES.cielo(j, sc) : false;
    DP.balas(j);
    if (!P) DP.impactos(j);
    tramoT('balas');
    avisosDeEntrada(j);
    if (!cieloEscenario) capasDeCielo(j, sc);
    tramoT('cielo');
    ox = oy = 0; // el HUD y los carteles no vibran
    logico();
    hud(j, record);
    DPr.hud(j);
    tramoT('hud');

    if (j.fase === 'completo') precargar(j.nivel + 1);
    if (j.fase === 'jugando' && j.cartelT > 0 && j.cartelT < 160) {
      const avisoJefe = j.mapa.jefe ? { texto: '¡ATENCIÓN: JEFE AL FINAL!', color: '#ff8a7a' }
        : j.mapa.minijefe ? { texto: j.minijefes13 && MINIJEFES13[j.mapa.minijefe]
          ? 'MINIJEFE: ' + MINIJEFES13[j.mapa.minijefe].nombre.toUpperCase() : 'UN BOMBARDERO PESADO TE ESPERA', color: '#ffb07a' }
          : null;
      cartel([{ texto: 'NIVEL ' + ceros(j.nivel, 2), esc: 2, color: '#f7c51e' }, { texto: NOMBRES[j.nivel - 1] }, ...(avisoJefe ? [avisoJefe] : [])]);
    } else if (j.fase === 'completo') {
      cartel([
        { texto: 'NIVEL ' + ceros(j.nivel, 2) + ' COMPLETO', esc: 2, color: '#f7c51e' },
        { texto: 'DERRIBOS ' + j.porcentaje + '%' },
        { texto: 'BONO ' + j.bonus, color: '#9fd0ff' },
        ...(j.porcentaje === 100 ? [{ texto: '¡PERFECTO!', color: '#3cbf6a' }] : []),
      ]);
    } else if (j.fase === 'fin') {
      cartel([{ texto: 'FIN DEL VUELO', esc: 2, color: '#e5483b' }, { texto: 'PUNTOS ' + j.puntos }, { texto: 'NIVEL ' + ceros(j.nivel, 2) }, { texto: 'ENTER PARA VOLVER', color: '#9fd0ff' }]);
    } else if (j.fase === 'victoria') {
      cartel([{ texto: '¡GANASTE!', esc: 3, color: '#f7c51e' }, { texto: 'LH LIMPIÓ LOS CIELOS' }, { texto: 'PUNTOS ' + j.puntos, color: '#9fd0ff' }, { texto: 'ENTER PARA VOLVER', color: '#9fd0ff' }]);
    }
    if (pausa) cartel([{ texto: 'PAUSA', esc: 2, color: '#f7c51e' }, { texto: 'P O ESPACIO PARA SEGUIR' }]);
    pixeles();
  }

  /** La pantalla de título, con el mar del primer nivel pasando de fondo. */
  function pantallaTitulo({ t, record, nivelMax, nivelElegido, mudo, modoGrafico, calidad = 'medio', vibracion: vib = true, reducidos: red = false, avion: avionTitulo = null }) {
    titulo ??= generarNivel(1);
    a = 1;
    precargar(nivelElegido);
    logico();
    fondo(titulo, (t * 0.5) % (titulo.largo - 10), t);
    ctx.fillStyle = 'rgba(8, 14, 30, 0.55)';
    ctx.fillRect(0, 0, ANCHO, ALTO);
    texto(ctx, 'LH', ANCHO / 2, 28, '#16161c', { esc: 6, alinear: 'centro', sombra: false });
    texto(ctx, 'LH', ANCHO / 2 - 2, 26, '#f7c51e', { esc: 6, alinear: 'centro', sombra: false });
    texto(ctx, 'PILOTO', ANCHO / 2, 64, '#ffffff', { esc: 4, alinear: 'centro' });
    if (mascota) { ctx.imageSmoothingEnabled = mejorado; ctx.drawImage(mascota, ANCHO / 2 - 48, 92 + Math.round(Math.sin(t * 0.05) * 3), 96, 96); ctx.imageSmoothingEnabled = false; }
    if (mejorado) {
      const x = ANCHO / 2 + Math.sin(t * 0.03) * 60;
      pixeles();
      if (H) { const e = estadoAvion(H.def, { muerto: 0, rizo: 0, inclinacion: Math.cos(t * 0.03), vy: 0, t }, { respawn: RESPAWN, duracionRizo: DURACION_RIZO }); dibujarAnclado(ctx, H.lienzo(e.anim, e.cuadro), x * E, 203 * E, { rotacion: e.rotacion }); }
      else { centrado(A.lh[Math.round(Math.cos(t * 0.03) * 2)], x, 203); helice(x, 203 - 8.6, 1, t); }
      logico();
    }
    else ctx.drawImage(S.avion.l, ANCHO / 2 - 7 + Math.round(Math.sin(t * 0.03) * 60), 196);
    texto(ctx, 'REC ' + ceros(record, 7), ANCHO / 2, 218, '#9fd0ff', { alinear: 'centro' });
    texto(ctx, 'NIVEL INICIAL  < ' + ceros(nivelElegido, 2) + ' >', ANCHO / 2, 232, nivelMax > 1 ? '#ffffff' : '#8a93a6', { alinear: 'centro' });
    // Etapa 15: la selección provisional solo aparece cuando hay más de un avión disponible; la pantalla original queda intacta en una partida nueva.
    if (avionTitulo) texto(ctx, 'AVION  < ' + avionTitulo.nombre.toUpperCase() + ' >', ANCHO / 2, 240, '#39bdf8', { alinear: 'centro' });
    if (Math.floor(t / 30) % 2) texto(ctx, 'ENTER O ESPACIO PARA DESPEGAR', ANCHO / 2, 250, '#f7c51e', { alinear: 'centro' });
    const ayuda = ['FLECHAS / WASD: VOLAR', 'ESPACIO / Z: DISPARAR', 'X / SHIFT: RIZO (ESQUIVA)', 'P: PAUSA   M: ' + (mudo ? 'CON SONIDO' : 'SIN SONIDO'), 'G: GRÁFICOS ' + (modoGrafico === 'clasico' ? 'CLÁSICOS' : 'MEJORADOS'),
      'Q: EFECTOS ' + calidad.toUpperCase() + '  V: VIBRA ' + (vib ? 'SÍ' : 'NO') + '  F: ' + (red ? 'SUAVES' : 'NORMALES')];
    if (avionTitulo) ayuda.push('N: CAMBIAR AVION   E: ' + (avionTitulo.habilidad?.nombre ?? 'SIN HABILIDAD').toUpperCase());
    ayuda.forEach((l, i) => texto(ctx, l, ANCHO / 2, 264 + i * 9, '#cfd6e6', { alinear: 'centro' }));
    pixeles();
  }

  return { partida, pantallaTitulo, medidas, get particulas() { return P?.vivas ?? 0; }, /** Motor de efectos (herramientas y pruebas). */ efectos: P, /** Dibujo de premios (etapa 8; herramientas). */ premios: DPr };
}
