import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
const hojas = { lh: await cargarHoja(new URL('/apps/piloto/piloto/sprites/player/lh-classic/', location.origin)), escolta: await cargarHoja(new URL('/apps/piloto/piloto/sprites/escorts/', location.origin), 'escort.png'), cazas: await cargarCazas(new URL('/apps/piloto/piloto/sprites/enemies/fighters/', location.origin)), bombarderos: await cargarBombarderos(new URL('/apps/piloto/piloto/sprites/enemies/bombers/', location.origin)), superficie: await cargarSuperficie(new URL('/apps/piloto/piloto/sprites/enemies/', location.origin)) };
import { escena, cargarMascota, paso } from '/pruebas/comun.js';
const mascota = await cargarMascota();
const lienzo = document.querySelector('canvas');
const pct = (v, p) => v[Math.min(v.length - 1, Math.floor(v.length * p))].toFixed(3);
const escala = Number(new URLSearchParams(location.search).get('escala') ?? 1);
const escenas = [['nivel 1 (mar)', 1, { pasos: 1500 }], ['nivel 1 minijefe', 1, { jefeT: 200 }], ['nivel 7 (selva)', 7, { pasos: 2000 }], ['nivel 14 (desierto)', 14, { pasos: 2500 }], ['nivel 18 (tormenta noche)', 18, { pasos: 2500 }], ['nivel 20 jefe final', 20, { jefeT: 700 }]];
lienzo.width = 240 * escala; lienzo.height = 320 * escala;
const ctx = lienzo.getContext('2d');
const resultado = { navegador: navigator.userAgent, escala, escenas: [] };
for (const [nombre, n, op] of escenas) {
  const j = escena(n, op);
  const pintor = crearPintor(ctx, { mascota, escala, medir: true, hojas });
  const tiempos = [];
  let entidades = 0, balas = 0;
  for (let i = 0; i < 600; i++) {
    paso(j, { izq: false, der: false, arr: false, aba: false, fuego: true, rizo: false });
    const t0 = performance.now();
    pintor.partida(j, { record: 1000, alfa: 0.5, pasos: 1 });
    tiempos.push(performance.now() - t0);
    entidades = Math.max(entidades, j.enemigos.length + j.explosiones.length + j.premios.length + pintor.particulas);
    balas = Math.max(balas, j.balas.length + j.balasEnemigas.length);
  }
  tiempos.sort((a, b) => a - b);
  const capas = Object.fromEntries(Object.entries(pintor.medidas).map(([k, v]) => [k, (k.endsWith('Max') ? v : v / 600).toFixed(2)]));
  resultado.escenas.push({ capas, nombre, prom: (tiempos.reduce((a, b) => a + b) / tiempos.length).toFixed(3), p50: pct(tiempos, 0.5), p95: pct(tiempos, 0.95), p99: pct(tiempos, 0.99), max: tiempos.at(-1).toFixed(3), entidades, balas });
}
// Simulación sola: un nivel completo con el piloto invulnerable.
const j = escena(20, { pasos: 0 });
const t0 = performance.now(); let n = 0;
while (j.fase === 'jugando' && n < 30000) { const o = j.jefe ?? j.enemigos.find(e => e.y > 0); paso(j, { izq: o && o.x < j.jugador.x - 2, der: o && o.x > j.jugador.x + 2, fuego: true }); n++; }
resultado.simulacion = ((performance.now() - t0) * 1000 / n).toFixed(1);
await fetch('/fin', { method: 'POST', body: JSON.stringify(resultado) });
