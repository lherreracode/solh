// Reglas de los seis modos de juego. El motor (mundo.js) no sabe de modos: cada modo es un conjunto de reglas que la interfaz aplica
// al crear la partida y en cada paso. Campaña no cambia nada. Todo aquí es puro (sin DOM) para poder probarlo solo.
import { ULTIMO_NIVEL } from '../constantes.js';

/** Pasos por segundo del motor. */
const PPS = 60;

/**
 * Reglas por modo:
 * - `progreso`: si el resultado cuenta para el avance de la campaña (niveles completados, capítulos, medallas, desbloqueos).
 * - `registra`: si se guardan estadísticas, récords y logros.
 * - `continuo`: encadena los niveles sin pantalla de resultados entre ellos.
 * - `vidas`: vidas iniciales (y sin vidas extra por puntos); `dios`: no recibe daño.
 * - `secuencia`: niveles que se juegan, en orden, directo contra el jefe.
 * - `limite`: segundos para terminar el nivel.
 */
export const REGLAS = Object.freeze({
  'campaña': Object.freeze({ progreso: true, registra: true, continuo: false }),
  arcade: Object.freeze({ progreso: true, registra: true, continuo: true }),
  supervivencia: Object.freeze({ progreso: true, registra: true, continuo: true, vidas: 1 }),
  'boss-rush': Object.freeze({ progreso: false, registra: true, continuo: true, secuencia: Object.freeze([5, 10, 15, 20]) }),
  contrarreloj: Object.freeze({ progreso: true, registra: true, continuo: false, limite: 150 }),
  entrenamiento: Object.freeze({ progreso: false, registra: false, continuo: false, dios: true }),
});

export const reglaDe = id => REGLAS[id] ?? REGLAS['campaña'];

/** Nivel con el que empieza la partida: el primero de la secuencia si la hay, y si no el elegido en el mapa. */
export const nivelInicial = (regla, elegido) => regla.secuencia ? regla.secuencia[0] : elegido;

/** El nivel que sigue en la secuencia, o `null` si era el último (o el modo no tiene secuencia). */
export function siguienteEnSecuencia(regla, nivel) {
  if (!regla.secuencia) return null;
  const i = regla.secuencia.indexOf(nivel);
  return i >= 0 ? regla.secuencia[i + 1] ?? null : null;
}

/** Aplica al juego recién creado lo que el modo cambia de las reglas de arranque. */
export function prepararJuego(j, regla) {
  if (regla.vidas != null) { j.vidas = regla.vidas; j.proximaVida = Infinity; }
  if (regla.dios) j.dios = true;
  return j;
}

/** Segundos que quedan, o `null` si el modo no tiene límite. */
export function segundosRestantes(regla, j) {
  if (!regla.limite) return null;
  return Math.max(0, Math.ceil((regla.limite * PPS - j.t) / PPS));
}

export const agotado = (regla, j) => !!regla.limite && j.t >= regla.limite * PPS;

/** Puntos extra por terminar antes de tiempo: 50 por segundo que sobra. */
export const bonoDeTiempo = (regla, j) => regla.limite ? segundosRestantes(regla, j) * 50 : 0;

const reloj = s => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;

/** Texto del indicador de modo del marcador; vacío en Campaña. */
export function textoDeModo(id, regla, j) {
  switch (id) {
    case 'contrarreloj': return `Tiempo ${reloj(segundosRestantes(regla, j))}`;
    case 'boss-rush': return `Jefe ${regla.secuencia.indexOf(j.nivel) + 1} de ${regla.secuencia.length}`;
    case 'supervivencia': return 'Una vida';
    case 'entrenamiento': return 'Entrenamiento';
    case 'arcade': return `Arcade ${j.nivel}/${ULTIMO_NIVEL}`;
    default: return '';
  }
}
