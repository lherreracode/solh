// Etapa 3: los 8 cazas enemigos dentro del juego (modo mejorado): vuelo, giro a cada lado, daño crítico, destrucción y avisos.
import { crearPintor } from '/apps/piloto/piloto/dibujo.js';
import { cargarHoja, cargarCazas, cargarBombarderos, cargarSuperficie } from '/apps/piloto/piloto/sprites.js';
import { TIPOS, paso } from '/apps/piloto/piloto/mundo.js';
import { escena, cargarMascota } from '/pruebas/comun.js';
const mascota = await cargarMascota();
const base = p => new URL('/apps/piloto/piloto/sprites/' + p, location.origin);
const hojas = { lh: await cargarHoja(base('player/lh-classic/')), escolta: await cargarHoja(base('escorts/'), 'escort.png'), cazas: await cargarCazas(base('enemies/fighters/')), bombarderos: await cargarBombarderos(base('enemies/bombers/')), superficie: await cargarSuperficie(base('enemies/')) };
const nocturno = hojas.cazas.nocturnal;
if (!nocturno) throw new Error('No cargó la hoja del caza nocturno');
for (const [anim, cantidad] of Object.entries({ normal: 4, izquierda: 4, derecha: 4, dano: 2, destruccion: 1 })) {
  if (nocturno.def.animaciones[anim]?.cuadros !== cantidad) throw new Error('Cuadros incompletos del nocturno: ' + anim);
}
const modelos = [['caza', 1], ['rojo', 1], ['pesado', 1], ['interceptor', 4], ['ataque', 6], ['elite', 9], ['nocturno', 17], ['experimental', 18]];
const estados = ['vuelo', 'giro der.', 'giro izq.', 'daño crítico', 'destrucción'];
const Q = { izq: false, der: false, arr: false, aba: false, fuego: false, rizo: false };
const W = 96, Z = 2, hoja = document.createElement('canvas');
hoja.width = estados.length * (W * Z + 8) + 120; hoja.height = modelos.length * (W * Z + 8) + 24;
const hx = hoja.getContext('2d'); hx.fillStyle = '#222'; hx.fillRect(0, 0, hoja.width, hoja.height); hx.imageSmoothingEnabled = false;
hx.fillStyle = '#fff'; hx.font = '13px sans-serif';
estados.forEach((e, i) => hx.fillText(e, 124 + i * (W * Z + 8), 16));
const informe = [];
for (const [fila, [tipo, nivel]] of modelos.entries()) {
  hx.fillStyle = '#fff'; hx.font = '13px sans-serif'; hx.fillText(`${tipo} (n${nivel})`, 4, 24 + fila * (W * Z + 8) + 20);
  for (const [col, estado] of estados.entries()) {
    const c = document.createElement('canvas'); c.width = 480; c.height = 640;
    const ctx = c.getContext('2d'); ctx.imageSmoothingEnabled = false;
    const pintor = crearPintor(ctx, { mascota, escala: 2, hojas });
    const j = escena(nivel, { pasos: 40, fuego: () => false, potencia: 1, escoltas: 0 });
    j.dios = true; j.enemigos = []; j.balasEnemigas = []; j.mapa.eventos = []; j.cartelT = 0; j.jugador.x = 60; j.jugador.y = 300;
    const T = TIPOS[tipo];
    const e = { tipo, w: T.w, h: T.h, hp: T.hp, hpMax: T.hp, t: 0, flash: 0, aviso: 0, fuegoT: 9999, x: 120, y: 120, x0: 120, y0: 120, ruta: 'quieto', lado: 1, fase: 0, escuadra: 0 };
    j.enemigos.push(e);
    const ver = () => pintor.partida(j, { record: 0, alfa: 1, pasos: 1 });
    for (let i = 0; i < 3; i++) { e.t++; ver(); }
    if (estado === 'giro der.') { e.px = e.x - 1; ver(); }
    if (estado === 'giro izq.') { e.px = e.x + 1; ver(); }
    if (estado === 'daño crítico') { e.hp = 1; if (T.hp === 1) { informe.push(`${tipo}: vida 1, no tiene daño crítico`); } ver(); }
    if (estado === 'destrucción') { e.hp = 0; paso(j, Q); for (let i = 0; i < 9; i++) { paso(j, Q); ver(); } }
    hx.drawImage(c, Math.round(e.x * 2) - W / 2, Math.round(120 * 2) - W / 2, W, W, 120 + col * (W * Z + 8), 24 + fila * (W * Z + 8), W * Z, W * Z);
  }
}
await fetch('/fin', { method: 'POST', body: JSON.stringify({ capturas: { 'etapa3-modelos': hoja.toDataURL() }, informe: informe.join('\n') || 'ok' }) });
