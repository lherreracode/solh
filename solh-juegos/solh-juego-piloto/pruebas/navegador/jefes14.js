// Etapa 14 en navegador real: carga las cuatro hojas, comprueba los catorce estados y seis capas, dibuja cada jefe y sus fases,
// verifica transformaciones y escudos, mide el cuadro y guarda capturas.
//   node pruebas/navegador.mjs jefes14
// Las capturas se escriben en docs/capturas/ a través de /fin; nada de esto entra en el paquete Debian.
import { crearJuego, paso, golpearJefe } from '/apps/piloto/piloto/mundo.js';
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { JEFES14, ESTADOS_JEFE } from '/apps/piloto/piloto/jefes.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie, cargarPremios, cargarJefes, cargarComponentesJefe } from '/apps/piloto/piloto/sprites.js';
import { PREMIOS } from '/apps/piloto/piloto/premios.js';

const Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false }, E = 2;
const CAPAS = ['casco', 'torretas', 'motores', 'nucleo', 'escudo', 'danos'];
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const mascota = await new Promise(r => { const i = new Image(); i.onload = () => r(i); i.onerror = () => r(null); i.src = '/apps/piloto/piloto/sprites/lh-reposo.png'; });
const hojas = {
  lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'),
  cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')),
  superficie: await cargarSuperficie(base('enemies/')), efectos: await cargarHoja(base('effects/'), 'explosions/small.png'),
  premios: await cargarPremios(base('powerups/'), PREMIOS),
  jefes14: await cargarJefes(base('bosses/')),
  componentesJefe: await cargarComponentesJefe(base('bosses/')),
};
const IDS = Object.keys(JEFES14);
if (Object.values(hojas.jefes14).filter(Boolean).length !== IDS.length) throw new Error('no cargaron las cuatro hojas de jefes');
if (!hojas.componentesJefe) throw new Error('no cargó el atlas compartido de componentes');
for (const pieza of ['body', 'turrets', 'engines', 'components', 'core', 'shield', 'armor', 'warning', 'energy', 'debris']) {
  const A = hojas.componentesJefe.def.animaciones[pieza];
  if (!A || !hojas.componentesJefe.lienzo(pieza, 0).width) throw new Error(`shared/${pieza}: pieza no dibujable`);
}
for (const [id, hoja] of Object.entries(hojas.jefes14)) {
  if (Object.keys(hoja.def.animaciones).length !== ESTADOS_JEFE.length + CAPAS.length) throw new Error(`${id}: animaciones incompletas`);
  for (const nombre of [...ESTADOS_JEFE, ...CAPAS.map(c => 'capa' + c[0].toUpperCase() + c.slice(1))]) {
    const A = hoja.def.animaciones[nombre];
    if (!A || !hoja.lienzo(nombre, 0).width) throw new Error(`${id}/${nombre}: cuadro no dibujable`);
  }
}

function lienzo() {
  const c = document.createElement('canvas'); c.width = 240 * E; c.height = 320 * E;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  return { c, ctx, pintor: crearPintor(ctx, { mascota, escala: E, hojas, perfil: 'alto', medir: true }) };
}
const L = lienzo();

/** Lleva un jefe experimental a combate, sin oleadas y con el jugador a salvo. */
function escena(def, semilla = 14) {
  const j = crearJuego({ nivel: def.nivel, semilla, jefes: true });
  j.mapa.eventos = []; j.pendientes = []; j.scroll = j.mapa.largo; j.cartelT = 0; j.dios = true;
  for (let i = 0; i < 300 && !j.jefe; i++) paso(j, Q);
  for (let i = 0; i < 400 && j.jefe && j.jefe.estado !== 'combate'; i++) paso(j, Q);
  return j;
}
function fijarFase(j, n, detectar = false) {
  const b = j.jefe, def = b.def14, hasta = def.fases[n].hasta;
  const fraccion = n === 0 ? Math.min(0.99, hasta + 0.05) : Math.max(0.01, hasta + 0.01);
  b.hp = Math.round(b.hpMax * fraccion);
  b.hpNucleo = Math.max(0, b.hp - b.componentes.reduce((a, c) => a + Math.max(0, c.hp), 0));
  for (const c of b.componentes) c.visible = (c.apareceEnFase ?? 0) <= n;
  // Para dibujar una fase basta con fijarla; para provocar la transición hay que dejar la anterior y que el siguiente paso la detecte.
  b.fase = detectar ? Math.max(0, n - 1) : n;
  return j;
}
function dibujar(j) { L.pintor.partida(j, { alfa: 1, pasos: 0 }); }

const capturas = {}, lineas = [];
let conFases = 0, conComponentes = 0;
for (const def of Object.values(JEFES14)) {
  const j = escena(def);
  if (j.jefe?.id !== def.id || j.jefe.estado !== 'combate') throw new Error(`${def.id}: no llegó a combate`);
  dibujar(j);
  capturas['jefe14-' + def.id] = L.c.toDataURL('image/png');
  conFases += def.fases.length;
  conComponentes += def.componentes.length;
  // Demo de fases: una tira con tantas columnas como fases.
  const ancho = 160 * def.fases.length, demo = document.createElement('canvas');
  demo.width = ancho; demo.height = 154;
  const g = demo.getContext('2d'); g.fillStyle = '#15171d'; g.fillRect(0, 0, demo.width, demo.height);
  for (let n = 0; n < def.fases.length; n++) {
    const k = escena(def, 20 + n);
    fijarFase(k, n);
    dibujar(k);
    g.drawImage(L.c, n * 160, 0, 160, 140);
    g.fillStyle = '#dde3ee'; g.font = '11px sans-serif'; g.fillText(`fase ${n + 1} · ${def.fases[n].nombre}`, n * 160 + 4, 150);
  }
  capturas['fases14-' + def.id] = demo.toDataURL('image/png');

  // Las catorce formas visuales, en una tira de siete por fila.
  const estados = document.createElement('canvas'); estados.width = 120 * 7; estados.height = 2 * 110;
  const ge = estados.getContext('2d'); ge.fillStyle = '#15171d'; ge.fillRect(0, 0, estados.width, estados.height);
  for (const [i, estado] of ESTADOS_JEFE.entries()) {
    const k = escena(def, 30 + i);
    if (k.jefe) { k.jefe.estado = estado; k.jefe.estadoT = 0; }
    dibujar(k);
    const x = (i % 7) * 120, y = Math.floor(i / 7) * 110;
    ge.drawImage(L.c, x, y, 118, 96);
    ge.fillStyle = '#dde3ee'; ge.font = '10px sans-serif'; ge.fillText(estado, x + 3, y + 106);
  }
  capturas['estados14-' + def.id] = estados.toDataURL('image/png');
  lineas.push(`${def.id}: ${def.fases.length} fases, ${def.componentes.length} componentes, ${def.puntosDebiles.length} puntos débiles`);
}

// Detalle de cubierta: tres fases y el hueco de una torreta tras un impacto real.
{
  const j = escena(JEFES14['b01-poseidon']);
  const b = j.jefe;
  const torreta = b.componentes.find(c => c.id === 'torretaLateralIzq');
  const detalle = document.createElement('canvas');
  detalle.width = 180 * 4; detalle.height = 122;
  const g = detalle.getContext('2d');
  const rotulos = ['Defensa naval', 'Cañón desplegado', 'Núcleo expuesto', 'Torreta destruida'];
  const pixel = (dx, dy) => L.ctx.getImageData(Math.round(b.x + dx) * E, Math.round(b.y + dy) * E, 1, 1).data;
  for (let i = 0; i < rotulos.length; i++) {
    fijarFase(j, Math.min(i, 2));
    if (i === 3 && !golpearJefe(j, { x: b.x + torreta.dx, y: b.y + torreta.dy, w: 1, h: 1 }, torreta.hp)) {
      throw new Error('Poseidón: falló el impacto contra la torreta');
    }
    dibujar(j);
    const [rojo, verde] = pixel(0, -2);
    if ((rojo > verde) !== (i >= 2)) throw new Error('Poseidón: el brillo del núcleo no coincide con su fase');
    const centroTorreta = pixel(torreta.dx, torreta.dy);
    if (i === 3 && (torreta.hp !== 0 || centroTorreta[2] > 70)) {
      throw new Error(`Poseidón: la torreta destruida no dejó el hueco esperado (vida ${torreta.hp}, color ${centroTorreta})`);
    }
    g.drawImage(L.c, Math.round(b.x * E) - 90, Math.round(b.y * E) - 52, 180, 104, i * 180, 0, 180, 104);
    g.fillStyle = '#15171d'; g.fillRect(i * 180, 104, 180, 18);
    g.fillStyle = '#dde3ee'; g.font = '11px sans-serif'; g.fillText(rotulos[i], i * 180 + 6, 117);
  }
  capturas['cubierta14-b01-poseidon'] = detalle.toDataURL('image/png');
}

// Transformación y escudo en jefes que los tienen, con captura antes y después.
for (const id of ['b01-poseidon', 'b03-anubis', 'b04-omega']) {
  const def = JEFES14[id], fase = Number(Object.keys(def.transformaciones)[0]);
  const j = escena(def, 44);
  fijarFase(j, fase, true);
  paso(j, Q);
  dibujar(j);
  capturas['transformacion14-' + id] = L.c.toDataURL('image/png');
  if (j.jefe?.estado !== 'transicionFase' || j.jefe.fase !== fase) throw new Error(`${id}: no entró en la fase de transformación`);
}
for (const id of ['b03-anubis', 'b04-omega']) {
  const def = JEFES14[id], j = escena(def, 55);
  j.jefe.fase = def.escudo.desdeFase;
  for (let i = 0; i < def.escudo.periodo + 5 && !j.jefe.escudo.activo; i++) paso(j, Q);
  if (!j.jefe.escudo.activo) throw new Error(`${id}: el escudo nunca se abrió`);
  dibujar(j);
  capturas['escudo14-' + id] = L.c.toDataURL('image/png');
}

// Rendimiento del pintor con Omega y muchos proyectiles en pantalla.
const peso = escena(JEFES14['b04-omega']);
for (let i = 0; i < 900; i++) paso(peso, { ...Q, fuego: i % 4 === 0 });
const tiempos = [];
for (let i = 0; i < 120; i++) { const t0 = performance.now(); dibujar(peso); tiempos.push(performance.now() - t0); }
tiempos.sort((a, b) => a - b);
const pm = tiempos.reduce((a, b) => a + b, 0) / tiempos.length, p95 = tiempos[Math.floor(tiempos.length * 0.95)], max = tiempos.at(-1);
// Un mismo estado y semilla produce la misma partida también en el navegador.
const firma = () => { const k = escena(JEFES14['b02-coloso'], 77); for (let i = 0; i < 300; i++) paso(k, Q); return [k.puntos, k.jefe?.x, k.jefe?.estadoT, k.balasEnemigas.length]; };
if (JSON.stringify(firma()) !== JSON.stringify(firma())) throw new Error('la simulación experimental no es determinista en el navegador');

const informe = [
  'Etapa 14 en navegador: 4 hojas cargadas, ' + ESTADOS_JEFE.length + ' estados y ' + conFases + ' fases comprobadas.',
  ...lineas,
  `Componentes dibujados: ${conComponentes}. Escudos y transformaciones: correctos.`,
  `Rendimiento (Omega, 480×640): ${pm.toFixed(2)} ms/cuadro · pico ${p95.toFixed(2)} ms · máx ${max.toFixed(2)} ms · balas ${peso.balasEnemigas.length}`,
  'Determinismo en navegador: correcto. Capturas: ' + Object.keys(capturas).length,
].join('\n');
fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, informe }) });
