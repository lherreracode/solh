/** Bucle con paso fijo: la física avanza en pasos de 1/60 s sin importar la frecuencia del monitor (60, 120, 144 Hz). */
export const STEP_MS = 1000 / 60;
/** Tras una pausa larga o un salto del reloj, no se recuperan cientos de pasos de golpe. */
export const MAX_STEPS_PER_FRAME = 5;
export function createAccumulator() { return { last: null, carry: 0 }; }
/** Cuántos pasos de simulación tocan para el instante `now` (ms). */
export function stepsFor(acc, now) {
    if (acc.last === null) {
        acc.last = now;
        return 0;
    }
    const delta = Math.max(0, now - acc.last);
    acc.last = now;
    acc.carry = Math.min(acc.carry + delta, STEP_MS * MAX_STEPS_PER_FRAME);
    const steps = Math.floor(acc.carry / STEP_MS);
    acc.carry -= steps * STEP_MS;
    return steps;
}
/** Al reanudar se olvida el tiempo transcurrido en pausa. */
export function resetAccumulator(acc) { acc.last = null; acc.carry = 0; }
