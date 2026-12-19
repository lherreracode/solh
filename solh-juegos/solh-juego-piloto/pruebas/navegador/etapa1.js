// Etapa 1: comparación del avión anterior y el nuevo, y el avión nuevo en cada estado dentro del juego (recortes ampliados del cuadro real).
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
import { crearArte } from '/apps/piloto/piloto/arte.js';
import { sprite, AVION, PALETA_AVION } from '/apps/piloto/piloto/pixel.js';
import { RESPAWN, DURACION_RIZO, ponerEscoltas } from '/apps/piloto/piloto/mundo.js';
import { escena, cargarMascota, paso } from '/pruebas/comun.js';
const mascota = await cargarMascota();
const hoja = await cargarHoja(new URL('/apps/piloto/piloto/sprites/player/lh-classic/', location.origin));
const capturas = {}, informe = [];
const Z = 3;

// 1. Comparación a tamaño de juego (×3): 1.0 clásico (240×320 → ×2 para igualar), procedural de la fase anterior, hoja nueva.
{
  const c = document.createElement('canvas'); c.width = 3 * 64 * Z + 40; c.height = 64 * Z + 40;
  const x = c.getContext('2d'); x.imageSmoothingEnabled = false; x.fillStyle = '#1d5c96'; x.fillRect(0, 0, c.width, c.height);
  const clasico = sprite(AVION, PALETA_AVION), proc = crearArte(2).lh[0], nuevo = hoja.lienzo('normal', 0);
  x.drawImage(clasico, 10 + (64 * Z - clasico.width * 2 * Z) / 2, 20 + (64 * Z - clasico.height * 2 * Z) / 2, clasico.width * 2 * Z, clasico.height * 2 * Z);
  x.drawImage(proc, 20 + 64 * Z + (64 * Z - proc.width * Z) / 2, 20 + (64 * Z - proc.height * Z) / 2, proc.width * Z, proc.height * Z);
  x.drawImage(nuevo, 30 + 128 * Z, 20, 64 * Z, 64 * Z);
  capturas['etapa1-comparacion'] = c.toDataURL();
}

// 2. Estados dentro del juego, en el modo mejorado (480×640), recortando 64×64 lógicos alrededor del avión.
const QUIETO = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const casos = [
  ['normal', j => { for (let i = 0; i < 30; i++) yield1(j, QUIETO); }],
  ['izquierda leve', j => { for (let i = 0; i < 2; i++) yield1(j, { ...QUIETO, izq: true }); }],
  ['izquierda', j => { for (let i = 0; i < 25; i++) yield1(j, { ...QUIETO, izq: true }); }],
  ['derecha', j => { for (let i = 0; i < 25; i++) yield1(j, { ...QUIETO, der: true }); }],
  ['subiendo', j => { for (let i = 0; i < 20; i++) yield1(j, { ...QUIETO, arr: true }); }],
  ['disparando', j => { j.potencia = 4; for (let i = 0; i < 8; i++) yield1(j, { ...QUIETO, fuego: true }); }],
  ['rizo (mitad)', j => { j.rizos = 3; yield1(j, { ...QUIETO, rizo: true }); for (let i = 0; i < DURACION_RIZO / 2; i++) yield1(j, QUIETO); }],
  ['invulnerable', j => { j.jugador.inv = 60; for (let i = 0; i < 5; i++) yield1(j, QUIETO); }],
  ['escoltas', j => { ponerEscoltas(j, 2); for (let i = 0; i < 5; i++) yield1(j, QUIETO); }],
  ['dañado (derribo)', j => { j.dios = false; j.jugador.inv = 0; j.balasEnemigas.push({ x: j.jugador.x, y: j.jugador.y, vx: 0, vy: 0 }); for (let i = 0; i < 8; i++) yield1(j, QUIETO); }],
  ['destrucción', j => { j.dios = false; j.jugador.inv = 0; j.balasEnemigas.push({ x: j.jugador.x, y: j.jugador.y, vx: 0, vy: 0 }); for (let i = 0; i < 30; i++) yield1(j, QUIETO); }],
  ['última vida (humo)', j => { j.vidas = 1; for (let i = 0; i < 40; i++) yield1(j, QUIETO); }],
];
let pintor, ctx;
function yield1(j, e) { paso(j, e); pintor.partida(j, { record: 0, alfa: 1, pasos: 1 }); }
const tam = 64 * 2, cols = 4, hoja2 = document.createElement('canvas');
hoja2.width = cols * (tam * 2 + 10) + 10; hoja2.height = Math.ceil(casos.length / cols) * (tam * 2 + 30) + 10;
const hx = hoja2.getContext('2d'); hx.fillStyle = '#222'; hx.fillRect(0, 0, hoja2.width, hoja2.height); hx.imageSmoothingEnabled = false;
for (const [k, [nombre, hacer]] of casos.entries()) {
  const c = document.createElement('canvas'); c.width = 480; c.height = 640;
  ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
  pintor = crearPintor(ctx, { mascota, escala: 2, hojas: { lh: hoja } });
  const j = escena(1, { pasos: 40, fuego: () => false, potencia: 1, escoltas: 0 });
  j.dios = true; j.enemigos = []; j.balasEnemigas = []; j.mapa.eventos = []; j.cartelT = 0;
  hacer(j);
  const p = j.jugador, cx = Math.round(p.x * 2), cy = Math.round(p.y * 2);
  const ox = 10 + (k % cols) * (tam * 2 + 10), oy = 10 + Math.floor(k / cols) * (tam * 2 + 30);
  hx.drawImage(c, cx - tam / 2, cy - tam / 2 - 10, tam, tam, ox, oy, tam * 2, tam * 2);
  hx.fillStyle = '#fff'; hx.font = '14px sans-serif'; hx.fillText(nombre, ox, oy + tam * 2 + 16);
  informe.push(`${nombre}: muerto=${p.muerto} rizo=${p.rizo} inv=${p.inv} vidas=${j.vidas} partículas=${pintor.particulas}`);
}
capturas['etapa1-estados'] = hoja2.toDataURL();
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas, informe: informe.join('\n') }) });
