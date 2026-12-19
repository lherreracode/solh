import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
const hojas = { lh: await cargarHoja(new URL('/apps/piloto/piloto/sprites/player/lh-classic/', location.origin)), escolta: await cargarHoja(new URL('/apps/piloto/piloto/sprites/escorts/', location.origin), 'escort.png'), cazas: await cargarCazas(new URL('/apps/piloto/piloto/sprites/enemies/fighters/', location.origin)), bombarderos: await cargarBombarderos(new URL('/apps/piloto/piloto/sprites/enemies/bombers/', location.origin)), superficie: await cargarSuperficie(new URL('/apps/piloto/piloto/sprites/enemies/', location.origin)) };
import { escena, cargarMascota, paso } from '/pruebas/comun.js';
const mascota = await cargarMascota();
const parametros = new URLSearchParams(location.search);
const prefijo = parametros.get('prefijo') ?? 'v2';
const capturas = {};
const ENTRADA = { izq: false, der: false, arr: false, aba: false, fuego: true, rizo: false };
function lienzo(escala) { const c = document.createElement('canvas'); c.width = 240 * escala; c.height = 320 * escala; const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false; return [c, ctx]; }
function guardar(nombre, c, ampliar) {
  const g = document.createElement('canvas'); g.width = c.width * ampliar; g.height = c.height * ampliar;
  const gc = g.getContext('2d'); gc.imageSmoothingEnabled = false; gc.drawImage(c, 0, 0, g.width, g.height);
  capturas[`${prefijo}-${nombre}`] = g.toDataURL('image/png');
}
const ESCENAS = [['nivel01-enemigos', 1, { pasos: 1250, fuego: () => false, potencia: 1, escoltas: 0 }], ['nivel01', 1, { pasos: 1700 }], ['nivel01-lanchas', 1, { pasos: 3150 }], ['nivel01-minijefe', 1, { jefeT: 150, fuego: (i, j) => !j.jefe && i % 3 !== 0 }], ['nivel07', 7, { pasos: 2000 }], ['nivel18', 18, { pasos: 2500 }], ['jefe1', 5, { jefeT: 400 }]];
for (const [modo, escala, ampliar] of [['clasico', 1, 2], ['mejorado', 2, 1]]) {
  const [c, ctx] = lienzo(escala);
  crearPintor(ctx, { mascota, escala, hojas }).pantallaTitulo({ t: 40, record: 123450, nivelMax: 8, nivelElegido: 3, mudo: false, modoGrafico: modo });
  guardar(`${modo}-titulo`, c, ampliar);
  for (const [nombre, n, op] of ESCENAS) {
    const j = escena(n, { ...op, pasos: Math.max(0, (op.pasos ?? 0) - 45) });
    const entrada = { ...ENTRADA, fuego: op.fuego ? false : true };
    if (nombre.includes('minijefe')) { j.jefe.componentes[0].hp = 0; j.jefe.hp = j.jefe.hpNucleo + j.jefe.componentes[1].hp; }
    const [c2, ctx2] = lienzo(escala);
    const p = crearPintor(ctx2, { mascota, escala, hojas });
    for (let i = 0; i < 45; i++) { paso(j, entrada); if (j.jefe) j.jefe.flash = 0; p.partida(j, { record: 99999, alfa: 1, pasos: 1 }); }
    p.partida(j, { record: 99999, alfa: 0.5, pasos: 0 });
    guardar(`${modo}-${nombre}`, c2, ampliar);
  }
}
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas }) });
