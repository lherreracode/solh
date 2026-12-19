// Etapa 13 en navegador real: carga las dieciséis hojas, comprueba animaciones, dibuja cada minijefe y sus fases, mide el cuadro y guarda capturas.
//   node pruebas/navegador.mjs minijefes13
// Las capturas se escriben en docs/capturas/ a través de /fin; nada de esto entra en el paquete Debian.
import { crearJuego, paso, golpearJefe } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { MINIJEFES13, ESTADOS } from '/apps/piloto/piloto/minijefes.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie, cargarPremios, cargarMinijefes, cargarComponentesMinijefe } from '/apps/piloto/piloto/sprites.js';
import { PREMIOS } from '/apps/piloto/piloto/premios.js';

const Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false }, E = 2;
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const mascota = await new Promise(r => { const i = new Image(); i.onload = () => r(i); i.onerror = () => r(null); i.src = '/apps/piloto/piloto/sprites/lh-reposo.png'; });
const hojas = {
  lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'),
  cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')),
  superficie: await cargarSuperficie(base('enemies/')), efectos: await cargarHoja(base('effects/'), 'explosions/small.png'),
  premios: await cargarPremios(base('powerups/'), PREMIOS),
  minijefes: await cargarMinijefes(base('minibosses/')),
  componentesMinijefe: await cargarComponentesMinijefe(base('minibosses/')),
};
if (Object.values(hojas.minijefes).filter(Boolean).length !== 16) throw new Error('no cargaron las 16 hojas de minijefes');
if (!hojas.componentesMinijefe) throw new Error('no cargó el atlas compartido de componentes');
for (const [id, hoja] of Object.entries(hojas.minijefes)) {
  if (!hoja || Object.keys(hoja.def.animaciones).length !== ESTADOS.length) throw new Error(`${id}: animaciones incompletas`);
  for (const estado of ESTADOS) {
    const A = hoja.def.animaciones[estado];
    if (!A || !hoja.lienzo(estado, 0).width) throw new Error(`${id}/${estado}: cuadro no dibujable`);
  }
}

function lienzo() {
  const c = document.createElement('canvas'); c.width = 240 * E; c.height = 320 * E;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  return { c, ctx, pintor: crearPintor(ctx, { mascota, escala: E, hojas, perfil: 'alto', medir: true }) };
}
const L = lienzo();

/** Lleva un minijefe hasta combate, sin oleadas y con el jugador a salvo. */
function escena(def, semilla = 13) {
  const j = crearJuego({ nivel: def.nivel, semilla, minijefes: true });
  j.mapa.eventos = []; j.pendientes = []; j.scroll = j.mapa.largo; j.cartelT = 0; j.dios = true;
  for (let i = 0; i < 300 && !j.jefe; i++) paso(j, Q);
  for (let i = 0; i < 400 && j.jefe && j.jefe.estado !== 'combate'; i++) paso(j, Q);
  return j;
}
function fijarFase(j, n) {
  const b = j.jefe, def = b.def13;
  const hasta = def.fases[n].hasta, fraccion = n === def.fases.length - 1 ? Math.max(0.05, hasta / 2) : Math.min(0.99, hasta + 0.05);
  b.hp = Math.round(b.hpMax * fraccion);
  b.hpNucleo = Math.max(0, b.hp - b.componentes.reduce((a, c) => a + Math.max(0, c.hp), 0));
  b.fase = n;
  return j;
}
function dibujar(j) { L.pintor.partida(j, { alfa: 1, pasos: 0 }); }

const capturas = {}, lineas = [];
let conFases = 0;
for (const def of Object.values(MINIJEFES13)) {
  const j = escena(def);
  if (j.jefe?.id !== def.id || j.jefe.estado !== 'combate') throw new Error(`${def.id}: no llegó a combate`);
  dibujar(j);
  capturas['minijefe-' + def.id] = L.c.toDataURL('image/png');
  conFases += def.fases.length;
  // Demo de fases de este minijefe: una tira con tantas columnas como fases.
  const ancho = 160 * def.fases.length, demo = document.createElement('canvas');
  demo.width = ancho; demo.height = 154;
  const g = demo.getContext('2d'); g.fillStyle = '#15171d'; g.fillRect(0, 0, demo.width, demo.height);
  for (let n = 0; n < def.fases.length; n++) {
    const k = escena(def, 20 + n);
    fijarFase(k, n);
    dibujar(k);
    g.drawImage(L.c, n * 160, 0, 160, 140);
    g.fillStyle = '#dde3ee'; g.font = '11px sans-serif'; g.fillText(`fase ${n + 1} · ${Math.round(100 * k.jefe.hp / k.jefe.hpMax)}%`, n * 160 + 4, 150);
  }
  capturas['fases-' + def.id] = demo.toDataURL('image/png');
  lineas.push(`${def.id}: ${def.fases.length} fases, ${def.componentes.length} componentes, premio ${def.recompensas.premio}`);
}

// Demo conjunta de las fases del más exigente y del más rápido, a tamaño completo.
const j = escena(MINIJEFES13['m16-nemesis']);
fijarFase(j, 0); dibujar(j); capturas['demo-fase1-m16'] = L.c.toDataURL('image/png');
fijarFase(j, 1); dibujar(j); capturas['demo-fase2-m16'] = L.c.toDataURL('image/png');
fijarFase(j, 2); dibujar(j); capturas['demo-fase3-m16'] = L.c.toDataURL('image/png');

// Rendimiento del pintor con el minijefe más grande y muchos proyectiles en pantalla.
const peso = escena(MINIJEFES13['m16-nemesis']);
for (let i = 0; i < 900; i++) paso(peso, { ...Q, fuego: i % 4 === 0 });
const tiempos = [];
for (let i = 0; i < 120; i++) { const t0 = performance.now(); dibujar(peso); tiempos.push(performance.now() - t0); }
tiempos.sort((a, b) => a - b);
const pm = tiempos.reduce((a, b) => a + b, 0) / tiempos.length, p95 = tiempos[Math.floor(tiempos.length * 0.95)], max = tiempos.at(-1);
// Un mismo estado y semilla produce la misma partida también en el navegador.
const firma = () => { const k = escena(MINIJEFES13['m04-kraken'], 77); for (let i = 0; i < 300; i++) paso(k, Q); return [k.puntos, k.jefe?.x, k.jefe?.estadoT, k.balasEnemigas.length]; };
if (JSON.stringify(firma()) !== JSON.stringify(firma())) throw new Error('la simulación experimental no es determinista en el navegador');

const informe = [
  'Etapa 13 en navegador: 16 hojas cargadas, ' + ESTADOS.length + ' estados y ' + conFases + ' fases comprobadas.',
  ...lineas,
  `Rendimiento (m16, 480×640): ${pm.toFixed(2)} ms/cuadro · pico ${p95.toFixed(2)} ms · máx ${max.toFixed(2)} ms · balas ${peso.balasEnemigas.length}`,
  'Determinismo en navegador: correcto. Capturas: ' + Object.keys(capturas).length,
].join('\n');
fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, informe }) });
