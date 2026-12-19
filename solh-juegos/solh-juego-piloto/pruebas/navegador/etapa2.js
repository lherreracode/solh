// Etapa 2: comparación de las escoltas anteriores y las nuevas, y las escoltas nuevas en cada situación dentro del juego.
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
import { crearArte } from '/apps/piloto/piloto/arte.js';
import { sprite, ESCOLTA, PALETA_AVION } from '/apps/piloto/piloto/pixel.js';
import { DURACION_RIZO, escoltasActivas } from '/apps/piloto/piloto/mundo.js';
import { escena, cargarMascota, paso } from '/pruebas/comun.js';
const mascota = await cargarMascota();
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const hojas = { lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'), cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')), superficie: await cargarSuperficie(base('enemies/')) };
const capturas = {}, informe = [];
{ // 1. Comparación (×6): clásica 1.0 (×2), procedural de la fase 1, nueva.
  const Z = 6, c = document.createElement('canvas'); c.width = 3 * 32 * Z + 40; c.height = 32 * Z + 20;
  const x = c.getContext('2d'); x.imageSmoothingEnabled = false; x.fillStyle = '#1d5c96'; x.fillRect(0, 0, c.width, c.height);
  const cl = sprite(ESCOLTA, PALETA_AVION), pr = crearArte(2).escolta[0], nu = hojas.escolta.lienzo('normal', 0);
  x.drawImage(cl, 10 + (32 * Z - cl.width * 2 * Z) / 2, 10 + (32 * Z - cl.height * 2 * Z) / 2, cl.width * 2 * Z, cl.height * 2 * Z);
  x.drawImage(pr, 20 + 32 * Z + (32 * Z - pr.width * Z) / 2, 10 + (32 * Z - pr.height * Z) / 2, pr.width * Z, pr.height * Z);
  x.drawImage(nu, 30 + 64 * Z, 10, 32 * Z, 32 * Z);
  capturas['etapa2-comparacion'] = c.toDataURL();
}
const Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
let pintor;
const paso1 = (j, e) => { paso(j, e); pintor.partida(j, { record: 0, alfa: 1, pasos: 1 }); };
const recogerE = j => { j.premios.push({ x: j.jugador.x, y: j.jugador.y, tipo: 'E', t: 0 }); paso1(j, Q); };
const enFormacion = j => { recogerE(j); for (let i = 0; i < 70; i++) paso1(j, Q); };
const casos = [
  ['entrando (premio E)', j => { recogerE(j); for (let i = 0; i < 14; i++) paso1(j, Q); }],
  ['en formación', j => enFormacion(j)],
  ['inclinación izquierda', j => { enFormacion(j); for (let i = 0; i < 25; i++) paso1(j, { ...Q, izq: true }); }],
  ['inclinación derecha', j => { enFormacion(j); for (let i = 0; i < 25; i++) paso1(j, { ...Q, der: true }); }],
  ['disparando', j => { enFormacion(j); j.potencia = 2; for (let i = 0; i < 9; i++) paso1(j, { ...Q, fuego: true }); }],
  ['rizo del jugador', j => { enFormacion(j); j.rizos = 2; paso1(j, { ...Q, rizo: true }); for (let i = 0; i < DURACION_RIZO / 2; i++) paso1(j, Q); }],
  ['impacto', j => { enFormacion(j); const d = escoltasActivas(j)[1]; j.balasEnemigas.push({ x: d.x, y: d.y, vx: 0, vy: 0 }); paso1(j, Q); paso1(j, Q); }],
  ['daño', j => { enFormacion(j); const d = escoltasActivas(j)[1]; j.balasEnemigas.push({ x: d.x, y: d.y, vx: 0, vy: 0 }); for (let i = 0; i < 8; i++) paso1(j, Q); }],
  ['destrucción', j => { enFormacion(j); const d = escoltasActivas(j)[1]; j.balasEnemigas.push({ x: d.x, y: d.y, vx: 0, vy: 0 }); for (let i = 0; i < 24; i++) paso1(j, Q); }],
  ['borde izquierdo', j => { enFormacion(j); for (let i = 0; i < 160; i++) paso1(j, { ...Q, izq: true }); for (let i = 0; i < 12; i++) paso1(j, Q); }],
  ['después del cambio de nivel', j => { enFormacion(j); j.fase = 'completo'; j.faseT = 219; for (let i = 0; i < 6; i++) paso1(j, Q); j.cartelT = 0; }],
  ['jugador derribado', j => { enFormacion(j); j.dios = false; j.jugador.inv = 0; j.balasEnemigas.push({ x: j.jugador.x, y: j.jugador.y, vx: 0, vy: 0 }); for (let i = 0; i < 10; i++) paso1(j, Q); }],
];
const W = 72, cols = 4, Z = 2, hoja = document.createElement('canvas');
hoja.width = cols * (W * 2 * Z + 10) + 10; hoja.height = Math.ceil(casos.length / cols) * (W * Z + 30) + 10;
const hx = hoja.getContext('2d'); hx.fillStyle = '#222'; hx.fillRect(0, 0, hoja.width, hoja.height); hx.imageSmoothingEnabled = false;
for (const [k, [nombre, hacer]] of casos.entries()) {
  const c = document.createElement('canvas'); c.width = 480; c.height = 640;
  const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  pintor = crearPintor(ctx, { mascota, escala: 2, hojas });
  const j = escena(1, { pasos: 40, fuego: () => false, potencia: 1, escoltas: 0 });
  j.dios = true; j.enemigos = []; j.balasEnemigas = []; j.mapa.eventos = []; j.cartelT = 0;
  hacer(j);
  const p = j.jugador, cx = Math.round(p.x * 2), cy = Math.round(p.y * 2);
  const ox = 10 + (k % cols) * (W * 2 * Z + 10), oy = 10 + Math.floor(k / cols) * (W * Z + 30);
  hx.drawImage(c, cx - W, cy - W / 2 - 4, W * 2, W, ox, oy, W * 2 * Z, W * Z);
  hx.fillStyle = '#fff'; hx.font = '14px sans-serif'; hx.fillText(nombre, ox, oy + W * Z + 16);
  informe.push(`${nombre}: ${j.escoltas.map(e => `${e.estado}@${Math.round(e.x - p.x)},${Math.round(e.y - p.y)}`).join(' ') || 'sin escoltas'} | jugador x=${Math.round(p.x)} nivel ${j.nivel}`);
}
capturas['etapa2-estados'] = hoja.toDataURL();
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, informe: informe.join('\n') }) });
