// Si algo falla, se informa en vez de dejar la prueba colgada.
window.addEventListener('error', e => fetch('/fin', { method: 'POST', body: JSON.stringify({ error: String(e.error?.stack ?? e.message) }) }));
window.addEventListener('unhandledrejection', e => fetch('/fin', { method: 'POST', body: JSON.stringify({ error: String(e.reason?.stack ?? e.reason) }) }));
// Fluidez real: un paso y un cuadro por requestAnimationFrame, como en el juego. Mide el trabajo de cada cuadro y los intervalos entre cuadros.
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
const hojas = { lh: await cargarHoja(new URL('/apps/piloto/piloto/sprites/player/lh-classic/', location.origin)), escolta: await cargarHoja(new URL('/apps/piloto/piloto/sprites/escorts/', location.origin), 'escort.png'), cazas: await cargarCazas(new URL('/apps/piloto/piloto/sprites/enemies/fighters/', location.origin)), bombarderos: await cargarBombarderos(new URL('/apps/piloto/piloto/sprites/enemies/bombers/', location.origin)), superficie: await cargarSuperficie(new URL('/apps/piloto/piloto/sprites/enemies/', location.origin)) };
import { escena, cargarMascota, paso } from '/pruebas/comun.js';
const escala = Number(new URLSearchParams(location.search).get('escala') ?? 2);
const mascota = await cargarMascota();
const lienzo = document.querySelector('canvas');
lienzo.width = 240 * escala; lienzo.height = 320 * escala;
const ctx = lienzo.getContext('2d');
const cuadro = () => new Promise(r => requestAnimationFrame(r));
const pct = (v, p) => [...v].sort((a, b) => a - b)[Math.min(v.length - 1, Math.floor(v.length * p))].toFixed(2);
const ENTRADA = { izq: false, der: false, arr: false, aba: false, fuego: true, rizo: false };
const escenas = [['nivel 1 en combate', 1, { pasos: 1500 }, 400], ['fin del nivel 1 → nivel 2', 1, { jefeT: 1, fuego: (i, j) => !j.jefe && i % 3 !== 0 }, 900], ['nivel 18 tormenta', 18, { pasos: 2400 }, 400]];
const resultado = { escala, navegador: navigator.userAgent, escenas: [] };
for (const [nombre, n, op, cuadros] of escenas) {
  const j = escena(n, op);
  j.dios = true;
  if (op.jefeT) { j.jefe.hpNucleo = 1; j.jefe.hp = 1; for (const c of j.jefe.componentes ?? []) c.hp = 0; }
  const pintor = crearPintor(ctx, { mascota, escala, hojas });
  const trabajo = [], intervalos = [], picos = [];
  let anterior = await cuadro(), cambioNivel = null;
  for (let i = 0; i < cuadros; i++) {
    const ahora = await cuadro();
    intervalos.push(ahora - anterior); anterior = ahora;
    const t0 = performance.now();
    const nivelAntes = j.nivel;
    paso(j, { ...ENTRADA, fuego: true });
    if (j.jefe && op.jefeT) j.balas.push({ x: j.jefe.x, y: j.jefe.y, vx: 0, vy: 0 });
    pintor.partida(j, { record: 1000, alfa: 0.5, pasos: 1 });
    const ms = performance.now() - t0;
    trabajo.push(ms);
    if (ms > 12) picos.push(`${i}:${ms.toFixed(0)}ms/${j.fase}/s${Math.round(j.scroll)}/p${pintor.particulas}`);
    if (j.nivel !== nivelAntes) cambioNivel = ms.toFixed(2);
  }
  resultado.escenas.push({ nombre, cuadros, trabajo: { prom: (trabajo.reduce((a, b) => a + b) / trabajo.length).toFixed(2), p95: pct(trabajo, 0.95), p99: pct(trabajo, 0.99), max: Math.max(...trabajo).toFixed(2) },
    intervalo: { prom: (intervalos.reduce((a, b) => a + b) / intervalos.length).toFixed(2), p99: pct(intervalos, 0.99) }, perdidos: intervalos.filter(v => v > 25).length, cambioNivel, picos });
}
await fetch('/fin', { method: 'POST', body: JSON.stringify(resultado) });
