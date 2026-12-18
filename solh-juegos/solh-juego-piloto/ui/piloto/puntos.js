// Récord y nivel más alto alcanzado, guardados en el navegador del shell. Si el almacenamiento falla, se sigue jugando sin guardar.
const CLAVES = { record: 'solh.games.v1.piloto.best', nivel: 'solh.games.v1.piloto.level', mudo: 'solh.games.v1.piloto.mute', graficos: 'solh.games.v1.piloto.graphics', contraste: 'solh.games.v1.piloto.contrast', calidad: 'solh.games.v1.piloto.quality', vibracion: 'solh.games.v1.piloto.shake', reducidos: 'solh.games.v1.piloto.reduced', premios: 'solh.games.v1.piloto.powerups' };
const LIMITES = { record: 99_999_999, nivel: 20 };
const almacen = () => { try { return window.localStorage; } catch { return null; } };

function leer(clave) {
  try {
    const v = Number(almacen()?.getItem(CLAVES[clave]));
    return Number.isInteger(v) && v >= 0 && v <= LIMITES[clave] ? v : 0;
  } catch { return 0; }
}
function guardarSiMejora(clave, valor) {
  const previo = leer(clave);
  if (!Number.isInteger(valor) || valor <= previo || valor > LIMITES[clave]) return previo;
  try { almacen()?.setItem(CLAVES[clave], String(valor)); } catch { /* sin almacenamiento: solo en memoria */ }
  return valor;
}
export const leerRecord = () => leer('record');
export const guardarRecord = puntos => guardarSiMejora('record', puntos);
/** El nivel más alto al que se llegó: desde la pantalla de título se puede empezar en cualquiera hasta ese. */
export const leerNivelMax = () => Math.max(1, leer('nivel'));
export const guardarNivelMax = nivel => guardarSiMejora('nivel', nivel);
export function leerMudo() { try { return almacen()?.getItem(CLAVES.mudo) === '1'; } catch { return false; } }
/** Modo gráfico: 'mejorado' (480×640, por omisión) o 'clasico' (240×320, el aspecto de la versión 1.0). */
export function leerGraficos() { try { return almacen()?.getItem(CLAVES.graficos) === 'clasico' ? 'clasico' : 'mejorado'; } catch { return 'mejorado'; } }
export function guardarGraficos(modo) { try { almacen()?.setItem(CLAVES.graficos, modo); } catch { /* nada */ } }
/** Alto contraste de los proyectiles enemigos (contorno blanco): accesibilidad, desactivado por omisión. */
export function leerContraste() { try { return almacen()?.getItem(CLAVES.contraste) === '1'; } catch { return false; } }
export function guardarContraste(si) { try { almacen()?.setItem(CLAVES.contraste, si ? '1' : '0'); } catch { /* nada */ } }
/** Calidad gráfica de los efectos (etapa 7): 'bajo', 'medio' (por omisión), 'alto' o 'ultra'. Solo el dibujo. */
export const CALIDADES = ['bajo', 'medio', 'alto', 'ultra'];
export function leerCalidad() { try { const v = almacen()?.getItem(CLAVES.calidad); return CALIDADES.includes(v) ? v : 'medio'; } catch { return 'medio'; } }
export function guardarCalidad(v) { try { almacen()?.setItem(CLAVES.calidad, v); } catch { /* nada */ } }
/** Vibración de cámara (encendida por omisión) y efectos reducidos (sin vibración ni destellos fuertes; apagado por omisión). */
export function leerVibracion() { try { return almacen()?.getItem(CLAVES.vibracion) !== '0'; } catch { return true; } }
export function guardarVibracion(si) { try { almacen()?.setItem(CLAVES.vibracion, si ? '1' : '0'); } catch { /* nada */ } }
export function leerReducidos() { try { return almacen()?.getItem(CLAVES.reducidos) === '1'; } catch { return false; } }
export function guardarReducidos(si) { try { almacen()?.setItem(CLAVES.reducidos, si ? '1' : '0'); } catch { /* nada */ } }
export function guardarMudo(mudo) { try { almacen()?.setItem(CLAVES.mudo, mudo ? '1' : '0'); } catch { /* nada */ } }
/** Premios ampliados (etapa 8): experimentales y apagados por omisión. No hay tecla: se activan con `localStorage['solh.games.v1.piloto.powerups'] = '1'`. */
export function leerPremiosAmpliados() { try { return almacen()?.getItem(CLAVES.premios) === '1'; } catch { return false; } }
