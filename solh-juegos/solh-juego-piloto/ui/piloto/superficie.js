// LH Piloto: registro de enemigos terrestres y marítimos (etapa 5) y terreno mínimo. Datos puros, sin DOM: los usan mundo.js, niveles.js y dibujo.js.
//
// Coordenadas: los enemigos de superficie viven en coordenadas del mundo. Se guardan en pantalla (x, y) pero su `y` avanza con el scroll en cada paso,
// así una estructura fija queda pegada al terreno; los vehículos suman su propio movimiento, que solo se aplica si su huella sigue sobre una
// superficie compatible (los barcos no cruzan tierra ni los tanques el agua).
//
// Valores del pedido de la etapa 5. La torreta antiaérea (G-01) y la lancha patrullera (N-01) conservan las reglas originales (vida 5 / 600 pts y
// vida 4 / 500 pts), como pide el pedido cuando hay diferencias. Medidas en unidades lógicas (pantalla de 240×320).
import { C, claseEn, altoMapa } from './niveles.js';
import { ALTO } from './constantes.js';

/** Superficies que distingue el juego. Ríos, caminos, puentes y zonas restringidas todavía no existen en los escenarios: quedan reservadas. */
export const SUP = { AGUA: 'agua', COSTA: 'costa', TIERRA: 'tierra' };
const SUPERFICIE_DE_CLASE = { [C.HONDO]: SUP.AGUA, [C.BAJO]: SUP.COSTA, [C.ARENA]: SUP.COSTA, [C.TIERRA]: SUP.TIERRA, [C.DENSO]: SUP.TIERRA };

/** Superficie bajo el punto de pantalla (x, y) con el scroll actual, o null fuera del mapa. */
export function superficieEn(j, x, y) {
  const c = claseEn(j.mapa, x, altoMapa(j.mapa) - ALTO - j.scroll + y);
  return c === null ? null : SUPERFICIE_DE_CLASE[c];
}

/** ¿Entra la huella de un enemigo (centro y 8 puntos del borde) sobre superficies que acepta? */
export function cabe(j, def, x, y) {
  const w = def.w / 2, h = def.h / 2;
  for (const [dx, dy] of [[0, 0], [-w, -h], [w, -h], [-w, h], [w, h], [0, -h], [0, h], [-w, 0], [w, 0]]) {
    const s = superficieEn(j, x + dx, y + dy);
    if (s === null || !def.superficies.includes(s)) return false;
  }
  return true;
}

const tierra = [SUP.TIERRA], agua = [SUP.AGUA];
/**
 * Catálogo. torretas: posición (dx, dy) respecto del centro, cañones y velocidad de giro (rad/paso); giran hacia el jugador en la simulación y solo
 * disparan si apuntan (cerca de) él. puntosDisparo: bocas de fuego extra (laterales, frontales). capitulos: en qué capítulos aparece (1 mar, 2 selva,
 * 3 desierto, 4 noche). hoja: carpeta de sprites si la lámina lo trae; null = dibujo procedural provisorio.
 */
export const SUPERFICIE = {
  bateria: {
    id: 'G-01', nombre: 'Torreta antiaérea', categoria: 'tierra', superficies: tierra, hoja: null, w: 11, h: 11, hp: 5, puntos: 600, nivelMin: 1, capitulos: [1, 2, 3], premio: 0,
    torretas: [{ dx: 0, dy: 0, canones: 1, giro: 0.05, largo: 7 }], movimiento: { tipo: 'fijo' }, ataque: { tipo: 'individual', ciclo: 1 }, restos: true,
  },
  tanqueLigero: {
    id: 'G-02', nombre: 'Tanque ligero', categoria: 'tierra', superficies: tierra, hoja: 'light-tank', w: 12, h: 14, ancho: 14, hp: 6, puntos: 500, nivelMin: 6, capitulos: [2, 3], premio: 0.06,
    torretas: [{ dx: 0, dy: 1, canones: 1, giro: 0.04, largo: 8 }], movimiento: { tipo: 'oruga', vel: 0.25 }, ataque: { tipo: 'individual', ciclo: 1.2 }, restos: true,
  },
  tanquePesado: {
    id: 'G-03', nombre: 'Tanque pesado', categoria: 'tierra', superficies: tierra, hoja: 'heavy-tank', w: 16, h: 18, ancho: 18, hp: 12, puntos: 900, nivelMin: 7, capitulos: [2, 3], premio: 0.1,
    torretas: [{ dx: 0, dy: 1, canones: 2, giro: 0.03, largo: 10 }], movimiento: { tipo: 'oruga', vel: 0.15 }, ataque: { tipo: 'doble', ciclo: 1.4 }, restos: true,
  },
  lanzamisiles: {
    id: 'G-04', nombre: 'Lanzamisiles', categoria: 'tierra', superficies: tierra, hoja: 'missile-launcher', w: 14, h: 16, ancho: 15, hp: 8, puntos: 750, nivelMin: 8, capitulos: [2, 3], premio: 0.08,
    torretas: [], puntosDisparo: [{ dx: -3, dy: -5 }, { dx: 3, dy: -5 }], movimiento: { tipo: 'oruga', vel: 0.12 }, ataque: { tipo: 'misiles', ciclo: 2 }, restos: true,
  },
  bunker: {
    id: 'G-05', nombre: 'Búnker blindado', categoria: 'tierra', superficies: tierra, hoja: null, w: 20, h: 16, hp: 20, puntos: 1500, nivelMin: 11, capitulos: [3], premio: 0.25,
    torretas: [], puntosDisparo: [{ dx: -6, dy: 7 }, { dx: 0, dy: 8 }, { dx: 6, dy: 7 }], movimiento: { tipo: 'fijo' }, ataque: { tipo: 'abanico', ciclo: 1.8 }, restos: true,
  },
  bateriaDoble: {
    id: 'G-06', nombre: 'Batería antiaérea doble', categoria: 'tierra', superficies: tierra, hoja: null, w: 20, h: 14, hp: 16, puntos: 1200, nivelMin: 12, capitulos: [3, 4], premio: 0.2,
    torretas: [{ dx: -5, dy: 0, canones: 2, giro: 0.06, largo: 7 }, { dx: 5, dy: 0, canones: 2, giro: 0.06, largo: 7 }], movimiento: { tipo: 'fijo' }, ataque: { tipo: 'alternado', ciclo: 1.1 }, restos: true,
  },
  lancha: {
    id: 'N-01', nombre: 'Lancha patrullera', categoria: 'agua', superficies: agua, hoja: 'patrol-boat', w: 7, h: 16, hp: 4, puntos: 500, nivelMin: 1, capitulos: [1, 2, 4], premio: 0,
    torretas: [{ dx: 0, dy: -4, canones: 1, giro: 0.08, largo: 5 }], movimiento: { tipo: 'deriva' }, ataque: { tipo: 'individual', ciclo: 1 }, restos: false,
  },
  torpedera: {
    id: 'N-02', nombre: 'Lancha torpedera', categoria: 'agua', superficies: agua, hoja: 'torpedo-boat', w: 7, h: 18, hp: 6, puntos: 500, nivelMin: 2, capitulos: [1, 2], premio: 0.05,
    torretas: [], puntosDisparo: [{ dx: -4, dy: 2 }, { dx: 4, dy: 2 }], movimiento: { tipo: 'diagonal', vel: 0.55 }, ataque: { tipo: 'alternado', ciclo: 1 }, restos: false,
  },
  corbeta: {
    id: 'N-03', nombre: 'Corbeta', categoria: 'agua', superficies: agua, hoja: 'corvette', w: 12, h: 30, hp: 12, puntos: 1000, nivelMin: 3, capitulos: [1, 4], premio: 0.12,
    torretas: [{ dx: 0, dy: 8, canones: 1, giro: 0.04, largo: 6 }, { dx: 0, dy: -8, canones: 1, giro: 0.04, largo: 6 }], movimiento: { tipo: 'navega', vel: 0.12 }, ataque: { tipo: 'doble', ciclo: 1.3 }, restos: false,
  },
  submarino: {
    id: 'N-04', nombre: 'Submarino', categoria: 'agua', superficies: agua, hoja: 'submarine', w: 8, h: 30, hp: 15, puntos: 1500, nivelMin: 4, capitulos: [1, 4], premio: 0.2,
    torretas: [{ dx: 0, dy: 3, canones: 1, giro: 0.05, largo: 5 }], movimiento: { tipo: 'submarino', vel: 0.1 }, ataque: { tipo: 'submarino' }, restos: false,
  },
  destructor: {
    id: 'N-05', nombre: 'Destructor', categoria: 'agua', superficies: agua, hoja: 'destroyer', w: 14, h: 44, ancho: 22, hp: 25, puntos: 2500, nivelMin: 16, capitulos: [4], premio: 0.3,
    torretas: [{ dx: 0, dy: 13, canones: 1, giro: 0.035, largo: 7 }, { dx: 0, dy: 0, canones: 1, giro: 0.035, largo: 7 }, { dx: 0, dy: -13, canones: 1, giro: 0.035, largo: 7 }],
    movimiento: { tipo: 'navega', vel: 0.08 }, ataque: { tipo: 'rafagas', ciclo: 1.2 }, restos: false,
  },
  crucero: {
    id: 'N-06', nombre: 'Crucero blindado', categoria: 'agua', superficies: agua, hoja: 'cruiser', w: 18, h: 56, hp: 40, puntos: 4000, nivelMin: 17, capitulos: [4], premio: 0.45,
    torretas: [{ dx: 0, dy: 18, canones: 2, giro: 0.03, largo: 9 }, { dx: 0, dy: 6, canones: 2, giro: 0.03, largo: 9 }, { dx: -6, dy: -8, canones: 1, giro: 0.04, largo: 6 }, { dx: 6, dy: -8, canones: 1, giro: 0.04, largo: 6 }, { dx: 0, dy: -20, canones: 2, giro: 0.03, largo: 8 }],
    puntosDisparo: [{ dx: 0, dy: 28 }], movimiento: { tipo: 'navega', vel: 0.06 }, ataque: { tipo: 'combinado', ciclo: 1.1 }, restos: false,
  },
};

export const TIPOS_SUPERFICIE = Object.keys(SUPERFICIE);
export const esSuperficie = tipo => tipo in SUPERFICIE;
/** Capítulo de un nivel: 1 mar (1–5), 2 selva (6–10), 3 desierto (11–15), 4 noche (16–20). */
export const capituloDe = n => Math.ceil(n / 5);
/** Modelos posibles en un nivel para una superficie, en el orden del catálogo. */
export const candidatos = (n, superficie) => TIPOS_SUPERFICIE.filter(t => {
  const d = SUPERFICIE[t];
  return d.nivelMin <= n && d.capitulos.includes(capituloDe(n)) && d.superficies.includes(superficie);
});

/**
 * Submarino: máquina de estados con duración en pasos. Solo recibe impactos y dispara cuando está en superficie (emergiendo a partir de la mitad,
 * en superficie, atacando o sumergiéndose hasta la mitad). Antes de emerger, «preparando» muestra burbujas y ondas (advertencia).
 */
export const ESTADOS_SUBMARINO = {
  sumergido: { dura: 150, sigue: 'preparando' },
  preparando: { dura: 70, sigue: 'emergiendo' },
  emergiendo: { dura: 36, sigue: 'superficie' },
  superficie: { dura: 40, sigue: 'atacando' },
  atacando: { dura: 110, sigue: 'sumergiendose' },
  sumergiendose: { dura: 36, sigue: 'sumergido' },
};
export function submarinoVulnerable(e) {
  const s = e.sub?.estado;
  if (!s) return true;
  if (s === 'emergiendo') return e.sub.t >= ESTADOS_SUBMARINO.emergiendo.dura / 2;
  if (s === 'sumergiendose') return e.sub.t < ESTADOS_SUBMARINO.sumergiendose.dura / 2;
  return s === 'superficie' || s === 'atacando';
}

/** Pasos que quedan los restos de un barco hundiéndose antes de quitarlos; los terrestres quedan hasta salir de pantalla. */
export const DURACION_HUNDIMIENTO = 150;
/** Máximo de balas enemigas en pantalla para que los de superficie sigan disparando (no saturar desde varias capas). */
export const TOPE_BALAS_SUPERFICIE = 36;
