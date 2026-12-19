// Escenas de prueba: llevan una partida real (con semilla fija) hasta un momento interesante.
import { crearJuego, paso, ponerEscoltas } from '/apps/piloto/piloto/mundo.js';

export function cargarMascota() {
  return new Promise(r => { const i = new Image(); i.onload = () => r(i); i.onerror = () => r(null); i.src = '/apps/piloto/piloto/sprites/lh-reposo.png'; });
}
const objetivo = j => j.jefe ?? j.enemigos.find(e => e.y > 0);
/** Avanza `pasos` con un piloto invulnerable (o hasta que el jefe lleve `jefeT` pasos en pantalla). */
export function escena(nivel, { pasos = 0, jefeT = 0, potencia = 3, escoltas = 2, fuego = i => i % 3 !== 0, semilla = 99 } = {}) {
  const j = crearJuego({ nivel, semilla });
  j.dios = true; j.potencia = potencia; ponerEscoltas(j, escoltas);
  const mover = i => { const o = objetivo(j); paso(j, { izq: o && o.x < j.jugador.x - 2, der: o && o.x > j.jugador.x + 2, arr: false, aba: false, fuego: fuego(i, j), rizo: false }); };
  if (jefeT) { let i = 0; while ((!j.jefe || j.jefe.t < jefeT) && j.nivel === nivel && j.fase === 'jugando' && i < 30000) mover(i++); }
  else for (let i = 0; i < pasos; i++) mover(i);
  return j;
}
export { paso };
