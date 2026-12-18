// escenarios: parte de escenarios.js (ver ese archivo). Comparte funciones con él por import/export.
import { hash } from './escenarios.js';

export const CAPAS = ['aguaProfunda', 'fondoMarino', 'aguaSuperficial', 'arrecifes', 'costas', 'estructuras', 'decoraciones', 'enemigos', 'sombras', 'aeronaves', 'nubes', 'particulas', 'proyectiles', 'interfaz'];
/** Capas del capítulo 3 (desierto), en el orden de referencia del pedido de la etapa 11. */
export const CAPAS_DESIERTO = ['terreno', 'arena', 'dunas', 'rocas', 'caminos', 'agua', 'decoraciones', 'sombras', 'enemigos', 'aeronaves', 'polvo', 'particulas', 'proyectiles', 'interfaz'];
/** Estados visuales de la tormenta de arena (nivel 14). */
export const ESTADOS_TORMENTA = ['tranquilo', 'viento', 'moderada', 'intensa', 'disminucion'];
/** Capas del capítulo 4 (noche), en el orden de referencia del pedido de la etapa 12. */
export const CAPAS_NOCHE = ['terreno', 'agua', 'estructuras', 'decoraciones', 'sombras', 'enemigos', 'aeronaves', 'iluminacion', 'reflectores', 'nubes', 'lluvia', 'particulas', 'proyectiles', 'criticos', 'interfaz'];
/** Estados visuales de la lluvia (niveles 17 a 20). */
export const ESTADOS_LLUVIA = ['seca', 'ligera', 'moderada', 'intensa', 'disminucion'];
const PERFILES_CLIMA = { bajo: 0.4, medio: 0.72, alto: 1, ultra: 1.25 };
const acotar = v => Math.max(0, Math.min(1, v));
/**
 * Intensidad visual de la tormenta para un escenario. Es una función pura de la posición del scroll y del paso de simulación: no usa `j.rng`,
 * así que activar o desactivar efectos no cambia la partida. `reducidos` baja la densidad de partículas, no la dificultad.
 */
export function estadoTormenta(def, scroll = 0, t = 0, reducidos = false) {
  const T = def?.tormenta;
  if (!T?.activa) return { activo: false, estado: 'tranquilo', intensidad: 0, viento: 0, particulas: 0, opacidad: 0, fase: t };
  // El scroll real de cada nivel termina en `mapa.largo` (≈2930 en nivel 14), no en 4200: si se normalizara
  // a 4200 la tormenta nunca pasaría de «moderada» en una partida normal.
  const k = Math.max(0, Math.min(1, scroll / (T.duracion ?? 4200)));
  const curva = k < 0.25 ? (k / 0.25) * 0.28
    : k < 0.7 ? 0.28 + ((k - 0.25) / 0.45) * 0.57
      : k < 0.9 ? 0.85 - ((k - 0.7) / 0.2) * 0.35
        : 0.5 - ((k - 0.9) / 0.1) * 0.3;
  const intensidad = Math.max(0, Math.min(1, curva * (T.intensidadMax ?? 1)));
  // Nombres del pedido: calma, viento, moderada, intensa y disminución progresiva (la última fase del scroll).
  const estado = k < 0.08 ? 'tranquilo' : k < 0.3 ? 'viento' : k < 0.7 ? 'moderada' : k < 0.9 ? 'intensa' : 'disminucion';
  const max = T.maxParticulas ?? 90;
  return {
    activo: true, estado, intensidad, viento: T.direccion ?? -1,
    particulas: Math.round(max * intensidad * (reducidos ? 0.35 : 1)),
    opacidad: (T.opacidad ?? 0.24) * intensidad,
    // Opacidad de las motas procedurales. El fondo del nivel 14 ya trae polvo integrado en la imagen,
    // así que se baja aquí sin tocar el velo ni la dificultad.
    polvo: T.polvoOpacidad ?? 0.28, fase: t,
  };
}
/**
 * Estado ambiental de los escenarios nocturnos. Es una función pura del scroll, del paso y del perfil: no usa `j.rng`,
 * así que cambiar la lluvia, los rayos o la accesibilidad nunca altera la simulación. Los rayos Son decorativos.
 */
export function estadoClima(def, scroll = 0, t = 0, reducidos = false, perfil = 'medio') {
  const L = def?.clima;
  const apagado = { activo: false, estado: 'seca', lluvia: 0, gotas: 0, rayo: false, destello: 0, viento: 0, reflejo: 0, fase: t };
  if (!L?.activa) return apagado;
  const total = Math.max(1, L.duracion ?? 4200);
  const k = acotar(scroll / total);
  const estado = k < 0.06 ? 'seca' : k < 0.28 ? 'ligera' : k < 0.62 ? 'moderada' : k < 0.9 ? 'intensa' : 'disminucion';
  const curva = estado === 'seca' ? 0 : estado === 'disminucion' ? 0.5 * (1 - (k - 0.9) / 0.1)
    : estado === 'ligera' ? 0.12 + (k / 0.28) * 0.18
      : estado === 'moderada' ? 0.3 + ((k - 0.28) / 0.34) * 0.42
        : 0.72 + ((k - 0.62) / 0.28) * 0.28;
  const lluvia = acotar(curva * (PERFILES_CLIMA[perfil] ?? 1) * (reducidos ? 0.42 : 1));
  const periodo = L.frecuenciaRayos ?? 300;
  const ciclo = Math.floor(t / periodo);
  const sem = hash(def.semilla, ciclo, 91);
  const enVentana = t % periodo < 12;
  const rayo = !!L.rayos?.activos && perfil !== 'bajo' && enVentana && sem > (reducidos ? 0.88 : 0.58);
  const brilloRayo = L.rayos?.intensidad ?? 0.24;
  const destello = rayo ? (reducidos ? 0.08 : brilloRayo) * (1 - (t % 12) / 12) : 0;
  return {
    activo: true, estado, lluvia, gotas: Math.round((L.maxGotas ?? 160) * lluvia),
    rayo, destello, viento: (L.direccion ?? -1) * (0.5 + lluvia * 0.9) + Math.sin(t / 110) * 0.12,
    reflejo: acotar((L.reflejos ?? 0.7) * (1 - lluvia * 0.45)), fase: t,
  };
}