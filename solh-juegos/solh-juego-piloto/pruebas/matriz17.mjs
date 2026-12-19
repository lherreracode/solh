// Etapa 17: matriz de campaña 20 niveles × 6 aeronaves (120 combinaciones) con semillas deterministas.
// No es una medida de dificultad para jugadores: usa el piloto invulnerable de desarrollo solo para detectar bloqueos y regresiones.
//   node pruebas/matriz17.mjs → docs/matriz17.json
import { writeFileSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { crearJuego, paso } from '../ui/piloto/mundo.js';
import { IDS_AVIONES } from '../ui/piloto/aviones.js';
import { pilotoInvulnerable } from './pilotos.js';

const RAIZ = join(import.meta.dirname, '..');
const filas = [];
const t0 = performance.now();
for (let nivel = 1; nivel <= 20; nivel++) {
  for (const avion of IDS_AVIONES) {
    const semilla = 1000 + nivel * 31 + IDS_AVIONES.indexOf(avion);
    const j = crearJuego({ nivel, semilla, avion });
    const inicioVidas = j.vidas;
    let pasos = 0, error = null, maxProyectiles = 0, maxExplosiones = 0;
    try {
      while (pasos < 120000 && j.fase !== 'completo' && j.fase !== 'fin' && j.fase !== 'victoria') {
        paso(j, pilotoInvulnerable(j));
        pasos++;
        maxProyectiles = Math.max(maxProyectiles, j.balas.length + j.balasEnemigas.length);
        maxExplosiones = Math.max(maxExplosiones, j.explosiones?.length ?? j.particulas?.length ?? 0);
      }
    } catch (e) { error = String(e?.stack ?? e); }
    const dictamen = error ? 'error' : j.fase === 'fin' ? 'sin terminar' : 'ok';
    filas.push({
      nivel, avion, semilla, resultado: dictamen, pasos, segundos: +(pasos / 60).toFixed(2),
      puntos: j.puntos, vidas: j.vidas, danos: inicioVidas - j.vidas,
      derribados: j.stats?.derribados ?? 0, maxProyectiles, maxExplosiones, error,
    });
  }
}
const datos = {
  generado: new Date().toISOString(),
  descripcion: 'Matriz de regresión con piloto invulnerable de desarrollo: comprueba que las 120 combinaciones terminan sin bloqueos. No evalúa la dificultad para jugadores reales.',
  entorno: { node: process.version, plataforma: process.platform, arquitectura: process.arch },
  duracionTotalMs: +(performance.now() - t0).toFixed(1),
  heapFinalMB: +(process.memoryUsage().heapUsed / 1048576).toFixed(1),
  combinaciones: filas.length,
  fallos: filas.filter(f => f.resultado !== 'ok').length,
  filas,
};
mkdirSync(join(RAIZ, 'docs'), { recursive: true });
writeFileSync(join(RAIZ, 'docs', 'matriz17.json'), JSON.stringify(datos, null, 2) + '\n');
console.log(`matriz 17: ${datos.combinaciones} combinaciones, ${datos.fallos} fallos, ${datos.duracionTotalMs} ms, heap ${datos.heapFinalMB} MB`);
if (datos.fallos) { for (const f of filas.filter(x => x.resultado !== 'ok')) console.error(JSON.stringify(f)); process.exitCode = 1; }
