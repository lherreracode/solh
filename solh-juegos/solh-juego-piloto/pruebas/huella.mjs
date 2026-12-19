// Huella de la simulación: juega los 20 niveles con pilotos fijos y resume todo el estado paso a paso en un hash.
// Sirve para comprobar que un cambio interno (por ejemplo, el sistema de proyectiles de la etapa 6) no altera la partida original.
// Uso: node pruebas/huella.mjs  → imprime un hash por nivel y piloto.
import { createHash } from 'node:crypto';
import { crearJuego, paso } from '../ui/piloto/mundo.js';
import { pilotoInvulnerable, pilotoEvasivo, pilotoBasico } from './pilotos.js';

const r = v => Math.round(v * 1e6);
export function huella(n, piloto, semilla = 3, max = 12000) {
  const h = createHash('sha256'), j = crearJuego({ nivel: n, semilla });
  for (let i = 0; i < max && j.fase !== 'fin' && j.fase !== 'victoria' && j.nivel === n && j.fase !== 'completo'; i++) {
    paso(j, piloto(j));
    let s = `${j.t}|${j.puntos}|${j.vidas}|${j.potencia}|${r(j.jugador.x)},${r(j.jugador.y)}|`;
    for (const b of j.balas) s += `${r(b.x)},${r(b.y)};`;
    s += '|';
    for (const b of j.balasEnemigas) s += `${r(b.x)},${r(b.y)};`;
    s += '|';
    for (const e of j.enemigos) s += `${e.tipo}${r(e.x)},${r(e.y)},${e.hp};`;
    if (j.jefe) s += `J${r(j.jefe.x)},${r(j.jefe.y)},${j.jefe.hp}`;
    s += '|' + j.eventos.join(',');
    h.update(s);
  }
  return h.digest('hex').slice(0, 16) + ` ${j.fase} t=${j.t} p=${j.puntos}`;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  for (let n = 1; n <= 20; n++) for (const [nombre, p] of [['inv', pilotoInvulnerable], ['eva', pilotoEvasivo], ['bas', pilotoBasico]]) console.log(n, nombre, huella(n, p));
}
