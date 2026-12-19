// Pilotos automáticos para probar la simulación. Ninguno reemplaza a una persona jugando: sirven para detectar errores y comparar el balance entre versiones.
import { crearJuego, paso, ponerEscoltas, escoltasActivas } from '../ui/piloto/mundo.js';

const objetivo = j => j.jefe ?? j.enemigos.filter(e => e.y > 0 && e.y < 280).sort((a, b) => b.y - a.y)[0];
const hacia = (j, tx) => ({ izq: tx < j.jugador.x - 2, der: tx > j.jugador.x + 2 });

/** No puede morir: solo verifica que el nivel se pueda terminar sin errores. */
export function pilotoInvulnerable(j) {
  j.dios = true;
  j.potencia = 4;
  if (escoltasActivas(j).length < 2) ponerEscoltas(j, 2);
  const o = objetivo(j);
  return { ...hacia(j, o ? o.x : 120), arr: j.jugador.y > 250, aba: j.jugador.y < 240, fuego: true, rizo: false };
}

/** Quieto en el centro, disparando: los enemigos tienen que poder matarlo. */
export function pilotoEstatico() {
  return { izq: false, der: false, arr: false, aba: false, fuego: true, rizo: false };
}

/** Dispara y se mueve de lado a lado, sin mirar las balas. */
export function pilotoBasico(j) {
  const ida = Math.floor(j.t / 150) % 2 === 0;
  return { izq: !ida, der: ida, arr: false, aba: false, fuego: true, rizo: false };
}

/** Busca la posición más segura cerca (pocas balas en un radio), apunta al enemigo más cercano y usa el rizo si una bala está por pegarle. */
export function pilotoEvasivo(j) {
  const p = j.jugador;
  let mejor = null;
  for (const [dx, dy] of [[0, 0], [-1, 0], [1, 0], [0, -1], [0, 1], [-1, -1], [1, -1], [-1, 1], [1, 1]]) {
    const x = p.x + dx * 10, y = p.y + dy * 10;
    if ((dx || dy) && (x < 10 || x > 230 || y < 120 || y > 305)) continue; // quedarse donde está siempre es una opción
    let peligro = 0;
    for (const b of j.balasEnemigas) {
      const bx = b.x + b.vx * 6, by = b.y + b.vy * 6, d = Math.hypot(bx - x, by - y);
      if (d < 26) peligro += (26 - d) ** 2;
    }
    for (const e of j.enemigos) if (e.y > 0 && Math.abs(e.x - x) < 16 && Math.abs(e.y - y) < 18) peligro += 400;
    const o = objetivo(j);
    peligro += o ? Math.abs(o.x - x) * 0.6 : 0;
    if (!mejor || peligro < mejor.peligro) mejor = { dx, dy, peligro };
  }
  const cerca = j.balasEnemigas.some(b => Math.hypot(b.x - p.x, b.y - p.y) < 7);
  return { izq: mejor.dx < 0, der: mejor.dx > 0, arr: mejor.dy < 0, aba: mejor.dy > 0, fuego: true, rizo: cerca && j.rizos > 0 };
}

/** Como el evasivo, pero además va a buscar los premios cuando no hay balas cerca. */
export function pilotoAvanzado(j) {
  const base = pilotoEvasivo(j);
  const pr = j.premios[0];
  const tranquilo = !j.balasEnemigas.some(b => Math.hypot(b.x - j.jugador.x, b.y - j.jugador.y) < 40);
  if (pr && tranquilo) return { ...base, ...hacia(j, pr.x), arr: pr.y < j.jugador.y - 4, aba: pr.y > j.jugador.y + 4 };
  return base;
}

/**
 * Juega el nivel `n` con un piloto. Termina al completar el nivel (o al morir del todo si `hastaFin`) o al llegar a `max` pasos.
 * Devuelve lo que pasó: fase final, pasos, pasos vivo, muertes, derribos, premios tomados y en qué paso cayó el jefe.
 */
export function jugarNivel(n, piloto, { semilla = 1, max = 30000, hastaFin = false } = {}) {
  const j = crearJuego({ nivel: n, semilla });
  let pasos = 0, pasosVivo = 0, muertes = 0, premios = 0, jefeEn = null, disparos = 0;
  while (pasos < max) {
    if (j.fase === 'fin' || (j.fase === 'completo' && !hastaFin) || j.fase === 'victoria') break;
    if (j.fase === 'completo' && hastaFin && j.nivel !== n) break;
    paso(j, piloto(j));
    pasos++;
    if (j.jugador.muerto === 0) pasosVivo++;
    for (const ev of j.eventos) {
      if (ev === 'muerte') muertes++;
      else if (ev === 'premio') premios++;
      else if (ev === 'jefeDerrotado') jefeEn = pasos;
      else if (ev === 'disparo') disparos++;
    }
    if (j.nivel !== n) break;
  }
  return {
    nivel: n, fase: j.fase, pasos, pasosVivo, muertes, premios, jefeEn, disparos, vidas: j.vidas, puntos: j.puntos,
    derribos: j.stats.total ? Math.round((j.stats.derribados / j.stats.total) * 100) : 100, jefeDerrotado: j.jefeDerrotado,
  };
}
