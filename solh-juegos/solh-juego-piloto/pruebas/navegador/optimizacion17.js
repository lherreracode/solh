// Etapa 17: matriz de render 120/480 × cuatro perfiles, estrés de proyectiles/explosiones/tormenta, huella de la simulación y memoria.
//   node pruebas/navegador.mjs optimizacion17
import { crearJuego, paso } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { emitirEnemigo } from '/apps/piloto/piloto/proyectiles.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie, cargarPremios, cargarEscenarios, cargarAviones } from '/apps/piloto/piloto/sprites.js';
import { PREMIOS } from '/apps/piloto/piloto/premios.js';

const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const NOMBRES_DESIERTO = ['sand', 'dunes', 'rocks', 'cliffs', 'roads', 'palms', 'oasis', 'ruins', 'bridges', 'buildings', 'dust', 'storm', 'decorations'];
const mascota = await new Promise(r => { const i = new Image(); i.onload = () => r(i); i.onerror = () => r(null); i.src = '/apps/piloto/piloto/sprites/lh-reposo.png'; });
const [aviones, escolta, cazas, bombarderos, superficie, efectos, premios, desierto] = await Promise.all([
  cargarAviones(base('player/')), cargarHoja(base('escorts/'), 'escort.png'), cargarCazas(base('enemies/fighters/')),
  cargarBombarderos(base('enemies/bombers/')), cargarSuperficie(base('enemies/')),
  cargarHoja(base('effects/'), 'explosions/small.png'), cargarPremios(base('powerups/'), PREMIOS),
  cargarEscenarios(base('scenarios/desert/'), [11, 12, 13, 14, 15], NOMBRES_DESIERTO, 'desierto_'),
]);
const hojas = { aviones, lh: aviones['lh-classic'], escolta, cazas, bombarderos, superficie, efectos, premios,
  escenarios: { fondos: desierto.fondos, definiciones: desierto.definiciones, terrenos: desierto.terrenos,
    decoraciones: desierto.decoraciones, animaciones: desierto.animaciones, comunes: desierto.comunes, atlas: null } };
const Q = { izq: false, der: false, arr: false, aba: false, fuego: true, rizo: false, habilidad: false };
/** Huella de la simulación: ningún dibujo puede cambiar estos valores. */
function huella(j) {
  return JSON.stringify([j.t, Math.round(j.jugador.x * 100), Math.round(j.jugador.y * 100), j.vidas, j.puntos,
    j.balas.map(b => [Math.round(b.x * 100), Math.round(b.y * 100)]),
    j.balasEnemigas.map(b => [Math.round(b.x * 100), Math.round(b.y * 100)]),
    j.enemigos.map(e => [e.tipo, Math.round(e.x * 100), Math.round(e.y * 100)]),
    j.explosiones.map(e => e.t)]);
}
function escenaEstres() {
  const j = crearJuego({ nivel: 14, semilla: 17, avion: 'lh-omega' });
  j.mapa.eventos = []; j.pendientes = []; j.scroll = 1400; j.dios = true; j.potencia = 4;
  for (let i = 0; i < 120; i++) emitirEnemigo(j, 20 + (i * 37) % 200, -10 - (i % 12) * 8, Math.PI / 2 + (i % 7 - 3) * 0.04, 1.2 + (i % 5) * 0.2, 'circular');
  for (let i = 0; i < 8; i++) j.explosiones.push({ x: 30 + i * 24, y: 60 + (i % 3) * 60, t: 0, max: 40, grande: i % 3 === 0, tipo: i % 2 ? 'tierra' : 'aire' });
  return j;
}
function lienzo(escala) {
  const c = document.createElement('canvas'); c.width = 240 * escala; c.height = 320 * escala;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false; return { c, ctx };
}
const informe = [], capturas = {}, perfiles = ['bajo', 'medio', 'alto', 'ultra'];
for (const escala of [1, 2]) {
  for (const perfil of perfiles) {
    const j = escenaEstres(), { c, ctx } = lienzo(escala);
    const pintor = crearPintor(ctx, { mascota, escala, perfil, hojas, medir: true, avion: 'lh-omega', reducidos: perfil === 'bajo', vibracion: perfil !== 'bajo' });
    const tiempos = [];
    for (let i = 0; i < 90; i++) {
      paso(j, Q);
      const antes = huella(j);
      const t0 = performance.now(); pintor.partida(j, { alfa: 0.35, pasos: 1 }); tiempos.push(performance.now() - t0);
      if (huella(j) !== antes) throw new Error(`el dibujo cambió la simulación en ${escala}/${perfil}`);
    }
    tiempos.sort((a, b) => a - b);
    const media = tiempos.reduce((a, b) => a + b, 0) / tiempos.length;
    informe.push(`${240 * escala}×${320 * escala} ${perfil}: medio ${media.toFixed(2)} ms · p95 ${tiempos[Math.floor(tiempos.length * 0.95)].toFixed(2)} ms · máx ${tiempos.at(-1).toFixed(2)} ms · partículas ${pintor.particulas}`);
    if (perfil === 'alto') capturas[`optimizacion17-${240 * escala}`] = c.toDataURL();
  }
}
// El mismo estado con los ocho ajustes produce la misma huella: el audio, el perfil y la escala no tocan la simulación.
const referencia = escenaEstres();
for (let i = 0; i < 40; i++) paso(referencia, Q);
const huellaEsperada = huella(referencia);
for (const escala of [1, 2]) for (const perfil of perfiles) {
  const j = escenaEstres(), { ctx } = lienzo(escala);
  const pintor = crearPintor(ctx, { mascota, escala, perfil, hojas, avion: 'lh-omega' });
  for (let i = 0; i < 40; i++) { paso(j, Q); pintor.partida(j, { alfa: 0.5, pasos: 1 }); }
  if (huella(j) !== huellaEsperada) throw new Error(`la simulación cambió con ${escala}/${perfil}`);
}
informe.push('Determinismo 120/480 × 4 perfiles: idéntico.');
const antesMem = performance.memory?.usedJSHeapSize ?? 0;
for (let n = 0; n < 12; n++) {
  const j = crearJuego({ nivel: 1 + n % 20, semilla: n, avion: 'lh-classic' });
  const { ctx } = lienzo(2);
  const pintor = crearPintor(ctx, { mascota, escala: 2, perfil: 'alto', hojas });
  for (let i = 0; i < 30; i++) { paso(j, Q); pintor.partida(j, { alfa: 1, pasos: 1 }); }
}
if (globalThis.gc) globalThis.gc();
const despuesMem = performance.memory?.usedJSHeapSize ?? 0;
informe.push(`12 reinicios consecutivos: heap ${(antesMem / 1048576).toFixed(1)} → ${(despuesMem / 1048576).toFixed(1)} MB (delta ${((despuesMem - antesMem) / 1048576).toFixed(1)} MB).`);
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, informe: informe.join('\n') }) });
